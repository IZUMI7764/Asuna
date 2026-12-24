import { useEffect, useRef } from "react";

interface VoiceWaveformProps {
  active: boolean;
  getAudioLevels?: () => { volume: number; mouthOpen: number; mouthForm: number };
  color?: string;
  className?: string;
}

const BAR_WEIGHTS = [0.6, 1.0, 0.85, 1.0, 0.55];
const RESTING_SCALE = 0.18;

/**
 * 5-bar live voice waveform updated directly via refs + requestAnimationFrame
 * so audio frames cause zero React re-renders.
 */
export function VoiceWaveform({
  active,
  getAudioLevels,
  color,
  className = "",
}: VoiceWaveformProps) {
  const barRefs = useRef<Array<HTMLSpanElement | null>>([]);
  const levelsRef = useRef<number[]>([0.18, 0.18, 0.18, 0.18, 0.18]);

  useEffect(() => {
    let raf = 0;
    const tick = (t: number) => {
      const vol = active
        ? getAudioLevels
          ? Math.min(1, Math.max(0, getAudioLevels().volume * 2.2))
          : 0.45 + 0.35 * Math.abs(Math.sin(t / 190))
        : 0;
      for (let i = 0; i < BAR_WEIGHTS.length; i++) {
        const wobble = active ? 0.85 + 0.3 * Math.sin(t / 110 + i * 1.4) : 0;
        const target = active
          ? Math.min(1, Math.max(RESTING_SCALE, vol * BAR_WEIGHTS[i] * wobble))
          : RESTING_SCALE;
        levelsRef.current[i] += (target - levelsRef.current[i]) * (active ? 0.35 : 0.16);
        const el = barRefs.current[i];
        if (el) {
          el.style.transform = `scaleY(${levelsRef.current[i].toFixed(3)})`;
        }
      }
      if (active || levelsRef.current.some((v) => Math.abs(v - RESTING_SCALE) > 0.01)) {
        raf = requestAnimationFrame(tick);
      }
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, [active, getAudioLevels]);

  return (
    <span
      className={`inline-flex h-4 items-center gap-[2px] ${className}`}
      aria-hidden="true"
    >
      {BAR_WEIGHTS.map((_, i) => (
        <span
          key={i}
          ref={(el) => {
            barRefs.current[i] = el;
          }}
          className="h-full w-[2.5px] origin-center rounded-full bg-accent-500 will-change-transform"
          style={{
            transform: `scaleY(${RESTING_SCALE})`,
            ...(color ? { backgroundColor: color } : {}),
          }}
        />
      ))}
    </span>
  );
}
