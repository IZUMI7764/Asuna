import { useState } from "react";
import { resolveMoodPalette } from "../../lib/moodTheme";

interface TodayPillProps {
  expression: string;
  characterName: string;
  onOpenBond: () => void;
}

export function TodayPill({
  expression,
  characterName,
  onOpenBond,
}: TodayPillProps) {
  const [open, setOpen] = useState(false);
  const palette = resolveMoodPalette(expression);
  const label = expression && expression !== "neutral" ? expression : "calm";

  return (
    <div className="relative">
      <button
        type="button"
        onClick={() => setOpen((v) => !v)}
        className="flex items-center gap-1.5 rounded-full border border-line/70 bg-surface-2/85 px-2.5 py-1 text-[11px] font-medium text-ink shadow-soft backdrop-blur-md transition hover:bg-surface-2"
        aria-expanded={open}
      >
        <span
          className="h-2 w-2 rounded-full"
          style={{ backgroundColor: palette.accent500 }}
        />
        <span className="capitalize">{label}</span>
        <span className="text-[10px] text-ink-3">{open ? "▴" : "▾"}</span>
      </button>

      {open && (
        <div className="mt-1.5 w-56 rounded-2xl border border-line bg-surface-2/95 p-3 text-xs shadow-float backdrop-blur-md">
          <p className="text-[10px] font-semibold uppercase tracking-wide text-ink-3">
            Today together
          </p>
          <p className="mt-1 text-ink">
            {characterName} looks <span className="font-medium capitalize">{label}</span> right now.
          </p>
          <button
            type="button"
            onClick={() => {
              setOpen(false);
              onOpenBond();
            }}
            className="mt-2.5 w-full rounded-full bg-well px-3 py-1.5 text-[11px] font-medium text-ink transition hover:bg-accent-100 hover:text-accent-700"
          >
            Open Bond &amp; Favorites →
          </button>
        </div>
      )}
    </div>
  );
}
