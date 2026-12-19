// The app's logic, apart from the DOM: a state machine over the engine's worker, its states the
// `State` union below, which a view (./view.ts) draws
// (docs/decisions/0045-app-typescript-vite.md).
import type { Golden } from "../edition";
import type { EngineClient } from "./engine/client";
import { errorOf, type Job, type Outcome } from "./engine/protocol";
import type { Foreign } from "./url";

/** What the app needs of the worker. */
export type Client = Pick<EngineClient, "load" | "open" | "random" | "next" | "find" | "stop" | "terminate">;

/** The load job: the edition's engine and GGUF, by hash. */
export type Load = Omit<Extract<Job, { type: "load" }>, "type">;

/** Tokens per page: presentation only, so a page size changes no address. */
export const PAGE = 256;

/** The self-test's sentence: the PoC's (docs/research/poc.md). Each edition's record pins the
 * golden values found for it ([selftest]), so it never changes. */
export const SAMPLE =
  "The library is composed of an indefinite number of rooms, and every book in it is a sentence someone might have written.";

/** What every state after the load has: the cap in tokens, a message about the last thing asked
 * that couldn't be done, why find is off for the session, if it is, the error popup's failure, if
 * the engine has stopped, and the link followed that this edition can't open, until a document
 * opens (home's warning). */
export type Shell = { cap: number; notice?: string; findOff?: string; failure?: Stopped; foreign?: Foreign };

/** A failure, as the worker protocol names it. */
export type Failure = Omit<Extract<Outcome, { type: "failed" }>, "type">;

/** What the engine was doing when it stopped: the error popup says so. */
export type Action = "open" | "random" | "retrieve" | "find" | "selftest";

/** The error popup, over the state shown when the engine stopped after the load, doing `action`
 * (page `number`, retrieving). Its retry loads a new worker, `restart` its progress in bytes (`total`
 * 0 until known), then closes the popup, which leaves that state, and does the action again. */
export type Stopped = { action: Action; number?: number; error: Failure; restart?: { done: number; total: number } };

/** Whether the error popup is up. */
export const stopped = (state: State): boolean => "failure" in state && !!state.failure;

/** A token as shown: its text, and its cost in bits, for display only. A character split across
 * tokens is the text of the token that completes it. */
export type Piece = { text: string; bits: number };

/** A page of the open document: page `page` of the `pages` retrieved so far (from 1), its tokens as
 * `pieces`, the document's `tokens` and `bits` so far, and whether it ended at its end of text
 * (`pages` is then all of them; at the token limit it would have gone on). */
export type Page = { address: string; page: number; pages: number; pieces: Piece[]; tokens: number; bits: number; ended: boolean };

/** What the self-test found: whether `text` and `shortest` came back as `SAMPLE` and `address`,
 * and, if the edition has golden values, whether `address` and the fingerprint are theirs
 * (`golden`); the decode's tokens, bits (end-of-text's included) and coder fingerprint, if it ended. */
export type SelfTest = { pass: boolean; golden?: boolean; address: string; text: string; shortest: string; tokens: number; bits: number; fingerprint?: number };

export type State =
  /** The boot screen: the engine and the GGUF loading, `done` of `total` bytes (0 before the
   * download's length is known). */
  | { name: "loading"; done: number; total: number }
  /** The boot screen with what failed: `error.name` as the worker protocol names it
   * (`Download`, `File`, `Memory`, `Trap`, `Worker`, …). Retry loads in a new worker, then does
   * again what failed, if it wasn't the load. */
  | { name: "error"; error: Failure }
  | (Shell &
      (
        /** No document open. */
        | { name: "home" }
        /** Page `page.page` arriving; first, if the worker doesn't have the document open, the
         * `page.tokens` before it decoded again unshown, `catchingUp` of them so far. */
        | { name: "retrieving"; page: Page; catchingUp?: number }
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
        /** The self-test, `running`, then its `result` unless stopped or it couldn't run;
         * `golden`, the edition's values it's checked against, if it has them. */
        | { name: "selftest"; running: boolean; result?: SelfTest; golden?: Golden }
      ));

export type Found = { address: string; tokens: number; dropped: boolean };

/** The panels over the reader: what they're over waits, and Esc leaves them. */
export const isPanel = (name: State["name"]): name is "find" | "selftest" => name === "find" || name === "selftest";

/** The open document as far as it's retrieved. */
type Doc = {
  address: string;
  /** Each page's tokens, the last maybe in part. */
  pages: Piece[][];
  /** The page shown, from 1. */
  page: number;
  tokens: number;
  /** The bits of the tokens shown. */
  bits: number;
  /** Whether the current worker has the document open at `tokens`: not after a retry in a new
   * worker, which decodes them again, unshown, first (docs/decisions/0064-error-popup-after-the-load.md). */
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
  /** Find's box's text as typed while a find ran: `edit` takes it once the find ends. */
  #typed: string | undefined;
  #doc: Doc | undefined;
  /** The latest load or action: an older one's replies change nothing. */
  #generation = 0;
  /** What runs once loaded, the latest asked for: the retry of what failed (unless it was the
   * load), or a link followed before the load ended. */
  #redo: (() => Promise<void>) | undefined;
  /** The link followed that this edition can't open, until a document opens. */
  #foreign: Foreign | undefined;
  readonly #load: Load;
  readonly #spawn: () => Client;
  readonly #onChange: (state: State) => void;
  readonly #golden: Golden | undefined;

  /** `spawn` gives a client on a new worker: one per load (docs/decisions/0052-only-find-slot-fallible.md).
   * `onChange` sees every change of state: the view. `golden`, the edition's self-test values, if
   * it has them. */
  constructor(load: Load, spawn: () => Client, onChange: (state: State) => void, golden?: Golden) {
    this.#load = load;
    this.#spawn = spawn;
    this.#onChange = onChange;
    this.#golden = golden;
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
   * retry, which then does again what failed. `quiet`, the error popup's retry, shows its progress
   * in the popup rather than on the boot screen, and closes the popup once loaded. */
  async load(quiet = false): Promise<void> {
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
    if (!quiet) this.#set(LOADING);
    try {
      const loaded = await client.load(this.#load, (done, total) => {
        if (current()) this.#set(quiet ? this.#restarting(done, total) : { name: "loading", done, total });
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
    // The popup closes, over what the action shows as it runs again.
    if (quiet && stopped(this.#state)) this.#set({ ...this.#state, failure: undefined } as State);
    const redo = this.#redo;
    this.#redo = undefined;
    if (redo) await redo();
    else this.#set(this.#reading());
  }

  /** The engine stopped: its worker is taken as dead. Doing `action` after the load, the error
   * popup over what's shown; otherwise the error screen. Either's retry loads, then runs `redo`
   * (docs/decisions/0064-error-popup-after-the-load.md). */
  #fail(error: unknown, redo?: () => Promise<void>, action?: Omit<Stopped, "error">) {
    const e = errorOf(error);
    const failure = { name: e.name, message: e.message };
    this.#loaded = false;
    this.#redo = redo;
    const state = this.#state;
    if (!action || state.name === "loading" || state.name === "error") return this.#set({ name: "error", error: failure });
    this.#set({ ...state, failure: { ...action, error: failure } });
  }

  /** The error popup's retry: a new worker loads, its progress in the popup, nothing else working;
   * then the popup goes, and the action is done again, its progress shown as if it hadn't failed. */
  retry(): Promise<void> {
    const state = this.#state;
    if (!stopped(state) || (state as Shell).failure?.restart) return Promise.resolve();
    this.#set(this.#restarting(0, 0));
    return this.load(true);
  }

  /** The error popup's state, its retry's load at `done` of `total` bytes. */
  #restarting(done: number, total: number): State {
    const state = this.#state as Exclude<State, { name: "loading" | "error" }>;
    return { ...state, failure: { ...state.failure!, restart: { done, total } } };
  }

  #shell(notice?: string): Shell {
    return { cap: this.#cap, findOff: this.#findOff, ...(notice && { notice }), ...(this.#foreign && { foreign: this.#foreign }) };
  }

  /** A new action on the loaded worker, the running one stopped; undefined before a load, and once
   * the engine has stopped: a link followed then waits for the retry's load. */
  #start(): { client: Client; current: () => boolean } | undefined {
    const client = this.#client;
    if (!client || !this.#loaded) return;
    client.stop();
    return { client, current: this.#next() };
  }

  /** Whether a page is being retrieved or a panel or the error popup is up: Prev and Next wait. */
  get #busy(): boolean {
    return this.#state.name === "retrieving" || stopped(this.#state) || isPanel(this.#state.name);
  }

  #page(doc: Doc): Page {
    const n = doc.page;
    // A copy: a state is a snapshot, and the page grows.
    return { address: doc.address, page: n, pages: doc.pages.length, pieces: doc.pages[n - 1].slice(), tokens: doc.tokens, bits: doc.bits, ended: doc.ended?.end === "eot" };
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
   * reader where they were, told why. `link`, a link followed: home's warning of the last one goes. */
  open(address: string, link = false): Promise<void> {
    if (link) this.#foreign = undefined;
    return this.#open("open", (client) => client.open(address));
  }

  /** Opens a random document, and retrieves its first page. */
  random(): Promise<void> {
    return this.#open("random", (client) => client.random());
  }

  /** Opens the document `job` opens. Asked before the load ends (a link, at start), it waits for
   * the load, replacing what was waiting. */
  async #open(kind: "open" | "random", job: (client: Client) => ReturnType<Client["open"]>): Promise<void> {
    const action = this.#start();
    if (!action) {
      this.#redo = () => this.#open(kind, job);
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
      return this.#fail(e, () => this.#open(kind, job), { action: kind });
    }
    if (!action.current()) return;
    if (opened.type !== "opened") {
      // Stopped before it ran: the open document as it was.
      if (doc) doc.open = wasOpen;
      return this.#set(this.#reading());
    }
    this.#foreign = undefined;
    this.#doc = { address: opened.address, pages: [], page: 1, tokens: 0, bits: 0, open: true, utf8: new TextDecoder() };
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

  /** Stops what's running: a page being retrieved stays as far as it got; a find, where it was.
   * Not a load: the error popup's retry loads under the state shown, its STOP still on. */
  stop(): void {
    if (this.#loaded) this.#client?.stop();
  }

  /** Retrieves page `n` of the open document, the last one or the one after it, its tokens shown
   * as they come. */
  async #retrieve(n: number, { client, current }: { client: Client; current: () => boolean }): Promise<void> {
    const doc = this.#doc!;
    doc.page = n;
    if (doc.pages.length < n) doc.pages.push([]);
    const show = (catchingUp?: number) =>
      current() &&
      // Nothing before the page to decode again: no 0/0 meter.
      this.#set({ name: "retrieving", page: this.#page(doc), ...(catchingUp !== undefined && doc.tokens > 0 && { catchingUp }), ...this.#shell() });
    let outcome;
    try {
      if (!doc.open && (await this.#resume(doc, client, current, show)).type === "stopped") outcome = { type: "stopped" as const };
      else {
        show();
        outcome = await client.next(n * PAGE - doc.tokens, (bytes, bits) => {
          // End-of-text has no bytes, and isn't counted or shown.
          if (!bytes.length) return;
          doc.pages[n - 1].push({ text: doc.utf8.decode(bytes, { stream: true }), bits });
          doc.tokens++;
          doc.bits += bits;
          show();
        });
      }
    } catch (error) {
      if (current())
        this.#fail(
          error,
          async () => {
            const action = this.#start();
            if (action) await this.#retrieve(n, action);
          },
          { action: "retrieve", number: n },
        );
      return;
    }
    if (outcome.type === "ended") {
      // Bytes of a character never completed: shown with the last token.
      const rest = doc.utf8.decode();
      const pieces = doc.pages[n - 1];
      const last = pieces.at(-1);
      if (rest && last) pieces[pieces.length - 1] = { ...last, text: last.text + rest };
      // A page of end-of-text alone: the bytes are the previous page's last token's, shown here.
      else if (rest) pieces.push({ text: rest, bits: 0 });
      doc.ended = { end: outcome.end, shortest: outcome.shortest, fingerprint: outcome.fingerprint };
    }
    if (current()) this.#set(this.#reading());
  }

  /** Opens `doc` in a new worker, at the tokens already shown, decoding them again unshown, `done`
   * of them so far shown as they go: a long wait otherwise looks frozen. */
  async #resume(doc: Doc, client: Client, current: () => boolean, show: (done: number) => void) {
    let done = 0;
    show(done);
    const opened = await client.open(doc.address);
    // Stopped before it ran: nothing open to go on from.
    if (opened.type !== "opened") return opened;
    const outcome = await client.next(doc.tokens, () => show(++done));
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
    const state = (s: { finding: boolean; done?: number; total?: number; found?: Found }, notice?: string) => {
      this.#set({ name: "find", text, done: 0, total: 0, ...s, ...this.#shell(notice) });
      // The text changed while it ran: what it found, or why it couldn't, goes.
      if (!s.finding && this.#typed !== undefined) this.edit(this.#typed);
    };
    this.#typed = undefined;
    state({ finding: true });
    let outcome;
    try {
      outcome = await action.client.find(text, (done, total) => action.current() && state({ finding: true, done, total }));
    } catch (error) {
      if (action.current())
        this.#findFailed(
          error,
          () => this.find(text),
          "find",
          (notice, off) => (off ? this.#set(this.#reading(notice)) : state({ finding: false }, notice)),
        );
      return;
    }
    if (!action.current()) return;
    if (outcome.type !== "found") return state({ finding: false }, "Stopped.");
    const { type: _, ...found } = outcome;
    state({ finding: false, found });
  }

  /** Find's box now holds `text`: what was found for another text, or why it couldn't be, goes,
   * so finding runs again. A find running goes on, and its result
   * goes once it ends. */
  edit(text: string): void {
    const state = this.#state;
    if (state.name !== "find" || stopped(state)) return;
    if (state.finding) return void (this.#typed = text);
    this.#typed = undefined;
    if (text === state.text) return;
    this.#set({ name: "find", text, finding: false, done: 0, total: 0, ...this.#shell() });
  }

  /** Closes the open document, stopping what's running, and goes home: a link with no address, or
   * `foreign`, one this edition can't open, which home warns of. Before the load ends, that's what
   * it does once loaded, instead of what was waiting. */
  close(foreign?: Foreign): void {
    this.#doc = undefined;
    this.#foreign = foreign;
    const home = async () => this.#set(this.#reading());
    if (this.#start()) void home();
    else this.#redo = foreign ? home : undefined;
  }

  /** A failure in a job that used find's slot: out of memory, find is off for the session; a text
   * the slot can't take is said; either is `told` (`off` for the first). Anything else is the error
   * popup's, whose retry runs `redo` (docs/decisions/0052-only-find-slot-fallible.md). */
  #findFailed(error: unknown, redo: () => Promise<void>, action: Action, told: (notice: string, off: boolean) => void) {
    const e = errorOf(error);
    if (e.name === "Memory") this.#findOff = e.message;
    if (e.name === "Memory" || e.name === "Cap" || e.name === "TooLong") return told(e.message, e.name === "Memory");
    this.#fail(e, redo, { action });
  }

  /** Runs the self-test: finds `SAMPLE`, opens the address found and decodes it to its end, in
   * the open document's decoder, which then decodes that document again, unshown, on Next
   * (docs/decisions/0060-self-test-in-the-open-documents-decoder.md), and compares what it got
   * with the edition's golden values, if it has them
   * (docs/decisions/0066-self-test-golden-values-in-the-record.md). With find off, it can't run. */
  async selfTest(): Promise<void> {
    const state = (running: boolean, result?: SelfTest, notice?: string) =>
      this.#set({ name: "selftest", running, ...(result && { result }), ...(this.#golden && { golden: this.#golden }), ...this.#shell(notice) });
    if (this.#findOff) {
      if (this.#loaded) state(false, undefined, "The self-test needs find, which is off.");
      return;
    }
    const action = this.#start();
    if (!action) return;
    state(true);
    const phase = { finding: true };
    let result;
    try {
      result = await this.#selfTest(action, phase);
    } catch (error) {
      if (!action.current()) return;
      const redo = () => this.selfTest();
      // Only find's job uses find's slot: the decoder's failures are the error popup's.
      if (phase.finding) this.#findFailed(error, redo, "selftest", (notice) => state(false, undefined, notice));
      else this.#fail(error, redo, { action: "selftest" });
      return;
    }
    if (action.current()) state(false, result, result ? undefined : "Stopped.");
  }

  /** The self-test's jobs: what it found, or undefined if stopped or replaced by a later action,
   * whose jobs may already be queued after it. `phase.finding` is false once find has ended. */
  async #selfTest({ client, current }: { client: Client; current: () => boolean }, phase: { finding: boolean }): Promise<SelfTest | undefined> {
    const found = await client.find(SAMPLE);
    phase.finding = false;
    if (found.type !== "found" || !current()) return;
    // From here the decoder is the self-test's.
    if (this.#doc) this.#doc.open = false;
    const opened = await client.open(found.address);
    if (opened.type !== "opened" || !current()) return;
    const utf8 = new TextDecoder();
    let [text, bits] = ["", 0];
    const outcome = await client.next(this.#cap, (bytes, b) => {
      text += utf8.decode(bytes, { stream: true });
      bits += b;
    });
    if (outcome.type === "stopped") return;
    text += utf8.decode();
    // Not ended within the cap, it has no shortest address: a failure.
    const ended = outcome.type === "ended" ? outcome : undefined;
    const shortest = ended?.shortest ?? "";
    const { address } = found;
    const g = this.#golden;
    const golden = g && { golden: address === g.address && ended?.fingerprint === g.fingerprint };
    const pass = text === SAMPLE && shortest === address && !found.dropped && golden?.golden !== false;
    const fingerprint = ended && { fingerprint: ended.fingerprint };
    return { pass, ...golden, address, text, shortest, tokens: outcome.tokens, bits, ...fingerprint };
  }

  /** Leaves find or the self-test, stopping it if it's running: back to the document, or home. */
  back(): void {
    if (!isPanel(this.#state.name) || !this.#start()) return;
    this.#set(this.#reading());
  }
}
