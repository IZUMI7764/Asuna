import { describe, it, expect } from "vitest";
import { contrastRatio } from "./appThemes";

describe("contrastRatio", () => {
  it("computes WCAG contrast ratio accurately for black on white", () => {
    expect(contrastRatio("#000000", "#ffffff")).toBeCloseTo(21, 0);
  });

  it("flags low-contrast dark gray on dark surface below 4.5", () => {
    expect(contrastRatio("#333333", "#1d1a36")).toBeLessThan(4.5);
  });

  it("accepts light ink on dark surface above 4.5", () => {
    expect(contrastRatio("#f3f0ff", "#1d1a36")).toBeGreaterThan(4.5);
  });
});
