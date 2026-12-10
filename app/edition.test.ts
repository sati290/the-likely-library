import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { editionName, readEdition } from "./edition";

const record = (name: string) => readFileSync(new URL(`../editions/${name}.toml`, import.meta.url), "utf-8");
const Q8_0 = "025c4d364533a98855ad06afecc834155e1f28059f165d3a38f1d69452370bf5";
const HASH = "ab".repeat(32);
/** A record not cut yet: one published GGUF, no [engine]. */
const UNCUT = `[[gguf]]\nname = "a"\npublish = true\nsha256 = "${Q8_0}"\n`;

describe("editionName", () => {
  it("is dev unless VITE_EDITION names another", () => {
    expect(editionName("development", {})).toBe("dev");
    expect(editionName("production", { VITE_EDITION: "v1-rc1" })).toBe("v1-rc1");
  });

  it("refuses a deploy of dev", () => {
    expect(() => editionName("deploy", {})).toThrow(/\.env\.deploy/);
    expect(() => editionName("deploy", { VITE_EDITION: "dev" })).toThrow(/\.env\.deploy/);
    expect(editionName("deploy", { VITE_EDITION: "v1-rc1" })).toBe("v1-rc1");
  });

  it("refuses what isn't an edition's name", () => {
    expect(() => editionName("deploy", { VITE_EDITION: "../dev" })).toThrow(/not an edition/);
  });
});

describe("readEdition", () => {
  it("takes dev's engine from the current build", () => {
    expect(readEdition("dev", record("dev"), HASH)).toEqual({ name: "dev", engine: HASH, gguf: Q8_0 });
    expect(readEdition("dev", record("dev")).engine).toBe("");
  });

  it("takes any other edition's engine from its record", () => {
    const cut = `${UNCUT}\n[engine]\nsha256 = "${HASH}"\ncommit = "c"\n`;
    expect(readEdition("x", cut, "ignored")).toEqual({ name: "x", engine: HASH, gguf: Q8_0 });
    expect(readEdition("v1-rc1", record("v1-rc1")).engine).toMatch(/^[0-9a-f]{64}$/);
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
