// The reading screen's text (./screen.ts).
import { describe, expect, it } from "vitest";
import { PAGE, SAMPLE, type Page, type State, type Stopped } from "./app";
import { DEFAULTS, OPTIONS } from "./options";
import { ending, failedAction, failureCode, finding, keys, KEYS, link, optionRows, optionValue, selfTest, shade, status, touch, warning } from "./screen";

const page = (n: number, pages: number, tokens: number, ended = false): Page => ({
  address: "a<b",
  page: n,
  pages,
  pieces: [{ text: "x", bits: 3 }],
  tokens,
  bits: 12.34,
  ended,
});
const shell = { cap: 4096 };
const NONE = { finder: false };
const FINDER = { finder: true };
/** The status line as its text, parts apart. */
const plain = (parts: string[]) => parts.map((part) => part.replace(/<[^>]+>/g, "")).join(" | ");

describe("shade", () => {
  it("rises with the bits to the ceiling, and stays there", () => {
    expect(shade(0)).toBe(0);
    expect(shade(7)).toBe(0.5);
    expect(shade(14)).toBe(1);
    expect(shade(30)).toBe(1);
  });
});

describe("keys", () => {
  it("turns off what does nothing, and blinks what's in progress", () => {
    expect(keys({ name: "home", ...shell }, NONE)).toEqual({ off: ["prev", "next", "stop"] });
    expect(keys({ name: "retrieving", page: page(2, 2, 300), ...shell }, NONE)).toEqual({ off: ["prev", "next"], hot: "stop" });
    expect(keys({ name: "page", page: page(1, 2, 256), ...shell }, NONE).off).toEqual(["prev", "stop"]);
    expect(keys({ name: "stopped", page: page(2, 2, 300), ...shell }, NONE).off).toEqual(["stop"]);
    expect(keys({ name: "end", page: page(2, 2, 300), shortest: "a", fingerprint: 1, ...shell }, NONE).off).toEqual(["next", "stop"]);
  });

  it("lights FIND in find, with STOP on only while it runs, HELP or OPTIONS while open, and OPTIONS in the self-test", () => {
    const find: State = { name: "find", text: "t", finding: true, done: 0, total: 0, ...shell };
    expect(keys(find, NONE)).toEqual({ off: ["prev", "next"], hot: "find" });
    expect(keys({ ...find, finding: false }, NONE).off).toEqual(["prev", "next", "stop"]);
    expect(keys({ name: "home", ...shell }, { finder: true }).hot).toBe("find");
    expect(keys({ name: "retrieving", page: page(1, 1, 1), ...shell }, { panel: "help", finder: false }).hot).toBe("help");
    expect(keys({ name: "page", page: page(1, 1, 1), ...shell }, { panel: "options", finder: false }).hot).toBe("options");
    expect(keys({ name: "selftest", running: true, ...shell }, NONE)).toEqual({ off: ["prev", "next"], hot: "options" });
    expect(keys({ name: "home", findOff: "out of memory", ...shell }, NONE).off).toContain("find");
  });
});

describe("touch", () => {
  /** The bar as text: off keys in brackets, the lit one starred, the toggle that's on inverted. */
  const bar = (state: State, overlay = NONE) =>
    touch(state, overlay).map(({ label, off, hot, on }) => (off ? `[${label}]` : `${on ? `<${label}>` : label}${hot ? "*" : ""}`)).join(" ");

  it("follows the keys, its second slot RANDOM, STOP while retrieving, BACK while finding", () => {
    expect(bar({ name: "home", ...shell })).toBe("[◀] RANDOM FIND OPEN [▶]");
    expect(bar({ name: "retrieving", page: page(2, 2, 300), ...shell })).toBe("[◀] STOP* FIND OPEN [▶]");
    expect(bar({ name: "page", page: page(2, 2, 300), ...shell })).toBe("◀ RANDOM FIND OPEN ▶");
    expect(bar({ name: "find", text: "t", finding: true, done: 0, total: 0, ...shell })).toBe("[◀] BACK <FIND>* GO [▶]");
    // Once found, it opens what it found.
    const found = { address: "ab", tokens: 2, dropped: false };
    expect(bar({ name: "find", text: "t", finding: false, done: 0, total: 0, found, ...shell })).toBe("[◀] BACK <FIND>* OPEN [▶]");
    // Find's box over a page being retrieved: BACK leaves it, and the page goes on.
    expect(bar({ name: "retrieving", page: page(1, 1, 1), ...shell }, FINDER)).toBe("[◀] BACK <FIND>* GO [▶]");
  });

  it("runs the slot's action", () => {
    expect(touch({ name: "retrieving", page: page(1, 1, 1), ...shell }, NONE).map(({ action }) => action)).toEqual(["prev", "stop", "find", "open", "next"]);
    expect(touch({ name: "home", ...shell }, FINDER)[1].action).toBe("back");
  });
});

describe("status", () => {
  it("says where the reader is, and the numbers that matter", () => {
    expect(plain(status({ name: "home", ...shell }, NONE))).toBe("NO DOCUMENT OPEN");
    expect(plain(status({ name: "page", page: page(1, 2, 256), ...shell }, NONE))).toBe(
      "PAGE 1/? | 256 TOKENS | 12.3 BITS | ADDRESS 3 CHARS",
    );
    expect(plain(status({ name: "page", page: page(1, 2, 300, true), ...shell }, NONE))).toMatch(/^PAGE 1\/2 \|/);
    expect(plain(status({ name: "retrieving", page: page(2, 2, 257), ...shell }, NONE, 21.43))).toMatch(
      new RegExp(`^RETRIEVING GETTING PAGE 2 \\| .+ \\| 1/${PAGE} TOK \\| 21.4 TOK/S$`),
    );
    expect(plain(status({ name: "retrieving", page: page(2, 2, 256), catchingUp: 3, ...shell }, NONE, 21.43))).toMatch(
      /^CATCHING UP \| .+ \| 3\/256 TOK$/,
    );
    expect(plain(status({ name: "limit", page: page(16, 16, 4096), fingerprint: 1, ...shell }, NONE))).toBe(
      "PAGE 16/? · LIMIT | 4096 TOKENS | 12.3 BITS",
    );
  });

  it("gives the whole line to a notice, escaped", () => {
    expect(status({ name: "home", notice: "a <b>", ...shell }, NONE)).toEqual([
      `<span class="err" id="notice" title="a &lt;b>">a &lt;b></span>`,
    ]);
  });

  it("follows find", () => {
    const find: State = { name: "find", text: "t", finding: true, done: 2, total: 5, ...shell };
    expect(plain(status(find, FINDER))).toMatch(/^FINDING \| .+ \| 2\/5$/);
    const found = { ...find, finding: false, found: { address: "abcd", tokens: 3, dropped: false } };
    expect(plain(status(found, FINDER))).toBe("FOUND | 3 TOK | 4 CHARS");
    expect(plain(status({ name: "home", ...shell }, FINDER))).toBe("FIND A TEXT, ENTER FINDS");
  });
});

describe("the document area", () => {
  it("warns at home of a link this site can't open, escaped", () => {
    expect(warning({ name: "home", ...shell }, "v1")).toBe("");
    expect(warning({ name: "home", foreign: { edition: "v<0" }, ...shell }, "v1")).toBe(
      `<span class="inv">WARNING</span> THAT LINK IS FOR EDITION V&lt;0. THIS SITE HAS V1, WHERE ITS ADDRESS IS ANOTHER DOCUMENT.\n\n`,
    );
    expect(warning({ name: "home", foreign: {}, ...shell }, "v1")).toMatch(/NAMES NO EDITION\. THIS SITE HAS V1\./);
  });

  it("links an address to open it, escaped", () => {
    expect(link("v1", "a<b")).toBe(`<a href="#e=v1&amp;a=a%3Cb" data-open="a&lt;b">0.a&lt;b</a>`);
  });

  it("ends a page with the next one's number, or as the document stopped or ended", () => {
    const at = page(1, 1, 10);
    expect(ending({ name: "retrieving", page: at, ...shell }, "v1")).toContain("crt-cur");
    expect(ending({ name: "stopped", page: at, ...shell }, "v1")).toContain("STOPPED · → TO CARRY ON");
    const end = ending({ name: "end", page: at, shortest: "ab", fingerprint: 0xb04b7094, ...shell }, "v1");
    expect(end).toContain("is 2 characters");
    expect(end).toContain("Fingerprint b04b7094.");
    expect(ending({ name: "limit", page: at, fingerprint: 1, ...shell }, "v1")).toContain("stop at 4,096 tokens");
    expect(ending({ name: "page", page: at, ...shell }, "v1")).toBe(`\n\n<span class="crt-rule">→ PAGE 2</span>`);
  });

  it("shows find's text and the address it found", () => {
    expect(finding({ name: "home", ...shell }, "v1")).toContain("finds its address");
    const found = finding({ name: "find", text: "<hi>", finding: false, done: 0, total: 0, found: { address: "ab", tokens: 2, dropped: true }, ...shell }, "v1");
    // The text is in the box above, not again here.
    expect(found).not.toContain("&lt;hi>");
    expect(found).toContain(link("v1", "ab"));
    expect(found).toContain("were dropped");
  });

  it("gives the self-test's verdicts apart", () => {
    const result = { pass: false, address: "ab", text: "nope", shortest: "ab", tokens: 3, bits: 9.87, fingerprint: 0xb04b7094 };
    const body = selfTest({ name: "selftest", running: false, result, ...shell }, "v1", "abc123").replace(/<[^>]+>/g, "");
    expect(body).toMatch(/ROUND TRIP\s+FAIL\nSHORTEST ADDRESS\s+PASS/);
    expect(body).toContain("It came back as &quot;nope&quot;.");
    expect(body).toMatch(/FINGERPRINT b04b7094\nEDITION\s+v1\nCOMMIT\s+abc123/);
    const pass = selfTest({ name: "selftest", running: false, result: { ...result, pass: true, text: SAMPLE }, ...shell }, "v1", "abc123");
    expect(pass).toContain("No reference: in another browser, the fingerprint must match.");
    expect(selfTest({ name: "selftest", running: true, ...shell }, "v1", "abc123")).toContain("RUNNING");
  });

  it("gives a verdict on the edition's golden values as the reference, if it has them, never naming the edition", () => {
    const golden = { address: "ab", fingerprint: 0xb04b7094 };
    const result = { pass: true, golden: true, address: "ab", text: SAMPLE, shortest: "ab", tokens: 3, bits: 9.87, fingerprint: 0xb04b7094 };
    const strip = (html: string) => html.replace(/<[^>]+>/g, "");
    const body = (r?: typeof result) => strip(selfTest({ name: "selftest", running: !r, ...(r && { result: r }), golden, ...shell }, "v1", "abc123"));
    expect(body()).toMatch(/MATCHES REFERENCE\s+RUNNING/);
    // Passing, nothing under the values.
    expect(body(result)).toMatch(/SHORTEST ADDRESS\s+PASS\nMATCHES REFERENCE\s+PASS\n[^]*COMMIT\s+abc123$/);
    const wrong = body({ ...result, pass: false, golden: false, fingerprint: 1 });
    expect(wrong).toMatch(/MATCHES REFERENCE\s+FAIL/);
    expect(wrong).toMatch(/\n\nThe reference is address ab, fingerprint b04b7094\.$/);
    expect(strip(selfTest({ name: "selftest", running: false, result, ...shell }, "v1", "abc123"))).not.toContain("MATCHES REFERENCE");
  });
});

describe("optionValue", () => {
  it("shows a choice by name, an effect ON or a dim OFF, and the self-test's key on desktop", () => {
    const values = OPTIONS.map((option) => optionValue({ ...DEFAULTS, fx: "glow" }, option));
    const off = '<span class="dim">OFF</span>';
    expect(values).toEqual(["&lt; AMBER &gt;", "&lt; VT323 &gt;", "ON", off, off, off, off, '<span class="only-d"><span class="inv">T</span></span>', ""]);
  });
});

describe("optionRows", () => {
  it("gives a row each, a blank row before the self-test, HELP only on phones", () => {
    const rows = optionRows();
    expect(rows.match(/class="crt-key crt-opt/g)).toHaveLength(OPTIONS.length);
    expect(rows).toContain('<div class="gap"></div><button class="crt-key crt-opt" data-row="7"><span class="k">SELF-TEST</span>');
    expect(rows).toContain('<button class="crt-key crt-opt phone" data-row="8"><span class="k">HELP</span>');
  });
});

describe("the error popup", () => {
  const failed = (action: Stopped["action"], number?: number): Stopped => ({ action, ...(number && { number }), error: { name: "Trap", message: "" } });

  it("says what couldn't be done", () => {
    expect(failedAction(failed("retrieve", 3))).toBe("COULD NOT RETRIEVE PAGE 3");
    expect(failedAction(failed("open"))).toBe("COULD NOT OPEN THE ADDRESS");
    expect(failedAction(failed("random"))).toBe("COULD NOT OPEN A RANDOM ADDRESS");
    expect(failedAction(failed("find"))).toBe("COULD NOT FIND THE TEXT");
    expect(failedAction(failed("selftest"))).toBe("COULD NOT RUN THE SELF-TEST");
  });

  it("names each cause, a trap by its message in every browser", () => {
    const trap = (message: string) => failureCode({ name: "Trap", message: `the engine trapped: ${message}` });
    expect(trap("RuntimeError: unreachable")).toBe("ENGINE PANIC");
    expect(trap("RuntimeError: unreachable executed")).toBe("ENGINE PANIC");
    expect(trap("RuntimeError: Unreachable code should not be executed")).toBe("ENGINE PANIC");
    expect(trap("RangeError: Maximum call stack size exceeded")).toBe("STACK OVERFLOW");
    expect(trap("InternalError: too much recursion")).toBe("STACK OVERFLOW");
    expect(trap("RuntimeError: memory access out of bounds")).toBe("MEMORY FAULT");
    expect(trap("RuntimeError: Out of bounds memory access")).toBe("MEMORY FAULT");
    expect(trap("RuntimeError: divide by zero")).toBe("ENGINE FAULT");
    expect(trap("RangeError: WebAssembly.Memory.grow(): Maximum memory size exceeded")).toBe("ENGINE FAULT");
    expect(failureCode({ name: "Worker", message: "" })).toBe("COMMUNICATION ERROR");
    expect(failureCode({ name: "State", message: "" })).toBe("PROTOCOL ERROR");
    expect(failureCode({ name: "Memory", message: "" })).toBe("MEMORY ERROR");
    expect(failureCode({ name: "TypeError", message: "" })).toBe("TYPE ERROR");
    expect(failureCode({ name: "Error", message: "" })).toBe("UNKNOWN ERROR");
  });

  it("turns every key off, and the status line says ERROR", () => {
    const state: State = { name: "retrieving", page: page(2, 2, 300), ...shell, failure: failed("retrieve", 2) };
    expect(keys(state, NONE).off).toEqual(KEYS.map(([id]) => id));
    expect(touch(state, NONE).every((t) => t.off)).toBe(true);
    // BACK too, over find's box.
    expect(touch(state, FINDER).every((t) => t.off)).toBe(true);
    expect(plain(status(state, NONE))).toBe("ERROR");
    // No cursor: nothing is arriving.
    expect(ending(state, "v1")).not.toContain("crt-cur");
  });
});
