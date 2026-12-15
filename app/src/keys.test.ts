// The keys (./keys.ts).
import { describe, expect, it } from "vitest";
import { addressOf, command, scroll } from "./keys";

describe("command", () => {
  it("does nothing on the boot screen", () => {
    for (const key of ["F2", "F3", "F4", "Escape", "ArrowRight"]) {
      expect(command(key, "loading", false)).toBeUndefined();
      expect(command(key, "error", false)).toBeUndefined();
    }
  });

  it("maps the function keys, F4 toggling find", () => {
    expect(command("F2", "page", true)).toBe("open");
    expect(command("F3", "home", true)).toBe("random");
    expect(command("F4", "page", false)).toBe("find");
    expect(command("F4", "find", true)).toBe("back");
    expect(command("F1", "page", false)).toBe("help");
  });

  it("leaves arrows and Esc to a text field, but Esc leaves find", () => {
    expect(command("ArrowLeft", "page", false)).toBe("prev");
    expect(command("ArrowRight", "page", false)).toBe("next");
    expect(command("ArrowRight", "page", true)).toBeUndefined();
    expect(command("Escape", "retrieving", false)).toBe("stop");
    expect(command("Escape", "retrieving", true)).toBeUndefined();
    expect(command("Escape", "find", true)).toBe("back");
    expect(command("ArrowRight", "find", false)).toBeUndefined();
  });

  it("leaves the self-test with Esc, which turns no pages", () => {
    expect(command("Escape", "selftest", false)).toBe("back");
    expect(command("ArrowLeft", "selftest", false)).toBeUndefined();
    expect(command("F4", "selftest", false)).toBe("find");
  });

  it("closes help with Esc or F1, runs the self-test from it with T, and lets the rest through", () => {
    expect(command("Escape", "retrieving", false, true)).toBe("help");
    expect(command("F1", "page", true, true)).toBe("help");
    expect(command("t", "page", false, true)).toBe("selftest");
    expect(command("t", "page", true, true)).toBeUndefined();
    expect(command("t", "page", false)).toBeUndefined();
    expect(command("F3", "page", false, true)).toBe("random");
  });
});

describe("scroll", () => {
  it("scrolls a row by the arrows, a screen by the page keys and space, to the ends by Home and End", () => {
    expect(["ArrowUp", "ArrowDown", "PageUp", "PageDown", " ", "Home", "End"].map((key) => scroll(key, "page", false))).toEqual([
      { by: "row", dir: -1 },
      { by: "row", dir: 1 },
      { by: "screen", dir: -1 },
      { by: "screen", dir: 1 },
      { by: "screen", dir: 1 },
      { by: "end", dir: -1 },
      { by: "end", dir: 1 },
    ]);
  });

  it("scrolls find's result and home too", () => {
    expect(scroll("ArrowDown", "find", false)).toEqual({ by: "row", dir: 1 });
    expect(scroll("End", "home", false)).toEqual({ by: "end", dir: 1 });
  });

  it("leaves the keys to a box being typed in, and does nothing under help, the self-test or the boot screen", () => {
    expect(scroll("ArrowDown", "page", true)).toBeUndefined();
    expect(scroll("ArrowDown", "page", false, true)).toBeUndefined();
    for (const state of ["selftest", "loading", "error"] as const) expect(scroll("ArrowDown", state, false)).toBeUndefined();
  });

  it("leaves ← and → to turn the page", () => {
    expect(scroll("ArrowLeft", "page", false)).toBeUndefined();
    expect(command("ArrowLeft", "page", false)).toBe("prev");
  });
});

describe("addressOf", () => {
  it("keeps only address characters, lowercased", () => {
    expect(addressOf("Hello, World!")).toBe("helloorld");
    expect(addressOf("a b-c.d:e/f\n")).toBe("abcdef");
    expect(addressOf("xyzVV")).toBe("vv");
  });

  it("drops a leading 0., typed or pasted", () => {
    expect(addressOf(" 0.abc")).toBe("abc");
    // Typed a key at a time: 0, then 0. (gone), then 5.
    expect(addressOf("0")).toBe("0");
    expect(addressOf("0.")).toBe("");
    expect(addressOf("00.1")).toBe("001");
  });
});
