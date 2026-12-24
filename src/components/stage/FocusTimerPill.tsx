import { useEffect, useState } from "react";

type TimerPhase = "idle" | "focus" | "break";

interface StoredFocusState {
  phase: TimerPhase;
  durationSec: number;
  endsAt: number | null;
  remainingSec: number;
  paused: boolean;
}

const STORAGE_KEY = "asuna.focus_timer.v1";
const FOCUS_PRESETS = [25, 45, 60];
const RING_R = 9;
const RING_C = 2 * Math.PI * RING_R;

function loadState(): StoredFocusState {
  try {
    const raw = JSON.parse(localStorage.getItem(STORAGE_KEY) || "null") as StoredFocusState | null;
    if (raw && typeof raw.durationSec === "number") return raw;
  } catch {
    // ignore
  }
  return { phase: "idle", durationSec: 25 * 60, endsAt: null, remainingSec: 25 * 60, paused: false };
}

function saveState(st: StoredFocusState) {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(st));
  } catch {
    // ignore
  }
}

function formatClock(sec: number): string {
  const s = Math.max(0, Math.floor(sec));
  const m = Math.floor(s / 60);
  const r = s % 60;
  return `${m}:${r.toString().padStart(2, "0")}`;
}

export function FocusTimerPill({
  onComplete,
}: {
  onComplete?: (phase: "focus" | "break") => void;
}) {
  const [st, setSt] = useState<StoredFocusState>(() => loadState());
  const [open, setOpen] = useState(false);

  useEffect(() => {
    saveState(st);
  }, [st]);

  useEffect(() => {
    if (st.phase === "idle" || st.paused || !st.endsAt) return;
    const tid = window.setInterval(() => {
      const left = Math.max(0, Math.round((st.endsAt! - Date.now()) / 1000));
      if (left <= 0) {
        const finished = st.phase as "focus" | "break";
        onComplete?.(finished);
        const nextPhase: TimerPhase = finished === "focus" ? "break" : "idle";
        const nextDur = nextPhase === "break" ? 5 * 60 : 25 * 60;
        setSt({
          phase: nextPhase,
          durationSec: nextDur,
          endsAt: nextPhase === "break" ? Date.now() + nextDur * 1000 : null,
          remainingSec: nextDur,
          paused: false,
        });
      } else {
        setSt((prev) => ({ ...prev, remainingSec: left }));
      }
    }, 500);
    return () => window.clearInterval(tid);
  }, [st.phase, st.paused, st.endsAt, onComplete]);

  const start = (mins: number, phase: TimerPhase = "focus") => {
    const dur = mins * 60;
    setSt({ phase, durationSec: dur, endsAt: Date.now() + dur * 1000, remainingSec: dur, paused: false });
    setOpen(false);
  };

  const togglePause = () => {
    setSt((prev) => {
      if (prev.phase === "idle") return prev;
      if (prev.paused) {
        return { ...prev, paused: false, endsAt: Date.now() + prev.remainingSec * 1000 };
      }
      return { ...prev, paused: true, endsAt: null };
    });
  };

  const reset = () => {
    setSt({ phase: "idle", durationSec: 25 * 60, endsAt: null, remainingSec: 25 * 60, paused: false });
  };

  const ratio = st.durationSec > 0 ? st.remainingSec / st.durationSec : 1;
  const offset = RING_C * (1 - Math.max(0, Math.min(1, ratio)));

  return (
    <div className="relative">
      <button
        type="button"
        onClick={() => setOpen((v) => !v)}
        className="flex items-center gap-1.5 rounded-full border border-line/70 bg-surface-2/85 px-2.5 py-1 text-[11px] font-medium text-ink shadow-soft backdrop-blur-md transition hover:bg-surface-2"
        title="Focus timer"
      >
        <svg className="h-5 w-5 -rotate-90" viewBox="0 0 24 24">
          <circle cx="12" cy="12" r={RING_R} fill="none" stroke="currentColor" strokeOpacity="0.18" strokeWidth="2.5" />
          <circle
            cx="12"
            cy="12"
            r={RING_R}
            fill="none"
            stroke="currentColor"
            strokeWidth="2.5"
            strokeDasharray={RING_C}
            strokeDashoffset={offset}
            className="text-accent-500 transition-[stroke-dashoffset] duration-300"
          />
        </svg>
        <span className="tabular-nums">
          {st.phase === "idle" ? "Focus" : `${st.phase === "break" ? "Break " : ""}${formatClock(st.remainingSec)}`}
        </span>
      </button>

      {open && (
        <div className="mt-1.5 w-52 space-y-2 rounded-2xl border border-line bg-surface-2/95 p-3 text-xs shadow-float backdrop-blur-md">
          <p className="text-[10px] font-semibold uppercase tracking-wide text-ink-3">
            Focus sprint
          </p>
          <div className="flex gap-1.5">
            {FOCUS_PRESETS.map((m) => (
              <button
                key={m}
                type="button"
                onClick={() => start(m, "focus")}
                className="flex-1 rounded-full bg-well py-1 font-medium text-ink transition hover:bg-accent-100 hover:text-accent-700"
              >
                {m}m
              </button>
            ))}
          </div>
          {st.phase !== "idle" && (
            <div className="flex gap-1.5 pt-1">
              <button
                type="button"
                onClick={togglePause}
                className="flex-1 rounded-full bg-accent-100 py-1 font-medium text-accent-700 hover:bg-accent-200"
              >
                {st.paused ? "Resume" : "Pause"}
              </button>
              <button
                type="button"
                onClick={reset}
                className="rounded-full bg-well px-3 py-1 font-medium text-ink-2 hover:bg-well-2"
              >
                Reset
              </button>
            </div>
          )}
        </div>
      )}
    </div>
  );
}
