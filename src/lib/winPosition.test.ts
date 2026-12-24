import { describe, it, expect } from "vitest";
import { clampWindowPos, monitorSignature } from "./winPosition";

describe("winPosition", () => {
  it("formats monitor signatures cleanly", () => {
    expect(monitorSignature(1920, 1080, 1.25)).toBe("1920x1080@1.25");
  });

  it("clamps corrupted off-screen coordinates back inside monitor bounds", () => {
    const clamped = clampWindowPos({ x: 99999, y: 99999 }, 300, 460, [
      { x: 0, y: 0, width: 1920, height: 1080 },
    ]);
    expect(clamped.x).toBe(1620);
    expect(clamped.y).toBe(620);
  });

  it("supports multi-monitor union bounds", () => {
    const clamped = clampWindowPos({ x: 2500, y: 100 }, 300, 400, [
      { x: 0, y: 0, width: 1920, height: 1080 },
      { x: 1920, y: 0, width: 1920, height: 1080 },
    ]);
    expect(clamped).toEqual({ x: 2500, y: 100 });
  });
});
