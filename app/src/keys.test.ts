// The keys (./keys.ts).
import { describe, expect, it } from "vitest";
import { command } from "./keys";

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
