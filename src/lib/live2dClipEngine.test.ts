import { describe, expect, it } from "vitest";
import {
  clampParamToCatalog,
  computeClipEnvelope,
  evaluateMotion3Segments,
  motion3JsonToLive2DClip,
} from "./live2dClipEngine";
import type { Live2DCatalog } from "./live2dCatalog";

describe("live2dClipEngine", () => {
  it("evaluates Linear (0), Bezier (1), Stepped (2), and InverseStepped (3) segments", () => {
    // Linear: (0,0) -> (1,10)
    expect(evaluateMotion3Segments([0, 0, 0, 1, 10], 0.5)).toBeCloseTo(5, 3);
    // Bezier: (0,0) -> (1,10) with symmetric smooth handles
    const bez = evaluateMotion3Segments([0, 0, 1, 0.333, 0, 0.667, 10, 1, 10], 0.5);
    expect(bez).toBeGreaterThan(4.5);
    expect(bez).toBeLessThan(5.5);
    // Stepped: holds v0 until t1
    expect(evaluateMotion3Segments([0, 2, 2, 1, 8], 0.9)).toBe(2);
    expect(evaluateMotion3Segments([0, 2, 2, 1, 8], 1.0)).toBe(8);
    // InverseStepped: jumps immediately to v1
    expect(evaluateMotion3Segments([0, 2, 3, 1, 8], 0.1)).toBe(8);
  });

  it("computes smooth fade-in/out envelopes and holds 1.0 in the middle", () => {
    expect(computeClipEnvelope(0, 2, 0.2, 0.2, false)).toBeCloseTo(0, 3);
    expect(computeClipEnvelope(0.1, 2, 0.2, 0.2, false)).toBeCloseTo(0.5, 3);
    expect(computeClipEnvelope(1.0, 2, 0.2, 0.2, false)).toBeCloseTo(1, 3);
    expect(computeClipEnvelope(1.9, 2, 0.2, 0.2, false)).toBeCloseTo(0.5, 3);
    expect(computeClipEnvelope(2.0, 2, 0.2, 0.2, false)).toBeCloseTo(0, 3);
  });

  it("clamps evaluated parameter values to catalog bounds", () => {
    const fakeCatalog = {
      parameters: [{ id: "ParamAngleX", min: -30, max: 30 }],
    } as Live2DCatalog;
    expect(clampParamToCatalog(fakeCatalog, "ParamAngleX", 99)).toBe(30);
    expect(clampParamToCatalog(fakeCatalog, "ParamAngleX", -45)).toBe(-30);
    expect(clampParamToCatalog(fakeCatalog, "ParamAngleX", 12)).toBe(12);
    expect(clampParamToCatalog(fakeCatalog, "Unknown", 123)).toBe(123);
  });

  it("converts both Parameter and PartOpacity curves", () => {
    const clip = motion3JsonToLive2DClip("test", {
      Version: 3,
      Meta: { Duration: 1.0 },
      Curves: [
        { Target: "Parameter", Id: "ParamAngleX", Segments: [0, 0, 0, 1, 10] },
        { Target: "PartOpacity", Id: "PartJacket", Segments: [0, 1, 0, 1, 0] },
      ],
    });
    expect(clip.curves).toHaveLength(2);
    expect(clip.curves[0].target).toBe("Parameter");
    expect(clip.curves[1].target).toBe("PartOpacity");
    expect(clip.curves[1].mode).toBe("override");
  });
});
