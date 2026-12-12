import { describe, expect, it } from "vitest";
import { fit } from "./layout";

/** crt.css's defaults. */
const CSS: Record<string, number> = { "--pad": 32, "--gap": 28, "--bezel": 18, "--band-min": 220, "--cap": 1400, "--rows": 26, "--min-row": 17 };
const px = (name: string) => CSS[name];

describe("fit", () => {
  it("puts the bands beside the monitor when they're wide enough", () => {
    expect(fit(1920, 1080, px)).toEqual({ mode: "desktop", monitor: (980 * 4) / 3 + 36 });
  });

  it("stacks them when they'd be too narrow", () => {
    expect(fit(1024, 768, px).mode).toBe("stacked");
  });

  it("fills a phone's screen when the rows would be too short", () => {
    expect(fit(390, 844, px).mode).toBe("mobile");
  });

  it("caps the monitor's width", () => {
    expect(fit(4000, 2000, px)).toEqual({ mode: "desktop", monitor: 1400 });
  });
});

describe("fit, before the stylesheet is in", () => {
  it("gives no width, which watchLayout skips", () => {
    expect(fit(1280, 720, () => NaN).monitor).toBeNaN();
  });
});
