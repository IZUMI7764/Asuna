import { useEffect, useRef, useState } from "react";

export interface TimelineKeyframe {
  time: number;
  value: number;
}

interface KeyframeTimelineProps {
  paramId: string;
  durationSec: number;
  min: number;
  max: number;
  keyframes: TimelineKeyframe[];
  playheadSec: number;
  onChange: (next: TimelineKeyframe[]) => void;
  onScrub: (timeSec: number) => void;
}

export function KeyframeTimeline({
  paramId,
  durationSec,
  min,
  max,
  keyframes,
  playheadSec,
  onChange,
  onScrub,
}: KeyframeTimelineProps) {
  const trackRef = useRef<HTMLDivElement>(null);
  const [selectedIdx, setSelectedIdx] = useState<number | null>(null);
  const [draggingIdx, setDraggingIdx] = useState<number | null>(null);
  const [past, setPast] = useState<TimelineKeyframe[][]>([]);
  const [future, setFuture] = useState<TimelineKeyframe[][]>([]);

  const commit = (next: TimelineKeyframe[]) => {
    setPast((p) => [...p.slice(-29), keyframes]);
    setFuture([]);
    onChange([...next].sort((a, b) => a.time - b.time));
  };

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const tag = (e.target as HTMLElement | null)?.tagName;
      if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return;
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "z") {
        if (e.shiftKey && future.length > 0) {
          e.preventDefault();
          const next = future[0];
          setFuture((f) => f.slice(1));
          setPast((p) => [...p.slice(-29), keyframes]);
          onChange(next);
        } else if (!e.shiftKey && past.length > 0) {
          e.preventDefault();
          const prev = past[past.length - 1];
          setPast((p) => p.slice(0, -1));
          setFuture((f) => [keyframes, ...f.slice(0, 29)]);
          onChange(prev);
        }
      } else if ((e.key === "Delete" || e.key === "Backspace") && selectedIdx !== null) {
        if (keyframes.length <= 1) return;
        e.preventDefault();
        commit(keyframes.filter((_, i) => i !== selectedIdx));
        setSelectedIdx(null);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [past, future, keyframes, selectedIdx]);

  const timeFromClientX = (clientX: number) => {
    const rect = trackRef.current?.getBoundingClientRect();
    if (!rect || rect.width <= 0) return 0;
    const ratio = Math.max(0, Math.min(1, (clientX - rect.left) / rect.width));
    return Number((ratio * durationSec).toFixed(2));
  };

  const handlePointerMove = (e: React.PointerEvent) => {
    if (draggingIdx === null) return;
    const t = timeFromClientX(e.clientX);
    const next = keyframes.map((kf, i) => (i === draggingIdx ? { ...kf, time: t } : kf));
    onChange(next);
    onScrub(t);
  };

  const handleDoubleClick = (e: React.MouseEvent) => {
    const t = timeFromClientX(e.clientX);
    const mid = (min + max) / 2;
    commit([...keyframes, { time: t, value: mid }]);
  };

  const playPct = durationSec > 0 ? Math.max(0, Math.min(100, (playheadSec / durationSec) * 100)) : 0;

  return (
    <div className="space-y-1">
      <div className="flex items-center justify-between text-[11px] text-ink-3">
        <span className="font-mono font-medium text-ink-2">{paramId}</span>
        <span className="tabular-nums">{playheadSec.toFixed(2)}s / {durationSec.toFixed(1)}s</span>
      </div>
      <div
        ref={trackRef}
        onPointerDown={(e) => {
          onScrub(timeFromClientX(e.clientX));
        }}
        onPointerMove={handlePointerMove}
        onPointerUp={() => setDraggingIdx(null)}
        onPointerLeave={() => setDraggingIdx(null)}
        onDoubleClick={handleDoubleClick}
        className="relative h-8 cursor-crosshair rounded-lg border border-line bg-well select-none"
      >
        {/* Playhead scrubber */}
        <div
          className="pointer-events-none absolute bottom-0 top-0 z-10 w-[2px] bg-accent-500"
          style={{ left: `${playPct}%` }}
        />
        {keyframes.map((kf, idx) => {
          const leftPct = durationSec > 0 ? Math.max(0, Math.min(100, (kf.time / durationSec) * 100)) : 0;
          const selected = idx === selectedIdx;
          return (
            <button
              key={idx}
              type="button"
              onPointerDown={(e) => {
                e.stopPropagation();
                setSelectedIdx(idx);
                setDraggingIdx(idx);
                setPast((p) => [...p.slice(-29), keyframes]);
                setFuture([]);
              }}
              aria-label={`Keyframe at ${kf.time.toFixed(2)}s`}
              style={{ left: `${leftPct}%` }}
              className={`absolute top-1/2 z-20 h-3 w-3 -translate-x-1/2 -translate-y-1/2 rotate-45 border transition ${
                selected
                  ? "border-accent-700 bg-accent-500 scale-110"
                  : "border-ink-3 bg-surface-2 hover:border-accent-500"
              }`}
            />
          );
        })}
      </div>
    </div>
  );
}
