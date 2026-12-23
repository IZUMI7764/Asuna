import type { Motion3Curve, Motion3Json } from "./live2dClipEngine";

export interface SimpleKeyframe {
  time: number;
  value: number;
  easing?: "linear" | "smooth" | "stepped";
}

export interface SimpleTrack {
  target?: "Parameter" | "PartOpacity";
  id: string;
  keys: SimpleKeyframe[];
}

export interface Exp3Json {
  Type: "Live2D Expression";
  Parameters: Array<{
    Id: string;
    Value: number;
    Blend: "Add" | "Multiply" | "Overwrite";
  }>;
}

export function buildMotion3Json(opts: {
  duration: number;
  fps?: number;
  fadeIn?: number;
  fadeOut?: number;
  loop?: boolean;
  tracks: SimpleTrack[];
}): Motion3Json {
  const fps = opts.fps ?? 30;
  const duration = Math.max(0.1, Math.min(30, opts.duration));
  let totalSegments = 0;
  let totalPoints = 0;

  const curves: Motion3Curve[] = [];

  for (const track of opts.tracks) {
    const sorted = [...track.keys].sort((a, b) => a.time - b.time);
    if (sorted.length === 0) continue;

    const segments: number[] = [sorted[0].time, sorted[0].value];
    totalPoints += 1;

    for (let i = 0; i < sorted.length - 1; i++) {
      const a = sorted[i];
      const b = sorted[i + 1];
      const easing = b.easing ?? a.easing ?? "smooth";
      if (easing === "linear") {
        segments.push(0, b.time, b.value);
        totalSegments += 1;
        totalPoints += 1;
      } else if (easing === "stepped") {
        segments.push(2, b.time, b.value);
        totalSegments += 1;
        totalPoints += 1;
      } else {
        // Smooth ease-in-out Bezier handles at 1/3 and 2/3 of dt
        const dt = b.time - a.time;
        const cx1 = a.time + dt / 3;
        const cy1 = a.value;
        const cx2 = b.time - dt / 3;
        const cy2 = b.value;
        segments.push(1, cx1, cy1, cx2, cy2, b.time, b.value);
        totalSegments += 1;
        totalPoints += 3;
      }
    }

    curves.push({
      Target: track.target ?? "Parameter",
      Id: track.id,
      Segments: segments,
    });
  }

  return {
    Version: 3,
    Meta: {
      Duration: duration,
      Fps: fps,
      Loop: Boolean(opts.loop),
      AreBeziersRestricted: true,
      FadeInTime: opts.fadeIn ?? 0.15,
      FadeOutTime: opts.fadeOut ?? 0.2,
      CurveCount: curves.length,
      TotalSegmentCount: totalSegments,
      TotalPointCount: totalPoints,
    },
    Curves: curves,
  };
}

export function buildExp3Json(
  params: Array<{ id: string; value: number; blend?: "Add" | "Multiply" | "Overwrite" }>,
): Exp3Json {
  return {
    Type: "Live2D Expression",
    Parameters: params.map((p) => ({
      Id: p.id,
      Value: p.value,
      Blend: p.blend ?? "Add",
    })),
  };
}
