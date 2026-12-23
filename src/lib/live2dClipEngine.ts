import type { Live2DCatalog, Live2DClip, Live2DClipCurve } from "./live2dCatalog";

export interface Motion3Curve {
  Target: "Parameter" | "PartOpacity" | string;
  Id: string;
  Segments: number[];
}

export interface Motion3Json {
  Version: number;
  Meta: {
    Duration: number;
    Fps?: number;
    Loop?: boolean;
    AreBeziersRestricted?: boolean;
    FadeInTime?: number;
    FadeOutTime?: number;
    CurveCount?: number;
    TotalSegmentCount?: number;
    TotalPointCount?: number;
  };
  Curves: Motion3Curve[];
}

function cubicBezier(p0: number, p1: number, p2: number, p3: number, u: number): number {
  const inv = 1 - u;
  return (
    inv * inv * inv * p0 +
    3 * inv * inv * u * p1 +
    3 * inv * u * u * p2 +
    u * u * u * p3
  );
}

function solveBezierU(t0: number, cx1: number, cx2: number, t1: number, targetT: number): number {
  let lo = 0;
  let hi = 1;
  let u = (targetT - t0) / Math.max(1e-6, t1 - t0);
  u = Math.max(0, Math.min(1, u));

  for (let iter = 0; iter < 6; iter++) {
    const x = cubicBezier(t0, cx1, cx2, t1, u);
    if (Math.abs(x - targetT) < 1e-4) return u;
    if (x < targetT) lo = u;
    else hi = u;
    u = (lo + hi) * 0.5;
  }
  return u;
}

/**
 * Evaluate a Cubism 4 `.motion3.json` `Segments` array at time `t`.
 * Supports segment types:
 *  - 0: Linear (t1, v1)
 *  - 1: Bezier (cx1, cy1, cx2, cy2, t1, v1)
 *  - 2: Stepped (t1, v1) -> hold v0 until t1
 *  - 3: InverseStepped (t1, v1) -> jump to v1 immediately
 */
export function evaluateMotion3Segments(segments: number[], t: number): number {
  if (!Array.isArray(segments) || segments.length < 2) return 0;
  let t0 = segments[0];
  let v0 = segments[1];
  if (t <= t0) return v0;

  let i = 2;
  while (i < segments.length) {
    const type = segments[i++];
    if (type === 0) {
      if (i + 1 >= segments.length) break;
      const t1 = segments[i++];
      const v1 = segments[i++];
      if (t <= t1) {
        const u = (t - t0) / Math.max(1e-6, t1 - t0);
        return v0 + (v1 - v0) * Math.max(0, Math.min(1, u));
      }
      t0 = t1;
      v0 = v1;
    } else if (type === 1) {
      if (i + 5 >= segments.length) break;
      const cx1 = segments[i++];
      const cy1 = segments[i++];
      const cx2 = segments[i++];
      const cy2 = segments[i++];
      const t1 = segments[i++];
      const v1 = segments[i++];
      if (t <= t1) {
        const u = solveBezierU(t0, cx1, cx2, t1, t);
        return cubicBezier(v0, cy1, cy2, v1, u);
      }
      t0 = t1;
      v0 = v1;
    } else if (type === 2) {
      if (i + 1 >= segments.length) break;
      const t1 = segments[i++];
      const v1 = segments[i++];
      if (t < t1) return v0;
      t0 = t1;
      v0 = v1;
    } else if (type === 3) {
      if (i + 1 >= segments.length) break;
      const t1 = segments[i++];
      const v1 = segments[i++];
      if (t <= t1) return v1;
      t0 = t1;
      v0 = v1;
    } else {
      break;
    }
  }
  return v0;
}

export function decodeMotion3CurveToClipCurve(
  curve: Motion3Curve,
  duration: number,
  sampleFps = 30,
  mode: "additive" | "override" = "override",
): Live2DClipCurve {
  const safeDur = Math.max(0.05, duration);
  const steps = Math.max(2, Math.ceil(safeDur * sampleFps));
  const keys = [];
  for (let s = 0; s <= steps; s++) {
    const t = (s / steps) * safeDur;
    keys.push({ t, v: evaluateMotion3Segments(curve.Segments, t) });
  }
  return { paramId: curve.Id, mode, keys };
}

export function motion3JsonToLive2DClip(
  name: string,
  json: Motion3Json,
  mode: "additive" | "override" = "override",
): Live2DClip {
  const durationSec = Math.max(0.1, Number(json?.Meta?.Duration ?? 1));
  const curves: Live2DClipCurve[] = [];
  if (Array.isArray(json?.Curves)) {
    for (const c of json.Curves) {
      if (
        c &&
        (c.Target === "Parameter" || c.Target === "PartOpacity") &&
        typeof c.Id === "string" &&
        Array.isArray(c.Segments)
      ) {
        const decoded = decodeMotion3CurveToClipCurve(
          c,
          durationSec,
          24,
          c.Target === "PartOpacity" ? "override" : mode,
        );
        decoded.target = c.Target;
        curves.push(decoded);
      }
    }
  }
  return { name, durationSec, curves };
}

export function computeClipEnvelope(
  elapsedSec: number,
  durationSec: number,
  fadeInSec = 0.15,
  fadeOutSec = 0.2,
  loop = false,
): number {
  if (loop) {
    if (elapsedSec < fadeInSec && fadeInSec > 0) {
      return Math.max(0, Math.min(1, elapsedSec / fadeInSec));
    }
    return 1;
  }
  let env = 1;
  if (fadeInSec > 0 && elapsedSec < fadeInSec) {
    env = Math.min(env, elapsedSec / fadeInSec);
  }
  if (fadeOutSec > 0 && elapsedSec > durationSec - fadeOutSec) {
    env = Math.min(env, (durationSec - elapsedSec) / fadeOutSec);
  }
  return Math.max(0, Math.min(1, env));
}

export function clampParamToCatalog(
  catalog: Live2DCatalog | null,
  paramId: string,
  value: number,
): number {
  if (!catalog) return value;
  const info = catalog.parameters.find((p) => p.id === paramId);
  if (!info) return value;
  return Math.max(info.min, Math.min(info.max, value));
}
