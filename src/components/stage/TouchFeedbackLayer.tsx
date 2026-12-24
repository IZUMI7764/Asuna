import { useEffect } from "react";
import { resolveMoodPalette } from "../../lib/moodTheme";

export type TouchParticleKind = "heart" | "sparkle" | "ring";

export interface TouchBurst {
  id: number;
  x: number;
  y: number;
  kind: TouchParticleKind;
}

interface TouchFeedbackLayerProps {
  bursts: TouchBurst[];
  expression: string;
  onBurstDone: (id: number) => void;
}

const OFFSETS = [
  { dx: -18, dy: -26, delay: 0 },
  { dx: 14, dy: -30, delay: 35 },
  { dx: 0, dy: -36, delay: 70 },
  { dx: -24, dy: -12, delay: 50 },
];

export function TouchFeedbackLayer({
  bursts,
  expression,
  onBurstDone,
}: TouchFeedbackLayerProps) {
  const palette = resolveMoodPalette(expression);

  useEffect(() => {
    if (bursts.length === 0) return;
    const timers = bursts.map((b) =>
      window.setTimeout(() => onBurstDone(b.id), 700),
    );
    return () => {
      for (const t of timers) window.clearTimeout(t);
    };
  }, [bursts, onBurstDone]);

  return (
    <div className="pointer-events-none absolute inset-0 overflow-hidden">
      {bursts.map((burst) =>
        burst.kind === "ring" ? (
          <span
            key={burst.id}
            onAnimationEnd={() => onBurstDone(burst.id)}
            className="touch-ripple-ring motion-reduce:hidden absolute rounded-full border-2"
            style={{
              left: burst.x,
              top: burst.y,
              borderColor: palette.accent400,
            }}
          />
        ) : (
          <div key={burst.id} className="absolute" style={{ left: burst.x, top: burst.y }}>
            {OFFSETS.map((o, idx) => (
              <span
                key={idx}
                onAnimationEnd={idx === 0 ? () => onBurstDone(burst.id) : undefined}
                className="touch-particle motion-reduce:hidden absolute -translate-x-1/2 -translate-y-1/2 select-none text-xs"
                style={
                  {
                    color: palette.accent500,
                    animationDelay: `${o.delay}ms`,
                    "--dx": `${o.dx}px`,
                    "--dy": `${o.dy}px`,
                  } as React.CSSProperties
                }
              >
                {burst.kind === "heart" ? "♥" : "✦"}
              </span>
            ))}
          </div>
        ),
      )}
    </div>
  );
}
