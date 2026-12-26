/**
 * Native Android bridge injected by `scripts/patch_tauri_android.py` as `window.AsunaNative`.
 * Provides instant, zero-latency SpeechRecognizer STT, Android TextToSpeech,
 * runtime permission requests, and special-access checks without overwriting
 * Tauri's `RustWebChromeClient`.
 */
export interface NativePermStatus {
  mic: boolean;
  camera: boolean;
  notifications: boolean;
  contacts: boolean;
  calendar: boolean;
  callPhone: boolean;
  overlay: boolean;
  accessibility: boolean;
  notifListener: boolean;
  defaultAssistant: boolean;
  dnd: boolean;
  writeSettings: boolean;
  batteryUnrestricted: boolean;
}

interface AsunaNativeBridge {
  startStt?: (lang: string) => void;
  stopStt?: () => void;
  ttsSpeak?: (text: string, rate: number, pitch: number) => void;
  ttsStop?: () => void;
  requestMicPermission?: () => void;
  getPermissionsJson?: () => string;
  openPermSettings?: (kind: string) => void;
  reportOverlayState?: (text: string, state: string) => void;
  consumePendingOverlayPrompts?: () => string;
}

type WindowWithNative = Window & {
  AsunaNative?: AsunaNativeBridge;
  __asunaOnSttPartial?: (text: string) => void;
  __asunaOnSttFinal?: (text: string) => void;
  __asunaOnSttError?: (msg: string) => void;
  __asunaOnTtsDone?: () => void;
  __asunaOnOverlayPrompt?: (text: string) => void;
};

export function hasNativeAndroidBridge(): boolean {
  return typeof window !== "undefined" && Boolean((window as WindowWithNative).AsunaNative);
}

export function getNativePermissions(): NativePermStatus | null {
  try {
    const raw = (window as WindowWithNative).AsunaNative?.getPermissionsJson?.();
    if (!raw) return null;
    return JSON.parse(raw) as NativePermStatus;
  } catch {
    return null;
  }
}

export function requestNativeMicPermission(): void {
  (window as WindowWithNative).AsunaNative?.requestMicPermission?.();
}

export function startNativeStt(
  callbacks: {
    onPartial?: (text: string) => void;
    onFinal: (text: string) => void;
    onError: (msg: string) => void;
  },
  lang = "en-US",
): boolean {
  const w = window as WindowWithNative;
  if (!w.AsunaNative?.startStt) return false;
  w.__asunaOnSttPartial = callbacks.onPartial;
  w.__asunaOnSttFinal = callbacks.onFinal;
  w.__asunaOnSttError = callbacks.onError;
  w.AsunaNative.startStt(lang);
  return true;
}

export function stopNativeStt(): void {
  (window as WindowWithNative).AsunaNative?.stopStt?.();
}

export function speakNativeTts(text: string, rate = 1.04, pitch = 1.06): Promise<void> {
  const w = window as WindowWithNative;
  if (!w.AsunaNative?.ttsSpeak) {
    return Promise.reject(new Error("Native Android TTS bridge unavailable"));
  }
  return new Promise((resolve) => {
    const timer = window.setTimeout(() => resolve(), 15000);
    w.__asunaOnTtsDone = () => {
      window.clearTimeout(timer);
      resolve();
    };
    w.AsunaNative!.ttsSpeak!(text, rate, pitch);
  });
}

export function stopNativeTts(): void {
  (window as WindowWithNative).AsunaNative?.ttsStop?.();
}

export function reportOverlayState(
  text: string,
  state: "listening" | "thinking" | "speaking" | "idle",
): void {
  (window as WindowWithNative).AsunaNative?.reportOverlayState?.(text, state);
}

export function registerOverlayPromptHandler(cb: (text: string) => void): () => void {
  const w = window as WindowWithNative;
  w.__asunaOnOverlayPrompt = cb;
  // Drain any prompts spoken while the app was cold-starting
  try {
    const raw = w.AsunaNative?.consumePendingOverlayPrompts?.();
    if (raw) {
      const items = JSON.parse(raw) as string[];
      if (Array.isArray(items)) {
        for (const item of items) {
          if (item && item.trim()) cb(item.trim());
        }
      }
    }
  } catch {
    // ignore malformed pending payload
  }
  return () => {
    if (w.__asunaOnOverlayPrompt === cb) {
      delete w.__asunaOnOverlayPrompt;
    }
  };
}
