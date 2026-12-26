import { useState, useEffect, useCallback, useRef, useMemo, lazy, Suspense, memo } from "react";
import { listen } from "@tauri-apps/api/event";
import { isMobilePlatform } from "./lib/platform";
import type { ChoreographyMode, Live2DCatalog, Live2DController } from "./lib/live2dCatalog";
import { setCompanionLive2DModel } from "./lib/live2dModels";
import { motion3JsonToLive2DClip, type Motion3Json } from "./lib/live2dClipEngine";
import { ChatPanel } from "./components/ChatPanel";
import { HistoryDrawer } from "./components/chat/HistoryDrawer";
import { FloatingChatInput } from "./components/chat/FloatingChatInput";
import { Sidebar } from "./components/shell/Sidebar";
import { Button, Dots, Mascot, Notice, Pill } from "./components/ui";
import { AddCharacterModal } from "./components/AddCharacterModal";
import { CharacterSelect } from "./components/CharacterSelect";
import { Onboarding } from "./components/Onboarding";
import { Settings } from "./components/Settings";
import { UpdateBanner } from "./components/UpdateBanner";
import { MiniWidget } from "./components/MiniWidget";
import { FreeroamPet } from "./components/FreeroamPet";
import { StageEmptyState } from "./components/stage/StageEmptyState";
import { SubtitleBar } from "./components/stage/SubtitleBar";
import { TodayPill } from "./components/stage/TodayPill";
import { FocusTimerPill } from "./components/stage/FocusTimerPill";
import { VibePopover, type StageModesState } from "./components/stage/VibePopover";
import { BondPanel } from "./components/stage/BondPanel";
import { KeyboardCheatsheet } from "./components/stage/KeyboardCheatsheet";
import { CommandPalette, type CommandPaletteItem } from "./components/ui/CommandPalette";
import { applyAppTheme, getAllThemes } from "./lib/appThemes";
import { Live2DStudioDrawer } from "./components/stage/Live2DStudioDrawer";
import { ambientAudioEngine, loadAmbientSoundSettings } from "./lib/ambientAudio";
import { WhisperDownloadCard } from "./components/voice/WhisperDownloadCard";
import { cleanCompanionDisplayText } from "./hooks/useChat";
import { registerOverlayPromptHandler, reportOverlayState } from "./lib/androidVoice";
import { useCompanionSession } from "./hooks/useCompanionSession";
import { useGlobalShortcuts } from "./hooks/useGlobalShortcuts";
import { useVoiceWakeup } from "./hooks/useVoiceWakeup";
import { useWindow } from "./hooks/useWindow";
import type { PetMotionState } from "./lib/companionActions";
import {
  getCircadianPreset,
  loadCircadianEnabled,
  loadMoodRimEnabled,
} from "./lib/circadianBackdrop";
import { resolveMoodPalette } from "./lib/moodTheme";
import { applySavedAppTheme } from "./lib/appThemes";
import { applyMoodTheme } from "./lib/moodTheme";
import {
  getConfig,
  getAgentSetupStatus,
  setActiveCharacter,
  setAlwaysOnTop as setAlwaysOnTopApi,
  deleteCharacter,
  listCharacters,
  listModels,
  getExpressions,
  getModelExpressions,
  resolveAssetUrl,
  resolveLive2DModelUrl,
  bodyGetWardrobe,
  bodySetOutfit,
  getMemorySnapshot,
  heartGetStatus,
  heartSetCareMode,
  heartSetSharedSilence,
  mediaPlaySong,
  momentsEndWatch,
  momentsGetStatus,
  momentsSetFocusBuddy,
  momentsStartWatch,
  setWatchAlongEnabled,
  soulGetStatus,
  soulPrivacyLock,
  type OutfitPreset,
} from "./api/tauri";
import { DEFAULT_AVATAR_ZOOM, zoomForFraming } from "./lib/vrmCursorZoom";
import {
  COMPANION_ACTIONS,
  getTouchReaction,
  type CompanionActionId,
} from "./lib/companionActions";
import type { AppConfig, Character, ModelInfo } from "./types";

const Live2DCanvas = lazy(() =>
  import("./components/Live2DCanvas").then((m) => ({ default: m.Live2DCanvas }))
);
const VRMCanvas = lazy(() =>
  import("./components/VRMCanvas").then((m) => ({ default: m.VRMCanvas }))
);

type AvatarStageProps = {
  modelType: "vrm" | "live2d";
  selectedCharId: string;
  modelPath: string | null;
  canvasProps: {
    modelPath: string | null;
    studioSourcePath?: string | null;
    expression: string;
    speaking: boolean;
    userTyping: boolean;
    listening?: boolean;
    thinking?: boolean;
    uiMode: "full" | "mini";
    background: string;
    zoom: number;
    framing: "full" | "half";
    viewResetTick?: number;
    onZoomChange: (zoom: number) => void;
    onBackgroundChange: (bg: string) => void;
    onFramingChange: (framing: "full" | "half") => void;
    onControllerReady?: (ctrl: Live2DController | null) => void;
    onCatalogReady?: (catalog: Live2DCatalog | null) => void;
    onLoadError?: (message: string) => void;
    getAudioLevels: () => { volume: number; mouthOpen: number; mouthForm: number };
  };
  animations?: import("./types").AnimationInfo[];
  modelMapping: import("./types").ModelMapping | null;
};

const AvatarStage = memo(function AvatarStage({
  modelType,
  selectedCharId,
  canvasProps,
  animations,
  modelMapping,
}: AvatarStageProps) {
  return (
    <Suspense
      fallback={
        <div className="flex h-full w-full items-center justify-center text-sm text-ink-3">
          Loading model...
        </div>
      }
    >
      {modelType === "vrm" ? (
        <VRMCanvas key={`vrm-${selectedCharId}`} {...canvasProps} animations={animations} />
      ) : (
        <Live2DCanvas
          key={`l2d-${selectedCharId}`}
          {...canvasProps}
          modelMapping={modelMapping}
        />
      )}
    </Suspense>
  );
});


function devAvatarPreview(): "haru" | "utsuwa" | null {
  if (!import.meta.env.DEV) return null;
  const value = new URLSearchParams(window.location.search).get("avatar");
  if (value === "haru" || value === "utsuwa") return value;
  return null;
}

function App() {
  const avatarPreview = useMemo(() => devAvatarPreview(), []);
  const { isMiniMode, isFreeroamMode, miniCharacterId, toggleMini, toggleFreeroam } = useWindow();

  // Refs for global shortcut callbacks (so they always see latest state)
  const selectedCharIdRef = useRef("");

  const [characters, setCharacters] = useState<Character[]>([]);
  const [models, setModels] = useState<ModelInfo[]>([]);
  const [selectedCharId, setSelectedCharId] = useState("");
  selectedCharIdRef.current = selectedCharId;
  const [charSelectOpen, setCharSelectOpen] = useState(false);
  const [addCharacterOpen, setAddCharacterOpen] = useState(false);
  const [paletteOpen, setPaletteOpen] = useState(false);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setPaletteOpen((open) => !open);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
  const [currentExpression, setCurrentExpression] = useState("neutral");
  const dragDepthRef = useRef(0);
  const [dragOverlayOpen, setDragOverlayOpen] = useState(false);
  const [circadianEnabled, setCircadianEnabled] = useState<boolean>(() => loadCircadianEnabled());
  const [moodRimEnabled, setMoodRimEnabled] = useState<boolean>(() => loadMoodRimEnabled());
  const [circadianPreset, setCircadianPreset] = useState(() => getCircadianPreset());
  useEffect(() => {
    const syncLighting = () => {
      setCircadianEnabled(loadCircadianEnabled());
      setMoodRimEnabled(loadMoodRimEnabled());
    };
    window.addEventListener("asuna:stage-lighting-change", syncLighting);
    const tid = window.setInterval(() => {
      setCircadianPreset(getCircadianPreset());
    }, 5 * 60 * 1000);
    return () => {
      window.removeEventListener("asuna:stage-lighting-change", syncLighting);
      window.clearInterval(tid);
    };
  }, []);
  const moodPalette = useMemo(() => resolveMoodPalette(currentExpression), [currentExpression]);
  const [petMotion, setPetMotion] = useState<PetMotionState>({
    walking: false,
    facing: "right",
    sleeping: false,
    speed: 0,
  });
  useEffect(() => {
    applySavedAppTheme();
  }, []);
  useEffect(() => {
    const active = document.documentElement.dataset.asunaTheme;
    if (!active || active === "soft-daylight") {
      applyMoodTheme(currentExpression);
    }
  }, [currentExpression]);
  const [background, setBackground] = useState("transparent");
  const [zoom, setZoom] = useState(DEFAULT_AVATAR_ZOOM);
  const [viewResetTick, setViewResetTick] = useState(0);
  const resetAvatarView = useCallback(() => {
    setZoom(DEFAULT_AVATAR_ZOOM);
    setViewResetTick((tick) => tick + 1);
  }, []);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [historyOpen, setHistoryOpen] = useState(false);
  const [expressionsConfigured, setExpressionsConfigured] = useState<boolean | null>(null);
  const [onboardingComplete, setOnboardingComplete] = useState<boolean | null>(null);
  const [userTyping, setUserTyping] = useState(false);
  const [agentReady, setAgentReady] = useState(true);
  const [alwaysOnTop, setAlwaysOnTop] = useState(false);
  const [voiceWakeup, setVoiceWakeup] = useState(false);
  const [actionsMenuOpen, setActionsMenuOpen] = useState(false);
  const [vibeMenuOpen, setVibeMenuOpen] = useState(false);
  const [vibeBusyKey, setVibeBusyKey] = useState<string | null>(null);
  const [stageModes, setStageModes] = useState<StageModesState>({
    sharedSilence: false,
    careMode: false,
    focusBuddy: false,
    watchAlong: false,
    privacyLocked: false,
  });
  const [outfits, setOutfits] = useState<OutfitPreset[]>([]);
  const [activeOutfitId, setActiveOutfitId] = useState("casual_day");
  const [autoOutfit, setAutoOutfit] = useState(true);
  const [stageMoodLabel, setStageMoodLabel] = useState<string | null>(null);
  const [secondsSinceLastTalk, setSecondsSinceLastTalk] = useState<number | null>(null);
  const [activeAction, setActiveAction] = useState<CompanionActionId>("idle");
  const [stageReaction, setStageReaction] = useState<string | null>(null);
  const [cheatsheetOpen, setCheatsheetOpen] = useState(false);
  const [studioOpen, setStudioOpen] = useState(false);
  const [debugHudEnabled, setDebugHudEnabled] = useState(false);
  const [live2dCatalog, setLive2dCatalog] = useState<Live2DCatalog | null>(null);
  const [choreographyMode, setChoreographyMode] = useState<ChoreographyMode>("auto");
  const [unlockedMove, setUnlockedMove] = useState<{ name: string; json: Motion3Json } | null>(null);
  const pokeRef = useRef<{ zone: string; count: number; lastMs: number }>({ zone: "", count: 0, lastMs: 0 });
  const stageStrokeRef = useRef<{ startX: number; startY: number; startMs: number; relY: number } | null>(null);
  const live2dCtrlRef = useRef<Live2DController | null>(null);
  const handleLive2DControllerReady = useCallback((ctrl: Live2DController | null) => {
    live2dCtrlRef.current = ctrl;
  }, []);
  const lastWorkingLive2DRef = useRef<{ companionId: string; modelId: string } | null>(null);
  const rollingBackModelRef = useRef(false);
  const handleLive2DCatalogReady = useCallback((cat: Live2DCatalog | null) => {
    setLive2dCatalog(cat);
    const curChar = characters.find((c) => c.id === selectedCharIdRef.current);
    if (cat && curChar?.live2d_model) {
      lastWorkingLive2DRef.current = {
        companionId: curChar.id,
        modelId: curChar.live2d_model,
      };
      rollingBackModelRef.current = false;
    }
  }, [characters]);
  const handleLive2DLoadError = useCallback((message: string) => {
    const prev = lastWorkingLive2DRef.current;
    const cid = selectedCharIdRef.current;
    if (!cid || rollingBackModelRef.current) return;
    const fallbackModel = prev && prev.companionId === cid ? prev.modelId : "haru";
    const curChar = characters.find((c) => c.id === cid);
    if (!curChar?.live2d_model || curChar.live2d_model === fallbackModel) return;
    rollingBackModelRef.current = true;
    setStageReaction(`Failed to load model (${message}). Reverted to ${fallbackModel}.`);
    window.setTimeout(() => setStageReaction(null), 4500);
    void setCompanionLive2DModel(cid, fallbackModel).catch(() => {
      rollingBackModelRef.current = false;
    });
  }, [characters]);
  const handleChoreographyModeChange = useCallback((mode: ChoreographyMode) => {
    setChoreographyMode(mode);
    live2dCtrlRef.current?.setChoreographyMode(mode);
  }, []);

  // 2.5 Wire live backend `asuna:body-reaction` gestures & expressions
  useEffect(() => {
    const unlisten = listen<{ gesture?: string; expression?: string; message?: string; duration_ms?: number }>(
      "asuna:body-reaction",
      (event) => {
        const { gesture, expression, message, duration_ms } = event.payload || {};
        if (expression) setCurrentExpression(expression);
        if (gesture) live2dCtrlRef.current?.playGesture(gesture);
        if (message) {
          setStageReaction(message);
          window.setTimeout(() => setStageReaction(null), duration_ms ?? 3500);
        }
      },
    );
    return () => {
      void unlisten.then((fn) => fn());
    };
  }, []);

  // 3.1 + POLISH-2: Buffer AI `asuna:avatar-command` by (request_id, sentence_index)
  // and flush right when that sentence begins speaking (or after a short fallback if muted).
  useEffect(() => {
    type AvatarCmd = {
      request_id: string;
      sentence_index: number;
      kind: "motion" | "gesture" | "param" | "toggle" | "part";
      target: string;
      value?: number | null;
      index?: number | null;
      blend_ms?: number | null;
    };
    const pending = new Map<string, AvatarCmd[]>();
    const timers = new Map<string, number>();
    const seenSentenceStart = new Set<string>();

    const execCmd = (cmd: AvatarCmd) => {
      const ctrl = live2dCtrlRef.current;
      if (!ctrl) return;
      const { kind, target, value, index, blend_ms } = cmd;
      if (kind === "gesture") ctrl.playGesture(target);
      else if (kind === "motion") ctrl.playMotion(target, index ?? undefined, 2);
      else if (kind === "toggle") ctrl.toggleProp(target, (value ?? 1) >= 0.5, blend_ms ?? 220);
      else if (kind === "param") ctrl.setParameter(target, value ?? 0, blend_ms ?? 200);
      else if (kind === "part") ctrl.setPartOpacity(target, value ?? 1, blend_ms ?? 200);
    };

    const flushKey = (key: string) => {
      const list = pending.get(key);
      if (!list) return;
      pending.delete(key);
      for (const cmd of list) execCmd(cmd);
    };

    const onSentenceStart = (e: Event) => {
      const detail = (e as CustomEvent<{ requestId: string; index: number }>).detail;
      if (!detail) return;
      const key = `${detail.requestId}:${detail.index}`;
      seenSentenceStart.add(detail.requestId);
      if (seenSentenceStart.size > 64) {
        const oldest = seenSentenceStart.values().next().value;
        if (oldest !== undefined) seenSentenceStart.delete(oldest);
      }
      const tid = timers.get(key);
      if (tid !== undefined) {
        window.clearTimeout(tid);
        timers.delete(key);
      }
      flushKey(key);
    };
    window.addEventListener("asuna:sentence-start", onSentenceStart);

    const unlistenCmd = listen<AvatarCmd>("asuna:avatar-command", (event) => {
      const cmd = event.payload;
      const key = `${cmd.request_id}:${cmd.sentence_index}`;
      const list = pending.get(key) ?? [];
      list.push(cmd);
      pending.set(key, list);
      // Fallback flush only if TTS/quiet mode hasn't fired any `asuna:sentence-start` for this request
      if (!seenSentenceStart.has(cmd.request_id) && !timers.has(key)) {
        const tid = window.setTimeout(() => {
          timers.delete(key);
          if (!seenSentenceStart.has(cmd.request_id)) flushKey(key);
        }, 900);
        timers.set(key, tid);
      }
    });

    const unlistenCustom = listen<{ name: string; json: Motion3Json }>(
      "asuna:custom-motion-created",
      (event) => {
        const ctrl = live2dCtrlRef.current;
        if (!event.payload?.json) return;
        const { name, json } = event.payload;
        if (ctrl) {
          ctrl.registerCustomMotion("Custom", name, json);
          ctrl.playClip(motion3JsonToLive2DClip(name, json, "additive"), { loop: false, speed: 1 });
        }
        setUnlockedMove({ name, json });
      },
    );

    // 5.5 Apply wardrobe outfit Live2D param/part overrides
    const unlistenOutfit = listen<{
      live2d_params?: Record<string, number>;
      live2d_parts?: Record<string, number>;
    }>("asuna:outfit-changed", (event) => {
      const ctrl = live2dCtrlRef.current;
      if (!ctrl || !event.payload) return;
      for (const [id, val] of Object.entries(event.payload.live2d_params ?? {})) {
        ctrl.setParameter(id, val, 260);
      }
      for (const [id, op] of Object.entries(event.payload.live2d_parts ?? {})) {
        ctrl.setPartOpacity(id, op, 260);
      }
    });

    return () => {
      window.removeEventListener("asuna:sentence-start", onSentenceStart);
      for (const tid of timers.values()) window.clearTimeout(tid);
      timers.clear();
      seenSentenceStart.clear();
      pending.clear();
      void unlistenCmd.then((fn) => fn());
      void unlistenCustom.then((fn) => fn());
      void unlistenOutfit.then((fn) => fn());
    };
  }, []);
  const [patParticles, setPatParticles] = useState<Array<{ id: number; x: number; y: number; glyph: string }>>([]);
  const stageReactionTimerRef = useRef<number | null>(null);
  const stageTapRef = useRef<{ x: number; y: number } | null>(null);

  const refreshStageModes = useCallback(() => {
    soulGetStatus()
      .then((s) => setStageModes((m) => ({ ...m, privacyLocked: Boolean(s.privacy_locked) })))
      .catch(() => {});
    heartGetStatus()
      .then((h) =>
        setStageModes((m) => ({
          ...m,
          sharedSilence: Boolean(h.shared_silence),
          careMode: Boolean(h.care_mode),
        })),
      )
      .catch(() => {});
    momentsGetStatus()
      .then((ms) => {
        const activeWatch = ms.active_watch as { active?: boolean } | null | undefined;
        const active = Boolean(activeWatch?.active);
        void setWatchAlongEnabled(active).catch(() => {});
        setStageModes((m) => ({
          ...m,
          focusBuddy: Boolean(ms.focus_buddy_active),
          watchAlong: active,
        }));
      })
      .catch(() => {});
    bodyGetWardrobe()
      .then((w) => {
        setOutfits(w.outfits || []);
        setActiveOutfitId(w.active?.id || "casual_day");
        setAutoOutfit(Boolean(w.auto_outfit));
      })
      .catch(() => {});
  }, []);

  useEffect(() => {
    refreshStageModes();
    const handler = () => refreshStageModes();
    window.addEventListener("asuna:modes-changed", handler);
    return () => window.removeEventListener("asuna:modes-changed", handler);
  }, [refreshStageModes]);

  useEffect(() => {
    if (!selectedCharId) return;
    getMemorySnapshot(selectedCharId)
      .then((snap) => {
        setStageMoodLabel(snap.bond?.mood?.name ?? null);
        setSecondsSinceLastTalk(snap.bond?.seconds_since_last_talk ?? null);
      })
      .catch(() => {});
  }, [selectedCharId]);

  const handleToggleStageMode = useCallback(
    async (key: keyof StageModesState, next: boolean) => {
      setVibeBusyKey(key);
      try {
        if (key === "sharedSilence") {
          const val = await heartSetSharedSilence(next);
          setStageModes((m) => ({ ...m, sharedSilence: val }));
        } else if (key === "careMode") {
          const val = await heartSetCareMode(next, next ? "enabled from stage" : undefined);
          setStageModes((m) => ({ ...m, careMode: val }));
        } else if (key === "focusBuddy") {
          const val = await momentsSetFocusBuddy(next);
          setStageModes((m) => ({ ...m, focusBuddy: val }));
        } else if (key === "watchAlong") {
          if (next) {
            await momentsStartWatch("Current watch session");
          } else {
            await momentsEndWatch();
          }
          await setWatchAlongEnabled(next);
          setStageModes((m) => ({ ...m, watchAlong: next }));
        } else if (key === "privacyLocked") {
          const val = await soulPrivacyLock(next);
          setStageModes((m) => ({ ...m, privacyLocked: val }));
        }
        window.dispatchEvent(new Event("asuna:modes-changed"));
      } finally {
        setVibeBusyKey(null);
      }
    },
    [],
  );

  const handleSelectOutfit = useCallback(
    async (outfitId: string) => {
      setVibeBusyKey(`outfit:${outfitId}`);
      try {
        await bodySetOutfit(outfitId, autoOutfit);
        setActiveOutfitId(outfitId);
        window.dispatchEvent(new Event("asuna:modes-changed"));
      } finally {
        setVibeBusyKey(null);
      }
    },
    [autoOutfit],
  );

  const showStageReaction = useCallback((text: string, durationMs = 4000) => {
    setStageReaction(text);
    if (stageReactionTimerRef.current !== null) {
      window.clearTimeout(stageReactionTimerRef.current);
    }
    if (durationMs > 0) {
      stageReactionTimerRef.current = window.setTimeout(() => {
        setStageReaction(null);
      }, durationMs);
    }
  }, []);

  const handleStageNotice = useCallback(
    (message: string) => {
      showStageReaction(message, 7000);
    },
    [showStageReaction],
  );

  const openSettings = useCallback(() => setSettingsOpen(true), []);
  const { setMessages, timeline, isStreaming, streamingText, toolCalls, handleConfirm, cancel,
    chatError, clearChatError, listening, voiceError, clearVoiceError, needsWhisperDownload,
    downloadProgress, downloading, downloadWhisper, speaking, speakingSentence, speechSessionActive,
    clearQueue, getAudioLevels, setNeutralExpression, loadHistory, clearMessages,
    handleSend, handleMicToggle, pendingToolConfirm, replayVoice } = useCompanionSession({
      selectedCharId,
      expressionsConfigured,
      agentReady,
      openSettings,
      setCurrentExpression,
      onStageNotice: handleStageNotice,
      quietAudio: stageModes.sharedSilence || stageModes.watchAlong,
    });
  useEffect(() => {
    ambientAudioEngine.setDucked(speaking || listening);
  }, [speaking, listening]);

  // 5.1 Barge-in micro-impulse when user triggers mic while Asuna is mid-sentence
  const prevListeningRef = useRef(false);
  useEffect(() => {
    if (!prevListeningRef.current && listening && speaking) {
      live2dCtrlRef.current?.triggerImpulse("jolt");
    }
    prevListeningRef.current = listening;
  }, [listening, speaking]);

  useEffect(() => {
    const startAmbient = () => ambientAudioEngine.apply(loadAmbientSoundSettings());
    window.addEventListener("pointerdown", startAmbient, { once: true });
    const onAmbientChanged = () => ambientAudioEngine.apply(loadAmbientSoundSettings());
    window.addEventListener("asuna:ambient-changed", onAmbientChanged);
    return () => {
      window.removeEventListener("pointerdown", startAmbient);
      window.removeEventListener("asuna:ambient-changed", onAmbientChanged);
    };
  }, []);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const tag = (e.target as HTMLElement | null)?.tagName?.toLowerCase();
      const inInput = tag === "input" || tag === "textarea";
      if ((e.ctrlKey && e.key === "/") || (!inInput && !e.ctrlKey && !e.altKey && !e.metaKey && e.key === "?")) {
        e.preventDefault();
        setCheatsheetOpen((o) => !o);
      } else if (e.key === "Escape" && cheatsheetOpen) {
        setCheatsheetOpen(false);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [cheatsheetOpen]);

  const { miniComposerTrigger, fullChatInputRef } = useGlobalShortcuts({
    isMiniMode, selectedCharId, toggleMini, onMicToggle: handleMicToggle,
  });

  const handleDeleteCharacter = useCallback(
    async (id: string) => {
      await deleteCharacter(id);
      const list = await listCharacters();
      setCharacters(list);
      if (selectedCharId === id) {
        const nextId = list[0]?.id ?? "";
        setSelectedCharId(nextId);
        if (nextId) {
          await setActiveCharacter(nextId).catch(() => {});
          loadHistory(nextId);
        }
      }
    },
    [selectedCharId, loadHistory],
  );

  const refreshAgentReady = useCallback(async (cfg?: AppConfig) => {
    try {
      const config = cfg ?? (await getConfig());
      if (isMobilePlatform()) {
        setAgentReady(Boolean(config.llm?.api_key?.trim()));
        return;
      }
      const preset = config.agent?.preset || "opencode";
      const status = await getAgentSetupStatus(preset, config.agent?.program);
      setAgentReady(status.agent.ready);
    } catch {
      setAgentReady(false);
    }
  }, []);

  const refreshCharacters = useCallback(async (preferredId?: string) => {
    try {
      const data = await listCharacters();
      const chars = data;
      setCharacters(chars);

      if (preferredId && chars.some((char) => char.id === preferredId)) {
        setSelectedCharId(preferredId);
        return;
      }

      const currentId = selectedCharIdRef.current;
      if (!currentId && chars.length > 0) {
        setSelectedCharId(chars[0].id);
      } else if (currentId && !chars.some((char) => char.id === currentId) && chars.length > 0) {
        setSelectedCharId(chars[0].id);
      }
    } catch (err) {
      console.error("Character list load error:", err);
    }
  }, []);

  useEffect(() => {
    const unlisten = listen<{ companionId?: string; modelId?: string; entryPath?: string }>(
      "asuna:model-changed",
      () => {
        setLive2dCatalog(null);
        void listModels().then((data) => setModels(data)).catch(() => {});
        void refreshCharacters(selectedCharIdRef.current || undefined);
      },
    );
    return () => {
      void unlisten.then((fn) => fn());
    };
  }, [refreshCharacters]);

  useEffect(() => {
    if (avatarPreview) {
      setOnboardingComplete(true);
      setExpressionsConfigured(true);
      const expr = new URLSearchParams(window.location.search).get("expr") || "happy";
      const mapped =
        avatarPreview === "haru"
          ? ({
              happy: "F05",
              angry: "F02",
              sad: "F03",
              surprised: "F06",
              thinking: "F08",
              embarrassed: "F07",
              blush: "F07",
              smirk: "F04",
              excited: "F05",
              scared: "F06",
              disgusted: "F02",
              neutral: "F01",
            }[expr] ?? expr)
          : expr;
      setCurrentExpression(mapped);
    }
  }, [avatarPreview]);

  useEffect(() => {
    refreshCharacters();
    listModels()
      .then((data) => setModels(data))
      .catch(console.error);
  }, [refreshCharacters]);

  useEffect(() => {
    getConfig()
      .then((data) => {
        const complete = !!data.onboarding_complete;
        setOnboardingComplete(complete);
        setAlwaysOnTop(Boolean(data.always_on_top));
        setVoiceWakeup(Boolean(data.voice_wakeup));
        const activeChar = data.active_character ?? "";
        if (miniCharacterId) {
          setSelectedCharId(miniCharacterId);
        } else if (activeChar) {
          setSelectedCharId(activeChar);
        }
        void refreshAgentReady(data);
      })
      .catch((err) => {
        console.error("[App] config load error:", err);
        setOnboardingComplete(avatarPreview ? true : false);
      });
  }, [miniCharacterId, avatarPreview, refreshAgentReady]);

  const selectedChar = useMemo(
    () => characters.find((c) => c.id === selectedCharId),
    [characters, selectedCharId]
  );

  const selectedModel = useMemo<ModelInfo | null>(() => {
    if (avatarPreview === "haru") {
      return {
        id: "haru",
        type: "live2d" as const,
        model_file: "Haru.model3.json",
        path: "models/live2d/haru/Haru.model3.json",
        mapping: null,
      };
    }
    if (avatarPreview === "utsuwa") {
      return {
        id: "utsuwa",
        type: "vrm" as const,
        model_file: "utsuwa.vrm",
        path: "models/vrm/utsuwa/utsuwa.vrm",
        mapping: null,
        animations: [
          { name: "idle", path: "models/vrm/utsuwa/animations/idle.vrma" },
          { name: "talking", path: "models/vrm/utsuwa/animations/talking.vrma" },
        ],
      };
    }
    if (!selectedChar?.live2d_model) return null;
    return models.find((m) => m.id === selectedChar.live2d_model) ?? null;
  }, [avatarPreview, selectedChar, models]);

  const [resolvedModelPath, setResolvedModelPath] = useState<string | null>(null);

  useEffect(() => {
    if (!selectedModel?.path) {
      setResolvedModelPath(null);
      return;
    }

    let cancelled = false;
    const resolvePromise =
      selectedModel.type === "live2d"
        ? resolveLive2DModelUrl(selectedModel.path, selectedModel.id)
        : resolveAssetUrl(selectedModel.path);
    resolvePromise
      .then((url) => {
        if (!cancelled) {
          setResolvedModelPath(url);
        }
      })
      .catch((err) => {
        console.error("[App] Failed to resolve model asset URL:", err);
        if (!cancelled) {
          setResolvedModelPath(null);
        }
      });

    return () => {
      cancelled = true;
    };
  }, [selectedModel?.path, selectedModel?.type, selectedModel?.id]);

  useEffect(() => {
    return () => {
      if (resolvedModelPath?.startsWith("blob:")) {
        URL.revokeObjectURL(resolvedModelPath);
      }
    };
  }, [resolvedModelPath]);

  const modelPath = resolvedModelPath;
  const modelType = selectedModel?.type === "vrm" ? "vrm" : "live2d";
  const modelMapping = selectedModel?.mapping ?? null;

  // Match chat backend: expression files are keyed by character.live2d_model.
  const expressionModelId = selectedChar?.live2d_model || selectedModel?.id || null;

  const refreshExpressionConfiguration = useCallback(async () => {
    if (!expressionModelId) {
      setExpressionsConfigured(true);
      return;
    }

    try {
      const [modelExpressions, mapping] = await Promise.all([
        getModelExpressions(expressionModelId),
        getExpressions(expressionModelId),
      ]);

      const hasModelExpressions = modelExpressions.length > 0;
      const hasMapping = Object.values(mapping).some((value) => value.trim().length > 0);

      setExpressionsConfigured(!hasModelExpressions || hasMapping);
      if (mapping["neutral"]) {
        setNeutralExpression(mapping["neutral"]);
      }
    } catch (err) {
      console.error("Expression configuration load error:", err);
      setExpressionsConfigured(true);
    }
  }, [expressionModelId, setNeutralExpression]);

  // Check if expression mapping is configured for current model
  useEffect(() => {
    refreshExpressionConfiguration();
  }, [refreshExpressionConfiguration]);

  const handleSettingsClose = useCallback(() => {
    setSettingsOpen(false);
    refreshCharacters();
    void refreshAgentReady();
    if (selectedCharId) {
      loadHistory(selectedCharId);
    }
    if (expressionModelId) {
      refreshExpressionConfiguration().catch(console.error);
    }
  }, [
    refreshCharacters,
    selectedCharId,
    loadHistory,
    expressionModelId,
    refreshExpressionConfiguration,
    refreshAgentReady,
  ]);

  const handleTypingChange = useCallback(
    (isTyping: boolean) => {
      setUserTyping(isTyping);
    },
    []
  );

  const handleCharacterChange = useCallback(
    (id: string) => {
      setSelectedCharId(id);
      setMessages([]);
      clearQueue();
      setCurrentExpression("neutral");
      setZoom(DEFAULT_AVATAR_ZOOM);
      setActiveCharacter(id).catch(console.error);
    },
    [setMessages, clearQueue]
  );

  const handleCharacterCreated = useCallback(
    async (characterId: string) => {
      try {
        const data = await listModels();
        setModels(data);
      } catch (err) {
        console.error("Model list load error:", err);
      }
      await refreshCharacters(characterId);
      setMessages([]);
      clearQueue();
      setCurrentExpression("neutral");
      setZoom(DEFAULT_AVATAR_ZOOM);
      setSettingsOpen(false);
      setActiveCharacter(characterId).catch(console.error);
    },
    [refreshCharacters, setMessages, clearQueue]
  );

  const [framing, setFraming] = useState<"full" | "half">("full");
  const handleFramingChange = useCallback((next: "full" | "half") => {
    setFraming(next);
    setZoom(zoomForFraming(next));
    setViewResetTick((tick) => tick + 1);
  }, []);

  const canvasProps = useMemo(
    () => ({
      modelPath,
      studioSourcePath: selectedModel?.path ?? null,
      expression: currentExpression,
      speaking,
      userTyping,
      listening,
      thinking: isStreaming && !speaking,
      petMotion: isFreeroamMode ? petMotion : undefined,
      uiMode: isMiniMode ? "mini" as const : "full" as const,
      background,
      zoom,
      framing,
      viewResetTick,
      onZoomChange: setZoom,
      onBackgroundChange: setBackground,
      onFramingChange: handleFramingChange,
      onControllerReady: handleLive2DControllerReady,
      onCatalogReady: handleLive2DCatalogReady,
      onLoadError: handleLive2DLoadError,
      getAudioLevels,
    }),
    [modelPath, selectedModel?.path, currentExpression, speaking, userTyping, listening, isStreaming, isFreeroamMode, petMotion, isMiniMode, background, zoom, framing, viewResetTick, getAudioLevels, handleFramingChange, handleLive2DCatalogReady, handleLive2DLoadError]
  );

  const avatarCanvas = (
    <AvatarStage
      modelType={modelType}
      selectedCharId={selectedCharId}
      modelPath={modelPath}
      canvasProps={canvasProps}
      animations={selectedModel?.animations}
      modelMapping={modelMapping}
    />
  );

  const charName = selectedChar?.name || "Companion";

  const spokenCaption = useMemo(() => {
    if (speakingSentence?.trim()) {
      return cleanCompanionDisplayText(speakingSentence);
    }
    return null;
  }, [speakingSentence]);

  useVoiceWakeup({
    enabled: voiceWakeup,
    paused: listening || speaking || isStreaming,
    onWakeup: (inlineCommand) => {
      setCurrentExpression("happy");
      if (inlineCommand) {
        void handleSend(inlineCommand);
      } else {
        void handleMicToggle();
      }
    },
  });

  // Connect power-button overlay directly to the in-app chat, tools & Asuna TTS pipeline
  const overlayTurnRef = useRef<{ active: boolean; sawBusy: boolean; lastText: string }>({
    active: false,
    sawBusy: false,
    lastText: "",
  });
  useEffect(() => {
    return registerOverlayPromptHandler((text) => {
      overlayTurnRef.current = { active: true, sawBusy: false, lastText: "" };
      reportOverlayState("Thinking...", "thinking");
      void handleSend(text);
    });
  }, [handleSend]);

  useEffect(() => {
    const st = overlayTurnRef.current;
    if (!st.active) return;
    if (chatError) {
      reportOverlayState(chatError, "idle");
      st.active = false;
      st.sawBusy = false;
      return;
    }
    const cleanReply = cleanCompanionDisplayText(spokenCaption || streamingText || "").trim();
    if (cleanReply) st.lastText = cleanReply;
    if (speaking) {
      st.sawBusy = true;
      reportOverlayState(st.lastText || "Speaking...", "speaking");
    } else if (isStreaming) {
      st.sawBusy = true;
      reportOverlayState(st.lastText || "Thinking...", "thinking");
    } else if (st.sawBusy) {
      reportOverlayState(st.lastText || "Done", "idle");
      st.active = false;
      st.sawBusy = false;
    }
  }, [isStreaming, speaking, spokenCaption, streamingText, chatError]);

  const handleToggleAlwaysOnTop = useCallback(async () => {
    const next = !alwaysOnTop;
    setAlwaysOnTop(next);
    try {
      await setAlwaysOnTopApi(next);
    } catch {
      setAlwaysOnTop(!next);
    }
  }, [alwaysOnTop]);

  // Mini mode: render just the avatar in MiniWidget
  if (isMiniMode) {
    return (
      <MiniWidget
        avatarComponent={avatarCanvas}
        listening={listening}
        speaking={speaking}
        isStreaming={isStreaming}
        speechSessionActive={speechSessionActive}
        caption={spokenCaption}
        captionSpeaker={spokenCaption ? charName : undefined}
        toolCalls={toolCalls}
        onSend={handleSend}
        onMicToggle={handleMicToggle}
        onToolConfirm={handleConfirm}
        onCancel={cancel}
        pendingConfirmation={pendingToolConfirm !== null}
        openComposerTrigger={miniComposerTrigger}
      />
    );
  }

  if (isFreeroamMode) {
    return (
      <FreeroamPet
        avatarComponent={avatarCanvas}
        characterName={charName}
        listening={listening}
        speaking={speaking}
        isStreaming={isStreaming}
        caption={spokenCaption}
        onSend={handleSend}
        onMicToggle={handleMicToggle}
        onExpressionChange={setCurrentExpression}
        onMotionChange={setPetMotion}
      />
    );
  }

  if (onboardingComplete === null) {
    return (
      <div className="flex h-screen items-center justify-center bg-canvas">
        <div className="flex flex-col items-center gap-4">
          <Mascot mood="sleepy" className="h-20 w-20" />
          <Dots tone="accent" />
          <p className="text-sm text-ink-3">Waking up…</p>
        </div>
      </div>
    );
  }

  if (!onboardingComplete) {
    return (
      <Onboarding
        onComplete={() => {
          setOnboardingComplete(true);
          getConfig()
            .then((cfg) => {
              refreshCharacters(cfg.active_character);
            })
            .catch(() => refreshCharacters());
          listModels()
            .then((data) => setModels(data))
            .catch(console.error);
        }}
      />
    );
  }

  const companionStatus = listening
    ? { tone: "peach" as const, label: "Listening" }
    : speaking
      ? { tone: "accent" as const, label: "Speaking" }
      : isStreaming || (speechSessionActive && !speaking)
        ? { tone: "honey" as const, label: "Thinking" }
        : null;

  return (
    <div className="flex h-screen gap-3 bg-canvas p-3 font-sans text-ink">
      {!isMobilePlatform() && <UpdateBanner />}
      {expressionsConfigured && (
        <Sidebar
          historyOpen={historyOpen}
          onHistoryToggle={() => {
            setHistoryOpen((o) => !o);
            setCharSelectOpen(false);
          }}
          onMini={() => toggleMini(selectedCharId)}
          onFreeroam={() => toggleFreeroam(selectedCharId)}
          alwaysOnTop={alwaysOnTop}
          onToggleAlwaysOnTop={() => void handleToggleAlwaysOnTop()}
          onSettings={() => {
            setSettingsOpen((o) => !o);
            setCharSelectOpen(false);
          }}
          settingsOpen={settingsOpen}
          onCharacters={() => {
            setCharSelectOpen((o) => !o);
            setHistoryOpen(false);
          }}
          charSelectOpen={charSelectOpen}
          framing={framing}
          onFramingChange={handleFramingChange}
        />
      )}

      <main className="squircle relative min-h-0 min-w-0 flex-1 overflow-hidden rounded-panel bg-surface shadow-soft">
        {expressionsConfigured === null ? (
          <div className="flex h-full flex-col items-center justify-center gap-4">
            <Mascot mood="sleepy" className="h-20 w-20" />
            <Dots tone="accent" />
            <p className="text-sm text-ink-3">Waking up…</p>
          </div>
        ) : !expressionsConfigured ? (
          <div className="flex h-full flex-col items-center justify-center gap-5 p-8 text-center">
            <Mascot mood="thinking" className="h-20 w-20" />
            <p className="max-w-sm text-sm leading-relaxed text-ink-2">
              Map your companion&apos;s expressions in Settings before you chat.
            </p>
            <Button variant="primary" onClick={() => setSettingsOpen(true)}>
              Open settings
            </Button>
          </div>
        ) : (
          <>
            <div
              className={`absolute inset-0 ${activeAction === "sleep" ? "freeroam-sleep" : ""}`}
              style={{
                background:
                  "radial-gradient(circle at 50% 42%, var(--asuna-mood-glow, transparent) 0%, transparent 62%)",
                transition: "background 1.2s ease",
              }}
              onDragEnter={(e) => {
                if (!e.dataTransfer?.types?.includes("Files")) return;
                dragDepthRef.current += 1;
                setDragOverlayOpen(true);
              }}
              onDragOver={(e) => {
                if (e.dataTransfer?.types?.includes("Files")) e.preventDefault();
              }}
              onDragLeave={() => {
                dragDepthRef.current = Math.max(0, dragDepthRef.current - 1);
                if (dragDepthRef.current === 0) setDragOverlayOpen(false);
              }}
              onDrop={(e) => {
                dragDepthRef.current = 0;
                setDragOverlayOpen(false);
                if (e.dataTransfer?.files?.length) {
                  e.preventDefault();
                  window.dispatchEvent(
                    new CustomEvent("asuna:drop-files", { detail: e.dataTransfer.files }),
                  );
                }
              }}
              onPointerDownCapture={(e) => {
                stageTapRef.current = { x: e.clientX, y: e.clientY };
                const rect = e.currentTarget.getBoundingClientRect();
                const relY = rect.height > 0 ? (e.clientY - rect.top) / rect.height : 0.5;
                stageStrokeRef.current = { startX: e.clientX, startY: e.clientY, startMs: Date.now(), relY };
              }}
              onPointerUpCapture={(e) => {
                const start = stageTapRef.current;
                const stroke = stageStrokeRef.current;
                stageTapRef.current = null;
                stageStrokeRef.current = null;
                if (!start) return;
                const rect = e.currentTarget.getBoundingClientRect();
                const dist = Math.hypot(e.clientX - start.x, e.clientY - start.y);

                // 5.1 Gentle horizontal headpat stroke (>= 400ms drag on head area)
                if (stroke && stroke.relY < 0.3 && Date.now() - stroke.startMs >= 400 && dist > 20) {
                  setActiveAction("idle");
                  setCurrentExpression("blush");
                  live2dCtrlRef.current?.playGesture("headpat_melt");
                  showStageReaction("Mmh... that headpat feels really nice.", 4000);
                  const baseId = Date.now();
                  const px = e.clientX - rect.left;
                  const py = e.clientY - rect.top;
                  setPatParticles((prev) => [
                    ...prev,
                    { id: baseId, x: px - 16, y: py - 6, glyph: "💖" },
                    { id: baseId + 1, x: px, y: py - 18, glyph: "💕" },
                    { id: baseId + 2, x: px + 16, y: py - 6, glyph: "💖" },
                  ]);
                  window.setTimeout(() => {
                    setPatParticles((prev) => prev.filter((p) => p.id < baseId));
                  }, 650);
                  return;
                }

                if (dist > 6) return;
                const relY = rect.height > 0 ? (e.clientY - rect.top) / rect.height : 0.5;
                const reaction = getTouchReaction(relY);

                // 5.1 Rapid 3+ poke detection on face or body within 2s
                const now = Date.now();
                const poke = pokeRef.current;
                if (poke.zone === reaction.zone && now - poke.lastMs < 2000) {
                  poke.count += 1;
                } else {
                  poke.zone = reaction.zone;
                  poke.count = 1;
                }
                poke.lastMs = now;

                if (poke.count >= 3 && (reaction.zone === "face" || reaction.zone === "body")) {
                  poke.count = 0;
                  setActiveAction("idle");
                  setCurrentExpression(reaction.zone === "face" ? "embarrassed" : "angry");
                  live2dCtrlRef.current?.playGesture(reaction.zone === "face" ? "pout" : "angry_huff");
                  showStageReaction(
                    reaction.zone === "face" ? "Hey, stop poking my cheek!" : "Stop poking me!",
                    3500,
                  );
                  return;
                }

                setActiveAction("idle");
                setCurrentExpression(reaction.expression);
                showStageReaction(reaction.line, 4000);
                // 4.5 Headpat sparkle/heart particles on head or face tap
                if (reaction.zone === "head" || reaction.zone === "face") {
                  const baseId = Date.now();
                  const px = e.clientX - rect.left;
                  const py = e.clientY - rect.top;
                  const spawned = [
                    { id: baseId, x: px - 14, y: py - 4, glyph: "✨" },
                    { id: baseId + 1, x: px, y: py - 14, glyph: "💖" },
                    { id: baseId + 2, x: px + 14, y: py - 6, glyph: "✨" },
                  ];
                  setPatParticles((prev) => [...prev, ...spawned]);
                  window.setTimeout(() => {
                    setPatParticles((prev) => prev.filter((p) => p.id < baseId));
                  }, 650);
                }
              }}
            >
              {/* Group 1.1: Living time-of-day stage backdrop */}
              <div
                className="pointer-events-none absolute inset-0 z-0 transition-[background,opacity] duration-[2000ms] motion-reduce:transition-none"
                style={{
                  background: circadianPreset.background,
                  opacity: circadianEnabled ? circadianPreset.opacity : 0,
                }}
              />
              {/* Group 1.2: Mood-synced radial rim glow behind avatar */}
              <div
                className="pointer-events-none absolute inset-0 z-0 transition-[background,opacity] duration-700 motion-reduce:transition-none"
                style={{
                  background: `radial-gradient(ellipse 55% 60% at 50% 42%, ${moodPalette.glow} 0%, transparent 72%)`,
                  opacity: moodRimEnabled ? (speaking ? 0.97 : 0.85) : 0,
                }}
              />
              {/* Group 2.10: Full-window drag-and-drop media overlay */}
              {dragOverlayOpen && (
                <div className="pointer-events-none absolute inset-4 z-40 flex items-center justify-center rounded-panel border-2 border-dashed border-accent-400 bg-surface/80 backdrop-blur-sm">
                  <p className="text-sm font-semibold text-ink">Drop images or clips to share</p>
                </div>
              )}
              {/* Group 3.14 & 3.16: Quiet Today + Focus Timer pills */}
              {!isMiniMode && !isFreeroamMode && !addCharacterOpen && (
                <div className="pointer-events-auto absolute left-4 top-16 z-20 flex flex-col items-start gap-1.5">
                  <TodayPill
                    expression={currentExpression}
                    characterName={charName}
                    onOpenBond={() => {
                      setHistoryOpen(true);
                    }}
                  />
                  <FocusTimerPill
                    onComplete={(phase) => {
                      live2dCtrlRef.current?.playGesture(
                        phase === "focus" ? "victory_cheer" : "happy_sway",
                      );
                      setCurrentExpression("happy");
                      showStageReaction(
                        phase === "focus"
                          ? "Sprint done! Take a quick breather and grab water."
                          : "Break's up—ready for another round?",
                        5000,
                      );
                    }}
                  />
                </div>
              )}
              {!addCharacterOpen ? avatarCanvas : null}
              {/* 5.4 Subtle time-of-day lighting tint overlay */}
              <div
                className="pointer-events-none absolute inset-0 z-10 transition-colors duration-1000"
                style={{
                  background: (() => {
                    const hr = new Date().getHours();
                    if (hr >= 6 && hr < 10) return "rgba(255, 214, 153, 0.04)";
                    if (hr >= 17 && hr < 21) return "rgba(255, 178, 102, 0.05)";
                    if (hr >= 21 || hr < 6) return "rgba(70, 90, 160, 0.06)";
                    return "transparent";
                  })(),
                }}
              />
              {patParticles.map((p) => (
                <span
                  key={p.id}
                  style={{ left: p.x, top: p.y }}
                  className="asuna-headpat-particle pointer-events-none absolute z-30 text-base"
                >
                  {p.glyph}
                </span>
              ))}
            </div>

            <CharacterSelect
              menuOnly
              characters={characters}
              models={models}
              selected={selectedCharId}
              onSelect={handleCharacterChange}
              onAddCharacter={() => setAddCharacterOpen(true)}
              onDeleteCharacter={handleDeleteCharacter}
              open={charSelectOpen}
              onToggle={() => setCharSelectOpen(false)}
            />

            <div className="pointer-events-auto absolute left-5 top-5 z-20 flex flex-col items-start gap-2">
              <div className="flex items-center gap-2.5 rounded-full bg-surface-2/90 py-1.5 pl-1.5 pr-2.5 shadow-soft">
                <div className="flex h-7 w-7 items-center justify-center rounded-full bg-accent-100 text-xs font-bold text-accent-700">
                  {charName.charAt(0).toUpperCase()}
                </div>
                <span className="text-sm font-semibold text-ink">{charName}</span>
                {companionStatus && (
                  <Pill tone={companionStatus.tone} dot pulse>
                    {companionStatus.label}
                  </Pill>
                )}
                {activeAction === "sleep" && <Pill tone="accent">Zzz...</Pill>}
                {avatarPreview && (
                  <Pill tone="honey">{currentExpression}</Pill>
                )}
                {stageModes.sharedSilence && <span title="Quiet (Shared Silence)" className="text-xs">🌙</span>}
                {stageModes.careMode && <span title="Care Mode" className="text-xs">💛</span>}
                {stageModes.focusBuddy && <span title="Focus Buddy" className="text-xs">🎧</span>}
                {stageModes.watchAlong && <span title="Watch-Along" className="text-xs">📺</span>}
                {stageModes.privacyLocked && <span title="Privacy Lock" className="text-xs">🔒</span>}
                <button
                  type="button"
                  onClick={() => {
                    setActionsMenuOpen((o) => !o);
                    setVibeMenuOpen(false);
                  }}
                  className="rounded-full bg-well px-2.5 py-1 text-xs font-medium text-ink-2 transition-colors hover:bg-well-2 hover:text-ink"
                >
                  Actions
                </button>
                <button
                  type="button"
                  onClick={() => {
                    setVibeMenuOpen((o) => !o);
                    setActionsMenuOpen(false);
                  }}
                  className={`rounded-full px-2.5 py-1 text-xs font-medium transition-colors ${
                    vibeMenuOpen
                      ? "bg-accent-100 text-accent-700"
                      : "bg-well text-ink-2 hover:bg-well-2 hover:text-ink"
                  }`}
                >
                  Vibe
                </button>
              </div>

              {vibeMenuOpen && (
                <VibePopover
                  modes={stageModes}
                  outfits={outfits}
                  activeOutfitId={activeOutfitId}
                  onToggleMode={handleToggleStageMode}
                  onSelectOutfit={handleSelectOutfit}
                  onPlaySongOfDay={() => {
                    void mediaPlaySong();
                    setVibeMenuOpen(false);
                  }}
                  busyKey={vibeBusyKey}
                  live2dController={modelType === "live2d" ? live2dCtrlRef.current : null}
                  live2dCatalog={live2dCatalog}
                  choreographyMode={choreographyMode}
                  onChoreographyModeChange={handleChoreographyModeChange}
                  onOpenStudio={() => {
                    setVibeMenuOpen(false);
                    setStudioOpen(true);
                  }}
                />
              )}

              {actionsMenuOpen && (
                <div className="flex flex-wrap gap-1.5 rounded-card bg-surface-2/95 p-2 shadow-float">
                  {COMPANION_ACTIONS.map((action) => (
                    <button
                      key={action.id}
                      type="button"
                      onClick={() => {
                        setActiveAction(action.id);
                        setCurrentExpression(action.expression);
                        showStageReaction(action.line, action.id === "sleep" ? 0 : 4000);
                        setActionsMenuOpen(false);
                      }}
                      className={`rounded-full px-2.5 py-1 text-xs font-medium transition-colors ${
                        activeAction === action.id
                          ? "bg-accent-100 text-accent-700"
                          : "bg-well text-ink-2 hover:bg-well-2"
                      }`}
                    >
                      {action.emoji} {action.label}
                    </button>
                  ))}
                </div>
              )}

              {stageReaction && (
                <button
                  type="button"
                  onClick={() => {
                    setStageReaction(null);
                    fullChatInputRef.current?.focus();
                  }}
                  title="Click to reply"
                  className="max-w-xs rounded-card bg-surface-2/95 px-3.5 py-2 text-left text-xs text-ink shadow-soft transition hover:bg-accent-100"
                >
                  {stageReaction}
                </button>
              )}
            </div>

            <div className="pointer-events-none absolute inset-x-0 bottom-0 z-20 flex flex-col items-center px-4 pb-6 pt-16">
              {timeline.length === 0 && !streamingText && !isStreaming && agentReady && (
                <div className="mb-3 w-full max-w-xl">
                  <StageEmptyState
                    characterName={charName}
                    agentReady
                    onOpenSettings={() => setSettingsOpen(true)}
                    mood={stageMoodLabel}
                    secondsSinceLastTalk={secondsSinceLastTalk}
                    onQuickPrompt={(prompt) => {
                      void handleSend(prompt);
                    }}
                  />
                </div>
              )}
              {!isMobilePlatform() && needsWhisperDownload && (
                <div className="pointer-events-auto mb-3 w-full max-w-xl">
                  <WhisperDownloadCard
                    compact
                    progress={downloadProgress}
                    error={voiceError}
                    downloading={downloading}
                    onDownload={() => {
                      void downloadWhisper();
                    }}
                  />
                </div>
              )}
              {(chatError || (voiceError && !needsWhisperDownload)) && (
                <div className="pointer-events-auto mb-3 w-full max-w-xl">
                  <Notice
                    tone="danger"
                    title={chatError ? "Could not send that" : "Microphone"}
                  >
                    <p>{chatError || voiceError}</p>
                    <button
                      type="button"
                      className="mt-2 text-xs font-semibold underline"
                      onClick={() => {
                        clearChatError();
                        clearVoiceError();
                      }}
                    >
                      Dismiss
                    </button>
                  </Notice>
                </div>
              )}
              {spokenCaption && (
                <div className="mb-2 flex justify-center">
                  <SubtitleBar
                    caption={spokenCaption}
                    speaker={charName}
                    expression={currentExpression}
                    speaking={speaking}
                    getAudioLevels={getAudioLevels}
                    onReplay={replayVoice}
                  />
                </div>
              )}
              <FloatingChatInput
                isProcessing={isStreaming}
                isStreaming={isStreaming}
                onSend={handleSend}
                onCancel={cancel}
                onTypingChange={handleTypingChange}
                listening={listening}
                onMicToggle={handleMicToggle}
                inputRef={fullChatInputRef}
                placeholder={agentReady ? `Say hello to ${charName}` : "Set up an assistant in Settings to chat"}
              />
            </div>
          </>
        )}
      </main>

      {expressionsConfigured && (
        <HistoryDrawer
          open={historyOpen}
          onClose={() => setHistoryOpen(false)}
          title={`Chat with ${charName}`}
          bondContent={
            <BondPanel
              characterId={selectedCharId}
              characterName={charName}
              onOpenMemorySettings={() => {
                setHistoryOpen(false);
                setSettingsOpen(true);
              }}
            />
          }
        >
          <ChatPanel
            hideInput
            showSearch
            appearance="light"
            timeline={timeline}
            loading={isStreaming}
            streamingText={streamingText}
            characterName={charName}
            characterId={selectedCharId}
            onSend={handleSend}
            onTypingChange={handleTypingChange}
            listening={listening}
            onMicToggle={handleMicToggle}
            onToolConfirm={handleConfirm}
            onCancel={cancel}
            onReplayVoice={replayVoice}
          />
        </HistoryDrawer>
      )}

      {settingsOpen && (
        <Settings
          characterId={selectedCharId}
          characterName={charName}
          modelId={expressionModelId || ""}
          onPreviewExpression={(expr) => setCurrentExpression(expr)}
          onExpressionsSaved={() => {
            refreshExpressionConfiguration().catch(console.error);
          }}
          onConversationCleared={async () => {
            await clearMessages(selectedCharId);
          }}
          onResetAll={() => {
            setSettingsOpen(false);
            setOnboardingComplete(false);
            setCharacters([]);
            setSelectedCharId("");
            setMessages([]);
            clearQueue();
            setExpressionsConfigured(null);
            setCurrentExpression("neutral");
          }}
          onResetOnboarding={() => {
            setSettingsOpen(false);
            setOnboardingComplete(false);
          }}
          onClose={handleSettingsClose}
          avatarZoom={zoom}
          avatarBackground={background}
          onAvatarZoomChange={setZoom}
          onAvatarResetView={resetAvatarView}
          onAvatarBackgroundChange={setBackground}
        />
      )}

      <AddCharacterModal
        open={addCharacterOpen}
        onClose={() => setAddCharacterOpen(false)}
        onCreated={handleCharacterCreated}
      />

      <Live2DStudioDrawer
        open={studioOpen}
        onClose={() => setStudioOpen(false)}
        controller={live2dCtrlRef.current}
        catalog={live2dCatalog}
        activeCompanionId={selectedCharId}
        onModelChanged={() => {
          setLive2dCatalog(null);
          void listModels().then((data) => setModels(data)).catch(() => {});
          void refreshCharacters(selectedCharIdRef.current || undefined);
        }}
        onOpenExpressionMapping={() => setSettingsOpen(true)}
        choreographyMode={choreographyMode}
        onChoreographyModeChange={handleChoreographyModeChange}
        debugHudEnabled={debugHudEnabled}
        onToggleDebugHud={() => setDebugHudEnabled((d) => !d)}
      />

      {debugHudEnabled && (
        <div className="pointer-events-none fixed right-4 top-4 z-40 rounded-full bg-surface-2/90 px-3 py-1 font-mono text-[10px] text-ink shadow-soft">
          expr: {currentExpression} · mode: {choreographyMode} · props: {live2dCatalog?.detectedProps.length ?? 0}
        </div>
      )}

      {unlockedMove && (
        <div className="fixed bottom-24 left-1/2 z-40 flex -translate-x-1/2 items-center gap-2 rounded-full bg-surface-2 px-3.5 py-2 text-xs text-ink shadow-float">
          <span>✨ New move unlocked: <strong>{unlockedMove.name}</strong></span>
          <button
            type="button"
            onClick={() =>
              live2dCtrlRef.current?.playClip(
                motion3JsonToLive2DClip(unlockedMove.name, unlockedMove.json, "additive"),
                { loop: false, speed: 1 },
              )
            }
            className="rounded-full bg-accent-100 px-2 py-0.5 font-medium text-accent-700"
          >
            Preview
          </button>
          <button
            type="button"
            onClick={() => {
              setStudioOpen(true);
              setUnlockedMove(null);
            }}
            className="rounded-full bg-well px-2 py-0.5 font-medium text-ink-2 hover:bg-well-2"
          >
            Studio
          </button>
          <button
            type="button"
            onClick={() => setUnlockedMove(null)}
            className="text-ink-3 hover:text-ink"
          >
            ×
          </button>
        </div>
      )}

      {!isMobilePlatform() && (
        <KeyboardCheatsheet open={cheatsheetOpen} onClose={() => setCheatsheetOpen(false)} />
      )}
      <CommandPalette
        open={paletteOpen}
        onClose={() => {
          setPaletteOpen(false);
          window.setTimeout(() => fullChatInputRef.current?.focus(), 20);
        }}
        items={[
          ...(!isMobilePlatform()
            ? [
                { id: "action-mini", label: "Toggle Mini mode", group: "Quick", onRun: () => void toggleMini(selectedCharId || undefined) },
                { id: "action-pet", label: "Toggle Pet mode", group: "Quick", onRun: () => void toggleFreeroam(selectedCharId || undefined) },
              ]
            : []),
          { id: "action-studio", label: "Open Live2D Studio", group: "Quick", onRun: () => setStudioOpen(true) },
          { id: "action-bond", label: "Open Bond & Favorites", group: "Quick", onRun: () => setHistoryOpen(true) },
          { id: "action-settings", label: "Open Settings", group: "Quick", onRun: () => setSettingsOpen(true) },
          ...getAllThemes().map<CommandPaletteItem>((t) => ({
            id: `theme-${t.id}`,
            label: `Theme: ${t.name}`,
            group: "Themes",
            hint: t.ambient !== "none" ? t.ambient : t.category,
            onRun: () => applyAppTheme(t),
          })),
        ]}
      />
    </div>
  );
}

export default App;
