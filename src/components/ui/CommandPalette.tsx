import { useEffect, useMemo, useRef, useState } from "react";
import { Surface } from "./index";

export interface CommandPaletteItem {
  id: string;
  label: string;
  group: string;
  hint?: string;
  onRun: () => void;
}

export function CommandPalette({
  open,
  items,
  onClose,
}: {
  open: boolean;
  items: CommandPaletteItem[];
  onClose: () => void;
}) {
  const [query, setQuery] = useState("");
  const [activeIdx, setActiveIdx] = useState(0);
  const inputRef = useRef<HTMLInputElement>(null);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return items.slice(0, 14);
    return items
      .map((item) => {
        const l = item.label.toLowerCase();
        const g = item.group.toLowerCase();
        const score = l.startsWith(q) ? 3 : l.includes(q) ? 2 : g.includes(q) ? 1 : 0;
        return { item, score };
      })
      .filter((x) => x.score > 0)
      .sort((a, b) => b.score - a.score)
      .slice(0, 14)
      .map((x) => x.item);
  }, [items, query]);

  useEffect(() => {
    if (open) {
      setQuery("");
      setActiveIdx(0);
      window.setTimeout(() => inputRef.current?.focus(), 20);
    }
  }, [open]);

  if (!open) return null;

  const runItem = (item?: CommandPaletteItem) => {
    if (!item) return;
    onClose();
    item.onRun();
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-start justify-center bg-black/30 pt-24 backdrop-blur-[2px]"
      onMouseDown={onClose}
    >
      <div
        className="w-full max-w-lg px-4"
        onMouseDown={(e) => e.stopPropagation()}
      >
        <Surface elevation="pop" radius="sheet" className="overflow-hidden border border-line bg-surface-2">
          <div className="flex items-center gap-2 border-b border-line px-4 py-3">
            <input
              ref={inputRef}
              type="text"
              value={query}
              onChange={(e) => {
                setQuery(e.target.value);
                setActiveIdx(0);
              }}
              onKeyDown={(e) => {
                if (e.key === "Escape") {
                  e.preventDefault();
                  onClose();
                } else if (e.key === "ArrowDown") {
                  e.preventDefault();
                  setActiveIdx((i) => (filtered.length ? (i + 1) % filtered.length : 0));
                } else if (e.key === "ArrowUp") {
                  e.preventDefault();
                  setActiveIdx((i) => (filtered.length ? (i - 1 + filtered.length) % filtered.length : 0));
                } else if (e.key === "Enter") {
                  e.preventDefault();
                  runItem(filtered[activeIdx]);
                }
              }}
              placeholder="Search themes, gestures, actions…"
              className="min-w-0 flex-1 bg-transparent text-sm text-ink outline-none placeholder:text-ink-3"
            />
            <kbd className="rounded-md bg-well px-1.5 py-0.5 font-mono text-[10px] text-ink-3">Esc</kbd>
          </div>
          <div className="max-h-72 overflow-y-auto p-1.5 scrollbar-thin">
            {filtered.length === 0 ? (
              <p className="px-3 py-6 text-center text-xs text-ink-3">No matching commands.</p>
            ) : (
              filtered.map((item, idx) => (
                <button
                  key={item.id}
                  type="button"
                  onMouseEnter={() => setActiveIdx(idx)}
                  onClick={() => runItem(item)}
                  className={`flex w-full items-center justify-between gap-3 rounded-xl px-3 py-2 text-left text-xs transition ${
                    idx === activeIdx
                      ? "bg-accent-100 text-accent-700"
                      : "text-ink hover:bg-well"
                  }`}
                >
                  <span className="truncate font-medium">{item.label}</span>
                  <span className="shrink-0 text-[10px] uppercase tracking-wide text-ink-3">
                    {item.hint || item.group}
                  </span>
                </button>
              ))
            )}
          </div>
        </Surface>
      </div>
    </div>
  );
}
