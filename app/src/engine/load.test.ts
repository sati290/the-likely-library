import { describe, expect, it } from "vitest";
import { r2Path } from "./load";

describe("r2Path", () => {
  it("encodes each segment of the key, not the slashes", () => {
    expect(r2Path("dev/a b#.js")).toBe("/w/dev/a%20b%23.js");
  });
});
