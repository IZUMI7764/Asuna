import { describe, expect, it } from "vitest";
import { buildExp3Json, buildMotion3Json } from "./motion3Builder";

describe("motion3Builder", () => {
  it("builds valid Version 3 motion3 JSON with sorted keys and accurate segment types", () => {
    const doc = buildMotion3Json({
      duration: 2.0,
      fps: 30,
      tracks: [
        {
          id: "ParamAngleZ",
          keys: [
            { time: 1.0, value: 10, easing: "smooth" },
            { time: 0.0, value: 0, easing: "linear" },
            { time: 1.5, value: 5, easing: "linear" },
            { time: 2.0, value: 0, easing: "stepped" },
          ],
        },
      ],
    });

    expect(doc.Version).toBe(3);
    expect(doc.Meta.Duration).toBe(2.0);
    expect(doc.Meta.CurveCount).toBe(1);
    expect(doc.Meta.TotalSegmentCount).toBe(3);

    const segs = doc.Curves[0].Segments;
    // Start point (0, 0)
    expect(segs[0]).toBe(0);
    expect(segs[1]).toBe(0);
    // Smooth -> type 1 (6 floats after type)
    expect(segs[2]).toBe(1);
    // Linear -> type 0 (2 floats after type)
    expect(segs[9]).toBe(0);
    // Stepped -> type 2 (2 floats after type)
    expect(segs[12]).toBe(2);
  });

  it("builds valid Exp3 JSON with default Add blend", () => {
    const exp = buildExp3Json([
      { id: "ParamCheek", value: 1.0 },
      { id: "ParamMouthForm", value: 0.5, blend: "Overwrite" },
    ]);
    expect(exp.Type).toBe("Live2D Expression");
    expect(exp.Parameters).toEqual([
      { Id: "ParamCheek", Value: 1.0, Blend: "Add" },
      { Id: "ParamMouthForm", Value: 0.5, Blend: "Overwrite" },
    ]);
  });
});
