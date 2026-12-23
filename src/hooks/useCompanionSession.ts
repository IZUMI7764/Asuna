import { useCallback, useEffect, useRef } from "react";
import { listen } from "@tauri-apps/api/event";
import { getChatHistory, clearChat } from "../api/tauri";
import { sessionMessagesToChat } from "../lib/sessionHistory";
import { useChat } from "./useChat";
import { unlockAudioPlayback, useAudioQueue } from "./useAudioQueue";
import { useVoice } from "./useVoice";

/** Owns conversation history, chat/voice actions, and the speech event pipeline. */
export function useCompanionSession({
  selectedCharId,
  expressionsConfigured,
  agentReady,
  openSettings,
  setCurrentExpression,
  onStageNotice,
  quietAudio = false,
}: {
  selectedCharId: string;
  expressionsConfigured: boolean | null;
  agentReady: boolean;
  openSettings: () => void;
  setCurrentExpression: (expression: string) => void;
  onStageNotice?: (message: string, expression?: string) => void;
  quietAudio?: boolean;
}) {
  const historyGenerationRef = useRef(0);
  const {
    setMessages,
    appendAssistantMessage,
    timeline,
    isStreaming,
    streamingText,
    send,
    setOnSentence,
    setOnAudio,
    setOnAudioFailed,
    setOnDone,
    setOnError,
    toolCalls,
    handleConfirm,
    cancel,
    error: chatError,
    clearError: clearChatError,
  } = useChat();
  const {
    listening,
    startListening,
    stopListening,
    error: voiceError,
    clearError: clearVoiceError,
    needsWhisperDownload,
    downloadProgress,
    downloading,
    downloadWhisper,
  } = useVoice();
  const {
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
    setNeutralExpression,
  } = useAudioQueue();

  const loadHistory = useCallback(
    async (characterId: string) => {
      const generation = ++historyGenerationRef.current;
      try {
        const history = await getChatHistory(characterId);
        if (generation !== historyGenerationRef.current) return;
        setMessages(sessionMessagesToChat(history));
      } catch (err) {
        console.error("History load error:", err);
      }
    },
    [setMessages]
  );

  const clearMessages = useCallback(
    async (characterId?: string) => {
      if (characterId) {
        await clearChat(characterId).catch(console.error);
      }
      setMessages([]);
    },
    [setMessages]
  );

  // Wire audio queue events to model
  useEffect(() => {
    setOnExpressionChange((expr: string) => {
      setCurrentExpression(expr);
    });
  }, [setOnExpressionChange, setCurrentExpression]);

  // Wire chat sentence events to audio queue with reactive micro-expressions (4.3 & 4.4)
  useEffect(() => {
    setOnSentence((payload) => {
      const lower = payload.text.toLowerCase();
      let expr = payload.expression;
      if (!expr || expr === "neutral") {
        if (lower.includes("blush") || lower.includes("cute") || lower.includes("sweet") || lower.includes("love")) {
          expr = "blush";
        } else if (lower.includes("heh") || lower.includes("smirk") || lower.includes("teas")) {
          expr = "smirk";
        } else if (lower.includes("done!") || lower.includes("opened") || lower.includes("launched") || lower.includes("sent ")) {
          expr = "happy";
        } else if (lower.includes("izumi")) {
          expr = "happy";
        } else if (lower.includes("sleep") || lower.includes("yawn") || lower.includes("tired")) {
          expr = "sleepy";
        }
      }
      addSentence(payload.request_id, { ...payload, expression: expr });
    });
    setOnAudio((payload) => {
      addAudio(
        payload.request_id,
        payload.index,
        payload.data,
        payload.engine === "system" ? "system" : "remote",
      );
    });
    setOnAudioFailed((payload) => {
      failAudio(payload.request_id, payload.index);
    });
    setOnDone((payload) => {
      markTextDone(payload.request_id);
    });
    setOnError((requestId) => {
      if (failRequest(requestId) === "accepted") clearQueue();
    });
  }, [
    setOnSentence,
    setOnAudio,
    setOnAudioFailed,
    setOnDone,
    setOnError,
    addSentence,
    addAudio,
    failAudio,
    markTextDone,
    failRequest,
    clearQueue,
  ]);

  const handleSend = useCallback(
    async (text: string) => {
      if (!selectedCharId || !expressionsConfigured) return;
      if (!agentReady) {
        openSettings();
        return;
      }
      unlockAudioPlayback();
      const requestId = crypto.randomUUID();
      beginRequest(requestId);
      await send(selectedCharId, text, requestId);
    },
    [selectedCharId, expressionsConfigured, agentReady, send, beginRequest, openSettings]
  );

  useEffect(() => {
    const unlock = () => unlockAudioPlayback();
    document.addEventListener("pointerdown", unlock, { once: true });
    document.addEventListener("keydown", unlock, { once: true });
    return () => {
      document.removeEventListener("pointerdown", unlock);
      document.removeEventListener("keydown", unlock);
    };
  }, []);

  useEffect(() => {
    if (!selectedCharId) return;
    const generation = ++historyGenerationRef.current;
    setMessages([]);
    void (async () => {
      try {
        const history = await getChatHistory(selectedCharId);
        if (generation !== historyGenerationRef.current) return;
        setMessages(sessionMessagesToChat(history));
      } catch (err) {
        console.error("History load error:", err);
      }
    })();
  }, [selectedCharId, setMessages]);

  // Reload chat history when switching from mini mode back to full mode
  useEffect(() => {
    const unlisten = listen<{ mode: string }>("app:mode-changed", (event) => {
      if (event.payload.mode === "full" && selectedCharId) {
        loadHistory(selectedCharId);
      }
    });
    return () => { unlisten.then((fn) => fn()); };
  }, [selectedCharId, loadHistory]);

  const isStreamingRef = useRef(isStreaming);
  const quietAudioRef = useRef(quietAudio);
  const onStageNoticeRef = useRef(onStageNotice);
  useEffect(() => { isStreamingRef.current = isStreaming; }, [isStreaming]);
  useEffect(() => { quietAudioRef.current = quietAudio; }, [quietAudio]);
  useEffect(() => { onStageNoticeRef.current = onStageNotice; }, [onStageNotice]);

  // Proactive idle & welcome-back awareness notices
  useEffect(() => {
    const unlisten = listen<{ kind: string; message: string; expression: string }>(
      "asuna:proactive",
      (event) => {
        if (isStreamingRef.current) return;
        const { expression, message } = event.payload;
        if (expression) setCurrentExpression(expression);
        if (message && selectedCharId) {
          appendAssistantMessage(message, expression || "happy");
          onStageNoticeRef.current?.(message, expression || "happy");
          if (!quietAudioRef.current) {
            const id = `proactive-${Date.now()}`;
            addSentence(id, {
              index: 0,
              text: message,
              expression: expression || "happy",
            });
            markTextDone(id);
          }
        }
      },
    );
    return () => { unlisten.then((fn) => fn()); };
  }, [selectedCharId, setCurrentExpression, appendAssistantMessage, addSentence, markTextDone]);

  // Sandboxed playful mischief protocol alerts
  useEffect(() => {
    const unlisten = listen<{ title: string; message: string; expression: string }>(
      "asuna:mischief",
      (event) => {
        if (isStreamingRef.current) return;
        const { expression, message } = event.payload;
        if (expression) setCurrentExpression(expression);
        if (message && selectedCharId) {
          appendAssistantMessage(message, expression || "smirk");
          onStageNoticeRef.current?.(message, expression || "smirk");
          if (!quietAudioRef.current) {
            const id = `mischief-${Date.now()}`;
            addSentence(id, {
              index: 0,
              text: message,
              expression: expression || "smirk",
            });
            markTextDone(id);
          }
        }
      },
    );
    return () => { unlisten.then((fn) => fn()); };
  }, [selectedCharId, setCurrentExpression, appendAssistantMessage, addSentence, markTextDone]);

  const pendingToolConfirm = toolCalls.find((tc) => tc.status === "awaiting_confirmation") ?? null;

  const handleMicToggle = useCallback(() => {
    if (listening) {
      stopListening();
    } else {
      // 8.1 Barge-In Support: immediately stop speaking when user starts talking
      if (speaking || speechSessionActive) {
        clearQueue();
      }
      startListening((transcript) => {
        handleSend(transcript);
      });
    }
  }, [listening, speaking, speechSessionActive, clearQueue, startListening, stopListening, handleSend]);

  const replayVoice = useCallback(
    (text: string, expression = "neutral") => {
      unlockAudioPlayback();
      const id = `replay-${Date.now()}`;
      addSentence(id, { index: 0, text, expression });
      markTextDone(id);
    },
    [addSentence, markTextDone],
  );

  return { setMessages, timeline, isStreaming, streamingText, toolCalls, handleConfirm, cancel,
    chatError, clearChatError, listening, voiceError, clearVoiceError, needsWhisperDownload,
    downloadProgress, downloading, downloadWhisper, speaking, speakingSentence, speechSessionActive,
    clearQueue, getAudioLevels, setNeutralExpression, loadHistory, clearMessages,
    handleSend, handleMicToggle, pendingToolConfirm, replayVoice };
}
