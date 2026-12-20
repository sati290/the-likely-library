// The options' settings (./options.ts).
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { change, CHOOSABLE, DEFAULTS, isOn, OPTIONS, restore, SELFTEST_ROW, STORAGE_KEY, type Option } from "./options";

const row = (label: string) => OPTIONS.find((option) => option.label === label) as Option;

describe("change", () => {
  it("cycles a choice either way, Enter as →, wrapping", () => {
    expect(change(DEFAULTS, row("PHOSPHOR"), 1).phos).toBe("green");
    expect(change(DEFAULTS, row("PHOSPHOR"), 0).phos).toBe("green");
    expect(change(DEFAULTS, row("PHOSPHOR"), -1).phos).toBe("cyan");
    expect(change({ ...DEFAULTS, font: "plex" }, row("FONT"), 1).font).toBe("vt");
    expect(change({ ...DEFAULTS, font: "nope" }, row("FONT"), -1).font).toBe("vt");
  });

  it("flips an effect whichever way, and leaves the rest", () => {
    const off = change(DEFAULTS, row("SHADING"), -1);
    expect(off).toEqual({ ...DEFAULTS, fx: "glow scan curve" });
    expect(isOn(off, "surprisal")).toBe(false);
    expect(change(off, row("FLICKER"), 1).fx).toBe("glow scan curve flicker");
  });

  it("changes nothing for a row that runs something", () => {
    expect(change(DEFAULTS, OPTIONS[SELFTEST_ROW], 1)).toBe(DEFAULTS);
  });
});

describe("restore", () => {
  it("takes what's kept that this version knows, the defaults for the rest", () => {
    expect(restore(null)).toEqual(DEFAULTS);
    expect(restore("not json")).toEqual(DEFAULTS);
    expect(restore("null")).toEqual(DEFAULTS);
    expect(restore(JSON.stringify({ phos: "green", font: "comic", fx: "flicker  sparkle glow" }))).toEqual({ phos: "green", font: "vt", fx: "flicker glow" });
    expect(restore(JSON.stringify({ fx: "" }))).toEqual({ ...DEFAULTS, fx: "" });
  });
});

describe("the rows", () => {
  it("choose among all but the phone's HELP, the self-test last of them", () => {
    expect(CHOOSABLE).toBe(OPTIONS.length - 1);
    expect(SELFTEST_ROW).toBe(CHOOSABLE - 1);
  });
});

describe("index.html", () => {
  const html = readFileSync(new URL("../index.html", import.meta.url), "utf8");

  it("starts on the defaults", () => {
    const body = html.match(/<body [^>]*>/)![0];
    for (const [key, value] of Object.entries(DEFAULTS)) expect(body).toContain(`data-${key}="${value}"`);
  });

  it("puts the kept settings in place before the first paint, from where they're kept", () => {
    expect(html).toContain(`localStorage.getItem("${STORAGE_KEY}")`);
  });
});
