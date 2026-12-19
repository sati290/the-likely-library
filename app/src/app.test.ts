// The app's state machine (./app.ts) on fake clients: no worker, no engine, no DOM.
import { describe, expect, it } from "vitest";
import type { Golden } from "../edition";
import { App, PAGE, SAMPLE, type Client, type Load, type State } from "./app";
import { WorkerError, type Job, type Outcome } from "./engine/protocol";

const LOAD: Load = { edition: "test", engine: "e".repeat(64), gguf: "g".repeat(64) };
const CAP = 4 * PAGE;
const ADDRESS = "abc";

type Pending = {
  job: Job;
  /** A job's progress or tokens, as the test sends them. */
  onProgress?: (...args: any[]) => void;
  resolve: (outcome: Outcome) => void;
  reject: (error: Error) => void;
};

/** A client whose jobs the test ends by hand; `stop` ends every one pending as `stopped`, as the
 * worker does. */
function fake() {
  const jobs: Pending[] = [];
  const send = (job: Job, onProgress?: Pending["onProgress"]) =>
    new Promise<Outcome>((resolve, reject) => jobs.push({ job, onProgress, resolve, reject }));
  const client = {
    terminated: false,
    jobs,
    load: (job: Load, onProgress?: (done: number, total: number) => void) => send({ type: "load", ...job }, onProgress),
    open: (address: string) => send({ type: "open", address }),
    random: () => send({ type: "random" }),
    next: (count: number, onToken: (bytes: Uint8Array, bits: number) => void) => send({ type: "next", count }, onToken),
    find: (text: string, onProgress?: (done: number, total: number) => void) => send({ type: "find", text }, onProgress),
    stop() {
      for (const p of jobs.splice(0)) p.resolve({ type: "stopped" });
    },
    terminate() {
      client.terminated = true;
    },
    /** The oldest job pending, which must be of type `type`, taken off the list. */
    take(type: Job["type"]) {
      const p = jobs.shift();
      expect(p?.job.type).toBe(type);
      return p!;
    },
    /** Ends the oldest job, of type `type`, with `outcome`. */
    end(type: Job["type"], outcome: Outcome) {
      client.take(type).resolve(outcome);
    },
    fail(type: Job["type"], name: string) {
      client.take(type).reject(new WorkerError(name, `${name} failed`));
    },
    /** Sends `text`'s bytes as tokens to the oldest job, a `next`, one byte each, then ends it. */
    tokens(text: string, outcome: Outcome) {
      const p = client.take("next");
      for (const byte of new TextEncoder().encode(text)) p.onProgress!(Uint8Array.of(byte), 1);
      p.resolve(outcome);
    },
  };
  return client;
}

/** Lets the app's awaits run. */
const settle = () => new Promise((resolve) => setTimeout(resolve));

/** An app on fake clients, each new one in `clients`, and every state it went through; `golden`,
 * the edition's self-test values. */
function app(golden?: Golden) {
  const clients: ReturnType<typeof fake>[] = [];
  const states: State[] = [];
  const a = new App(
    LOAD,
    () => {
      clients.push(fake());
      return clients.at(-1)! as unknown as Client;
    },
    (s) => states.push(s),
    golden,
  );
  return { app: a, clients, states, last: () => clients.at(-1)! };
}

/** An app loaded, at home. */
async function home(golden?: Golden) {
  const t = app(golden);
  const loading = t.app.load();
  t.last().end("load", { type: "loaded", sha256: LOAD.gguf, cap: CAP });
  await loading;
  return t;
}

/** An app with `ADDRESS` open, its first page retrieved: `text`, ending as `outcome`. */
async function reading(text = "x".repeat(PAGE), outcome: Outcome = { type: "paused", tokens: PAGE }) {
  const t = await home();
  const opening = t.app.open(ADDRESS);
  t.last().end("open", { type: "opened", address: ADDRESS });
  await settle();
  t.last().tokens(text, outcome);
  await opening;
  return t;
}

/** Page `n` of `pages`, its ASCII `text` sent a byte a token, at 1 bit each (`fake().tokens`). */
const page = (n: number, pages: number, text: string, tokens: number, ended = false) => {
  const pieces = [...text].map((c) => ({ text: c, bits: 1 }));
  return { address: ADDRESS, page: n, pages, pieces, tokens, bits: tokens, ended };
};

/** The text of the state's page. */
const shown = (state: State) => ("page" in state ? state.page.pieces.map((p) => p.text).join("") : undefined);

describe("App: the load", () => {
  it("loads with progress, then opens the library", async () => {
    const { app: a, clients, states } = app();
    const loading = a.load();
    expect(clients[0].jobs[0].job).toEqual({ type: "load", ...LOAD });
    clients[0].jobs[0].onProgress!(10, 100);
    clients[0].end("load", { type: "loaded", sha256: LOAD.gguf, cap: 4096 });
    await loading;
    expect(states).toEqual([
      { name: "loading", done: 0, total: 0 },
      { name: "loading", done: 10, total: 100 },
      { name: "home", cap: 4096 },
    ]);
  });

  it.each(["Download", "File", "Memory", "Trap", "Worker"])("goes to the error screen on a failed load (%s)", async (name) => {
    const { app: a, clients } = app();
    const loading = a.load();
    clients[0].fail("load", name);
    await loading;
    expect(a.state).toEqual({ name: "error", error: { name, message: `${name} failed` } });
  });

  it("retries in a new worker, the failed one terminated", async () => {
    const { app: a, clients } = app();
    const first = a.load();
    clients[0].fail("load", "Download");
    await first;
    const retry = a.load();
    expect(clients).toHaveLength(2);
    expect(clients[0].terminated).toBe(true);
    expect(a.state).toEqual({ name: "loading", done: 0, total: 0 });
    clients[1].end("load", { type: "loaded", sha256: LOAD.gguf, cap: 256 });
    await retry;
    expect(a.state).toEqual({ name: "home", cap: 256 });
  });

  it("goes to the error screen when no worker starts", async () => {
    const a = new App(
      LOAD,
      () => {
        throw new DOMException("no workers", "SecurityError");
      },
      () => {},
    );
    await a.load();
    expect(a.state).toEqual({ name: "error", error: { name: "SecurityError", message: "no workers" } });
  });

  it("drops what a replaced load says", async () => {
    const { app: a, clients, states } = app();
    const first = a.load();
    const second = a.load();
    clients[0].fail("load", "Worker");
    await first;
    clients[1].end("load", { type: "loaded", sha256: LOAD.gguf, cap: 256 });
    await second;
    expect(states.map((s) => s.name)).toEqual(["loading", "loading", "home"]);
  });
});

describe("App: reading", () => {
  it("opens an address and retrieves its first page, a token at a time", async () => {
    const t = await home();
    const opening = t.app.open(ADDRESS);
    t.last().end("open", { type: "opened", address: ADDRESS });
    await settle();
    expect(t.last().jobs[0].job).toEqual({ type: "next", count: PAGE });
    t.last().tokens("hi", { type: "paused", tokens: 2 });
    await opening;
    const retrieving = t.states.filter((s) => s.name === "retrieving");
    expect(retrieving.map((s) => s.name === "retrieving" && shown(s))).toEqual(["", "h", "hi"]);
  });

  it("decodes characters split across tokens", async () => {
    const t = await reading("é€", { type: "ended", end: "eot", tokens: 5, shortest: "ab", fingerprint: 1 });
    expect(t.app.state).toMatchObject({ name: "end" });
    expect(shown(t.app.state)).toBe("é€");
  });

  it("gives each token's text and bits: a split character the token that completes it", async () => {
    const t = await reading("é!", { type: "ended", end: "eot", tokens: 3, shortest: "ab", fingerprint: 1 });
    const pieces = [{ text: "", bits: 1 }, { text: "é", bits: 1 }, { text: "!", bits: 1 }];
    expect(t.app.state).toMatchObject({ name: "end", page: { pieces } });
  });

  it("cuts pages on characters: one split by the page's last token starts the next page", async () => {
    const bytes = new TextEncoder().encode("x".repeat(PAGE - 1) + "é!");
    // The 256th token is the first byte of "é".
    const send = (from: number, to: number, outcome: Outcome) => {
      const job = t.last().take("next");
      for (const byte of bytes.subarray(from, to)) job.onProgress!(Uint8Array.of(byte), 1);
      job.resolve(outcome);
    };
    const t = await home();
    const opening = t.app.open(ADDRESS);
    t.last().end("open", { type: "opened", address: ADDRESS });
    await settle();
    send(0, PAGE, { type: "paused", tokens: PAGE });
    await opening;
    expect(t.app.state).toMatchObject({ name: "page" });
    expect(shown(t.app.state)).toBe("x".repeat(PAGE - 1));
    const next = t.app.next();
    send(PAGE, bytes.length, { type: "ended", end: "eot", tokens: bytes.length, shortest: "ab", fingerprint: 0 });
    await next;
    expect(t.app.state).toMatchObject({ name: "end", page: { page: 2 } });
    expect(shown(t.app.state)).toBe("é!");
  });

  it("goes to the end of the text, with the shortest address and the fingerprint", async () => {
    const t = await reading("the end", { type: "ended", end: "eot", tokens: 7, shortest: "ab", fingerprint: 7 });
    expect(t.app.state).toEqual({ name: "end", cap: CAP, page: page(1, 1, "the end", 7, true), shortest: "ab", fingerprint: 7 });
  });

  it("goes to the token limit", async () => {
    const t = await reading("x".repeat(PAGE), { type: "ended", end: "cap", tokens: PAGE, shortest: "ab", fingerprint: 3 });
    // It would have gone on: how many pages it has isn't known.
    expect(t.app.state).toMatchObject({ name: "limit", fingerprint: 3, page: { ended: false } });
  });

  it("retrieves the next page, and shows retrieved ones with Prev and Next", async () => {
    const t = await reading();
    expect(t.app.state).toMatchObject({ name: "page", page: page(1, 1, "x".repeat(PAGE), PAGE) });
    const next = t.app.next();
    expect(t.last().jobs[0].job).toEqual({ type: "next", count: PAGE });
    t.last().tokens("y", { type: "ended", end: "eot", tokens: PAGE + 1, shortest: "ab", fingerprint: 0 });
    await next;
    expect(t.app.state).toMatchObject({ name: "end", page: page(2, 2, "y", PAGE + 1, true) });
    t.app.prev();
    expect(t.app.state).toMatchObject({ name: "page", page: { page: 1 } });
    await t.app.next();
    expect(t.app.state).toMatchObject({ name: "end", page: { page: 2 } });
    expect(t.last().jobs).toEqual([]);
  });

  it("stops part way, and Next carries on with the same page", async () => {
    const t = await home();
    const opening = t.app.open(ADDRESS);
    t.last().end("open", { type: "opened", address: ADDRESS });
    await settle();
    t.last().jobs[0].onProgress!(Uint8Array.of(0x61), 1);
    t.app.stop();
    await opening;
    expect(t.app.state).toMatchObject({ name: "stopped", page: page(1, 1, "a", 1) });
    const next = t.app.next();
    expect(t.last().jobs[0].job).toEqual({ type: "next", count: PAGE - 1 });
    t.last().tokens("b", { type: "paused", tokens: 2 });
    await next;
    expect(t.app.state).toMatchObject({ name: "stopped", page: page(1, 1, "ab", 2) });
  });

  it("opens a random document at the address the worker gives", async () => {
    const t = await home();
    const opening = t.app.random();
    t.last().end("random", { type: "opened", address: "r4nd" });
    await settle();
    t.last().tokens("z", { type: "paused", tokens: 1 });
    await opening;
    expect(t.app.state).toMatchObject({ page: { address: "r4nd" } });
    expect(shown(t.app.state)).toBe("z");
  });

  it("keeps the open document on a malformed address, and says why", async () => {
    const t = await reading();
    const before = t.app.state;
    const opening = t.app.open("!");
    t.last().fail("open", "Address");
    await opening;
    expect(t.app.state).toEqual({ ...before, notice: "Address failed" });
  });

  it("goes back to the document when an open is stopped before it ran, which Next carries on", async () => {
    const t = await home();
    const first = t.app.open(ADDRESS);
    t.last().end("open", { type: "opened", address: ADDRESS });
    await settle();
    const second = t.app.open("other");
    t.app.stop();
    await first;
    await second;
    expect(t.app.state).toMatchObject({ name: "stopped", page: page(1, 1, "", 0) });
    const next = t.app.next();
    expect(t.last().jobs[0].job).toEqual({ type: "next", count: PAGE });
    t.last().tokens("a", { type: "paused", tokens: 1 });
    await next;
  });

  it("resumes the document on Next when an open it interrupted had run", async () => {
    const t = await reading();
    const opening = t.app.open("other");
    t.last().end("open", { type: "opened", address: "other" });
    const next = t.app.next();
    await opening;
    t.last().end("open", { type: "opened", address: ADDRESS });
    await settle();
    const resume = t.last().take("next");
    expect(resume.job).toEqual({ type: "next", count: PAGE });
    expect(t.app.state).toMatchObject({ name: "retrieving", catchingUp: 0 });
    resume.onProgress!(Uint8Array.of(120), 1);
    expect(t.app.state).toMatchObject({ name: "retrieving", page: { pieces: [] }, catchingUp: 1 });
    resume.resolve({ type: "paused", tokens: PAGE });
    await settle();
    expect(t.app.state).toMatchObject({ name: "retrieving", page: page(2, 2, "", PAGE) });
    expect(t.app.state).not.toHaveProperty("catchingUp");
    t.last().tokens("y", { type: "paused", tokens: PAGE + 1 });
    await next;
    expect(t.app.state).toMatchObject({ name: "stopped", page: page(2, 2, "y", PAGE + 1) });
  });

  it("stops the retrieval running to open another address", async () => {
    const t = await home();
    const first = t.app.open(ADDRESS);
    t.last().end("open", { type: "opened", address: ADDRESS });
    await settle();
    const second = t.app.open("other");
    await first;
    t.last().end("open", { type: "opened", address: "other" });
    await settle();
    t.last().tokens("o", { type: "paused", tokens: 1 });
    await second;
    expect(t.app.state).toMatchObject({ name: "stopped", page: { address: "other" } });
    expect(shown(t.app.state)).toBe("o");
  });
});

describe("App: find", () => {
  it("finds with progress, leaves the open document where it was, and opens what it found", async () => {
    const t = await reading();
    const finding = t.app.find("hello");
    const job = t.last().take("find");
    job.onProgress!(1, 2);
    expect(t.app.state).toMatchObject({ name: "find", text: "hello", finding: true, done: 1, total: 2 });
    job.resolve({ type: "found", address: "f0", tokens: 2, dropped: false });
    await finding;
    expect(t.app.state).toMatchObject({ name: "find", finding: false, found: { address: "f0", tokens: 2, dropped: false } });
    t.app.back();
    expect(t.app.state).toMatchObject({ name: "page", page: { address: ADDRESS } });
  });

  it("says why it can't find a text, and stays in find", async () => {
    const t = await home();
    const finding = t.app.find("x");
    t.last().fail("find", "TooLong");
    await finding;
    expect(t.app.state).toMatchObject({ name: "find", finding: false, notice: "TooLong failed" });
  });

  it("clears what it found, or why it couldn't, once the text changes", async () => {
    const t = await home();
    const finding = t.app.find("x");
    t.last().end("find", { type: "found", address: "f", tokens: 1, dropped: false });
    await finding;
    t.app.edit("x");
    expect(t.app.state).toMatchObject({ name: "find", found: { address: "f" } });
    t.app.edit("xy");
    expect(t.app.state).toMatchObject({ name: "find", text: "xy", finding: false });
    expect(t.app.state).not.toHaveProperty("found");
    const failing = t.app.find("y");
    t.last().fail("find", "TooLong");
    await failing;
    t.app.edit("z");
    expect(t.app.state).not.toHaveProperty("notice");
  });

  it("goes on finding as the text changes, and edits nothing outside find", async () => {
    const t = await home();
    void t.app.find("x");
    t.app.edit("xy");
    expect(t.app.state).toMatchObject({ name: "find", text: "x", finding: true });
    t.app.back();
    t.app.edit("z");
    expect(t.app.state).toMatchObject({ name: "home" });
  });

  it("drops what it found once it ends, if the text changed while it ran", async () => {
    const t = await home();
    const finding = t.app.find("x");
    t.app.edit("xy");
    t.last().end("find", { type: "found", address: "f", tokens: 1, dropped: false });
    await finding;
    expect(t.app.state).toMatchObject({ name: "find", text: "xy", finding: false });
    expect(t.app.state).not.toHaveProperty("found");
  });

  it("turns find off for the session when its slot is out of memory, keeping the document", async () => {
    const t = await reading();
    const finding = t.app.find("x");
    t.last().fail("find", "Memory");
    await finding;
    expect(t.app.state).toMatchObject({ name: "page", notice: "Memory failed", findOff: "Memory failed" });
    await t.app.find("x");
    expect(t.last().jobs).toEqual([]);
    void t.app.next();
    expect(t.app.state).toMatchObject({ name: "retrieving", findOff: "Memory failed" });
  });
});

describe("App: a failure while reading", () => {
  it.each(["Trap", "Worker"])("shows the error popup, and its retry opens the address again (%s)", async (name) => {
    const t = await home();
    const opening = t.app.open(ADDRESS);
    t.last().fail("open", name);
    await opening;
    // Over what was shown.
    expect(t.app.state).toEqual({ name: "home", cap: CAP, failure: { action: "open", error: { name, message: `${name} failed` } } });
    const retry = t.app.retry();
    // No boot screen: the popup stays up, its retry's load in it, and a second retry does nothing.
    const error = { name, message: `${name} failed` };
    const restarting = (done: number, total: number) => ({ name: "home", cap: CAP, failure: { action: "open", error, restart: { done, total } } });
    expect(t.app.state).toEqual(restarting(0, 0));
    await t.app.retry();
    expect(t.clients).toHaveLength(2);
    t.last().jobs[0].onProgress!(5, 10);
    expect(t.app.state).toEqual(restarting(5, 10));
    // Nothing else works while it loads.
    await t.app.find("x");
    t.app.stop();
    expect(t.last().jobs.map((j) => j.job.type)).toEqual(["load"]);
    t.last().end("load", { type: "loaded", sha256: LOAD.gguf, cap: CAP });
    await settle();
    // Loaded, the popup closes over what was shown, and the open runs again.
    expect(t.app.state).toEqual({ name: "home", cap: CAP });
    t.last().end("open", { type: "opened", address: ADDRESS });
    await settle();
    t.last().tokens("a", { type: "paused", tokens: 1 });
    await retry;
    expect(t.app.state).toMatchObject({ name: "stopped", page: page(1, 1, "a", 1) });
  });

  it("retries a page in a new worker, decoding the pages before it again unshown", async () => {
    const t = await reading();
    const next = t.app.next();
    t.last().tokens("b", { type: "paused", tokens: PAGE + 1 });
    // Not ended: the rest of page 2, which traps.
    await next;
    const third = t.app.next();
    t.last().fail("next", "Trap");
    await third;
    expect(t.app.state).toMatchObject({ name: "retrieving", failure: { action: "retrieve", number: 2, error: { name: "Trap" } } });
    // Nothing but the retry: Prev waits, and no job is sent.
    t.app.prev();
    await t.app.next();
    expect(t.app.state).toMatchObject({ failure: { action: "retrieve" } });
    // A retry whose load fails goes to the error screen, which keeps what to do again.
    let retry = t.app.retry();
    expect(t.app.state).toMatchObject({ name: "retrieving", page: { page: 2, pieces: [{ text: "b", bits: 1 }] } });
    t.last().fail("load", "Download");
    await retry;
    expect(t.app.state).toMatchObject({ name: "error", error: { name: "Download" } });
    retry = t.app.load();
    t.last().end("load", { type: "loaded", sha256: LOAD.gguf, cap: CAP });
    await settle();
    t.last().end("open", { type: "opened", address: ADDRESS });
    await settle();
    expect(t.last().jobs[0].job).toEqual({ type: "next", count: PAGE + 1 });
    t.last().tokens("x".repeat(PAGE + 1), { type: "paused", tokens: PAGE + 1 });
    await settle();
    expect(t.last().jobs[0].job).toEqual({ type: "next", count: PAGE - 1 });
    t.last().tokens("c", { type: "paused", tokens: PAGE + 2 });
    await retry;
    expect(t.app.state).toMatchObject({ name: "stopped", page: page(2, 2, "bc", PAGE + 2) });
  });

  it("retries a find in a new worker", async () => {
    const t = await home();
    const finding = t.app.find("x");
    t.last().fail("find", "Trap");
    await finding;
    expect(t.app.state).toMatchObject({ name: "find", finding: true, failure: { action: "find" } });
    const retry = t.app.retry();
    expect(t.app.state).toMatchObject({ name: "find", text: "x", finding: true });
    t.last().end("load", { type: "loaded", sha256: LOAD.gguf, cap: CAP });
    await settle();
    t.last().end("find", { type: "found", address: "f", tokens: 1, dropped: false });
    await retry;
    expect(t.app.state).toMatchObject({ name: "find", found: { address: "f" } });
  });
});

describe("App: links", () => {
  it("opens an address asked for during the load once it's loaded", async () => {
    const t = app();
    const loading = t.app.load();
    void t.app.open("first");
    void t.app.open(ADDRESS);
    t.last().end("load", { type: "loaded", sha256: LOAD.gguf, cap: CAP });
    await settle();
    t.last().end("open", { type: "opened", address: ADDRESS });
    await settle();
    t.last().tokens("a", { type: "paused", tokens: 1 });
    await loading;
    expect(t.app.state).toMatchObject({ name: "stopped", page: { address: ADDRESS } });
  });

  it("opens it after a failed load's retry", async () => {
    const t = app();
    const loading = t.app.load();
    void t.app.open(ADDRESS);
    t.last().fail("load", "Download");
    await loading;
    const retry = t.app.load();
    t.last().end("load", { type: "loaded", sha256: LOAD.gguf, cap: CAP });
    await settle();
    expect(t.last().jobs[0].job).toEqual({ type: "open", address: ADDRESS });
    t.last().end("open", { type: "opened", address: ADDRESS });
    await settle();
    t.last().tokens("a", { type: "paused", tokens: 1 });
    await retry;
    expect(t.app.state).toMatchObject({ name: "stopped", page: { address: ADDRESS } });
  });

  it("doesn't stop the retry's load: STOP is on in the state it shows", async () => {
    const t = await reading();
    const next = t.app.next();
    t.last().fail("next", "Trap");
    await next;
    const retry = t.app.retry();
    t.app.stop();
    expect(t.last().jobs.map((p) => p.job.type)).toEqual(["load"]);
    t.last().end("load", { type: "loaded", sha256: LOAD.gguf, cap: CAP });
    await settle();
    expect(t.app.state.name).toBe("retrieving");
    t.app.stop();
    await retry;
  });

  it("under the error popup, keeps it: a link or a close waits for the retry's load", async () => {
    const t = await reading();
    const next = t.app.next();
    t.last().fail("next", "Trap");
    await next;
    t.app.close();
    void t.app.open("other");
    expect(t.app.state).toMatchObject({ failure: { action: "retrieve" } });
    expect(t.last().jobs).toEqual([]);
    const retry = t.app.retry();
    t.last().end("load", { type: "loaded", sha256: LOAD.gguf, cap: CAP });
    await settle();
    expect(t.last().jobs[0].job).toEqual({ type: "open", address: "other" });
    t.last().end("open", { type: "opened", address: "other" });
    await settle();
    t.last().tokens("a", { type: "paused", tokens: 1 });
    await retry;
    expect(t.app.state).toMatchObject({ name: "stopped", page: { address: "other" } });
  });

  it("closes the document, stopping its retrieval, and goes home with the link it can't open", async () => {
    const t = await reading();
    void t.app.next();
    t.app.close({ edition: "v0" });
    await settle();
    expect(t.app.state).toEqual({ name: "home", cap: CAP, foreign: { edition: "v0" } });
    await t.app.next();
    expect(t.last().jobs).toEqual([]);
  });

  it("keeps the link it can't open until a document opens, or another link goes home", async () => {
    const t = await reading();
    t.app.close({});
    await settle();
    t.app.close({ edition: "v0" });
    await settle();
    expect(t.app.state).toMatchObject({ foreign: { edition: "v0" } });
    void t.app.open("other");
    await settle();
    t.last().end("open", { type: "opened", address: "other" });
    await settle();
    t.app.close();
    await settle();
    expect(t.app.state).toEqual({ name: "home", cap: CAP });
  });

  it("drops the link it can't open once another link is followed, even one that doesn't open", async () => {
    const t = await reading();
    t.app.close({ edition: "v0" });
    await settle();
    void t.app.open("bad", true);
    await settle();
    t.last().fail("open", "Address");
    await settle();
    expect(t.app.state).toEqual({ name: "home", cap: CAP, notice: "Address failed" });
  });

  it("closed during the load, drops the open that was waiting", async () => {
    const t = app();
    const loading = t.app.load();
    void t.app.open(ADDRESS);
    t.app.close();
    t.last().end("load", { type: "loaded", sha256: LOAD.gguf, cap: CAP });
    await loading;
    expect(t.app.state).toEqual({ name: "home", cap: CAP });
    expect(t.last().jobs).toEqual([]);
  });

  it("closed during the load by a link it can't open, goes home with it once loaded", async () => {
    const t = app();
    const loading = t.app.load();
    t.app.close({});
    t.last().end("load", { type: "loaded", sha256: LOAD.gguf, cap: CAP });
    await loading;
    expect(t.app.state).toEqual({ name: "home", cap: CAP, foreign: {} });
  });
});

describe("App: the self-test", () => {
  const FOUND = "s4mpl3";
  /** Runs the self-test on `t` until it decodes: its find found `FOUND`, which opened. */
  async function decoding(t: Awaited<ReturnType<typeof home>>) {
    const running = t.app.selfTest();
    expect(t.app.state).toMatchObject({ name: "selftest", running: true });
    expect(t.last().jobs[0].job).toEqual({ type: "find", text: SAMPLE });
    t.last().end("find", { type: "found", address: FOUND, tokens: 30, dropped: false });
    await settle();
    t.last().end("open", { type: "opened", address: FOUND });
    await settle();
    expect(t.last().jobs[0].job).toEqual({ type: "next", count: CAP });
    // Wrapped: an async function's promise would wait for it.
    return { running };
  }
  const ended = (shortest: string) => ({ type: "ended" as const, end: "eot" as const, tokens: 30, shortest, fingerprint: 0xb04b7094 });

  it("finds the sample, decodes its address and passes if both come back", async () => {
    const t = await home();
    const { running } = await decoding(t);
    t.last().tokens(SAMPLE, ended(FOUND));
    await running;
    expect(t.app.state).toMatchObject({
      name: "selftest",
      running: false,
      result: { pass: true, address: FOUND, shortest: FOUND, text: SAMPLE, tokens: 30, bits: SAMPLE.length, fingerprint: 0xb04b7094 },
    });
  });

  it("checks the edition's golden values, if it has them", async () => {
    for (const [golden, pass] of [
      [{ address: FOUND, fingerprint: 0xb04b7094 }, true],
      [{ address: "other", fingerprint: 0xb04b7094 }, false],
      [{ address: FOUND, fingerprint: 1 }, false],
    ] as const) {
      const t = await home(golden);
      const { running } = await decoding(t);
      t.last().tokens(SAMPLE, ended(FOUND));
      await running;
      expect(t.app.state).toMatchObject({ name: "selftest", result: { pass, golden: pass }, golden });
    }
  });

  it("fails if the text or the address differ", async () => {
    for (const [text, shortest] of [[SAMPLE + "!", FOUND], [SAMPLE, "other"]]) {
      const t = await home();
      const { running } = await decoding(t);
      t.last().tokens(text, ended(shortest));
      await running;
      expect(t.app.state).toMatchObject({ name: "selftest", result: { pass: false } });
    }
  });

  it("stops, and goes back to the document, which Next decodes again unshown", async () => {
    const t = await reading();
    const { running } = await decoding(t);
    t.app.stop();
    await running;
    expect(t.app.state).toMatchObject({ name: "selftest", running: false, notice: "Stopped." });
    expect(t.app.state).not.toHaveProperty("result");
    t.app.back();
    expect(t.app.state).toMatchObject({ name: "page", page: page(1, 1, "x".repeat(PAGE), PAGE) });
    void t.app.next();
    t.last().end("open", { type: "opened", address: ADDRESS });
    await settle();
    expect(t.last().jobs[0].job).toEqual({ type: "next", count: PAGE });
  });

  it("can't run with find off, and turns it off when find's slot is out of memory", async () => {
    const t = await home();
    const running = t.app.selfTest();
    t.last().fail("find", "Memory");
    await running;
    expect(t.app.state).toMatchObject({ name: "selftest", running: false, findOff: "Memory failed" });
    await t.app.selfTest();
    expect(t.last().jobs).toEqual([]);
    expect(t.app.state).toMatchObject({ name: "selftest", notice: "The self-test needs find, which is off." });
  });

  it("sends no more jobs once a later action replaces it", async () => {
    const t = await reading();
    const running = t.app.selfTest();
    // Found before the stop reached the worker: the self-test goes on after random has started.
    t.last().end("find", { type: "found", address: FOUND, tokens: 30, dropped: false });
    const random = t.app.random();
    await running;
    expect(t.last().jobs.map((j) => j.job.type)).toEqual(["random"]);
    t.app.stop();
    await random;
  });

  it("gives the decoder's out of memory to the error popup, find left on", async () => {
    const t = await home();
    const running = t.app.selfTest();
    t.last().end("find", { type: "found", address: FOUND, tokens: 30, dropped: false });
    await settle();
    t.last().fail("open", "Memory");
    await running;
    expect(t.app.state).toMatchObject({ name: "selftest", running: true, failure: { action: "selftest", error: { name: "Memory" } } });
    expect(t.app.state).toMatchObject({ findOff: undefined });
  });

  it("retries in a new worker after a trap", async () => {
    const t = await home();
    const { running } = await decoding(t);
    t.last().fail("next", "Trap");
    await running;
    expect(t.app.state).toMatchObject({ name: "selftest", running: true, failure: { action: "selftest", error: { name: "Trap" } } });
    const retry = t.app.retry();
    expect(t.app.state).toMatchObject({ name: "selftest", running: true });
    t.last().end("load", { type: "loaded", sha256: LOAD.gguf, cap: CAP });
    await settle();
    expect(t.last().jobs[0].job).toEqual({ type: "find", text: SAMPLE });
    t.app.stop();
    await retry;
  });
});
