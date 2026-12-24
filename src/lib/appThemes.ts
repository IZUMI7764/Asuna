export type AmbientEffect = "none" | "stars" | "sakura" | "rain" | "snow";

export interface AppThemePreset {
  id: string;
  name: string;
  tagline: string;
  category: "default" | "anime" | "weather" | "custom";
  ambient: AmbientEffect;
  colors: {
    canvas: string;
    surface: string;
    surface2: string;
    well: string;
    well2: string;
    line: string;
    line2: string;
    ink: string;
    ink2: string;
    ink3: string;
    ink4: string;
    accent50: string;
    accent100: string;
    accent200: string;
    accent500: string;
    accent600: string;
    peach100: string;
  };
}

export const BUILTIN_THEMES: AppThemePreset[] = [
  {
    id: "soft-daylight",
    name: "Soft Daylight",
    tagline: "Warm neutral studio",
    category: "default",
    ambient: "none",
    colors: {
      canvas: "#f4f4f5",
      surface: "#fcfcfc",
      surface2: "#ffffff",
      well: "#f0f0f2",
      well2: "#e6e6e9",
      line: "#ebebee",
      line2: "#dcdce0",
      ink: "#1b1b1e",
      ink2: "#58585e",
      ink3: "#8b8b92",
      ink4: "#bbbbc2",
      accent50: "#fdf8ec",
      accent100: "#fbefd1",
      accent200: "#f7dfa4",
      accent500: "#dea03a",
      accent600: "#b5802a",
      peach100: "#fbe4e9",
    },
  },
  {
    id: "starry-night",
    name: "Starry Night",
    tagline: "Deep indigo & twinkling stars",
    category: "weather",
    ambient: "stars",
    colors: {
      canvas: "#0d1021",
      surface: "#151933",
      surface2: "#1c2244",
      well: "#10142a",
      well2: "#222952",
      line: "#262d57",
      line2: "#333c70",
      ink: "#eef2ff",
      ink2: "#c2caf2",
      ink3: "#8a95cc",
      ink4: "#596399",
      accent50: "#1f2447",
      accent100: "#2a3161",
      accent200: "#3f4b8c",
      accent500: "#818cf8",
      accent600: "#a5b4fc",
      peach100: "#31234d",
    },
  },
  {
    id: "sakura-dusk",
    name: "Sakura Dusk",
    tagline: "Drifting petals & rose sky",
    category: "anime",
    ambient: "sakura",
    colors: {
      canvas: "#fdf1f5",
      surface: "#fff8fa",
      surface2: "#ffffff",
      well: "#f8e4ec",
      well2: "#f1d3df",
      line: "#f2d6e1",
      line2: "#e6bccd",
      ink: "#3b1d2e",
      ink2: "#6b3e57",
      ink3: "#9e6f89",
      ink4: "#caa3b8",
      accent50: "#fff0f6",
      accent100: "#ffd6e7",
      accent200: "#ffadd2",
      accent500: "#ec4899",
      accent600: "#be185d",
      peach100: "#fce7f3",
    },
  },
  {
    id: "rainy-cafe",
    name: "Rainy Café",
    tagline: "Soft raindrops & slate teal",
    category: "weather",
    ambient: "rain",
    colors: {
      canvas: "#141f24",
      surface: "#1c2b32",
      surface2: "#243740",
      well: "#172329",
      well2: "#2b424d",
      line: "#2b404a",
      line2: "#3b5663",
      ink: "#e6f2f5",
      ink2: "#aec7d1",
      ink3: "#7c9ca8",
      ink4: "#4d6b75",
      accent50: "#1a333b",
      accent100: "#1f424d",
      accent200: "#2e6170",
      accent500: "#38bdf8",
      accent600: "#7dd3fc",
      peach100: "#293545",
    },
  },
  {
    id: "tokyo-neon",
    name: "Tokyo Neon",
    tagline: "Cyber-anime midnight glow",
    category: "anime",
    ambient: "stars",
    colors: {
      canvas: "#120b1f",
      surface: "#1a112d",
      surface2: "#241740",
      well: "#150d26",
      well2: "#2f1e52",
      line: "#332157",
      line2: "#482e78",
      ink: "#f5edff",
      ink2: "#d3bef0",
      ink3: "#9f82c7",
      ink4: "#6c528f",
      accent50: "#27143d",
      accent100: "#3b1b5e",
      accent200: "#5d2894",
      accent500: "#d946ef",
      accent600: "#e879f9",
      peach100: "#3b1c47",
    },
  },
  {
    id: "snowfall-morning",
    name: "Snowfall Morning",
    tagline: "Crisp frost & drifting snow",
    category: "weather",
    ambient: "snow",
    colors: {
      canvas: "#eaf2f9",
      surface: "#f5f9fd",
      surface2: "#ffffff",
      well: "#e1ebf5",
      well2: "#cfe0f0",
      line: "#d4e3f0",
      line2: "#bccfe2",
      ink: "#162636",
      ink2: "#3f5870",
      ink3: "#728ba3",
      ink4: "#a6bacd",
      accent50: "#e0f2fe",
      accent100: "#bae6fd",
      accent200: "#7dd3fc",
      accent500: "#0284c7",
      accent600: "#0369a1",
      peach100: "#dbeafe",
    },
  },
  {
    id: "golden-hour",
    name: "Golden Hour",
    tagline: "Warm sunset anime amber",
    category: "anime",
    ambient: "sakura",
    colors: {
      canvas: "#fbf0e4",
      surface: "#fff7ee",
      surface2: "#ffffff",
      well: "#f3e2cf",
      well2: "#e8cfb3",
      line: "#ead4bc",
      line2: "#dac0a1",
      ink: "#362214",
      ink2: "#6b4a32",
      ink3: "#9e7a5f",
      ink4: "#cbb09a",
      accent50: "#fff3e0",
      accent100: "#ffe0b2",
      accent200: "#ffcc80",
      accent500: "#f97316",
      accent600: "#c2410c",
      peach100: "#ffedd5",
    },
  },
  {
    id: "forest-breeze",
    name: "Forest Breeze",
    tagline: "Calm matcha garden light",
    category: "weather",
    ambient: "none",
    colors: {
      canvas: "#edf4ef",
      surface: "#f7fbf8",
      surface2: "#ffffff",
      well: "#e1ece4",
      well2: "#d0e0d4",
      line: "#d4e2d8",
      line2: "#bacfbe",
      ink: "#182b20",
      ink2: "#3e5c4a",
      ink3: "#708f7c",
      ink4: "#a5bda9",
      accent50: "#ecfdf5",
      accent100: "#d1fae5",
      accent200: "#a7f3d0",
      accent500: "#10b981",
      accent600: "#047857",
      peach100: "#dcfce7",
    },
  },
];

const ACTIVE_KEY = "asuna_active_theme_id";
const CUSTOM_KEY = "asuna_custom_themes";

export function loadCustomThemes(): AppThemePreset[] {
  try {
    const raw = localStorage.getItem(CUSTOM_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    return Array.isArray(parsed) ? parsed : [];
  } catch {
    return [];
  }
}

export function getAllThemes(): AppThemePreset[] {
  return [...BUILTIN_THEMES, ...loadCustomThemes()];
}

export function getActiveThemeId(): string {
  try {
    return localStorage.getItem(ACTIVE_KEY) || "soft-daylight";
  } catch {
    return "soft-daylight";
  }
}

function hexToRgb(hex: string): [number, number, number] {
  const clean = hex.replace("#", "").trim();
  if (clean.length !== 6) return [128, 128, 128];
  const n = parseInt(clean, 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

function mixHex(a: string, b: string, ratio: number): string {
  const [ar, ag, ab] = hexToRgb(a);
  const [br, bg, bb] = hexToRgb(b);
  const r = Math.round(ar * (1 - ratio) + br * ratio);
  const g = Math.round(ag * (1 - ratio) + bg * ratio);
  const bl = Math.round(ab * (1 - ratio) + bb * ratio);
  return `#${r.toString(16).padStart(2, "0")}${g.toString(16).padStart(2, "0")}${bl.toString(16).padStart(2, "0")}`;
}

export function buildCustomTheme(
  name: string,
  canvas: string,
  surface: string,
  ink: string,
  accent: string,
  ambient: AmbientEffect,
): AppThemePreset {
  const id = `custom-${Date.now()}`;
  return {
    id,
    name: name.trim() || "My Theme",
    tagline: "Custom palette",
    category: "custom",
    ambient,
    colors: {
      canvas,
      surface,
      surface2: mixHex(surface, "#ffffff", 0.14),
      well: mixHex(canvas, ink, 0.06),
      well2: mixHex(canvas, ink, 0.12),
      line: mixHex(surface, ink, 0.12),
      line2: mixHex(surface, ink, 0.2),
      ink,
      ink2: mixHex(ink, canvas, 0.25),
      ink3: mixHex(ink, canvas, 0.45),
      ink4: mixHex(ink, canvas, 0.65),
      accent50: mixHex(canvas, accent, 0.12),
      accent100: mixHex(canvas, accent, 0.22),
      accent200: mixHex(canvas, accent, 0.38),
      accent500: accent,
      accent600: mixHex(accent, ink, 0.2),
      peach100: mixHex(surface, accent, 0.18),
    },
  };
}

export function saveCustomTheme(theme: AppThemePreset): AppThemePreset[] {
  const next = [...loadCustomThemes().filter((t) => t.id !== theme.id), theme];
  try {
    localStorage.setItem(CUSTOM_KEY, JSON.stringify(next));
  } catch {}
  return next;
}

export function deleteCustomTheme(id: string): AppThemePreset[] {
  const next = loadCustomThemes().filter((t) => t.id !== id);
  try {
    localStorage.setItem(CUSTOM_KEY, JSON.stringify(next));
    if (getActiveThemeId() === id) {
      applyAppTheme(BUILTIN_THEMES[0]);
    }
  } catch {}
  return next;
}

export function applyAppTheme(theme: AppThemePreset): void {
  if (typeof document === "undefined") return;
  const root = document.documentElement;
  const c = theme.colors;
  root.style.setProperty("--color-canvas", c.canvas);
  root.style.setProperty("--color-surface", c.surface);
  root.style.setProperty("--color-surface-2", c.surface2);
  root.style.setProperty("--color-well", c.well);
  root.style.setProperty("--color-well-2", c.well2);
  root.style.setProperty("--color-line", c.line);
  root.style.setProperty("--color-line-2", c.line2);
  root.style.setProperty("--color-ink", c.ink);
  root.style.setProperty("--color-ink-2", c.ink2);
  root.style.setProperty("--color-ink-3", c.ink3);
  root.style.setProperty("--color-ink-4", c.ink4);
  root.style.setProperty("--color-accent-50", c.accent50);
  root.style.setProperty("--color-accent-100", c.accent100);
  root.style.setProperty("--color-accent-200", c.accent200);
  root.style.setProperty("--color-accent-500", c.accent500);
  root.style.setProperty("--color-accent-600", c.accent600);
  root.style.setProperty("--color-peach-100", c.peach100);
  root.dataset.asunaTheme = theme.id;
  root.dataset.asunaAmbient = theme.ambient;
  try {
    localStorage.setItem(ACTIVE_KEY, theme.id);
  } catch {}
}

export function applySavedAppTheme(): void {
  const id = getActiveThemeId();
  const found = getAllThemes().find((t) => t.id === id) ?? BUILTIN_THEMES[0];
  applyAppTheme(found);
}

/** WCAG 2.1 relative-luminance contrast ratio between two hex colors (1..21). */
export function contrastRatio(hexA: string, hexB: string): number {
  const luminance = (hex: string): number => {
    const clean = hex.trim().replace(/^#/, "");
    const full =
      clean.length === 3
        ? clean
            .split("")
            .map((c) => c + c)
            .join("")
        : clean;
    const n = parseInt(full, 16);
    if (!Number.isFinite(n)) return 0.5;
    const channels = [(n >> 16) & 255, (n >> 8) & 255, n & 255].map((c) => {
      const s = c / 255;
      return s <= 0.03928 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4);
    });
    return 0.2126 * channels[0] + 0.7152 * channels[1] + 0.0722 * channels[2];
  };
  const l1 = luminance(hexA);
  const l2 = luminance(hexB);
  return (Math.max(l1, l2) + 0.05) / (Math.min(l1, l2) + 0.05);
}
