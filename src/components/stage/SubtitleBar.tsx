import { useEffect, useMemo, useState } from "react";
import { resolveMoodPalette } from "../../lib/moodTheme";
import { VoiceWaveform } from "../ui/VoiceWaveform";

interface SubtitleBarProps {
  caption: string;
  speaker?: string;
  expression: string;
  speaking: boolean;
  onReplay?: (text: string, expression?: string) => void;
  getAudioLevels?: () => { volume: number; mouthOpen: number; mouthForm: number };
  compact?: boolean;
}

function splitIntoPhrases(text: string): string[] {
  const cleaned = text.trim();
  if (!cleaned) return [];
  const raw = cleaned
    .split(/(?<=[,—.?!])\s+/)
    .map((s) => s.trim())
    .filter(Boolean);
  return raw.length > 0 ? raw : [cleaned];
}

export function SubtitleBar({
  caption,
  speaker,
  expression,
  speaking,
  onReplay,
  getAudioLevels,
  compact = false,
}: SubtitleBarProps) {
  const [visible, setVisible] = useState(false);
  const [phraseIdx, setPhraseIdx] = useState(0);
  const [lastText, setLastText] = useState("");

  const activeText = caption.trim() || lastText;
  const phrases = useMemo(() => splitIntoPhrases(activeText), [activeText]);
  const palette = useMemo(() => resolveMoodPalette(expression), [expression]);

  useEffect(() => {
    if (caption.trim()) {
      setLastText(caption.trim());
      setVisible(true);
      setPhraseIdx(0);
    }
  }, [caption]);

  useEffect(() => {
    if (speaking || !visible) return;
    const tid = window.setTimeout(() => {
      setVisible(false);
    }, 2400);
    return () => window.clearTimeout(tid);
  }, [speaking, visible, lastText]);

  useEffect(() => {
    if (!speaking || phrases.length <= 1) return;
    const cur = phrases[phraseIdx] ?? "";
    const words = Math.max(1, cur.split(/\s+/).length);
    const ms = Math.max(900, Math.min(3400, words * 310));
    const tid = window.setTimeout(() => {
      setPhraseIdx((idx) => (idx + 1 < phrases.length ? idx + 1 : idx));
    }, ms);
    return () => window.clearTimeout(tid);
  }, [speaking, phrases, phraseIdx]);

  if (!activeText) return null;
  const shown = phrases[Math.min(phraseIdx, phrases.length - 1)] ?? activeText;

  return (
    <div
      className={`group pointer-events-auto flex items-center gap-2.5 rounded-2xl bg-surface-2/85 backdrop-blur-md shadow-float transition-opacity duration-500 ${
        compact ? "max-w-[92%] px-3 py-1.5 text-xs" : "max-w-xl px-4 py-2.5 text-sm"
      } ${visible ? "opacity-100" : "pointer-events-none opacity-0"}`}
    >
      <span
        className="h-2 w-2 shrink-0 rounded-full transition-colors duration-500"
        style={{ backgroundColor: palette.accent500 }}
      />
      {speaking && (
        <VoiceWaveform
          active={speaking}
          getAudioLevels={getAudioLevels}
          color={palette.accent500}
          className="shrink-0"
        />
      )}
      <div className="min-w-0 flex-1">
        {speaker && (
          <span className="mr-1.5 text-[11px] font-semibold uppercase tracking-wide text-ink-3">
            {speaker}
          </span>
        )}
        <span key={`${lastText}-${phraseIdx}`} className="animate-fade-in text-ink">
          {shown}
        </span>
      </div>
      {onReplay && (
        <button
          type="button"
          onClick={() => onReplay(activeText, expression)}
          title="Replay line"
          aria-label="Replay line"
          className="shrink-0 rounded-full p-1 text-ink-3 opacity-0 transition-opacity duration-200 hover:bg-well hover:text-ink group-hover:opacity-100"
        >
          <svg className="h-3.5 w-3.5" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2">
            <path d="M3 12a9 9 0 1 0 3-6.7L3 8" />
            <path d="M3 3v5h5" />
          </svg>
        </button>
      )}
    </div>
  );
}
