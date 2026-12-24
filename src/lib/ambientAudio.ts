export type AmbientSoundId = "off" | "rain" | "cafe" | "vinyl" | "crickets";

export interface AmbientSoundSettings {
  id: AmbientSoundId;
  volume: number; // 0..1
  muted: boolean;
}

const STORAGE_KEY = "asuna.ambient.sound.v1";

export const AMBIENT_SOUND_OPTIONS: Array<{ id: AmbientSoundId; label: string; icon: string }> = [
  { id: "off", label: "Off", icon: "🔇" },
  { id: "rain", label: "Soft Rain", icon: "🌧️" },
  { id: "cafe", label: "Cafe", icon: "☕" },
  { id: "vinyl", label: "Vinyl", icon: "💿" },
  { id: "crickets", label: "Night", icon: "🦗" },
];

export type UiChimeKind = "send" | "reply" | "ritual";

const UI_CHIMES_KEY = "asuna.ui_chimes.v1";

export function loadUiChimesEnabled(): boolean {
  try {
    return localStorage.getItem(UI_CHIMES_KEY) === "true";
  } catch {
    return false;
  }
}

export function saveUiChimesEnabled(enabled: boolean): void {
  try {
    localStorage.setItem(UI_CHIMES_KEY, String(enabled));
  } catch {
    /* ignore */
  }
}

/** Tiny procedural Web Audio sine chimes (zero external MP3 assets, muted by default). */
export function playUiChime(kind: UiChimeKind): void {
  if (!loadUiChimesEnabled()) return;
  try {
    const AudioCtx =
      window.AudioContext ||
      (window as unknown as { webkitAudioContext: typeof AudioContext }).webkitAudioContext;
    const ctx = new AudioCtx();
    const osc = ctx.createOscillator();
    const gain = ctx.createGain();
    osc.type = "sine";
    const freq = kind === "send" ? 520 : kind === "reply" ? 660 : 784;
    osc.frequency.setValueAtTime(freq, ctx.currentTime);
    gain.gain.setValueAtTime(0.001, ctx.currentTime);
    gain.gain.exponentialRampToValueAtTime(0.05, ctx.currentTime + 0.015);
    gain.gain.exponentialRampToValueAtTime(0.0001, ctx.currentTime + 0.18);
    osc.connect(gain);
    gain.connect(ctx.destination);
    osc.start();
    osc.stop(ctx.currentTime + 0.2);
    window.setTimeout(() => void ctx.close().catch(() => {}), 260);
  } catch {
    /* ignore */
  }
}

export function loadAmbientSoundSettings(): AmbientSoundSettings {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (raw) {
      const parsed = JSON.parse(raw) as Partial<AmbientSoundSettings>;
      if (parsed.id && ["off", "rain", "cafe", "vinyl", "crickets"].includes(parsed.id)) {
        return {
          id: parsed.id as AmbientSoundId,
          volume: typeof parsed.volume === "number" ? Math.max(0, Math.min(1, parsed.volume)) : 0.25,
          muted: Boolean(parsed.muted),
        };
      }
    }
  } catch {
    /* ignore */
  }
  return { id: "off", volume: 0.25, muted: false };
}

export function saveAmbientSoundSettings(settings: AmbientSoundSettings) {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(settings));
    window.dispatchEvent(new CustomEvent("asuna:ambient-changed", { detail: settings }));
  } catch {
    /* ignore */
  }
}

class AmbientAudioEngine {
  private ctx: AudioContext | null = null;
  private masterGain: GainNode | null = null;
  private sourceNode: AudioBufferSourceNode | null = null;
  private filterNode: BiquadFilterNode | null = null;
  private activeId: AmbientSoundId = "off";
  private baseVolume = 0.25;
  private muted = false;
  private ducked = false;

  private ensureContext() {
    if (!this.ctx) {
      const AudioCtx = window.AudioContext || (window as unknown as { webkitAudioContext: typeof AudioContext }).webkitAudioContext;
      this.ctx = new AudioCtx();
      this.masterGain = this.ctx.createGain();
      this.masterGain.gain.value = 0;
      this.masterGain.connect(this.ctx.destination);
    }
    if (this.ctx.state === "suspended") {
      void this.ctx.resume().catch(() => {});
    }
  }

  private buildNoiseBuffer(kind: Exclude<AmbientSoundId, "off">): AudioBuffer {
    const ctx = this.ctx!;
    const len = ctx.sampleRate * 4;
    const buf = ctx.createBuffer(1, len, ctx.sampleRate);
    const data = buf.getChannelData(0);

    let last = 0;
    for (let i = 0; i < len; i++) {
      const white = Math.random() * 2 - 1;
      if (kind === "rain") {
        // Soft filtered pink-ish noise
        last = (last + 0.04 * white) / 1.04;
        data[i] = last * 1.4;
      } else if (kind === "cafe") {
        // Warm low murmur modulation
        last = (last + 0.02 * white) / 1.02;
        const mod = 0.75 + 0.25 * Math.sin((i / ctx.sampleRate) * 0.9);
        data[i] = last * 2.0 * mod;
      } else if (kind === "vinyl") {
        // Gentle hiss + occasional soft pop
        last = (last + 0.05 * white) / 1.05;
        const pop = Math.random() < 0.00018 ? (Math.random() - 0.5) * 0.7 : 0;
        data[i] = last * 0.45 + pop;
      } else {
        // Night crickets: very soft rhythmic chirp bed
        const t = i / ctx.sampleRate;
        const chirp = Math.pow(Math.max(0, Math.sin(t * 2.4 * Math.PI)), 18) * Math.sin(t * 4200 * 2 * Math.PI);
        data[i] = chirp * 0.06 + white * 0.004;
      }
    }
    return buf;
  }

  private updateGain(durationSec = 0.6) {
    if (!this.ctx || !this.masterGain) return;
    const target = this.muted || this.activeId === "off" ? 0 : this.baseVolume * (this.ducked ? 0.55 : 1.0);
    const now = this.ctx.currentTime;
    this.masterGain.gain.cancelScheduledValues(now);
    this.masterGain.gain.setTargetAtTime(target, now, Math.max(0.05, durationSec / 3));
  }

  apply(settings: AmbientSoundSettings) {
    this.baseVolume = Math.max(0, Math.min(1, settings.volume));
    this.muted = settings.muted;

    if (settings.id === "off") {
      this.activeId = "off";
      this.updateGain(0.35);
      if (this.sourceNode) {
        try {
          this.sourceNode.stop();
        } catch {
          /* ignore */
        }
        this.sourceNode.disconnect();
        this.sourceNode = null;
      }
      return;
    }

    this.ensureContext();
    if (this.activeId !== settings.id || !this.sourceNode) {
      if (this.sourceNode) {
        try {
          this.sourceNode.stop();
        } catch {
          /* ignore */
        }
        this.sourceNode.disconnect();
      }
      if (this.filterNode) {
        this.filterNode.disconnect();
      }
      const src = this.ctx!.createBufferSource();
      src.buffer = this.buildNoiseBuffer(settings.id);
      src.loop = true;

      const filter = this.ctx!.createBiquadFilter();
      filter.type = "lowpass";
      filter.frequency.value =
        settings.id === "rain" ? 1800 : settings.id === "cafe" ? 650 : settings.id === "vinyl" ? 2600 : 5200;

      src.connect(filter);
      filter.connect(this.masterGain!);
      src.start();

      this.sourceNode = src;
      this.filterNode = filter;
      this.activeId = settings.id;
    }
    this.updateGain(0.4);
  }

  setDucked(ducked: boolean) {
    if (this.ducked === ducked) return;
    this.ducked = ducked;
    this.updateGain(ducked ? 0.18 : 0.6);
  }
}

export const ambientAudioEngine = new AmbientAudioEngine();
