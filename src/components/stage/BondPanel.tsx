import { useCallback, useEffect, useState } from "react";
import {
  getMemorySnapshot,
  heartGetStatus,
  longMemoryAddFirst,
  longMemoryCompleteRitual,
  longMemoryGet,
} from "../../api/tauri";
import type { MemorySnapshot } from "../../types";
import {
  loadPinnedMessages,
  unpinMessage,
  type PinnedMessage,
} from "../../lib/chatExtras";

interface RitualItem {
  id: string;
  title?: string;
  name?: string;
  done_today?: boolean;
  completed_today?: boolean;
}

interface KeepsakeItem {
  id?: string;
  title?: string;
  icon?: string;
  story?: string;
}

export function BondPanel({
  characterId,
  characterName,
  onOpenMemorySettings,
}: {
  characterId: string;
  characterName: string;
  onOpenMemorySettings: () => void;
}) {
  const [snapshot, setSnapshot] = useState<MemorySnapshot | null>(null);
  const [rituals, setRituals] = useState<RitualItem[]>([]);
  const [keepsakes, setKeepsakes] = useState<KeepsakeItem[]>([]);
  const [loading, setLoading] = useState(true);
  const [newFirst, setNewFirst] = useState("");
  const [addingFirst, setAddingFirst] = useState(false);
  const [pinned, setPinned] = useState<PinnedMessage[]>(() =>
    characterId ? loadPinnedMessages(characterId) : [],
  );

  useEffect(() => {
    setPinned(characterId ? loadPinnedMessages(characterId) : []);
    const onChange = () => setPinned(characterId ? loadPinnedMessages(characterId) : []);
    window.addEventListener("asuna:pinned-change", onChange);
    return () => window.removeEventListener("asuna:pinned-change", onChange);
  }, [characterId]);

  const load = useCallback(async () => {
    setLoading(true);
    try {
      const [mem, longMem, heart] = await Promise.all([
        characterId ? getMemorySnapshot(characterId).catch(() => null) : Promise.resolve(null),
        longMemoryGet().catch(() => null),
        heartGetStatus().catch(() => null),
      ]);
      setSnapshot(mem);
      const rawRituals = Array.isArray((longMem as Record<string, unknown> | null)?.rituals)
        ? ((longMem as Record<string, unknown>).rituals as RitualItem[])
        : [];
      setRituals(rawRituals);
      const rawKeepsakes = Array.isArray((heart as Record<string, unknown> | null)?.keepsakes)
        ? ((heart as Record<string, unknown>).keepsakes as KeepsakeItem[])
        : [];
      setKeepsakes(rawKeepsakes);
    } finally {
      setLoading(false);
    }
  }, [characterId]);

  useEffect(() => {
    void load();
  }, [load]);

  const handleCompleteRitual = async (id: string) => {
    try {
      await longMemoryCompleteRitual(id);
      setRituals((prev) =>
        prev.map((r) => (r.id === id ? { ...r, done_today: true, completed_today: true } : r)),
      );
    } catch {
      /* ignore */
    }
  };

  const handleAddFirst = async (e: React.FormEvent) => {
    e.preventDefault();
    const text = newFirst.trim();
    if (!text || addingFirst) return;
    setAddingFirst(true);
    try {
      await longMemoryAddFirst("moment", text);
      setNewFirst("");
      await load();
    } finally {
      setAddingFirst(false);
    }
  };

  if (loading) {
    return (
      <div className="flex flex-1 items-center justify-center p-6 text-xs text-ink-3">
        Loading our story…
      </div>
    );
  }

  const mood = snapshot?.bond?.mood;
  const moodLine = mood
    ? mood.name.toLowerCase() === "neutral"
      ? `${characterName} feels settled right now.`
      : `Feeling ${mood.name}${mood.cause ? ` because ${mood.cause}` : ""}.`
    : `${characterName} is glad you're here.`;

  const threads = snapshot?.bond?.threads ?? [];

  return (
    <div className="flex-1 space-y-3 overflow-y-auto px-4 py-4 scrollbar-thin">
      <div className="rounded-card bg-surface-2 p-3.5 shadow-soft">
        <p className="text-[11px] font-semibold uppercase tracking-wide text-ink-3">
          Right now
        </p>
        <p className="mt-1 text-sm font-medium text-ink">{moodLine}</p>
        {snapshot?.bond?.stage && (
          <p className="mt-1 text-xs text-ink-3">
            Stage: <span className="capitalize text-ink-2">{snapshot.bond.stage}</span>
          </p>
        )}
      </div>

      <div className="rounded-card bg-surface-2 p-3.5 shadow-soft">
        <p className="mb-2 text-[11px] font-semibold uppercase tracking-wide text-ink-3">
          Today&apos;s Rituals
        </p>
        {rituals.length === 0 ? (
          <p className="text-xs text-ink-3">No daily rituals set yet.</p>
        ) : (
          <div className="space-y-1.5">
            {rituals.map((r) => {
              const done = Boolean(r.done_today || r.completed_today);
              return (
                <label
                  key={r.id}
                  className="flex cursor-pointer items-center gap-2 rounded-lg bg-well px-2.5 py-1.5 text-xs text-ink transition-colors hover:bg-well-2"
                >
                  <input
                    type="checkbox"
                    checked={done}
                    disabled={done}
                    onChange={() => void handleCompleteRitual(r.id)}
                    className="h-3.5 w-3.5 accent-accent-500"
                  />
                  <span className={done ? "line-through text-ink-3" : ""}>
                    {r.title || r.name || "Daily check-in"}
                  </span>
                </label>
              );
            })}
          </div>
        )}
      </div>

      <div className="rounded-card bg-surface-2 p-3.5 shadow-soft">
        <p className="mb-2 text-[11px] font-semibold uppercase tracking-wide text-ink-3">
          Keepsake Shelf
        </p>
        {keepsakes.length === 0 ? (
          <p className="text-xs text-ink-3">No keepsakes collected yet.</p>
        ) : (
          <div className="space-y-1.5">
            {keepsakes.slice(0, 6).map((k, idx) => (
              <div key={k.id ?? idx} className="rounded-lg bg-well px-2.5 py-2 text-xs">
                <p className="font-medium text-ink">
                  {k.icon || "✨"} {k.title || "Shared memory"}
                </p>
                {k.story && <p className="mt-0.5 text-[11px] text-ink-3">{k.story}</p>}
              </div>
            ))}
          </div>
        )}
        <form onSubmit={handleAddFirst} className="mt-2.5 flex gap-1.5">
          <input
            type="text"
            value={newFirst}
            onChange={(e) => setNewFirst(e.target.value)}
            placeholder="Record a 'first' moment…"
            className="min-w-0 flex-1 rounded-field bg-well px-2.5 py-1.5 text-xs text-ink outline-none placeholder:text-ink-3"
          />
          <button
            type="submit"
            disabled={!newFirst.trim() || addingFirst}
            className="rounded-field bg-accent-500 px-2.5 py-1.5 text-xs font-medium text-white transition hover:bg-accent-600 disabled:opacity-40"
          >
            Save
          </button>
        </form>
      </div>

      <div className="rounded-card bg-surface-2 p-3.5 shadow-soft">
        <p className="mb-2 text-[11px] font-semibold uppercase tracking-wide text-ink-3">
          Things left hanging
        </p>
        {threads.length === 0 ? (
          <p className="text-xs text-ink-3">Nothing left hanging between you two.</p>
        ) : (
          <ul className="space-y-1 text-xs text-ink-2">
            {threads.slice(0, 5).map((t) => (
              <li key={t.id} className="rounded-lg bg-well px-2.5 py-1.5">
                {t.text}
              </li>
            ))}
          </ul>
        )}
      </div>

      <div className="rounded-card bg-surface-2 p-3.5 shadow-soft">
        <p className="mb-2 text-[11px] font-semibold uppercase tracking-wide text-ink-3">
          Favorites ({pinned.length})
        </p>
        {pinned.length === 0 ? (
          <p className="text-xs text-ink-3">Pin a chat bubble to keep favorite lines here.</p>
        ) : (
          <ul className="space-y-1.5 text-xs text-ink-2">
            {pinned.slice(0, 8).map((p) => (
              <li key={p.id} className="flex items-start justify-between gap-2 rounded-lg bg-well px-2.5 py-2">
                <div className="min-w-0">
                  <p className="text-[10px] font-semibold uppercase tracking-wide text-ink-3">
                    {p.speaker}
                  </p>
                  <p className="mt-0.5 line-clamp-2 text-ink">{p.text}</p>
                </div>
                <button
                  type="button"
                  onClick={() => setPinned(unpinMessage(characterId, p.id))}
                  aria-label="Unpin message"
                  className="shrink-0 rounded px-1 text-ink-3 hover:bg-well-2 hover:text-ink"
                >
                  ×
                </button>
              </li>
            ))}
          </ul>
        )}
      </div>

      <button
        type="button"
        onClick={onOpenMemorySettings}
        className="w-full rounded-full bg-well px-3 py-2 text-xs font-medium text-ink-2 transition-colors hover:bg-well-2 hover:text-ink"
      >
        Edit or forget memories in Settings →
      </button>
    </div>
  );
}
