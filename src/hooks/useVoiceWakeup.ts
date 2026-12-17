import { useEffect, useRef } from "react";

interface SpeechRecognitionAlternativeLike {
  transcript: string;
}

interface SpeechRecognitionResultLike {
  isFinal: boolean;
  0: SpeechRecognitionAlternativeLike;
}

interface SpeechRecognitionEventLike extends Event {
  resultIndex: number;
  results: ArrayLike<SpeechRecognitionResultLike>;
}

interface SpeechRecognitionLike extends EventTarget {
  continuous: boolean;
  interimResults: boolean;
  lang: string;
  onresult: ((event: SpeechRecognitionEventLike) => void) | null;
  onerror: ((event: Event) => void) | null;
  onend: (() => void) | null;
  start: () => void;
  stop: () => void;
}

function getSpeechRecognitionCtor(): (new () => SpeechRecognitionLike) | null {
  if (typeof window === "undefined") return null;
  const w = window as unknown as {
    SpeechRecognition?: new () => SpeechRecognitionLike;
    webkitSpeechRecognition?: new () => SpeechRecognitionLike;
  };
  return w.SpeechRecognition || w.webkitSpeechRecognition || null;
}

/**
 * Listens in the background for the wake word "Asuna" (or "Hey Asuna") when enabled.
 * If a command follows the wake word (e.g. "Asuna open Chrome"), passes it to onWakeup(command).
 */
export function useVoiceWakeup({
  enabled,
  paused,
  onWakeup,
}: {
  enabled: boolean;
  paused: boolean;
  onWakeup: (inlineCommand?: string) => void;
}) {
  const onWakeupRef = useRef(onWakeup);
  onWakeupRef.current = onWakeup;
  const lastTriggerRef = useRef(0);

  useEffect(() => {
    if (!enabled || paused) return;
    const Ctor = getSpeechRecognitionCtor();
    if (!Ctor) return;

    let stopped = false;
    let recognition: SpeechRecognitionLike | null = null;
    let restartTimer: number | null = null;

    const start = () => {
      if (stopped) return;
      try {
        recognition = new Ctor();
        recognition.continuous = true;
        recognition.interimResults = true;
        recognition.lang = "en-US";

        recognition.onresult = (event) => {
          for (let i = event.resultIndex; i < event.results.length; i++) {
            const result = event.results[i];
            const transcript = result[0]?.transcript?.trim() ?? "";
            if (!transcript) continue;

            const match = transcript.match(/\b(?:hey\s+|hi\s+|ok\s+)?asuna\b[,:\s]*(.*)$/i);
            if (!match) continue;

            const trailing = (match[1] ?? "").trim();
            // Wait for final result if the user is still speaking a trailing command
            if (trailing && !result.isFinal) continue;

            const now = Date.now();
            if (now - lastTriggerRef.current < 2500) continue;
            lastTriggerRef.current = now;

            onWakeupRef.current(trailing || undefined);
            break;
          }
        };

        recognition.onerror = () => {
          // Ignore transient errors and allow onend to restart
        };

        recognition.onend = () => {
          if (stopped) return;
          restartTimer = window.setTimeout(start, 600);
        };

        recognition.start();
      } catch {
        if (!stopped) {
          restartTimer = window.setTimeout(start, 1500);
        }
      }
    };

    start();

    return () => {
      stopped = true;
      if (restartTimer !== null) window.clearTimeout(restartTimer);
      try {
        recognition?.stop();
      } catch {
        // ignore
      }
    };
  }, [enabled, paused]);
}
