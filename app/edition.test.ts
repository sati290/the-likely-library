import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { editionName, readEdition } from "./edition";

const record = (name: string) => readFileSync(new URL(`../editions/${name}.toml`, import.meta.url), "utf-8");
const Q8_0 = "025c4d364533a98855ad06afecc834155e1f28059f165d3a38f1d69452370bf5";
const HASH = "ab".repeat(32);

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
    const cut = `${record("v1-rc1")}\n[engine]\nsha256 = "${HASH}"\ncommit = "c"\n`;
    expect(readEdition("v1-rc1", cut, "ignored")).toEqual({ name: "v1-rc1", engine: HASH, gguf: Q8_0 });
  });

  it("refuses an edition not cut yet", () => {
    expect(() => readEdition("v1-rc1", record("v1-rc1"), HASH)).toThrow(/edition\.py cut v1-rc1/);
    const empty = `${record("v1-rc1")}\n[engine]\nsha256 = ""\ncommit = "c"\n`;
    expect(() => readEdition("v1-rc1", empty, HASH)).toThrow(/edition\.py cut v1-rc1/);
  });

  it("refuses a record without exactly one published GGUF", () => {
    expect(() => readEdition("x", '[[gguf]]\nname = "a"\nsha256 = "a"\n')).toThrow(/one published/);
  });
});
