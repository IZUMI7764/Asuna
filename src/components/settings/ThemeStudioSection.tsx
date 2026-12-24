import { useState } from "react";
import {
  applyAppTheme,
  buildCustomTheme,
  BUILTIN_THEMES,
  contrastRatio,
  deleteCustomTheme,
  getActiveThemeId,
  loadCustomThemes,
  saveCustomTheme,
} from "../../lib/appThemes";
import type { AmbientEffect, AppThemePreset } from "../../lib/appThemes";
import {
  AMBIENT_SOUND_OPTIONS,
  ambientAudioEngine,
  loadAmbientSoundSettings,
  loadUiChimesEnabled,
  playUiChime,
  saveAmbientSoundSettings,
  saveUiChimesEnabled,
  type AmbientSoundSettings,
} from "../../lib/ambientAudio";
import {
  loadCircadianEnabled,
  loadMoodRimEnabled,
  saveCircadianEnabled,
  saveMoodRimEnabled,
} from "../../lib/circadianBackdrop";
import { Button, Field, Input, Notice, SectionTitle, Surface } from "../ui";

const AMBIENT_OPTIONS: Array<{ id: AmbientEffect; label: string }> = [
  { id: "none", label: "Calm" },
  { id: "stars", label: "Starry" },
  { id: "sakura", label: "Sakura" },
  { id: "rain", label: "Rain" },
  { id: "snow", label: "Snow" },
];

export function ThemeStudioSection() {
  const [activeId, setActiveId] = useState<string>(() => getActiveThemeId());
  const [customThemes, setCustomThemes] = useState<AppThemePreset[]>(() => loadCustomThemes());
  const [name, setName] = useState("Midnight Sakura");
  const [canvas, setCanvas] = useState("#141226");
  const [surface, setSurface] = useState("#1d1a36");
  const [ink, setInk] = useState("#f3f0ff");
  const [accent, setAccent] = useState("#f472b6");
  const [ambient, setAmbient] = useState<AmbientEffect>("stars");
  const [sound, setSound] = useState<AmbientSoundSettings>(() => loadAmbientSoundSettings());
  const [circadianOn, setCircadianOn] = useState<boolean>(() => loadCircadianEnabled());
  const [moodRimOn, setMoodRimOn] = useState<boolean>(() => loadMoodRimEnabled());
  const [chimesOn, setChimesOn] = useState<boolean>(() => loadUiChimesEnabled());
  const draftContrast = contrastRatio(ink, surface);
  const [notice, setNotice] = useState<string | null>(null);

  const updateSound = (next: AmbientSoundSettings) => {
    setSound(next);
    saveAmbientSoundSettings(next);
    ambientAudioEngine.apply(next);
  };

  const selectTheme = (theme: AppThemePreset) => {
    applyAppTheme(theme);
    setActiveId(theme.id);
    setNotice(`Applied "${theme.name}"`);
    window.setTimeout(() => setNotice(null), 1800);
  };

  const renderCard = (theme: AppThemePreset, removable = false) => {
    const active = theme.id === activeId;
    return (
      <div
        key={theme.id}
        className={`asuna-card-lift relative overflow-hidden rounded-2xl border p-3 transition-all duration-300 ${
          active ? "border-accent-500 ring-2 ring-accent-500/30" : "border-line"
        }`}
        style={{ backgroundColor: theme.colors.surface }}
      >
        <button
          type="button"
          onClick={() => selectTheme(theme)}
          className="w-full cursor-pointer text-left"
        >
          <div
            className="mb-2.5 flex h-12 items-end justify-between rounded-xl p-2"
            style={{ backgroundColor: theme.colors.canvas }}
          >
            <span
              className="h-5 w-10 rounded-full shadow-sm"
              style={{ backgroundColor: theme.colors.accent500 }}
            />
            <span
              className="rounded-full px-2 py-0.5 text-[10px] font-semibold uppercase"
              style={{ backgroundColor: theme.colors.surface2, color: theme.colors.ink }}
            >
              {theme.ambient === "none" ? theme.category : theme.ambient}
            </span>
          </div>
          <p className="text-sm font-semibold" style={{ color: theme.colors.ink }}>
            {theme.name}
          </p>
          <p className="text-[11px]" style={{ color: theme.colors.ink3 }}>
            {theme.tagline}
          </p>
        </button>
        {removable && (
          <button
            type="button"
            onClick={() => {
              const next = deleteCustomTheme(theme.id);
              setCustomThemes(next);
              setActiveId(getActiveThemeId());
            }}
            className="absolute right-2 top-2 rounded-full bg-black/50 px-1.5 py-0.5 text-[10px] text-white hover:bg-black/70"
          >
            Delete
          </button>
        )}
      </div>
    );
  };

  return (
    <div className="asuna-fade-up space-y-6">
      {notice && <Notice tone="neutral">{notice}</Notice>}

      <div>
        <SectionTitle>Built-in anime &amp; weather themes</SectionTitle>
        <div className="grid grid-cols-2 gap-3 sm:grid-cols-3">
          {BUILTIN_THEMES.map((t) => renderCard(t))}
        </div>
      </div>

      {customThemes.length > 0 && (
        <div>
          <SectionTitle>Your custom themes</SectionTitle>
          <div className="grid grid-cols-2 gap-3 sm:grid-cols-3">
            {customThemes.map((t) => renderCard(t, true))}
          </div>
        </div>
      )}

      <div>
        <SectionTitle>Create your own theme</SectionTitle>
        <Surface tone="raised" elevation="soft" className="space-y-4 p-4">
          <Field label="Theme name">
            <Input value={name} onChange={(e) => setName(e.target.value)} placeholder="My custom vibe" />
          </Field>

          {/* Live draft preview + WCAG contrast guard */}
          <div
            className="space-y-2 rounded-2xl border border-line/60 p-3"
            style={{ backgroundColor: canvas }}
          >
            <div
              className="max-w-[78%] rounded-xl px-3 py-1.5 text-xs shadow-sm"
              style={{ backgroundColor: surface, color: ink }}
            >
              Previewing your custom vibe!
            </div>
            <div className="flex justify-end">
              <span
                className="rounded-xl px-3 py-1.5 text-xs font-medium text-white"
                style={{ backgroundColor: accent }}
              >
                Looks cozy
              </span>
            </div>
          </div>
          {draftContrast < 4.5 && (
            <Notice tone="warning">
              Text contrast is low ({draftContrast.toFixed(1)}:1) — consider adjusting Text or Surface.
            </Notice>
          )}

          <div className="grid grid-cols-2 gap-3 sm:grid-cols-4">
            <label className="space-y-1 text-xs text-ink-2">
              <span>Background</span>
              <input
                type="color"
                value={canvas}
                onChange={(e) => setCanvas(e.target.value)}
                className="h-9 w-full cursor-pointer rounded-lg border border-line bg-surface p-1"
              />
            </label>
            <label className="space-y-1 text-xs text-ink-2">
              <span>Surface</span>
              <input
                type="color"
                value={surface}
                onChange={(e) => setSurface(e.target.value)}
                className="h-9 w-full cursor-pointer rounded-lg border border-line bg-surface p-1"
              />
            </label>
            <label className="space-y-1 text-xs text-ink-2">
              <span>Text</span>
              <input
                type="color"
                value={ink}
                onChange={(e) => setInk(e.target.value)}
                className="h-9 w-full cursor-pointer rounded-lg border border-line bg-surface p-1"
              />
            </label>
            <label className="space-y-1 text-xs text-ink-2">
              <span>Accent</span>
              <input
                type="color"
                value={accent}
                onChange={(e) => setAccent(e.target.value)}
                className="h-9 w-full cursor-pointer rounded-lg border border-line bg-surface p-1"
              />
            </label>
          </div>

          <div className="space-y-1.5">
            <p className="text-xs font-medium text-ink-2">Ambient weather effect</p>
            <div className="flex flex-wrap gap-2">
              {AMBIENT_OPTIONS.map((opt) => (
                <button
                  key={opt.id}
                  type="button"
                  onClick={() => setAmbient(opt.id)}
                  className={`cursor-pointer rounded-lg border px-3 py-1 text-xs font-medium transition-all ${
                    ambient === opt.id
                      ? "border-accent-500 bg-accent-500/15 text-accent-600"
                      : "border-line bg-surface text-ink-2 hover:text-ink"
                  }`}
                >
                  {opt.label}
                </button>
              ))}
            </div>
          </div>

          <Button
            variant="secondary"
            onClick={() => {
              const built = buildCustomTheme(name, canvas, surface, ink, accent, ambient);
              const next = saveCustomTheme(built);
              setCustomThemes(next);
              selectTheme(built);
            }}
          >
            Save &amp; apply custom theme
          </Button>
        </Surface>
      </div>

      <div>
        <SectionTitle>Ambient soundscapes</SectionTitle>
        <Surface tone="raised" elevation="soft" className="space-y-3 p-4">
          <p className="text-xs text-ink-3">
            Optional cozy background audio. Automatically ducks softly whenever Asuna speaks or listens.
          </p>
          <div className="flex flex-wrap gap-1.5">
            {AMBIENT_SOUND_OPTIONS.map((opt) => (
              <button
                key={opt.id}
                type="button"
                onClick={() => updateSound({ ...sound, id: opt.id })}
                className={`rounded-full px-3 py-1 text-xs font-medium transition-colors ${
                  sound.id === opt.id
                    ? "bg-accent-100 text-accent-700"
                    : "bg-well text-ink-2 hover:bg-well-2 hover:text-ink"
                }`}
              >
                {opt.icon} {opt.label}
              </button>
            ))}
          </div>
          <div className="flex items-center gap-3 pt-1">
            <button
              type="button"
              onClick={() => updateSound({ ...sound, muted: !sound.muted })}
              className="rounded-full bg-well px-3 py-1 text-xs font-medium text-ink-2 transition-colors hover:bg-well-2 hover:text-ink"
            >
              {sound.muted ? "Unmute" : "Mute"}
            </button>
            <input
              type="range"
              min={0}
              max={1}
              step={0.05}
              value={sound.volume}
              onChange={(e) => updateSound({ ...sound, volume: Number(e.target.value) })}
              className="h-1.5 flex-1 accent-accent-500"
              aria-label="Ambient volume"
            />
            <span className="w-9 text-right text-xs text-ink-3">
              {Math.round(sound.volume * 100)}%
            </span>
          </div>
        </Surface>
      </div>

      <div>
        <SectionTitle>Stage lighting</SectionTitle>
        <Surface tone="raised" elevation="soft" className="space-y-3 p-4">
          <div className="flex items-center justify-between gap-3">
            <div>
              <p className="text-sm font-medium text-ink">Auto time-of-day lighting</p>
              <p className="text-xs text-ink-3">Soft dawn, day, golden hour, evening, and midnight backdrop wash.</p>
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={circadianOn}
              onClick={() => {
                const next = !circadianOn;
                setCircadianOn(next);
                saveCircadianEnabled(next);
              }}
              className={`relative h-6 w-11 shrink-0 rounded-full transition-colors ${
                circadianOn ? "bg-accent-500" : "bg-well-2"
              }`}
            >
              <span
                className={`absolute top-0.5 h-5 w-5 rounded-full bg-white shadow transition-transform ${
                  circadianOn ? "left-5" : "left-0.5"
                }`}
              />
            </button>
          </div>
          <div className="flex items-center justify-between gap-3 border-t border-line pt-3">
            <div>
              <p className="text-sm font-medium text-ink">Soft mood glow behind avatar</p>
              <p className="text-xs text-ink-3">Subtle radial aura synced to her current expression.</p>
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={moodRimOn}
              onClick={() => {
                const next = !moodRimOn;
                setMoodRimOn(next);
                saveMoodRimEnabled(next);
              }}
              className={`relative h-6 w-11 shrink-0 rounded-full transition-colors ${
                moodRimOn ? "bg-accent-500" : "bg-well-2"
              }`}
            >
              <span
                className={`absolute top-0.5 h-5 w-5 rounded-full bg-white shadow transition-transform ${
                  moodRimOn ? "left-5" : "left-0.5"
                }`}
              />
            </button>
          </div>
          <div className="flex items-center justify-between gap-3 border-t border-line pt-3">
            <div>
              <p className="text-sm font-medium text-ink">Soft UI chimes</p>
              <p className="text-xs text-ink-3">Gentle procedural sine tones on send, reply, and rituals.</p>
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={chimesOn}
              onClick={() => {
                const next = !chimesOn;
                setChimesOn(next);
                saveUiChimesEnabled(next);
                if (next) playUiChime("ritual");
              }}
              className={`relative h-6 w-11 shrink-0 rounded-full transition-colors ${
                chimesOn ? "bg-accent-500" : "bg-well-2"
              }`}
            >
              <span
                className={`absolute top-0.5 h-5 w-5 rounded-full bg-white shadow transition-transform ${
                  chimesOn ? "left-5" : "left-0.5"
                }`}
              />
            </button>
          </div>
        </Surface>
      </div>
    </div>
  );
}
