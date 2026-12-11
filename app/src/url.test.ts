// The URL's contract (./url.ts).
import { describe, expect, it } from "vitest";
import { format, parse, route } from "./url";

describe("url", () => {
  it("formats and parses a link", () => {
    expect(format("v1-rc1", "0av")).toBe("#e=v1-rc1&a=0av");
    expect(parse(format("v1-rc1", "0av"))).toEqual({ edition: "v1-rc1", address: "0av" });
    expect(parse("e=dev&a=1")).toEqual({ edition: "dev", address: "1" });
  });

  it("reads a missing or empty part as missing", () => {
    expect(parse("")).toEqual({});
    expect(parse("#e=&a=")).toEqual({});
    expect(parse("#a=1")).toEqual({ address: "1" });
  });

  it("opens a link of the edition served, and goes home otherwise", () => {
    expect(route({ edition: "v1", address: "1" }, "v1")).toEqual({ open: "1" });
    expect(route({ edition: "v1" }, "v1")).toEqual({ home: true });
    expect(route({}, "v1")).toEqual({ home: true });
    expect(route({ edition: "v2", address: "1" }, "v1")).toMatchObject({ home: true, notice: expect.stringMatching(/edition v2.*serves v1/) });
    expect(route({ address: "1" }, "v1")).toMatchObject({ home: true, notice: expect.stringMatching(/no edition/) });
  });
});
