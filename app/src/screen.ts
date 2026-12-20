// The reading screen's text, apart from the DOM: the status line, the
// keys on and off, the document area's endings, find's, the self-test's and the options' text, as HTML that
// ./view.ts puts in place. `only-d` and `only-m` are the desktop and mobile wordings (crt.css).
import { PAGE, SAMPLE, stopped, type Failure, type State, type Stopped } from "./app";
import { meter } from "./boot";
import { hex8 } from "./engine/protocol";
import { CHOOSABLE, isOn, OPTIONS, SELFTEST_ROW, type Option, type Settings } from "./options";
import { format } from "./url";

/** Where surprisal shading saturates, in bits: about the 95th percentile of per-token bits in
 * random documents on the `v1` model (median 4.9, 99th percentile 17.9), so only outliers glow
 * fully. */
const CEILING = 14;

/** A token's shade, 0 to 1, from its bits: crt.css's `--s`. */
export const shade = (bits: number): number => Math.min(1, bits / CEILING);

/** The function keys, in the bar's order: id, key cap, label. */
export const KEYS = [
  ["help", "F1", "HELP"],
  ["open", "F2", "OPEN"],
  ["random", "F3", "RANDOM"],
  ["find", "F4", "FIND"],
  ["options", "F5", "OPTIONS"],
  ["prev", "←", "PREV"],
  ["next", "→", "NEXT"],
  ["stop", "ESC", "STOP"],
] as const;
export type Key = (typeof KEYS)[number][0];

/** What the key row shows after a cap, where it isn't the key's label: ← and → are caps only. */
export const ROW_LABELS: Partial<Record<Key, string>> = { prev: "", next: "" };

/** Plain text on the key row after a key, not part of it: PAGE, which ← and → share. */
export const ROW_AFTER: Partial<Record<Key, string>> = { next: "PAGE" };

/** The view's panel over the screen: help or options. */
export type Panel = "help" | "options";

/** What the view shows over the state: a panel, and find's box opened before anything is found.
 * They change nothing in the engine, so a page being retrieved goes on under them; entering find in
 * the app would stop it. */
export type Overlay = { panel?: Panel; finder: boolean };

/** Whether find's box is up: in find, or opened over the reader (the self-test's panel is over it). */
export const showsFind = (state: State, { finder }: Overlay): boolean =>
  state.name === "find" || (finder && state.name !== "selftest");

/** Whether F2 (OPEN) goes: finds the text in find's box, labelled GO, rather than opening an
 * address. In find, until what it found is shown, a changed text clearing it (app.ts's `edit`). */
export const goes = (state: State, overlay: Overlay): boolean => showsFind(state, overlay) && !(state.name === "find" && state.found);

/** The keys that do nothing, and the one in progress (blinking). */
export function keys(state: State, overlay: Overlay): { off: Key[]; hot?: Key } {
  const hot = overlay.panel;
  if (state.name === "loading" || state.name === "error") return { off: [] };
  // The error popup: only its retry.
  if (stopped(state)) return { off: KEYS.map(([id]) => id) };
  // `state.name` again: TypeScript narrows on it.
  if (state.name === "find" || showsFind(state, overlay))
    return { off: ["prev", "next", ...(state.name === "find" && state.finding ? [] : ["stop" as const])], hot: hot ?? "find" };
  const { off, hot: busy } = reading(state);
  // Find off for the session: it says so when it goes off (app.ts).
  return { off: state.findOff ? [...off, "find"] : off, hot: hot ?? busy };
}

/** The touch bar's slots, in order; the second is RANDOM, STOP or BACK (`touch`). */
export const TOUCH = ["prev", "random", "find", "open", "next"] as const;
const LABELS = Object.fromEntries(KEYS.map(([id, , label]) => [id, label])) as Record<Key, string>;
const GLYPHS: Partial<Record<Key, string>> = { prev: "◀", next: "▶" };

/** A touch bar button: what it runs, its name, what it shows, whether it's off or lit (in
 * progress), and whether it's on: FIND, a toggle, while find is. */
export type Touch = { action: Key | "back"; name: string; label: string; off: boolean; hot: boolean; on: boolean };

/** The touch bar, phones' function keys (layout mode `crt-mobile`), from the keys' state
 * (`keys`): the second slot is STOP while a page is retrieved and BACK while finding. */
export function touch(state: State, overlay: Overlay, { off, hot } = keys(state, overlay)): Touch[] {
  const slot = showsFind(state, overlay) ? "back" : state.name === "retrieving" ? "stop" : "random";
  return TOUCH.map((key, i) => {
    const action = i === 1 ? slot : key;
    if (action === "back") return { action, name: "BACK", label: "BACK", off: stopped(state), hot: false, on: false };
    const name = action === "open" && goes(state, overlay) ? "GO" : LABELS[action];
    return { action, name, label: GLYPHS[action] ?? name, off: off.includes(action), hot: hot === action, on: action === "find" && showsFind(state, overlay) };
  });
}

/** The keys outside find. */
function reading(state: Exclude<State, { name: "loading" | "error" | "find" }>): { off: Key[]; hot?: Key } {
  switch (state.name) {
    case "home":
      return { off: ["prev", "next", "stop"] };
    case "retrieving":
      return { off: ["prev", "next"], hot: "stop" };
    // Reached from options, and back to them.
    case "selftest":
      return { off: ["prev", "next", ...(state.running ? [] : ["stop" as const])], hot: "options" };
    default:
      return {
        off: [
          ...(state.page.page === 1 ? ["prev" as const] : []),
          // End and limit are only ever the last page.
          ...(state.name === "end" || state.name === "limit" ? ["next" as const] : []),
          "stop",
        ],
      };
  }
}

/** `text` safe in HTML. */
const esc = (text: string): string => text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/"/g, "&quot;");
const b = (value: string | number) => `<b>${value}</b>`;
const d = (html: string) => `<span class="only-d">${html}</span>`;
const m = (html: string) => `<span class="only-m">${html}</span>`;
const dim = (html: string) => `<span class="dim">${html}</span>`;
const inv = (html: string) => `<span class="inv">${html}</span>`;
/** A meter `desktop` columns wide on desktop, `mobile` on phones. */
const meters = (done: number, total: number, desktop: number, mobile: number) =>
  `<span class="crt-meter only-d">${meter(done, total, desktop)}</span><span class="crt-meter only-m">${meter(done, total, mobile)}</span>`;

/** The status line's parts, as HTML: what's going on and the numbers that matter. A notice (what
 * couldn't be done) takes the whole line. `rate` is the tokens a second while retrieving. */
export function status(state: State, overlay: Overlay, rate?: number): string[] {
  if (state.name === "loading" || state.name === "error") return [];
  if (state.failure) return [`<span class="err">ERROR</span>`];
  if (state.notice) return [`<span class="err" id="notice" title="${esc(state.notice)}">${esc(state.notice)}</span>`];
  if (state.name === "find") {
    const { found } = state;
    if (state.finding) return ["FINDING", meters(state.done, state.total, 20, 8), ...(state.total ? [`${b(state.done)}/${state.total}`] : [])];
    if (found) return ["FOUND", `${b(found.tokens)} TOK`, `${b(found.address.length)} CHARS`];
  }
  if (state.name === "find" || showsFind(state, overlay)) return [`FIND A TEXT${d(", ENTER FINDS")}`];
  if (state.name === "home") return ["NO DOCUMENT OPEN"];
  if (state.name === "selftest") return [`SELF-TEST${state.running ? " RUNNING" : ""}`];
  const { page } = state;
  const tokens = `${b(page.tokens)} TOK${d("ENS")}`;
  const bits = `${b(page.bits.toFixed(1))} BITS`;
  // How many pages there are is known only once the text has ended, not at the token limit.
  const where = `PAGE ${page.page}/${page.ended ? page.pages : "?"}`;
  switch (state.name) {
    case "retrieving":
      // The tokens before the page decoded again, unshown: without a meter it looks frozen.
      if (state.catchingUp !== undefined)
        return ["CATCHING UP", meters(state.catchingUp, page.tokens, 20, 8), `${b(state.catchingUp)}/${page.tokens}${d(" TOK")}`];
      return [
        `${d("RETRIEVING ")}${m("GETTING ")}PAGE ${page.page}`,
        meters(page.pieces.length, PAGE, 20, 8),
        `${b(page.pieces.length)}/${PAGE} TOK`,
        ...(rate === undefined ? [] : [d(`${b(rate.toFixed(1))} TOK/S`)]),
      ];
    case "stopped":
      return ["STOPPED", `PAGE ${page.page} AT ${b(page.pieces.length)}/${PAGE} TOK`];
    case "end":
      return [`${where} · END`, tokens, bits, d(`SHORTEST ${b(state.shortest.length)} CHARS`)];
    case "limit":
      return [`${where} · LIMIT`, tokens, bits];
    case "page":
      return [where, tokens, bits, d(`ADDRESS ${b(page.address.length)} CHARS`)];
  }
}

/** A link that opens `address` in `edition`: the view opens it in place, and it can be copied. */
export const link = (edition: string, address: string): string =>
  `<a href="${esc(format(edition, address))}" data-open="${esc(address)}">0.${esc(address)}</a>`;

/** What follows a page's text: the cursor while it arrives, the next page's number while there's one, or how the
 * document stopped or ended. */
export function ending(state: State, edition: string): string {
  const fingerprint = (f: number) => dim(`Fingerprint ${hex8(f)}.`);
  const rule = (label: string) => `\n\n<span class="crt-rule">${label}</span>`;
  switch (state.name) {
    case "retrieving":
      // Not under the error popup: the engine has stopped.
      return stopped(state) ? "" : `<span class="crt-cur"></span>`;
    case "page":
      // Only the last page ends any other way: as `end` or `limit`.
      return rule(`→ PAGE ${state.page.page + 1}`);
    case "stopped":
      return rule("STOPPED · → TO CARRY ON");
    case "end":
      return `${rule("END OF TEXT")}
${dim(`The shortest address for this document is ${state.shortest.length} characters:`)}
${link(edition, state.shortest)}
${fingerprint(state.fingerprint)}`;
    case "limit":
      return `${rule("TOKEN LIMIT")}
${dim(`Documents stop at ${state.cap.toLocaleString("en")} tokens. This one would have gone on.`)}
${fingerprint(state.fingerprint)}`;
    default:
      return "";
  }
}

/** Home's warning, above its text, after a link this site can't open; empty otherwise. */
export function warning(state: State, edition: string): string {
  if (state.name !== "home" || !state.foreign) return "";
  const why = state.foreign.edition
    ? `THAT LINK IS FOR EDITION ${state.foreign.edition}. THIS SITE HAS ${edition}, WHERE ITS ADDRESS IS ANOTHER DOCUMENT.`
    : `THAT LINK NAMES NO EDITION. THIS SITE HAS ${edition}.`;
  return `${inv("WARNING")} ${esc(why.toUpperCase())}\n\n`;
}

/** Find's document area: what to do, or the address of the text in the box above once found. */
export function finding(state: State, edition: string): string {
  const keys = `${d("F2 opens it; F4 or ESC goes back.")}${m("OPEN opens it; BACK goes back.")}`;
  if (state.name !== "find" || (!state.finding && !state.found))
    return dim(`Type any text in the box above, and ENTER or ${d("F2")}${m("GO")} finds its address.\n${d("F4 or ESC goes back.")}${m("BACK goes back.")}`);
  if (state.finding) return `${dim("FINDING")}${stopped(state) ? "" : ` <span class="crt-cur"></span>`}`;
  const found = state.found!;
  const dropped = found.dropped ? " Some bytes it can't hold were dropped." : "";
  return `${dim("FOUND AT")}

${link(edition, found.address)}

${dim(`${found.address.length} characters, ${found.tokens} tokens.${dropped} ${keys}`)}`;
}

/** The self-test panel's body, below its title; with the edition's golden values, a verdict on
 * them too, as the reference. */
export function selfTest(state: Extract<State, { name: "selftest" }>, edition: string, commit: string): string {
  const { result, golden } = state;
  const verdict = (pass?: boolean) => (pass === undefined ? dim(state.running ? "RUNNING" : "—") : inv(pass ? "PASS" : "FAIL"));
  const roundTrip = result && result.text === SAMPLE;
  const lines = [
    `ROUND TRIP        ${verdict(roundTrip)}`,
    `SHORTEST ADDRESS  ${verdict(result && result.shortest === result.address)}`,
    ...(golden ? [`MATCHES REFERENCE ${verdict(result?.golden)}`] : []),
    "",
    `${dim("ADDRESS     ")}${result ? esc(result.address) : ""}`,
    `${dim("TOKENS      ")}${result?.tokens ?? ""}`,
    `${dim("BITS        ")}${result?.bits.toFixed(1) ?? ""}`,
    `${dim("FINGERPRINT ")}${result?.fingerprint === undefined ? "" : hex8(result.fingerprint)}`,
    `${dim("EDITION     ")}${esc(edition)}`,
    `${dim("COMMIT      ")}${esc(commit)}`,
  ];
  const note = selfTestNote(state);
  return [...lines, ...(note ? ["", dim(note)] : [])].join("\n");
}

/** The line under the self-test's values, if any: what went wrong first, or, with no reference to
 * check against, how to check it by hand. */
function selfTestNote({ result, golden }: Extract<State, { name: "selftest" }>): string | undefined {
  if (result && result.text !== SAMPLE) return `It came back as ${esc(JSON.stringify(result.text))}.`;
  if (result && result.shortest !== result.address) return `Its shortest address came back as ${result.shortest ? esc(result.shortest) : "none"}.`;
  if (!golden) return "No reference: in another browser, the fingerprint must match.";
  if (result?.golden === false) return `The reference is address ${esc(golden.address)}, fingerprint ${hex8(golden.fingerprint)}.`;
}

/** An options row's value, as HTML: a choice between `<` and `>`, an effect ON or a dim OFF, and on
 * desktop the self-test's key. */
export function optionValue(settings: Settings, option: Option): string {
  if ("set" in option) {
    const value = settings[option.set];
    return `&lt; ${esc(option.values.find(([v]) => v === value)?.[1] ?? value.toUpperCase())} &gt;`;
  }
  if ("fx" in option) return isOn(settings, option.fx) ? "ON" : dim("OFF");
  return option.run === "selftest" ? d(inv("T")) : "";
}

/** The options rows, their values left to `optionValue`: name, value and (desktop) a note, a blank
 * row before the self-test, and the rows past `CHOOSABLE` only on phones. */
export const optionRows = (): string =>
  OPTIONS.map(({ label, note }, i) => {
    const gap = i === SELFTEST_ROW ? `<div class="gap"></div>` : "";
    const phone = i >= CHOOSABLE ? " phone" : "";
    return `${gap}<button class="crt-key crt-opt${phone}" data-row="${i}"><span class="k">${esc(label)}</span><span class="v"></span><span class="n dim">${esc(note ?? "")}</span></button>`;
  }).join("");

/** What the error popup says was being done. */
export function failedAction(failure: Stopped): string {
  switch (failure.action) {
    case "open":
      return "COULD NOT OPEN THE ADDRESS";
    case "random":
      return "COULD NOT OPEN A RANDOM ADDRESS";
    case "retrieve":
      return `COULD NOT RETRIEVE PAGE ${failure.number}`;
    case "find":
      return "COULD NOT FIND THE TEXT";
    case "selftest":
      return "COULD NOT RUN THE SELF-TEST";
  }
}

/** Names for failures after the load, by the worker protocol's error name; a trap is named by its
 * message. The load's own failures are the boot screen's (./boot.ts). */
const CODES: Record<string, string> = {
  Worker: "COMMUNICATION ERROR",
  State: "PROTOCOL ERROR",
  Memory: "MEMORY ERROR",
};

/** The error popup's name for a failure: in the screen's voice, but one per cause, so a report
 * says which it was. The raw error is in the console (main.ts). */
export function failureCode({ name, message }: Failure): string {
  if (name === "Trap") {
    // A stack overflow (Firefox's says recursion): not every RangeError is one (serve.ts).
    if (/Maximum call stack|too much recursion/i.test(message)) return "STACK OVERFLOW";
    // A Rust panic, which aborts.
    if (/unreachable/i.test(message)) return "ENGINE PANIC";
    if (/out of bounds/i.test(message)) return "MEMORY FAULT";
    return "ENGINE FAULT";
  }
  if (Object.hasOwn(CODES, name)) return CODES[name];
  return `${name.replace(/Error$/, "").toUpperCase() || "UNKNOWN"} ERROR`;
}
