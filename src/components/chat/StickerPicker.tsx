import { useState } from "react";

const QUICK_STICKERS = [
  { key: "pat", emoji: "🫶", label: "Pat" },
  { key: "love", emoji: "💖", label: "Love" },
  { key: "gg", emoji: "🏆", label: "GG" },
  { key: "happy", emoji: "😊", label: "Happy" },
  { key: "blush", emoji: "😳", label: "Blush" },
  { key: "hype", emoji: "🔥", label: "Hype" },
  { key: "bonk", emoji: "🔨", label: "Bonk" },
  { key: "tea", emoji: "🍵", label: "Tea" },
  { key: "wave", emoji: "👋", label: "Wave" },
  { key: "star", emoji: "✨", label: "Star" },
];

export function StickerPickerButton({
  onPick,
  disabled = false,
}: {
  onPick: (token: string) => void;
  disabled?: boolean;
}) {
  const [open, setOpen] = useState(false);

  return (
    <div className="relative">
      <button
        type="button"
        disabled={disabled}
        onClick={() => setOpen((o) => !o)}
        title="Send reaction sticker"
        aria-label="Send reaction sticker"
        className="flex h-9 w-9 shrink-0 items-center justify-center rounded-full text-ink-3 transition hover:bg-ink/10 hover:text-ink disabled:opacity-40"
      >
        <span className="text-[15px] leading-none">☺</span>
      </button>
      {open && (
        <div className="absolute bottom-11 left-0 z-40 grid w-[220px] grid-cols-5 gap-1 rounded-card bg-surface-2 p-2 shadow-float">
          {QUICK_STICKERS.map((s) => (
            <button
              key={s.key}
              type="button"
              title={s.label}
              onClick={() => {
                onPick(`[sticker: ${s.key}]`);
                setOpen(false);
              }}
              className="flex h-9 w-9 items-center justify-center rounded-xl text-lg transition-colors hover:bg-accent-100"
            >
              {s.emoji}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
