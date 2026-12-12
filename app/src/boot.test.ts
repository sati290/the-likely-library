import { describe, expect, it } from "vitest";
import { failure, megabytes, meter } from "./boot";

describe("meter", () => {
  it("fills its share of the width", () => {
    expect(meter(0, 100, 4)).toBe("░░░░");
    expect(meter(54, 100, 10)).toBe("█████░░░░░");
    expect(meter(100, 100, 4)).toBe("████");
    expect(meter(99, 100, 40)).toBe("█".repeat(39) + "░");
  });

  it("is empty while the total is unknown, and never overfills", () => {
    expect(meter(5_000_000, 0, 4)).toBe("░░░░");
    expect(meter(200, 100, 4)).toBe("████");
  });
});

describe("megabytes", () => {
  it("counts whole MB, of the total once it's known", () => {
    expect(megabytes(74_400_000, 144_800_000)).toBe("74 / 145 MB");
    expect(megabytes(3_600_000, 0)).toBe("3 MB");
    expect(megabytes(144_700_000, 144_800_000)).toBe("144 / 145 MB");
    expect(megabytes(144_800_000, 144_800_000)).toBe("145 / 145 MB");
  });
});

describe("failure", () => {
  it("names the load's step, and anything else is the engine stopping", () => {
    expect(failure("Download")).toMatchObject({ step: "DOWNLOADING", advice: expect.stringMatching(/connection/) });
    expect(failure("File").step).toBe("CHECKING WEIGHTS");
    expect(failure("Memory").step).toBe("STARTING ENGINE");
    expect(failure("Trap")).toMatchObject({ headline: "THE ENGINE STOPPED", advice: "Retry starts it again." });
  });
});
