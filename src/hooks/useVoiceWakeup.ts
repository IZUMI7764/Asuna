import { useEffect, useRef } from "react";
import {
  presenceGetConfig,
  presenceWakeSummon,
  transcribeVoiceLocal,
  voiceIdentityAckPhrase,
} from "../api/tauri";
import { whisperModelStatus } from "../api/whisper";
import { isMobilePlatform } from "../lib/platform";

const TARGET_SAMPLE_RATE = 16000;
const WAKE_RMS_THRESHOLD = 0.024;
const WAKE_SILENCE_MS = 700;
const WAKE_MAX_UTTERANCE_MS = 2800;
const WAKE_COOLDOWN_MS = 1400;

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
  onerror: ((event: Event & { error?: string }) => void) | null;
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

function calcRms(samples: Float32Array): number {
  let sum = 0;
  for (let i = 0; i < samples.length; i++) {
    sum += samples[i] * samples[i];
  }
  return Math.sqrt(sum / samples.length);
}

function resampleTo16k(samples: Float32Array, fromRate: number): Float32Array {
  if (fromRate === TARGET_SAMPLE_RATE || fromRate <= 0) return samples;
  const ratio = fromRate / TARGET_SAMPLE_RATE;
  const newLength = Math.max(1, Math.round(samples.length / ratio));
  const out = new Float32Array(newLength);
  for (let i = 0; i < newLength; i++) {
    const srcIdx = i * ratio;
    const i0 = Math.floor(srcIdx);
    const i1 = Math.min(samples.length - 1, i0 + 1);
    const frac = srcIdx - i0;
    out[i] = samples[i0] * (1 - frac) + samples[i1] * frac;
  }
  return out;
}

function normalizeAndEncode(samples: Float32Array): string {
  let peak = 0;
  for (let i = 0; i < samples.length; i++) {
    const a = Math.abs(samples[i]);
    if (a > peak) peak = a;
  }
  let normalized = samples;
  if (peak > 0.001 && peak < 0.35) {
    const gain = Math.min(12, 0.7 / peak);
    normalized = new Float32Array(samples.length);
    for (let i = 0; i < samples.length; i++) {
      normalized[i] = Math.max(-1, Math.min(1, samples[i] * gain));
    }
  }
  const bytes = new Uint8Array(normalized.length * 4);
  const view = new DataView(bytes.buffer);
  for (let i = 0; i < normalized.length; i++) {
    view.setFloat32(i * 4, normalized[i], true);
  }
  let binary = "";
  const CHUNK = 0x8000;
  for (let i = 0; i < bytes.length; i += CHUNK) {
    const sub = bytes.subarray(i, i + CHUNK);
    // @ts-expect-error typed array spread
    binary += String.fromCharCode.apply(null, sub);
  }
  return btoa(binary);
}

/**
 * Listens in the background for the wake word "Asuna" (or "Hey Asuna") when enabled.
 * Uses Web Speech API when functional, and automatically falls back to local Whisper VAD
 * on Windows WebView2 where Web Speech API is unavailable or blocked.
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
    if (!enabled || paused || isMobilePlatform()) return;

    let stopped = false;
    let recognition: SpeechRecognitionLike | null = null;
    let restartTimer: number | null = null;

    // Local Whisper VAD resources
    let wakeStream: MediaStream | null = null;
    let wakeCtx: AudioContext | null = null;
    let wakeNode: ScriptProcessorNode | null = null;
    let wakeSource: MediaStreamAudioSourceNode | null = null;
    let wakeGain: GainNode | null = null;
    let localActive = false;

    let wakeNames = ["asuna", "hey asuna", "hi asuna", "ok asuna"];
    presenceGetConfig()
      .then((cfg) => {
        if (Array.isArray(cfg.wake_names) && cfg.wake_names.length > 0) {
          wakeNames = cfg.wake_names.map((n) => n.trim().toLowerCase()).filter(Boolean);
        }
      })
      .catch(() => {});

    const triggerWake = (transcript: string) => {
      const escaped = wakeNames
        .map((n) => n.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"))
        .sort((a, b) => b.length - a.length)
        .join("|");
      const re = new RegExp(`\\b(?:(?:hey|hi|ok)\\s+)?(?:${escaped})\\b[,:\\s]*(.*)$`, "i");
      const match = transcript.match(re);
      if (!match) return false;
      const now = Date.now();
      if (now - lastTriggerRef.current < 2500) return true;
      lastTriggerRef.current = now;
      const trailing = (match[1] ?? "").trim();
      // 15.2 Instant spoken acknowledgment in Asuna's voice before the window opens
      void voiceIdentityAckPhrase()
        .then((phrase) => {
          if (!phrase || typeof window === "undefined" || !("speechSynthesis" in window)) return;
          const utter = new SpeechSynthesisUtterance(phrase);
          utter.rate = 1.04;
          utter.pitch = 1.08;
          utter.volume = 0.9;
          window.speechSynthesis.cancel();
          window.speechSynthesis.speak(utter);
        })
        .catch(() => {});
      void presenceWakeSummon().catch(() => {});
      onWakeupRef.current(trailing || undefined);
      return true;
    };

    const stopLocalWake = () => {
      localActive = false;
      if (wakeNode) {
        wakeNode.onaudioprocess = null;
        wakeNode.disconnect();
      }
      wakeSource?.disconnect();
      wakeGain?.disconnect();
      wakeCtx?.close().catch(() => {});
      wakeStream?.getTracks().forEach((t) => t.stop());
      wakeNode = null;
      wakeSource = null;
      wakeGain = null;
      wakeCtx = null;
      wakeStream = null;
    };

    const startLocalWake = async () => {
      if (stopped || localActive) return;
      if (!navigator.mediaDevices?.getUserMedia) return;

      try {
        const status = await whisperModelStatus();
        if (stopped || !status.present || !status.loaded) return;

        const stream = await navigator.mediaDevices.getUserMedia({
          audio: {
            echoCancellation: true,
            noiseSuppression: true,
            autoGainControl: true,
          },
        });
        if (stopped) {
          stream.getTracks().forEach((t) => t.stop());
          return;
        }

        const ctx = new AudioContext();
        if (ctx.state === "suspended") await ctx.resume();
        const source = ctx.createMediaStreamSource(stream);
        const node = ctx.createScriptProcessor(4096, 1, 1);
        const gain = ctx.createGain();
        gain.gain.value = 0;

        wakeStream = stream;
        wakeCtx = ctx;
        wakeSource = source;
        wakeNode = node;
        wakeGain = gain;
        localActive = true;

        const preRoll: Float32Array[] = [];
        let speechChunks: Float32Array[] = [];
        let speaking = false;
        let speechStartTime = 0;
        let lastLoudTime = 0;
        let lastTranscribeAt = 0;
        let transcribing = false;

        const flushUtterance = async (chunks: Float32Array[], sampleRate: number) => {
          if (stopped || transcribing) return;
          if (Date.now() - lastTranscribeAt < WAKE_COOLDOWN_MS) return;
          const total = chunks.reduce((acc, c) => acc + c.length, 0);
          if (total < sampleRate * 0.45) return;
          const merged = new Float32Array(total);
          let off = 0;
          for (const c of chunks) {
            merged.set(c, off);
            off += c.length;
          }
          const resampled = resampleTo16k(merged, sampleRate);
          const b64 = normalizeAndEncode(resampled);
          transcribing = true;
          lastTranscribeAt = Date.now();
          try {
            const text = await transcribeVoiceLocal(b64);
            if (!stopped && text.trim()) {
              triggerWake(text.trim());
            }
          } catch {
            // ignore transient transcription errors
          } finally {
            transcribing = false;
          }
        };

        node.onaudioprocess = (e) => {
          if (stopped || !localActive) return;
          const input = new Float32Array(e.inputBuffer.getChannelData(0));
          const level = calcRms(input);
          const now = Date.now();

          if (!speaking) {
            preRoll.push(input);
            if (preRoll.length > 3) preRoll.shift();
            if (level >= WAKE_RMS_THRESHOLD) {
              speaking = true;
              speechStartTime = now;
              lastLoudTime = now;
              speechChunks = [...preRoll];
            }
          } else {
            speechChunks.push(input);
            if (level >= WAKE_RMS_THRESHOLD) {
              lastLoudTime = now;
            }
            if (
              now - lastLoudTime >= WAKE_SILENCE_MS ||
              now - speechStartTime >= WAKE_MAX_UTTERANCE_MS
            ) {
              const captured = speechChunks;
              speechChunks = [];
              speaking = false;
              void flushUtterance(captured, ctx.sampleRate || TARGET_SAMPLE_RATE);
            }
          }
        };

        source.connect(node);
        node.connect(gain);
        gain.connect(ctx.destination);
      } catch {
        stopLocalWake();
      }
    };

    const Ctor = getSpeechRecognitionCtor();
    if (!Ctor) {
      void startLocalWake();
    } else {
      const startSpeechApi = () => {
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
              if (trailing && !result.isFinal) continue;
              if (triggerWake(transcript)) break;
            }
          };

          recognition.onerror = (ev) => {
            if (ev?.error === "network" || ev?.error === "service-not-allowed" || ev?.error === "not-allowed") {
              try {
                recognition?.stop();
              } catch {
                // ignore
              }
              recognition = null;
              void startLocalWake();
            }
          };

          recognition.onend = () => {
            if (stopped || localActive) return;
            restartTimer = window.setTimeout(startSpeechApi, 600);
          };

          recognition.start();
        } catch {
          void startLocalWake();
        }
      };
      startSpeechApi();
    }

    return () => {
      stopped = true;
      if (restartTimer !== null) window.clearTimeout(restartTimer);
      try {
        recognition?.stop();
      } catch {
        // ignore
      }
      stopLocalWake();
    };
  }, [enabled, paused]);
}
