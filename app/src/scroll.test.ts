import { describe, expect, it } from "vitest";
import { block, clicks, rowsFor } from "./scroll";

describe("block", () => {
  it("sizes the lit block by the share shown, in whole rows", () => {
    // 16 rows shown of 32: the track's 14 rows, half of them lit.
    expect(block(16, 32, 0)).toEqual({ at: 0, size: 7, rows: 14 });
  });

  it("moves it down the track in whole rows", () => {
    expect(block(16, 32, 1)).toEqual({ at: 7, size: 7, rows: 14 });
    expect(block(16, 32, 0.5).at).toBe(4);
  });

  it("keeps it a row at least, however long the text", () => {
    expect(block(16, 10_000, 1)).toEqual({ at: 13, size: 1, rows: 14 });
  });
});

describe("clicks", () => {
  it("counts a wheel click as one, in pixels and in lines", () => {
    expect(clicks(100, 0, 15)).toBe(1);
    expect(clicks(-3, 1, 15)).toBe(-1);
  });

  it("counts a page as a screen's rows", () => {
    expect(clicks(1, 2, 15)).toBe(15);
  });

  it("leaves a trackpad's small movement a part of a click", () => {
    expect(clicks(4, 0, 15)).toBeCloseTo(0.04);
  });
});

describe("rowsFor", () => {
  it("scrolls a row by the arrows, a screen by the page keys and space", () => {
    expect([rowsFor("ArrowUp", 15), rowsFor("ArrowDown", 15)]).toEqual([-1, 1]);
    expect([rowsFor("PageUp", 15), rowsFor("PageDown", 15), rowsFor(" ", 15)]).toEqual([-15, 15, 15]);
  });

  it("goes to the ends by Home and End", () => {
    expect([rowsFor("Home", 15), rowsFor("End", 15)]).toEqual([-Infinity, Infinity]);
  });

  it("leaves the other keys alone: ← and → turn the page", () => {
    expect(rowsFor("ArrowLeft", 15)).toBeUndefined();
    expect(rowsFor("a", 15)).toBeUndefined();
  });
});
