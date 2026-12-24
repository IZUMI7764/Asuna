import { describe, it, expect } from "vitest";
import { getCircadianPreset } from "./circadianBackdrop";

function atHour(hour: number): Date {
  const d = new Date(2026, 0, 1, hour, 0, 0);
  return d;
}

describe("getCircadianPreset", () => {
  it("maps hours 6, 13, 18, 21, and 2 to the expected periods", () => {
    expect(getCircadianPreset(atHour(6)).period).toBe("dawn");
    expect(getCircadianPreset(atHour(13)).period).toBe("day");
    expect(getCircadianPreset(atHour(18)).period).toBe("golden");
    expect(getCircadianPreset(atHour(21)).period).toBe("evening");
    expect(getCircadianPreset(atHour(2)).period).toBe("midnight");
  });

  it("returns radial gradients with non-empty labels", () => {
    for (const h of [6, 13, 18, 21, 2]) {
      const p = getCircadianPreset(atHour(h));
      expect(p.background).toContain("radial-gradient");
      expect(p.label.length).toBeGreaterThan(0);
    }
  });
});
