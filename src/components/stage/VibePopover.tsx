import { useEffect, useState } from "react";
import {
  live2dGetOverrides,
  live2dSaveOverrides,
  type OutfitPreset,
} from "../../api/tauri";
import {
  AMBIENT_SOUND_OPTIONS,
  ambientAudioEngine,
  loadAmbientSoundSettings,
  saveAmbientSoundSettings,
  type AmbientSoundId,
} from "../../lib/ambientAudio";
import { isMobilePlatform } from "../../lib/platform";
import type { ChoreographyMode, Live2DCatalog, Live2DController } from "../../lib/live2dCatalog";

export interface StageModesState {
  sharedSilence: boolean;
  careMode: boolean;
  focusBuddy: boolean;
  watchAlong: boolean;
  privacyLocked: boolean;
}

export function VibePopover({
  modes,
  outfits,
  activeOutfitId,
  onToggleMode,
  onSelectOutfit,
  onPlaySongOfDay,
  busyKey,
  live2dController,
  live2dCatalog,
  choreographyMode = "auto",
  onChoreographyModeChange,
  onOpenStudio,
}: {
  modes: StageModesState;
  outfits: OutfitPreset[];
  activeOutfitId: string;
  onToggleMode: (key: keyof StageModesState, next: boolean) => void;
  onSelectOutfit: (outfitId: string) => void;
  onPlaySongOfDay: () => void;
  busyKey: string | null;
  live2dController?: Live2DController | null;
  live2dCatalog?: Live2DCatalog | null;
  choreographyMode?: ChoreographyMode;
  onChoreographyModeChange?: (mode: ChoreographyMode) => void;
  onOpenStudio?: () => void;
}) {
  const [songStatus, setSongStatus] = useState<"idle" | "playing">("idle");
  const [sound, setSound] = useState(() => loadAmbientSoundSettings());
  const [propStates, setPropStates] = useState<Record<string, boolean>>({});
  const studioId = live2dCatalog?.modelId || live2dCatalog?.modelName || "";

  useEffect(() => {
    if (!live2dCatalog) return;
    const initial: Record<string, boolean> = {};
    for (const p of live2dCatalog.detectedProps) {
      initial[p.id] = p.value > (p.min + p.max) * 0.5;
    }
    setPropStates(initial);
    if (!studioId) return;
    live2dGetOverrides(studioId)
      .then((ov) => {
        if (ov?.pinnedProps && typeof ov.pinnedProps === "object") {
          setPropStates((prev) => ({
            ...prev,
            ...(ov.pinnedProps as Record<string, boolean>),
          }));
        }
      })
      .catch(() => {});
  }, [live2dCatalog, studioId]);

  const pickSound = (id: AmbientSoundId) => {
    const next = { ...sound, id, muted: false };
    setSound(next);
    saveAmbientSoundSettings(next);
    ambientAudioEngine.apply(next);
  };

  const isMobile = isMobilePlatform();
  const modeChips: Array<{
    key: keyof StageModesState;
    label: string;
    icon: string;
  }> = [
    { key: "sharedSilence", label: "Quiet", icon: "🌙" },
    { key: "careMode", label: "Care", icon: "💛" },
    { key: "focusBuddy", label: "Focus", icon: "🎧" },
    ...(!isMobile ? [{ key: "watchAlong" as const, label: "Watch-Along", icon: "📺" }] : []),
    { key: "privacyLocked", label: "Privacy", icon: "🔒" },
  ];

  return (
    <div className="w-[310px] space-y-3 rounded-card bg-surface-2/95 p-3 shadow-float">
      <div>
        <p className="mb-1.5 text-[11px] font-semibold uppercase tracking-wide text-ink-3">
          Modes
        </p>
        <div className="flex flex-wrap gap-1.5">
          {modeChips.map((chip) => {
            const active = modes[chip.key];
            const disabled = busyKey === chip.key;
            return (
              <button
                key={chip.key}
                type="button"
                disabled={disabled}
                onClick={() => onToggleMode(chip.key, !active)}
                className={`rounded-full px-2.5 py-1 text-xs font-medium transition-colors disabled:opacity-50 ${
                  active
                    ? "bg-accent-100 text-accent-700"
                    : "bg-well text-ink-2 hover:bg-well-2 hover:text-ink"
                }`}
              >
                {chip.icon} {chip.label}
              </button>
            );
          })}
        </div>
      </div>

      {outfits.length > 0 && (
        <div>
          <p className="mb-1.5 text-[11px] font-semibold uppercase tracking-wide text-ink-3">
            Outfit
          </p>
          <div className="flex flex-wrap gap-1.5">
            {outfits.slice(0, 6).map((outfit) => {
              const active = outfit.id === activeOutfitId;
              return (
                <button
                  key={outfit.id}
                  type="button"
                  disabled={busyKey === `outfit:${outfit.id}`}
                  onClick={() => onSelectOutfit(outfit.id)}
                  className={`rounded-full px-2.5 py-1 text-xs font-medium transition-colors disabled:opacity-50 ${
                    active
                      ? "bg-peach-100 text-peach-500"
                      : "bg-well text-ink-2 hover:bg-well-2 hover:text-ink"
                  }`}
                >
                  {outfit.name}
                </button>
              );
            })}
          </div>
        </div>
      )}

      <div>
        <p className="mb-1.5 text-[11px] font-semibold uppercase tracking-wide text-ink-3">
          Ambient
        </p>
        <div className="flex flex-wrap gap-1">
          {AMBIENT_SOUND_OPTIONS.map((opt) => (
            <button
              key={opt.id}
              type="button"
              onClick={() => pickSound(opt.id)}
              className={`rounded-full px-2 py-0.5 text-[11px] font-medium transition-colors ${
                sound.id === opt.id
                  ? "bg-accent-100 text-accent-700"
                  : "bg-well text-ink-2 hover:bg-well-2 hover:text-ink"
              }`}
            >
              {opt.icon} {opt.label}
            </button>
          ))}
        </div>
      </div>

      {live2dController && (
        <div className="space-y-2 border-t border-line/60 pt-2">
          <div className="flex items-center justify-between">
            <p className="text-[11px] font-semibold uppercase tracking-wide text-ink-3">
              Body &amp; Props
            </p>
            {onOpenStudio && (
              <button
                type="button"
                onClick={onOpenStudio}
                className="text-[11px] font-semibold text-accent-700 hover:underline"
              >
                Open Studio…
              </button>
            )}
          </div>
          {onChoreographyModeChange && (
            <div className="flex gap-1">
              {(["auto", "subtle", "manual"] as ChoreographyMode[]).map((m) => (
                <button
                  key={m}
                  type="button"
                  onClick={() => onChoreographyModeChange(m)}
                  className={`flex-1 rounded-full py-0.5 text-[10px] font-medium capitalize ${
                    choreographyMode === m
                      ? "bg-accent-100 text-accent-700"
                      : "bg-well text-ink-3 hover:text-ink"
                  }`}
                >
                  {m}
                </button>
              ))}
            </div>
          )}
          <div className="flex flex-wrap gap-1">
            {[
              { label: "Wave", gesture: "wave" },
              { label: "Nod", gesture: "nod" },
              { label: "Pat", gesture: "headpat_melt" },
              { label: "Shy", gesture: "shy_lookaway" },
            ].map((g) => (
              <button
                key={g.gesture}
                type="button"
                onClick={() => live2dController.playGesture(g.gesture)}
                className="rounded-full bg-well px-2 py-0.5 text-[10px] font-medium text-ink-2 hover:bg-well-2 hover:text-ink"
              >
                {g.label}
              </button>
            ))}
            <button
              type="button"
              onClick={() => live2dController.resetRig()}
              className="rounded-full bg-clay-100 px-2 py-0.5 text-[10px] font-medium text-clay-700"
            >
              Reset
            </button>
          </div>
          {live2dCatalog && live2dCatalog.detectedProps.length > 0 && (
            <div className="flex flex-wrap gap-1">
              {live2dCatalog.detectedProps.slice(0, 6).map((p) => {
                const active = Boolean(propStates[p.id]);
                return (
                  <button
                    key={p.id}
                    type="button"
                    onClick={() => {
                      const next = !active;
                      live2dController.toggleProp(p.id, next, 180);
                      const updated = { ...propStates, [p.id]: next };
                      setPropStates(updated);
                      if (studioId) {
                        void live2dSaveOverrides(studioId, {
                          pinnedProps: updated,
                          choreographyMode,
                        }).catch(() => {});
                      }
                    }}
                    className={`rounded-full px-2 py-0.5 text-[10px] font-medium transition-colors ${
                      active
                        ? "bg-accent-100 text-accent-700"
                        : "bg-surface text-ink-3 hover:bg-accent-100 hover:text-accent-700"
                    }`}
                  >
                    {p.id}
                  </button>
                );
              })}
            </div>
          )}
        </div>
      )}

      <div className="border-t border-line/60 pt-2">
        <button
          type="button"
          onClick={() => {
            setSongStatus("playing");
            onPlaySongOfDay();
            window.setTimeout(() => setSongStatus("idle"), 2000);
          }}
          className="flex w-full items-center justify-center gap-1.5 rounded-full bg-well px-3 py-1.5 text-xs font-medium text-ink transition-colors hover:bg-well-2"
        >
          <span>🎵</span>
          <span>{songStatus === "playing" ? "Playing song of the day…" : "Play Song of the Day"}</span>
        </button>
      </div>
    </div>
  );
}
