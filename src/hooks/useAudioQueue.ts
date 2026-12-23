import { useRef, useCallback, useState, useEffect } from "react";
import { OrderedAudioQueue } from "../audio/orderedAudioQueue";
import type { AudioEngine, SentenceTask } from "../audio/orderedAudioQueue";
import { useAudioAnalyser } from "./useAudioAnalyser";
import { cancelSystemSpeech, speak as speakSystem } from "../lib/systemSpeech";

export type { SentenceTask } from "../audio/orderedAudioQueue";

const SILENT_WAV =
  "data:audio/wav;base64,UklGRiQAAABXQVZFZm10IBAAAAABAAEAESsAACJWAAACABAAZGF0YQAAAAA=";

let audioUnlocked = false;

/** Call from a user gesture so WebKit will play later TTS chunks. */
export function unlockAudioPlayback() {
  if (audioUnlocked || typeof Audio === "undefined") return;
  const probe = new Audio(SILENT_WAV);
  probe.muted = true;
  const attempt = probe.play();
  if (attempt) {
    void attempt
      .then(() => {
        probe.pause();
        audioUnlocked = true;
      })
      .catch(() => {
        /* next gesture will retry */
      });
  }
}

function isQuietHours(): boolean {
  const hour = new Date().getHours();
  return hour >= 23 || hour < 7;
}

function moodPlaybackParams(expression?: string): { rate: number; volume: number; leadPauseMs: number } {
  const lower = (expression || "neutral").toLowerCase();
  const hour = new Date().getHours();
  const quiet = isQuietHours();
  const lateNight = hour >= 0 && hour < 5 && !lower.includes("excited") && !lower.includes("angry");
  let rate = 1.0;
  let volume = quiet ? 0.55 : 1.0;
  let leadPauseMs = 0;

  if (lower.includes("excited") || lower.includes("happy")) {
    rate = 1.08;
  } else if (lower.includes("smirk") || lower.includes("teas")) {
    rate = 0.98;
    leadPauseMs = 90;
  } else if (lower.includes("angr") || lower.includes("annoy")) {
    rate = 0.97;
  } else if (
    lower.includes("blush") ||
    lower.includes("shy") ||
    lower.includes("tender") ||
    lower.includes("embarrass") ||
    lower.includes("care")
  ) {
    rate = 0.95;
    volume = Math.min(volume, 0.86);
    leadPauseMs = 180;
  } else if (lower.includes("sad") || lower.includes("miss")) {
    rate = 0.95;
    volume = Math.min(volume, 0.82);
    leadPauseMs = 220;
  } else if (lower.includes("sleep")) {
    rate = 0.88;
    volume = Math.min(volume, 0.65);
    leadPauseMs = 220;
  }

  if (lateNight) {
    rate *= 0.94;
    volume = Math.min(volume, 0.82);
    leadPauseMs += 80;
  } else if (quiet) {
    rate *= 0.96;
  }
  return { rate, volume, leadPauseMs };
}

function captionHoldMs(text: string): number {
  const words = text.trim().split(/\s+/).filter(Boolean).length;
  return Math.min(4000, Math.max(1400, words * 280));
}

interface CurrentPlayback {
  audio?: HTMLAudioElement;
  finish: () => void;
}

export function useAudioQueue() {
  const [speaking, setSpeaking] = useState(false);
  const [speakingSentence, setSpeakingSentence] = useState<string | null>(null);
  const [speechSessionActive, setSpeechSessionActive] = useState(false);
  const queueRef = useRef(new OrderedAudioQueue());
  const playingRef = useRef(false);
  const currentPlaybackRef = useRef<CurrentPlayback | null>(null);
  const fadeRafRef = useRef<number | null>(null);
  const onExpressionChangeRef = useRef<((expr: string) => void) | null>(null);
  const onAudioDoneRef = useRef<((requestId: string) => void) | null>(null);
  const neutralExpressionRef = useRef("neutral");
  const { connectAudio, getAudioLevels, disconnect } = useAudioAnalyser();

  const connectRef = useRef(connectAudio);
  const disconnectRef = useRef(disconnect);
  useEffect(() => {
    connectRef.current = connectAudio;
  }, [connectAudio]);
  useEffect(() => {
    disconnectRef.current = disconnect;
  }, [disconnect]);

  const playAudioChunk = useCallback((audioData: string, expression?: string): Promise<void> => {
    return new Promise((resolve) => {
      disconnectRef.current();

      const blobUrl = `data:audio/mp3;base64,${audioData}`;
      const audio = new Audio(blobUrl);
      audio.crossOrigin = "anonymous";
      const moodParams = moodPlaybackParams(expression);
      audio.playbackRate = moodParams.rate;
      audio.volume = moodParams.volume;
      let resumeListenersAttached = false;
      let settled = false;

      const removeResumeListeners = () => {
        if (!resumeListenersAttached) return;
        document.removeEventListener("pointerdown", resumePlay);
        document.removeEventListener("keydown", resumePlay);
        resumeListenersAttached = false;
      };

      const finish = () => {
        if (settled) return;
        settled = true;
        removeResumeListeners();
        disconnectRef.current();
        audio.oncanplay = null;
        audio.onended = null;
        audio.onerror = null;
        audio.src = "";
        audio.load();
        if (currentPlaybackRef.current?.audio === audio) {
          currentPlaybackRef.current = null;
        }
        resolve();
      };

      currentPlaybackRef.current = { audio, finish };

      audio.oncanplay = () => {
        connectRef.current(audio);
      };
      audio.onended = finish;
      audio.onerror = finish;

      const resumePlay = () => {
        removeResumeListeners();
        audio.play().catch((error) => {
          console.warn("[AudioQueue] Resume play failed:", error);
          finish();
        });
      };

      const waitForInteraction = () => {
        if (resumeListenersAttached) return;
        resumeListenersAttached = true;
        document.addEventListener("pointerdown", resumePlay, { once: true });
        document.addEventListener("keydown", resumePlay, { once: true });
      };

      const tryPlay = () =>
        audio.play().catch((error) => {
          console.warn("[AudioQueue] Autoplay blocked, trying muted fallback:", error);
          unlockAudioPlayback();
          audio.muted = true;
          audio.play().then(() => {
            audio.currentTime = 0;
            audio.muted = false;
          }).catch((fallbackError) => {
            console.warn("[AudioQueue] Muted autoplay fallback failed:", fallbackError);
            audio.muted = false;
            waitForInteraction();
          });
        });

      tryPlay();
    });
  }, []);

  const stopCurrentAudio = useCallback((immediate = false) => {
    if (fadeRafRef.current !== null) {
      cancelAnimationFrame(fadeRafRef.current);
      fadeRafRef.current = null;
    }
    cancelSystemSpeech();
    const current = currentPlaybackRef.current;
    if (!current) return;
    const audio = current.audio;
    if (!immediate && audio && !audio.paused && audio.volume > 0.02) {
      // 3.5 Smooth 120ms barge-in fade-out to avoid harsh audio clicks
      const startVol = audio.volume;
      const startMs = performance.now();
      const fadeMs = 120;
      const step = () => {
        const elapsed = performance.now() - startMs;
        if (elapsed >= fadeMs || audio.paused) {
          fadeRafRef.current = null;
          audio.pause();
          current.finish();
          return;
        }
        audio.volume = Math.max(0, startVol * (1 - elapsed / fadeMs));
        fadeRafRef.current = requestAnimationFrame(step);
      };
      fadeRafRef.current = requestAnimationFrame(step);
    } else {
      audio?.pause();
      current.finish();
    }
  }, []);

  const processQueue = useCallback(async () => {
    if (playingRef.current) return;
    playingRef.current = true;

    try {
      while (true) {
        const action = queueRef.current.peekNext();
        if (action.kind === "wait") break;
        if (action.kind === "complete") {
          queueRef.current.acknowledgeComplete(action.requestId);
          setSpeechSessionActive(false);
          onAudioDoneRef.current?.(action.requestId);
          break;
        }
        if (action.kind === "skip") {
          if (action.task) {
            setSpeaking(true);
            setSpeakingSentence(action.task.text);
            onExpressionChangeRef.current?.(action.task.expression);
            window.dispatchEvent(
              new CustomEvent("asuna:sentence-start", {
                detail: { requestId: action.requestId, index: action.index },
              }),
            );
            const holdMs =
              import.meta.env.MODE === "test" ? 0 : captionHoldMs(action.task.text);
            if (holdMs > 0) {
              await new Promise((resolve) => setTimeout(resolve, holdMs));
            }
            if (queueRef.current.activeRequestId() !== action.requestId) break;
            setSpeakingSentence(null);
          }
          queueRef.current.advance(action.requestId, action.index);
          continue;
        }

        setSpeaking(true);
        setSpeakingSentence(action.task.text);
        onExpressionChangeRef.current?.(action.task.expression);
        window.dispatchEvent(
          new CustomEvent("asuna:sentence-start", {
            detail: { requestId: action.requestId, index: action.index },
          }),
        );
        const leadPause = import.meta.env.MODE === "test" ? 0 : moodPlaybackParams(action.task.expression).leadPauseMs;
        if (leadPause > 0) {
          await new Promise((resolve) => setTimeout(resolve, leadPause));
          if (queueRef.current.activeRequestId() !== action.requestId) break;
        }
        if (action.kind === "speak") {
          try {
            await speakSystem(action.task.text);
          } catch (error) {
            console.warn("[AudioQueue] System speech failed:", error);
          }
        } else {
          await playAudioChunk(action.audio, action.task.expression);
        }
        if (queueRef.current.activeRequestId() !== action.requestId) break;
        // The caption belongs to the sentence being spoken; the next sentence
        // sets its own. The expression is kept until the next user turn.
        setSpeakingSentence(null);
        queueRef.current.advance(action.requestId, action.index);
      }
    } finally {
      playingRef.current = false;
      setSpeaking(false);
      // Do not reset the expression here: it stays until the next user turn so
      // the avatar does not go blank the instant TTS finishes.
      if (queueRef.current.peekNext().kind !== "wait") {
        queueMicrotask(() => processQueueRef.current());
      }
    }
  }, [playAudioChunk]);

  const processQueueRef = useRef(processQueue);
  useEffect(() => {
    processQueueRef.current = processQueue;
  }, [processQueue]);

  const processAcceptedMutation = useCallback((result: "accepted" | "ignored") => {
    if (result === "accepted") processQueueRef.current();
    return result;
  }, []);

  const beginRequest = useCallback((requestId: string) => {
    stopCurrentAudio(true);
    queueRef.current.begin(requestId);
    setSpeaking(false);
    setSpeakingSentence(null);
    setSpeechSessionActive(true);
    processQueueRef.current();
  }, [stopCurrentAudio]);

  const addSentence = useCallback((requestId: string, task: SentenceTask) => {
    return processAcceptedMutation(queueRef.current.addSentence(requestId, task));
  }, [processAcceptedMutation]);

  const addAudio = useCallback((
    requestId: string,
    index: number,
    audio: string,
    engine: AudioEngine = "remote",
  ) => {
    return processAcceptedMutation(queueRef.current.addAudio(requestId, index, audio, engine));
  }, [processAcceptedMutation]);

  const failAudio = useCallback((requestId: string, index: number) => {
    return processAcceptedMutation(queueRef.current.failAudio(requestId, index));
  }, [processAcceptedMutation]);

  const markTextDone = useCallback((requestId: string) => {
    return processAcceptedMutation(queueRef.current.markTextDone(requestId));
  }, [processAcceptedMutation]);

  const failRequest = useCallback((requestId: string) => {
    const result = processAcceptedMutation(queueRef.current.failPendingAndMarkDone(requestId));
    if (result === "accepted") {
      setSpeechSessionActive(false);
    }
    return result;
  }, [processAcceptedMutation]);

  const clearQueue = useCallback(() => {
    stopCurrentAudio();
    queueRef.current.clear();
    setSpeaking(false);
    setSpeakingSentence(null);
    setSpeechSessionActive(false);
    onExpressionChangeRef.current?.(neutralExpressionRef.current);
  }, [stopCurrentAudio]);

  useEffect(() => () => {
    stopCurrentAudio(true);
    queueRef.current.clear();
  }, [stopCurrentAudio]);

  const setOnExpressionChange = useCallback((cb: (expr: string) => void) => {
    onExpressionChangeRef.current = cb;
  }, []);

  const setOnAudioDone = useCallback((cb: (requestId: string) => void) => {
    onAudioDoneRef.current = cb;
  }, []);

  const setNeutralExpression = useCallback((expr: string) => {
    neutralExpressionRef.current = expr;
  }, []);

  return {
    speaking,
    speakingSentence,
    speechSessionActive,
    beginRequest,
    addSentence,
    addAudio,
    failAudio,
    markTextDone,
    failRequest,
    clearQueue,
    getAudioLevels,
    setOnExpressionChange,
    setOnAudioDone,
    setNeutralExpression,
  };
}
