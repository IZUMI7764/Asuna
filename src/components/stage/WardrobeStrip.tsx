export interface WardrobePreset {
  id: string;
  name: string;
  moodTag: string;
  overrides: Record<string, boolean>;
  params: Record<string, number>;
  defaultExpression?: string;
}

const STORAGE_KEY = "asuna.wardrobe_presets.v1";

export function loadWardrobePresets(modelId: string): WardrobePreset[] {
  try {
    const all = JSON.parse(localStorage.getItem(STORAGE_KEY) || "{}") as Record<string, WardrobePreset[]>;
    return Array.isArray(all[modelId]) ? all[modelId] : [];
  } catch {
    return [];
  }
}

export function saveWardrobePreset(modelId: string, preset: WardrobePreset): WardrobePreset[] {
  try {
    const all = JSON.parse(localStorage.getItem(STORAGE_KEY) || "{}") as Record<string, WardrobePreset[]>;
    const cur = Array.isArray(all[modelId]) ? all[modelId] : [];
    const next = [preset, ...cur.filter((p) => p.id !== preset.id)].slice(0, 20);
    all[modelId] = next;
    localStorage.setItem(STORAGE_KEY, JSON.stringify(all));
    return next;
  } catch {
    return [];
  }
}

export function WardrobeStrip({
  presets,
  onApply,
}: {
  presets: WardrobePreset[];
  onApply: (preset: WardrobePreset) => void;
}) {
  if (presets.length === 0) return null;
  return (
    <div className="flex gap-2 overflow-x-auto py-1 scrollbar-thin">
      {presets.map((p) => (
        <button
          key={p.id}
          type="button"
          onClick={() => onApply(p)}
          className="shrink-0 rounded-xl border border-line bg-well px-3 py-1.5 text-left transition hover:border-accent-400 hover:bg-accent-50"
        >
          <p className="text-xs font-semibold text-ink">{p.name}</p>
          <p className="text-[10px] text-ink-3">{p.moodTag}</p>
        </button>
      ))}
    </div>
  );
}
