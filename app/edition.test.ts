import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { editionName, readEdition } from "./edition";

const record = (name: string) => readFileSync(new URL(`../editions/${name}.toml`, import.meta.url), "utf-8");
const Q8_0 = "025c4d364533a98855ad06afecc834155e1f28059f165d3a38f1d69452370bf5";
const HASH = "ab".repeat(32);
/** A record not cut yet: one published GGUF, no [engine]. */
const UNCUT = `[[gguf]]\nname = "a"\npublish = true\nsha256 = "${Q8_0}"\n`;

describe("editionName", () => {
  it("is the one VITE_EDITION names, in any mode but engine", () => {
    expect(editionName("development", { VITE_EDITION: "v1-rc1" })).toBe("v1-rc1");
    expect(editionName("production", { VITE_EDITION: "v1-rc1" })).toBe("v1-rc1");
  });

  it("is dev in mode engine, whatever VITE_EDITION names", () => {
    expect(editionName("engine", { VITE_EDITION: "v1-rc1" })).toBe("dev");
  });

  it("refuses dev, or no edition, outside mode engine", () => {
    expect(() => editionName("production", {})).toThrow(/\.env\.deploy/);
    expect(() => editionName("development", { VITE_EDITION: "dev" })).toThrow(/mode engine/);
  });

  it("refuses what isn't an edition's name", () => {
    expect(() => editionName("production", { VITE_EDITION: "../dev" })).toThrow(/not an edition/);
  });
});

describe("readEdition", () => {
  it("takes dev's engine from the current build", () => {
    expect(readEdition("dev", record("dev"), HASH)).toEqual({ name: "dev", model: "SmolLM2-135M-Q8_0", engine: HASH, gguf: Q8_0 });
    expect(readEdition("dev", record("dev")).engine).toBe("");
  });

  it("takes any other edition's engine from its record", () => {
    const cut = `${UNCUT}\n[engine]\nsha256 = "${HASH}"\ncommit = "c"\n`;
    expect(readEdition("x", cut, "ignored")).toEqual({ name: "x", model: "a", engine: HASH, gguf: Q8_0 });
    expect(readEdition("v1-rc1", record("v1-rc1")).engine).toMatch(/^[0-9a-f]{64}$/);
  });

  it("takes the self-test's golden values, if the record has them", () => {
    const cut = `${UNCUT}\n[selftest]\naddress = "ab"\nfingerprint = "3fa765d3"\n\n[engine]\nsha256 = "${HASH}"\ncommit = "c"\n`;
    expect(readEdition("x", cut).selftest).toEqual({ address: "ab", fingerprint: 0x3fa765d3 });
    expect(readEdition("v1-rc2", record("v1-rc2"))).not.toHaveProperty("selftest");
    expect(() => readEdition("x", cut.replace("3fa765d3", "3FA765D3"))).toThrow(/\[selftest\]/);
    expect(() => readEdition("x", cut.replace('"ab"', '""'))).toThrow(/\[selftest\]/);
    expect(() => readEdition("x", cut.replace('"ab"', '"AB"'))).toThrow(/\[selftest\]/);
  });

  it("refuses an edition not cut yet", () => {
    expect(() => readEdition("x", UNCUT, HASH)).toThrow(/edition\.py cut x/);
    const empty = `${UNCUT}\n[engine]\nsha256 = ""\ncommit = "c"\n`;
    expect(() => readEdition("x", empty, HASH)).toThrow(/edition\.py cut x/);
  });

  it("refuses a record without exactly one published GGUF", () => {
    expect(() => readEdition("x", '[[gguf]]\nname = "a"\nsha256 = "a"\n')).toThrow(/one published/);
  });
});
