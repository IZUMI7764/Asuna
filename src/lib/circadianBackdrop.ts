export type CircadianPeriod = "dawn" | "day" | "golden" | "evening" | "midnight";

export interface CircadianPreset {
  period: CircadianPeriod;
  label: string;
  background: string;
  opacity: number;
}

export const CIRCADIAN_STORAGE_KEY = "asuna.stage.circadian.v1";
export const MOOD_RIM_STORAGE_KEY = "asuna.stage.moodRim.v1";

/**
 * Returns a gentle time-of-day studio backdrop gradient designed to keep
 * foreground ink contrast high (>= 4.5:1) without harsh neon tints.
 */
export function getCircadianPreset(date: Date = new Date()): CircadianPreset {
  const hour = date.getHours() + date.getMinutes() / 60;

  if (hour >= 5 && hour < 8) {
    return {
      period: "dawn",
      label: "Dawn",
      background:
        "radial-gradient(ellipse 80% 70% at 25% 20%, rgba(255, 214, 186, 0.34) 0%, rgba(226, 232, 240, 0.16) 52%, transparent 80%)",
      opacity: 0.9,
    };
  }
  if (hour >= 8 && hour < 16.5) {
    return {
      period: "day",
      label: "Day",
      background:
        "radial-gradient(ellipse 75% 65% at 50% 35%, rgba(255, 255, 255, 0.22) 0%, rgba(241, 245, 249, 0.08) 55%, transparent 82%)",
      opacity: 0.7,
    };
  }
  if (hour >= 16.5 && hour < 19.5) {
    return {
      period: "golden",
      label: "Golden hour",
      background:
        "radial-gradient(ellipse 75% 70% at 80% 30%, rgba(251, 191, 36, 0.20) 0%, rgba(253, 186, 116, 0.12) 48%, transparent 78%)",
      opacity: 0.85,
    };
  }
  if (hour >= 19.5 && hour < 23) {
    return {
      period: "evening",
      label: "Evening",
      background:
        "radial-gradient(ellipse 85% 75% at 50% 40%, rgba(129, 140, 248, 0.14) 0%, transparent 72%), radial-gradient(circle 280px at 88% 82%, rgba(251, 191, 36, 0.16) 0%, transparent 75%)",
      opacity: 0.85,
    };
  }
  return {
    period: "midnight",
    label: "Midnight",
    background:
      "radial-gradient(ellipse 85% 75% at 50% 35%, rgba(99, 102, 241, 0.16) 0%, rgba(30, 41, 59, 0.18) 58%, transparent 86%)",
    opacity: 0.85,
  };
}

export function loadCircadianEnabled(): boolean {
  try {
    const raw = localStorage.getItem(CIRCADIAN_STORAGE_KEY);
    return raw === null ? true : raw === "true";
  } catch {
    return true;
  }
}

export function saveCircadianEnabled(enabled: boolean): void {
  try {
    localStorage.setItem(CIRCADIAN_STORAGE_KEY, String(enabled));
    window.dispatchEvent(new CustomEvent("asuna:stage-lighting-change"));
  } catch {
    // ignore storage errors
  }
}

export function loadMoodRimEnabled(): boolean {
  try {
    const raw = localStorage.getItem(MOOD_RIM_STORAGE_KEY);
    return raw === null ? true : raw === "true";
  } catch {
    return true;
  }
}

export function saveMoodRimEnabled(enabled: boolean): void {
  try {
    localStorage.setItem(MOOD_RIM_STORAGE_KEY, String(enabled));
    window.dispatchEvent(new CustomEvent("asuna:stage-lighting-change"));
  } catch {
    // ignore storage errors
  }
}
