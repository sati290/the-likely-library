// The app's logic, apart from the DOM: a state machine over the engine's worker, its states named
// as in docs/ui/README.md#states, which a view (./view.ts) draws. Phase 5 swaps the view; this
// stays (docs/decisions/0045-app-typescript-vite.md).
import type { EngineClient } from "./engine/client";
import { errorOf, type Job } from "./engine/protocol";

/** What the app needs of the worker. */
export type Client = Pick<EngineClient, "load" | "open" | "random" | "next" | "find" | "stop" | "terminate">;

/** The load job: the edition's engine and GGUF, by hash. */
export type Load = Omit<Extract<Job, { type: "load" }>, "type">;

/** Tokens per page: presentation only, so a page size changes no address. */
export const PAGE = 256;

/** What every state after the load has: the cap in tokens, a message about the last thing asked
 * that couldn't be done, and why find is off for the session, if it is. */
export type Shell = { cap: number; notice?: string; findOff?: string };

/** A page of the open document: page `page` of the `pages` retrieved so far (from 1), the
 * document's `tokens` so far. */
export type Page = { address: string; page: number; pages: number; text: string; tokens: number };

export type State =
  /** The boot screen: the engine and the GGUF loading, `done` of `total` bytes (0 before the
   * download's length is known). */
  | { name: "loading"; done: number; total: number }
  /** The boot screen with what failed: `error.name` as the worker protocol names it
   * (`Download`, `File`, `Memory`, `Trap`, `Worker`, …). Retry loads in a new worker, then does
   * again what failed, if it wasn't the load. */
  | { name: "error"; error: { name: string; message: string } }
  | (Shell &
      (
        /** No document open. */
        | { name: "home" }
        /** Page `page.page` arriving. */
        | { name: "retrieving"; page: Page }
        /** A whole page, the document going on after it. */
        | { name: "page"; page: Page }
        /** The last page retrieved, stopped part way. */
        | { name: "stopped"; page: Page }
        /** The last page, at the end of the text: the document's shortest address, and its coder
         * fingerprint. */
        | { name: "end"; page: Page; shortest: string; fingerprint: number }
        /** The last page, at the token limit; the document's coder fingerprint. */
        | { name: "limit"; page: Page; fingerprint: number }
        /** Finding `text`: `done` of `total` steps until `found`. */
        | { name: "find"; text: string; finding: boolean; done: number; total: number; found?: Found }
      ));

export type Found = { address: string; tokens: number; dropped: boolean };

/** The open document as far as it's retrieved. */
type Doc = {
  address: string;
  /** Each page's text, the last maybe in part. */
  pages: string[];
  /** The page shown, from 1. */
  page: number;
  tokens: number;
  /** Whether the current worker has the document open at `tokens`: not after a retry in a new
   * worker, which decodes them again, unshown, first (docs/decisions/0057-retry-does-again-what-failed.md). */
  open: boolean;
  utf8: TextDecoder;
  ended?: { end: "eot" | "cap"; shortest: string; fingerprint: number };
};

/** The state the app starts in, and each load starts from. */
const LOADING: State = { name: "loading", done: 0, total: 0 };

/** Whether the document's last page retrieved is short of a whole page. */
const partial = (doc: Doc) => doc.tokens < doc.pages.length * PAGE;

export class App {
  #state = LOADING;
  #client: Client | undefined;
  /** Whether `#client` has loaded: actions wait for it. */
  #loaded = false;
  #cap = 0;
  #findOff: string | undefined;
  #doc: Doc | undefined;
  /** The latest load or action: an older one's replies change nothing. */
  #generation = 0;
  /** What runs once loaded, the latest asked for: the error screen's retry of what failed (unless
   * it was the load), or a link followed before the load ended. */
  #redo: (() => Promise<void>) | undefined;
  readonly #load: Load;
  readonly #spawn: () => Client;
  readonly #onChange: (state: State) => void;

  /** `spawn` gives a client on a new worker: one per load (docs/decisions/0052-only-find-slot-fallible.md).
   * `onChange` sees every change of state: the view. */
  constructor(load: Load, spawn: () => Client, onChange: (state: State) => void) {
    this.#load = load;
    this.#spawn = spawn;
    this.#onChange = onChange;
  }

  get state(): State {
    return this.#state;
  }

  #set(state: State) {
    this.#state = state;
    this.#onChange(state);
  }

  /** A new generation: `current` says whether a later load or action has replaced it. */
  #next(): () => boolean {
    const generation = ++this.#generation;
    return () => generation === this.#generation;
  }

  /** Loads the edition in a new worker, the last one terminated: at start, and the error screen's
   * retry, which then does again what failed. */
  async load(): Promise<void> {
    this.#client?.terminate();
    this.#loaded = false;
    const current = this.#next();
    let client: Client;
    try {
      client = this.#client = this.#spawn();
    } catch (error) {
      // No worker to load in (the browser refused one): the error screen, whose retry tries again.
      this.#client = undefined;
      return this.#fail(error, this.#redo);
    }
    this.#set(LOADING);
    try {
      const loaded = await client.load(this.#load, (done, total) => {
        if (current()) this.#set({ name: "loading", done, total });
      });
      if (!current()) return;
      // Nothing stops a load but a new one, which `current` has dropped.
      if (loaded.type !== "loaded") throw new Error(`the load ended ${loaded.type}`);
      this.#cap = loaded.cap;
    } catch (error) {
      if (current()) this.#fail(error, this.#redo);
      return;
    }
    this.#loaded = true;
    if (this.#doc) this.#doc.open = false;
    const redo = this.#redo;
    this.#redo = undefined;
    if (redo) await redo();
    else this.#set(this.#reading());
  }

  /** The error screen; its retry loads, then runs `redo`. */
  #fail(error: unknown, redo?: () => Promise<void>) {
    const e = errorOf(error);
    this.#redo = redo;
    this.#set({ name: "error", error: { name: e.name, message: e.message } });
  }

  #shell(notice?: string): Shell {
    return { cap: this.#cap, findOff: this.#findOff, ...(notice && { notice }) };
  }

  /** A new action on the loaded worker, the running one stopped; undefined before a load, and on
   * the error screen, whose worker may be dead: a link followed there waits for the retry's load. */
  #start(): { client: Client; current: () => boolean } | undefined {
    const client = this.#client;
    if (!client || !this.#loaded || this.#state.name === "error") return;
    client.stop();
    return { client, current: this.#next() };
  }

  /** Whether a page is being retrieved or find is up: Prev and Next wait. */
  get #busy(): boolean {
    return this.#state.name === "retrieving" || this.#state.name === "find";
  }

  #page(doc: Doc): Page {
    const n = doc.page;
    return { address: doc.address, page: n, pages: doc.pages.length, text: doc.pages[n - 1], tokens: doc.tokens };
  }

  /** The open document's page shown, or home: what the reader is on outside find. */
  #reading(notice?: string): State {
    const doc = this.#doc;
    const shell = this.#shell(notice);
    if (!doc) return { name: "home", ...shell };
    const page = this.#page(doc);
    if (doc.page < doc.pages.length) return { name: "page", page, ...shell };
    if (doc.ended?.end === "eot") return { name: "end", page, shortest: doc.ended.shortest, fingerprint: doc.ended.fingerprint, ...shell };
    if (doc.ended) return { name: "limit", page, fingerprint: doc.ended.fingerprint, ...shell };
    return { name: partial(doc) ? "stopped" : "page", page, ...shell };
  }

  /** Opens the document at `address`, and retrieves its first page. A malformed address leaves the
   * reader where they were, told why. */
  open(address: string): Promise<void> {
    return this.#open((client) => client.open(address));
  }

  /** Opens a random document, and retrieves its first page. */
  random(): Promise<void> {
    return this.#open((client) => client.random());
  }

  /** Opens the document `job` opens. Asked before the load ends (a link, at start), it waits for
   * the load, replacing what was waiting. */
  async #open(job: (client: Client) => ReturnType<Client["open"]>): Promise<void> {
    const action = this.#start();
    if (!action) {
      this.#redo = () => this.#open(job);
      return;
    }
    // Once the job runs, the worker has dropped the open document: until it's known not to have,
    // Next resumes it.
    const doc = this.#doc;
    const wasOpen = doc?.open ?? false;
    if (doc) doc.open = false;
    let opened;
    try {
      opened = await job(action.client);
    } catch (error) {
      if (!action.current()) return;
      const e = errorOf(error);
      // The worker goes on, the open document as it was (docs/decisions/0052-only-find-slot-fallible.md).
      if (e.name === "Address") {
        if (doc) doc.open = wasOpen;
        return this.#set(this.#reading(e.message));
      }
      return this.#fail(e, () => this.#open(job));
    }
    if (!action.current()) return;
    if (opened.type !== "opened") {
      // Stopped before it ran: the open document as it was.
      if (doc) doc.open = wasOpen;
      return this.#set(this.#reading());
    }
    this.#doc = { address: opened.address, pages: [], page: 1, tokens: 0, open: true, utf8: new TextDecoder() };
    await this.#retrieve(1, action);
  }

  /** Shows the next page: one retrieved already, or the next retrieved, or the rest of a stopped
   * one. */
  async next(): Promise<void> {
    const doc = this.#doc;
    if (!doc || this.#busy) return;
    if (doc.page < doc.pages.length) {
      doc.page++;
      return this.#set(this.#reading());
    }
    if (doc.ended) return;
    const action = this.#start();
    if (action) await this.#retrieve(partial(doc) ? doc.page : doc.page + 1, action);
  }

  /** Shows the page before. */
  prev(): void {
    const doc = this.#doc;
    if (!doc || doc.page === 1 || this.#busy) return;
    doc.page--;
    this.#set(this.#reading());
  }

  /** Stops what's running: a page being retrieved stays as far as it got; a find, where it was. */
  stop(): void {
    this.#client?.stop();
  }

  /** Retrieves page `n` of the open document, the last one or the one after it, its tokens shown
   * as they come. */
  async #retrieve(n: number, { client, current }: { client: Client; current: () => boolean }): Promise<void> {
    const doc = this.#doc!;
    doc.page = n;
    if (doc.pages.length < n) doc.pages.push("");
    const show = () => current() && this.#set({ name: "retrieving", page: this.#page(doc), ...this.#shell() });
    show();
    let outcome;
    try {
      if (!doc.open && (await this.#resume(doc, client, current)).type === "stopped") outcome = { type: "stopped" as const };
      else
        outcome = await client.next(n * PAGE - doc.tokens, (bytes) => {
          // End-of-text has no bytes, and isn't counted.
          if (!bytes.length) return;
          doc.pages[n - 1] += doc.utf8.decode(bytes, { stream: true });
          doc.tokens++;
          show();
        });
    } catch (error) {
      if (current())
        this.#fail(error, async () => {
          const action = this.#start();
          if (action) await this.#retrieve(n, action);
        });
      return;
    }
    if (outcome.type === "ended") {
      doc.pages[n - 1] += doc.utf8.decode();
      doc.ended = { end: outcome.end, shortest: outcome.shortest, fingerprint: outcome.fingerprint };
    }
    if (current()) this.#set(this.#reading());
  }

  /** Opens `doc` in a new worker, at the tokens already shown, decoding them again unshown. */
  async #resume(doc: Doc, client: Client, current: () => boolean) {
    const opened = await client.open(doc.address);
    // Stopped before it ran: nothing open to go on from.
    if (opened.type !== "opened") return opened;
    const outcome = await client.next(doc.tokens, () => {});
    // Not once a later action has started: it may have opened another document.
    if (outcome.type !== "stopped" && current()) doc.open = true;
    return outcome;
  }

  /** Finds `text`'s address; the open document stays where it was, stopped if it was being
   * retrieved. A text find can't take stays in find, told why; find out of memory turns find off
   * for the session and goes back to the document (docs/decisions/0052-only-find-slot-fallible.md). */
  async find(text: string): Promise<void> {
    if (this.#findOff) return;
    const action = this.#start();
    if (!action) return;
    const state = (s: { finding: boolean; done?: number; total?: number; found?: Found }, notice?: string) =>
      this.#set({ name: "find", text, done: 0, total: 0, ...s, ...this.#shell(notice) });
    state({ finding: true });
    let outcome;
    try {
      outcome = await action.client.find(text, (done, total) => action.current() && state({ finding: true, done, total }));
    } catch (error) {
      if (!action.current()) return;
      const e = errorOf(error);
      if (e.name === "Memory") {
        this.#findOff = e.message;
        return this.#set(this.#reading(e.message));
      }
      if (e.name === "Cap" || e.name === "TooLong") return state({ finding: false }, e.message);
      return this.#fail(e, () => this.find(text));
    }
    if (!action.current()) return;
    if (outcome.type !== "found") return state({ finding: false }, "Stopped.");
    const { type: _, ...found } = outcome;
    state({ finding: false, found });
  }

  /** Closes the open document, stopping what's running, and goes home, told `notice` if given: a
   * link with no address, or one this edition can't open. Before the load ends, that's what it
   * does once loaded, instead of what was waiting. */
  close(notice?: string): void {
    this.#doc = undefined;
    const home = async () => this.#set(this.#reading(notice));
    if (this.#start()) void home();
    else this.#redo = notice ? home : undefined;
  }

  /** Leaves find, stopping it if it's running: back to the document, or home. */
  back(): void {
    if (this.#state.name !== "find" || !this.#start()) return;
    this.#set(this.#reading());
  }
}
