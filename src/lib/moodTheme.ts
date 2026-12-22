export type MoodPalette = {
  name: string;
  accent50: string;
  accent100: string;
  accent200: string;
  accent300: string;
  accent400: string;
  accent500: string;
  accent600: string;
  accent700: string;
  glow: string;
};

const MOOD_PALETTES: Record<string, MoodPalette> = {
  // Default / relaxed / happy — soft amber
  relaxed: {
    name: "amber",
    accent50: "#fdf8ec",
    accent100: "#fbefd1",
    accent200: "#f7dfa4",
    accent300: "#f3cd78",
    accent400: "#ecb856",
    accent500: "#dea03a",
    accent600: "#b5802a",
    accent700: "#8a611f",
    glow: "rgba(222, 160, 58, 0.20)",
  },
  // Annoyed / angry — crimson
  angry: {
    name: "crimson",
    accent50: "#fef2f2",
    accent100: "#fee2e2",
    accent200: "#fecaca",
    accent300: "#fca5a5",
    accent400: "#f87171",
    accent500: "#dc2626",
    accent600: "#b91c1c",
    accent700: "#991b1b",
    glow: "rgba(220, 38, 38, 0.24)",
  },
  // Blush / shy / embarrassed — rose pink
  blush: {
    name: "rose",
    accent50: "#fff1f2",
    accent100: "#ffe4e6",
    accent200: "#fecdd3",
    accent300: "#fda4af",
    accent400: "#fb7185",
    accent500: "#e11d48",
    accent600: "#be123c",
    accent700: "#9f1239",
    glow: "rgba(251, 113, 133, 0.24)",
  },
  // Sad / missed — cool slate blue
  sad: {
    name: "slate-blue",
    accent50: "#f0f4ff",
    accent100: "#e0e7ff",
    accent200: "#c7d2fe",
    accent300: "#a5b4fc",
    accent400: "#818cf8",
    accent500: "#4f46e5",
    accent600: "#4338ca",
    accent700: "#3730a3",
    glow: "rgba(99, 102, 241, 0.22)",
  },
  // Sleepy / sleeping — lavender dusk
  sleepy: {
    name: "lavender",
    accent50: "#f5f3ff",
    accent100: "#ede9fe",
    accent200: "#ddd6fe",
    accent300: "#c4b5fd",
    accent400: "#a78bfa",
    accent500: "#7c3aed",
    accent600: "#6d28d9",
    accent700: "#5b21b6",
    glow: "rgba(139, 92, 246, 0.20)",
  },
  // Thinking / curious — soft teal
  thinking: {
    name: "teal",
    accent50: "#f0fdfa",
    accent100: "#ccfbf1",
    accent200: "#99f6e4",
    accent300: "#5eead4",
    accent400: "#2dd4bf",
    accent500: "#0d9488",
    accent600: "#0f766e",
    accent700: "#115e59",
    glow: "rgba(20, 184, 166, 0.20)",
  },
};

export function resolveMoodPalette(expression: string): MoodPalette {
  const lower = (expression || "neutral").toLowerCase();
  if (lower.includes("angr") || lower.includes("annoy") || lower.includes("grudg") || lower.includes("mad")) {
    return MOOD_PALETTES.angry;
  }
  if (lower.includes("blush") || lower.includes("embarrass") || lower.includes("shy") || lower.includes("love")) {
    return MOOD_PALETTES.blush;
  }
  if (lower.includes("sad") || lower.includes("miss") || lower.includes("hurt") || lower.includes("cry")) {
    return MOOD_PALETTES.sad;
  }
  if (lower.includes("sleep") || lower.includes("tired") || lower.includes("yawn")) {
    return MOOD_PALETTES.sleepy;
  }
  if (lower.includes("think") || lower.includes("curious") || lower.includes("smirk")) {
    return MOOD_PALETTES.thinking;
  }
  return MOOD_PALETTES.relaxed;
}

export function applyMoodTheme(expression: string): MoodPalette {
  const palette = resolveMoodPalette(expression);
  if (typeof document !== "undefined") {
    const root = document.documentElement;
    root.style.setProperty("--color-accent-50", palette.accent50);
    root.style.setProperty("--color-accent-100", palette.accent100);
    root.style.setProperty("--color-accent-200", palette.accent200);
    root.style.setProperty("--color-accent-300", palette.accent300);
    root.style.setProperty("--color-accent-400", palette.accent400);
    root.style.setProperty("--color-accent-500", palette.accent500);
    root.style.setProperty("--color-accent-600", palette.accent600);
    root.style.setProperty("--color-accent-700", palette.accent700);
    root.style.setProperty("--asuna-mood-glow", palette.glow);
    root.dataset.asunaMood = palette.name;
  }
  return palette;
}
