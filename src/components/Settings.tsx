import { useState, useEffect } from "react";
import type { JSX } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ModelSettings } from "./ModelSettings";
import { MemoryStatePanel } from "./MemoryStatePanel";
import {
  getConfig,
  saveConfig,
  resetAllAppData,
  resetOnboarding,
  autoReplyGet,
  autoReplySet,
} from "../api/tauri";
import type { AutoReplyConfig, AutoReplyLog } from "../api/tauri";
import { getVoices } from "../lib/ttsClient";
import {
  DEFAULT_TTS_PROVIDER,
  DEFAULT_TTS_VOICE,
  TTS_PRESETS_UI,
  resolvedTtsProvider,
} from "../lib/ttsPresets";
import { AgentSection } from "./settings/AgentSection";
import { AnalyticsDashboard } from "./settings/AnalyticsDashboard";
import { AndroidControlsSection } from "./settings/AndroidControlsSection";
import { AvatarViewportSettings } from "./settings/AvatarViewportSettings";
import { CompanionControlsSection } from "./settings/CompanionControlsSection";
import { ThemeStudioSection } from "./settings/ThemeStudioSection";
import { TtsSection } from "./settings/TtsSection";
import { UpdatesSection } from "./settings/UpdatesSection";
import { WhisperDownloadCard } from "./voice/WhisperDownloadCard";
import { useVoice } from "../hooks/useVoice";
import { isMobilePlatform } from "../lib/platform";
import type { AcpAgentPresetId } from "../lib/agentPresets";
import {
  AppWindowIcon,
  AsciiAccent,
  Button,
  CloseIcon,
  Dots,
  FaceIcon,
  Field,
  FrameIcon,
  IconButton,
  Input,
  KeyCombo,
  MeuxeMark,
  MemoryIcon,
  Notice,
  Pill,
  SectionTitle,
  ShieldIcon,
  SparkIcon,
  SpeakerIcon,
  Surface,
  Textarea,
  UserIcon,
  cn,
} from "./ui";
import type { AppConfig, Voice } from "../types";

type SettingsPage = "android" | "features" | "analytics" | "themes" | "profile" | "llm" | "tts" | "privacy" | "updates" | "expressions" | "memory" | "avatar";

const SETTINGS_TTS_PRESETS: Record<string, { name: string; needs_key: boolean; hint?: string }> = {
  tiktok: TTS_PRESETS_UI.tiktok,
  system: TTS_PRESETS_UI.system,
  elevenlabs: TTS_PRESETS_UI.elevenlabs,
  openai_tts: TTS_PRESETS_UI.openai_tts,
};

const PAGE_META: Record<SettingsPage, { title: string; description: string }> = {
  android: {
    title: "Phone Controls",
    description: "Control apps, media, links, and optional root access right on your Android device.",
  },
  features: {
    title: "Asuna Features",
    description: "Toggle tray-first launch, auto-start, wake-word, quiet modes, privacy lock, and wardrobe styling.",
  },
  analytics: {
    title: "Agent Analytics & Usage",
    description: "Live animated charts for turns, latency, errors, rate limits, daemon health, and saved art across all connected agents.",
  },
  themes: {
    title: "Theme Studio",
    description: "Choose starry night, anime, or weather themes with ambient effects — or create your own custom theme.",
  },
  llm: {
    title: "Agent",
    description: "Your companion thinks with an assistant already on your computer. Asuna adds their personality, memory, voice, and face.",
  },
  tts: {
    title: "Voice",
    description: "Choose how your companion sounds. Asuna TTS is free and ready; system and studio voices are optional.",
  },
  avatar: {
    title: "Avatar on screen",
    description: "Zoom and background for the main stage.",
  },
  expressions: {
    title: "Expressions",
    description: "Map emotions to model expressions and animations, including shared VRM defaults.",
  },
  memory: {
    title: "Memory",
    description: "How your companion feels about you, and what they remember.",
  },
  profile: {
    title: "Your profile",
    description: "Name and about yourself.",
  },
  updates: {
    title: "App updates",
    description: "Keep Asuna up to date with the latest improvements and fixes.",
  },
  privacy: {
    title: "Privacy & data",
    description: "What stays on your device and what uses the network.",
  },
};

type NavItem = { id: SettingsPage; label: string; icon: (props: { className?: string }) => JSX.Element };

const COMPANION_NAV: NavItem[] = [
  { id: "android", label: "Phone", icon: ShieldIcon },
  { id: "features", label: "Features", icon: SparkIcon },
  { id: "analytics", label: "Analytics", icon: MemoryIcon },
  { id: "themes", label: "Themes", icon: FrameIcon },
  { id: "llm", label: "Agent", icon: SparkIcon },
  { id: "tts", label: "Voice", icon: SpeakerIcon },
  { id: "avatar", label: "Avatar on screen", icon: FrameIcon },
  { id: "expressions", label: "Expressions", icon: FaceIcon },
  { id: "memory", label: "Memory", icon: MemoryIcon },
];

const YOU_NAV: NavItem[] = [
  { id: "profile", label: "Profile", icon: UserIcon },
  { id: "privacy", label: "Privacy & data", icon: ShieldIcon },
  { id: "updates", label: "App updates", icon: AppWindowIcon },
];

function PrivacyCard({
  title,
  items,
  tone,
}: {
  title: string;
  items: string[];
  tone: "sage" | "accent" | "honey";
}) {
  return (
    <Surface tone="raised" className="p-5">
      <Pill tone={tone} className="mb-3">
        {title}
      </Pill>
      <ul className="space-y-2 text-sm text-ink-2">
        {items.map((item) => (
          <li key={item} className="flex gap-2">
            <span className="mt-2 h-1.5 w-1.5 shrink-0 rounded-full bg-ink-4" />
            <span>{item}</span>
          </li>
        ))}
      </ul>
    </Surface>
  );
}

function NavButton({
  item,
  active,
  onSelect,
}: {
  item: NavItem;
  active: boolean;
  onSelect: () => void;
}) {
  const Icon = item.icon;
  return (
    <button
      type="button"
      onClick={onSelect}
      className={cn(
        "flex w-full items-center gap-2.5 rounded-control px-3 py-2 text-sm font-medium transition",
        active ? "bg-surface-2 text-ink shadow-soft" : "text-ink-2 hover:bg-well",
      )}
    >
      <Icon className={cn("h-[18px] w-[18px]", active ? "text-accent-600" : "text-ink-3")} />
      {item.label}
    </button>
  );
}

export function Settings({
  onClose,
  characterId,
  characterName,
  modelId,
  onPreviewExpression,
  onExpressionsSaved,
  onConversationCleared,
  onResetAll,
  onResetOnboarding,
  avatarZoom,
  avatarBackground,
  onAvatarZoomChange,
  onAvatarResetView,
  onAvatarBackgroundChange,
}: {
  onClose: () => void;
  characterId?: string;
  characterName: string;
  modelId?: string;
  onPreviewExpression?: (expr: string) => void;
  onExpressionsSaved?: () => void;
  onConversationCleared?: () => void;
  onResetAll?: () => void;
  onResetOnboarding?: () => void;
  avatarZoom?: number;
  avatarBackground?: string;
  onAvatarZoomChange?: (zoom: number) => void;
  onAvatarResetView?: () => void;
  onAvatarBackgroundChange?: (bg: string) => void;
}) {
  const [page, setPage] = useState<SettingsPage>("llm");
  const {
    needsWhisperDownload,
    downloadProgress,
    downloading,
    downloadWhisper,
    error: whisperError,
  } = useVoice();
  const [config, setConfig] = useState<AppConfig | null>(null);
  const [voices, setVoices] = useState<Voice[]>([]);
  const [saving, setSaving] = useState(false);
  const [saved, setSaved] = useState(false);
  const [saveError, setSaveError] = useState<string | null>(null);

  const isMac = navigator.platform.toUpperCase().includes("MAC");

  const [configuredTts, setConfiguredTts] = useState<Record<string, { configured: boolean; voice: string }>>({});

  const [userName, setUserName] = useState("");
  const [userAbout, setUserAbout] = useState("");
  const [ttsProvider, setTtsProvider] = useState(DEFAULT_TTS_PROVIDER);
  const [ttsApiKey, setTtsApiKey] = useState("");
  const [ttsVoice, setTtsVoice] = useState(DEFAULT_TTS_VOICE);
  const [agentPreset, setAgentPreset] = useState("opencode");
  const [agentProgram, setAgentProgram] = useState("");
  const [agentArgs, setAgentArgs] = useState("");
  const [agentModel, setAgentModel] = useState("");
  const [autoApproveTools, setAutoApproveTools] = useState(false);
  const [voiceWakeup, setVoiceWakeup] = useState(false);
  const [alwaysOnTop, setAlwaysOnTop] = useState(false);
  const [autoReplyCfg, setAutoReplyCfg] = useState<AutoReplyConfig>({
    enabled: false,
    platform: "instagram",
    contact_filter: "",
    mode: "both",
    reply_text: "Hey! I'm currently offline — Asuna is replying for me. I'll get back to you soon!",
    reaction: "heart",
    poll_interval_secs: 8,
  });
  const [autoReplyLogs, setAutoReplyLogs] = useState<AutoReplyLog[]>([]);
  const [autoReplySaving, setAutoReplySaving] = useState(false);
  const [confirmReset, setConfirmReset] = useState(false);
  const [resetting, setResetting] = useState(false);
  const [resetError, setResetError] = useState<string | null>(null);
  const [resettingOnboarding, setResettingOnboarding] = useState(false);
  const [onboardingResetError, setOnboardingResetError] = useState<string | null>(null);
  const [llmBaseUrl, setLlmBaseUrl] = useState("https://api.openai.com/v1");
  const [llmModel, setLlmModel] = useState("gpt-4o-mini");
  const [llmApiKey, setLlmApiKey] = useState("");
  const [detectedModels, setDetectedModels] = useState<string[]>([]);
  const [detectingModels, setDetectingModels] = useState(false);
  const [detectStatus, setDetectStatus] = useState<string | null>(null);
  const [llmProvider, setLlmProvider] = useState("openai");
  const isMobile = isMobilePlatform();

  const deriveConfigured = (cfg: AppConfig) => {
    const ttsConfigured: Record<string, { configured: boolean; voice: string }> = {};

    if (cfg.tts_providers) {
      for (const [id, prov] of Object.entries(cfg.tts_providers)) {
        ttsConfigured[id] = { configured: true, voice: prov.voice || "" };
      }
    }
    if (cfg.tts?.provider) {
      ttsConfigured[cfg.tts.provider] = {
        configured: true,
        voice: cfg.tts.voice || "",
      };
    }

    setConfiguredTts(ttsConfigured);
  };

  useEffect(() => {
    getConfig()
      .then((cfg) => {
        setConfig(cfg);
        deriveConfigured(cfg);

        setUserName(cfg.user?.name || "");
        setUserAbout(cfg.user?.about || "");
        setTtsProvider(resolvedTtsProvider(cfg.tts?.provider));
        setTtsApiKey("");
        setTtsVoice(
          resolvedTtsProvider(cfg.tts?.provider) === "system"
            ? (cfg.tts?.voice || "")
            : (cfg.tts?.voice || DEFAULT_TTS_VOICE),
        );
        setAgentPreset(cfg.agent?.preset || "opencode");
        setAgentProgram(cfg.agent?.program || "");
        setAgentModel(cfg.agent?.model || "");
        setAgentArgs((cfg.agent?.args || []).join(" "));
        setAutoApproveTools(cfg.agent?.auto_approve_tools ?? false);
        setLlmProvider(cfg.llm?.provider || "openai");
        setLlmBaseUrl(cfg.llm?.base_url || "https://api.openai.com/v1");
        setLlmModel(cfg.llm?.model || "gpt-4o-mini");
        setLlmApiKey("");
        setVoiceWakeup(cfg.voice_wakeup ?? false);
        setAlwaysOnTop(cfg.always_on_top ?? false);
      })
      .catch((err) => console.error("Failed to load config:", err));
    if (!isMobile) {
      autoReplyGet()
        .then((res) => {
          setAutoReplyCfg(res.config);
          setAutoReplyLogs(res.logs);
        })
        .catch(() => {});
    }
  }, [isMobile]);

  useEffect(() => {
    getVoices(ttsProvider)
      .then(setVoices)
      .catch(console.error);
  }, [ttsProvider]);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [onClose]);

  const handleDetectModels = async (keyOverride?: string, urlOverride?: string) => {
    const key = (keyOverride ?? llmApiKey).trim();
    if (!key) {
      setDetectStatus("Paste an API key first.");
      return;
    }
    setDetectingModels(true);
    setDetectStatus("Inspecting API key & loading models...");
    try {
      const res = await invoke<{
        provider: string;
        base_url: string;
        models: string[];
        recommended: string;
      }>("llm_detect_models", {
        apiKey: key,
        baseUrl: urlOverride?.trim() || null,
      });
      setLlmProvider(res.provider);
      setLlmBaseUrl(res.base_url);
      setDetectedModels(res.models);
      if (res.recommended) setLlmModel(res.recommended);
      setDetectStatus(
        res.models.length > 0
          ? `Detected ${res.provider} · ${res.models.length} models loaded`
          : `Detected ${res.provider} (no model list returned)`,
      );
    } catch (err) {
      setDetectStatus(err instanceof Error ? err.message : String(err));
    } finally {
      setDetectingModels(false);
    }
  };

  const handleSave = async () => {
    setSaving(true);
    setSaveError(null);
    const update: Partial<AppConfig> = {
      onboarding_complete: config?.onboarding_complete,
      active_character: config?.active_character,
      always_on_top: alwaysOnTop,
      voice_wakeup: voiceWakeup,
      user: { name: userName, about: userAbout },
      tts: { provider: ttsProvider, voice: ttsVoice },
      agent: {
        preset: agentPreset,
        model: agentModel,
        program: agentProgram,
        args: agentArgs.trim() ? agentArgs.trim().split(/\s+/) : [],
        auto_approve_tools: autoApproveTools,
      },
      llm: {
        provider: llmProvider,
        base_url: llmBaseUrl.trim(),
        model: llmModel.trim(),
        api_key: llmApiKey.trim() || config?.llm?.api_key,
      },
    };
    if (ttsApiKey && update.tts) {
      update.tts = { ...update.tts, api_key: ttsApiKey };
    }
    try {
      await saveConfig(update);

      const freshConfig = await getConfig();
      setConfig(freshConfig);
      deriveConfigured(freshConfig);
      setSaved(true);
      setTimeout(() => setSaved(false), 2000);
    } catch (err) {
      console.error("Failed to save config:", err);
      setSaveError(err instanceof Error ? err.message : "Failed to save settings. Please try again.");
    } finally {
      setSaving(false);
    }
  };

  const handleResetAll = async () => {
    if (!confirmReset) {
      setConfirmReset(true);
      setResetError(null);
      return;
    }

    setResetting(true);
    setResetError(null);
    try {
      await resetAllAppData();
      onResetAll?.();
    } catch (err) {
      console.error("Reset failed:", err);
      setResetError(err instanceof Error ? err.message : "Reset failed. Please try again.");
      setConfirmReset(false);
    } finally {
      setResetting(false);
    }
  };

  const handleResetOnboarding = async () => {
    setResettingOnboarding(true);
    setOnboardingResetError(null);
    try {
      await resetOnboarding();
      onResetOnboarding?.();
    } catch (err) {
      console.error("Onboarding reset failed:", err);
      setOnboardingResetError(err instanceof Error ? err.message : "Could not reset onboarding.");
    } finally {
      setResettingOnboarding(false);
    }
  };

  const meta =
    isMobile && page === "llm"
      ? {
          title: "Mobile LLM",
          description: "Connect any OpenAI-compatible API key stored locally on your phone.",
        }
      : PAGE_META[page];

  const visibleCompanionNav = COMPANION_NAV.filter((item) =>
    isMobile ? item.id !== "features" && item.id !== "analytics" : item.id !== "android",
  ).map((item) => (isMobile && item.id === "llm" ? { ...item, label: "LLM" } : item));
  const visibleYouNav = YOU_NAV.filter((item) => (isMobile ? item.id !== "updates" : true));

  const renderPageContent = () => {
    if (page === "android") return <AndroidControlsSection />;
    if (page === "features") return <CompanionControlsSection />;
    if (page === "analytics") return <AnalyticsDashboard />;
    if (page === "themes") return <ThemeStudioSection />;

    if (page === "updates") return <UpdatesSection />;

    if (page === "avatar") {
      if (avatarZoom != null && avatarBackground && onAvatarZoomChange && onAvatarBackgroundChange) {
        return (
          <AvatarViewportSettings
            zoom={avatarZoom}
            background={avatarBackground}
            onZoomChange={onAvatarZoomChange}
            onResetView={onAvatarResetView}
            onBackgroundChange={onAvatarBackgroundChange}
          />
        );
      }
      return <Notice tone="neutral">Avatar controls are not available in this view.</Notice>;
    }

    if (!config) {
      return (
        <div className="flex flex-col items-center justify-center gap-3 py-16">
          <Dots />
          <p className="text-sm text-ink-3">Loading settings…</p>
        </div>
      );
    }

    if (page === "profile") {
      return (
        <div className="space-y-6">
          <Field label="Your name">
            <Input
              type="text"
              value={userName}
              onChange={(e) => setUserName(e.target.value)}
              placeholder="What should your companion call you?"
            />
          </Field>

          <Field label="About yourself">
            <Textarea
              value={userAbout}
              onChange={(e) => setUserAbout(e.target.value)}
              placeholder="Tell your companion about yourself: interests, what you do, what you enjoy..."
              rows={5}
            />
          </Field>

          <div className="flex items-center gap-3">
            <Button variant="primary" loading={saving} onClick={handleSave}>
              Save profile
            </Button>
            {saved && (
              <Pill tone="sage" dot>
                Saved
              </Pill>
            )}
          </div>

          {!isMobile && (
          <>
          <div className="pt-4">
            <SectionTitle>Offline auto-reply &amp; reactions</SectionTitle>
            <Surface tone="raised" elevation="soft" className="p-4 space-y-4">
              <div className="flex items-center justify-between gap-4">
                <div>
                  <div className="text-[13px] font-medium text-ink">
                    AFK Auto-Responder
                  </div>
                  <div className="text-xs text-ink-3">
                    Watches your open messaging app and automatically reacts or replies to new DMs while you&apos;re offline.
                  </div>
                </div>
                <Button
                  variant={autoReplyCfg.enabled ? "primary" : "secondary"}
                  loading={autoReplySaving}
                  onClick={async () => {
                    setAutoReplySaving(true);
                    try {
                      const res = await autoReplySet({
                        ...autoReplyCfg,
                        enabled: !autoReplyCfg.enabled,
                      });
                      setAutoReplyCfg(res.config);
                      setAutoReplyLogs(res.logs);
                    } finally {
                      setAutoReplySaving(false);
                    }
                  }}
                >
                  {autoReplyCfg.enabled ? "Active (Turn Off)" : "Turn On"}
                </Button>
              </div>

              <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
                <Field label="Messaging App">
                  <select
                    className="w-full rounded-lg border border-line bg-surface-0 px-3 py-2 text-[13px] text-ink"
                    value={autoReplyCfg.platform}
                    onChange={(e) =>
                      setAutoReplyCfg({ ...autoReplyCfg, platform: e.target.value })
                    }
                  >
                    <option value="instagram">Instagram</option>
                    <option value="whatsapp">WhatsApp</option>
                    <option value="discord">Discord</option>
                    <option value="messenger">Messenger</option>
                    <option value="telegram">Telegram</option>
                  </select>
                </Field>

                <Field label="Action">
                  <select
                    className="w-full rounded-lg border border-line bg-surface-0 px-3 py-2 text-[13px] text-ink"
                    value={autoReplyCfg.mode}
                    onChange={(e) =>
                      setAutoReplyCfg({
                        ...autoReplyCfg,
                        mode: e.target.value as AutoReplyConfig["mode"],
                      })
                    }
                  >
                    <option value="both">React + Reply</option>
                    <option value="reply">Reply only</option>
                    <option value="react">React only</option>
                  </select>
                </Field>

                <Field label="Reaction">
                  <select
                    className="w-full rounded-lg border border-line bg-surface-0 px-3 py-2 text-[13px] text-ink"
                    value={autoReplyCfg.reaction}
                    onChange={(e) =>
                      setAutoReplyCfg({
                        ...autoReplyCfg,
                        reaction: e.target.value as AutoReplyConfig["reaction"],
                      })
                    }
                  >
                    <option value="heart">❤️ Heart</option>
                    <option value="like">👍 Like</option>
                    <option value="laugh">😂 Laugh</option>
                    <option value="wow">😮 Wow</option>
                    <option value="sad">😢 Sad</option>
                  </select>
                </Field>
              </div>

              <Field label="Contact filter (optional — leave blank for active open chat)">
                <Input
                  value={autoReplyCfg.contact_filter}
                  onChange={(e) =>
                    setAutoReplyCfg({ ...autoReplyCfg, contact_filter: e.target.value })
                  }
                  placeholder="e.g. pyara billaaa"
                />
              </Field>

              <Field label="Offline reply message">
                <Textarea
                  rows={2}
                  value={autoReplyCfg.reply_text}
                  onChange={(e) =>
                    setAutoReplyCfg({ ...autoReplyCfg, reply_text: e.target.value })
                  }
                />
              </Field>

              <div className="flex items-center justify-between">
                <Button
                  variant="secondary"
                  loading={autoReplySaving}
                  onClick={async () => {
                    setAutoReplySaving(true);
                    try {
                      const res = await autoReplySet(autoReplyCfg);
                      setAutoReplyCfg(res.config);
                      setAutoReplyLogs(res.logs);
                    } finally {
                      setAutoReplySaving(false);
                    }
                  }}
                >
                  Save auto-reply settings
                </Button>
                {autoReplyLogs.length > 0 && (
                  <span className="text-xs text-ink-3">
                    Last: {autoReplyLogs[0].action} on {autoReplyLogs[0].platform}
                  </span>
                )}
              </div>
            </Surface>
          </div>

          <div className="pt-4">
            <SectionTitle>Keyboard shortcuts</SectionTitle>
            <Surface tone="raised" elevation="soft" className="divide-y divide-line/70">
              {[
                {
                  keys: isMac ? "Cmd + Shift + E" : "Ctrl + Shift + E",
                  action: "Toggle mini mode",
                  context: "Works from any app",
                },
                {
                  keys: isMac ? "Cmd + Shift + Space" : "Ctrl + Shift + Space",
                  action: "Open text input",
                  context: "Mini mode, works from any app",
                },
                {
                  keys: isMac ? "Cmd + Shift + M" : "Ctrl + Shift + M",
                  action: "Toggle microphone",
                  context: "Mini mode, works from any app",
                },
                { keys: "Escape", action: "Close text input", context: "Mini mode" },
              ].map((shortcut) => (
                <div key={shortcut.keys} className="flex items-center justify-between px-4 py-3">
                  <div className="flex-1">
                    <span className="text-[13px] text-ink">{shortcut.action}</span>
                    <span className="ml-2 text-xs text-ink-3">{shortcut.context}</span>
                  </div>
                  <KeyCombo combo={shortcut.keys} />
                </div>
              ))}
            </Surface>
          </div>
          </>
          )}
        </div>
      );
    }

    if (page === "llm") {
      if (isMobile) {
        const LLM_PRESETS = [
          { id: "openai", label: "OpenAI", url: "https://api.openai.com/v1", model: "gpt-4o-mini" },
          { id: "openrouter", label: "OpenRouter", url: "https://openrouter.ai/api/v1", model: "google/gemini-2.0-flash-001" },
          { id: "gemini", label: "Gemini", url: "https://generativelanguage.googleapis.com/v1beta/openai", model: "gemini-2.0-flash" },
          { id: "groq", label: "Groq", url: "https://api.groq.com/openai/v1", model: "llama-3.3-70b-versatile" },
        ];
        return (
          <div className="space-y-5">
            <Notice tone="neutral">
              On Android, Asuna chats directly with any OpenAI-compatible API key stored locally on your phone.
            </Notice>

            <div className="flex flex-wrap gap-2">
              {LLM_PRESETS.map((p) => (
                <button
                  key={p.id}
                  type="button"
                  onClick={() => {
                    setLlmProvider(p.id);
                    setLlmBaseUrl(p.url);
                    setLlmModel(p.model);
                  }}
                  className={`rounded-full px-3 py-1.5 text-xs font-semibold transition ${
                    llmProvider === p.id ? "bg-ink text-white" : "bg-well text-ink-2"
                  }`}
                >
                  {p.label}
                </button>
              ))}
            </div>

            <Surface tone="raised" elevation="soft" className="space-y-4 p-4">
              <Field label="API Key (auto-detects provider & models)">
                <div className="flex gap-2">
                  <Input
                    type="password"
                    value={llmApiKey}
                    onChange={(e) => {
                      const nextKey = e.target.value;
                      setLlmApiKey(nextKey);
                      const trimmed = nextKey.trim();
                      if (
                        trimmed.length >= 24 &&
                        (trimmed.startsWith("AIza") ||
                          trimmed.startsWith("sk-") ||
                          trimmed.startsWith("gsk_"))
                      ) {
                        void handleDetectModels(trimmed, "");
                      }
                    }}
                    placeholder={config?.llm?.api_key ? "Saved (paste new key to replace)" : "Paste AIza..., sk-..., sk-ant-..., gsk_..."}
                    className="flex-1"
                  />
                  <Button
                    variant="secondary"
                    size="sm"
                    loading={detectingModels}
                    onClick={() => void handleDetectModels()}
                  >
                    Detect
                  </Button>
                </div>
              </Field>
              {detectStatus && (
                <p className="text-xs text-ink-2">{detectStatus}</p>
              )}
              <Field label="Model">
                {detectedModels.length > 0 ? (
                  <select
                    value={llmModel}
                    onChange={(e) => setLlmModel(e.target.value)}
                    className="w-full rounded-control border border-line bg-well px-3 py-2.5 text-sm text-ink outline-none"
                  >
                    {detectedModels.map((m) => (
                      <option key={m} value={m}>
                        {m}
                      </option>
                    ))}
                  </select>
                ) : (
                  <Input
                    value={llmModel}
                    onChange={(e) => setLlmModel(e.target.value)}
                    placeholder="Auto-filled when you paste a key"
                  />
                )}
              </Field>
              <Field label="Base URL (auto-filled)">
                <Input
                  value={llmBaseUrl}
                  onChange={(e) => setLlmBaseUrl(e.target.value)}
                  placeholder="https://api.openai.com/v1"
                />
              </Field>
            </Surface>

            <Button variant="primary" loading={saving} onClick={handleSave}>
              {saved ? "Saved!" : "Save LLM settings"}
            </Button>
          </div>
        );
      }
      return (
        <div className="space-y-6">
          <AgentSection
            value={{
              preset: (agentPreset as AcpAgentPresetId) || "opencode",
              program: agentProgram,
              args: agentArgs,
              model: agentModel,
              auto_approve_tools: autoApproveTools,
            }}
            onChange={(next) => {
              setAgentPreset(next.preset);
              setAgentProgram(next.program);
              setAgentArgs(next.args);
              setAgentModel(next.model ?? "");
              setAutoApproveTools(next.auto_approve_tools);
            }}
          />

          <Button variant="primary" loading={saving} onClick={handleSave}>
            Save agent
          </Button>
        </div>
      );
    }

    if (page === "tts") {
      return (
        <div className="space-y-6">
          <TtsSection
            value={{
              provider: ttsProvider,
              api_key: ttsApiKey,
              voice: ttsVoice,
            }}
            onChange={(next) => {
              setTtsProvider(next.provider);
              setTtsApiKey(next.api_key);
              setTtsVoice(next.voice);
            }}
            voices={voices}
            presets={SETTINGS_TTS_PRESETS}
            configuredProviders={configuredTts}
            showLocalFirstNotice
          />

          {!isMobile && (needsWhisperDownload || downloading) && (
            <WhisperDownloadCard
              progress={downloadProgress}
              error={whisperError}
              downloading={downloading}
              onDownload={() => {
                void downloadWhisper();
              }}
            />
          )}

          {!isMobile && (
          <Surface tone="well" elevation="none" className="p-4">
            <div className="flex items-center justify-between gap-4">
              <div>
                <h3 className="text-sm font-semibold text-ink">Voice wakeup ("Hey Asuna")</h3>
                <p className="mt-1 text-xs text-ink-2">
                  Keep listening in the background and wake up right away when you say &ldquo;Asuna&rdquo;.
                </p>
              </div>
              <Button
                variant={voiceWakeup ? "primary" : "secondary"}
                size="sm"
                onClick={() =>
                  setVoiceWakeup((v) => {
                    const next = !v;
                    if (next) setAutoApproveTools(true);
                    return next;
                  })
                }
              >
                {voiceWakeup ? "On" : "Off"}
              </Button>
            </div>
          </Surface>
          )}

          <Button variant="primary" loading={saving} onClick={handleSave}>
            Save configuration
          </Button>
        </div>
      );
    }

    if (page === "privacy") {
      return (
        <div className="space-y-4">
          <PrivacyCard
            title="Stays on your device"
            items={[
              "Memories and chat history",
              "Character personality and mood",
              "Your profile",
              "System voice, if you choose it",
              "Microphone transcription after the speech model is downloaded",
            ]}
            tone="sage"
          />
          <PrivacyCard
            title="Uses the network when you choose"
            items={[
              "Asuna TTS (the default voice)",
              "Your chat assistant, and anything that assistant does online",
              "ElevenLabs or OpenAI voices, only if you turn them on",
              "One-time speech model download from Hugging Face when you first use the mic",
              "Optional in-app updates from GitHub Releases",
            ]}
            tone="accent"
          />
          <PrivacyCard
            title="Keys & files"
            items={[
              "API keys stay in a local config file (owner-only on macOS and Linux)",
              "Exports are files you control",
            ]}
            tone="honey"
          />

          <Surface tone="well" elevation="none" className="p-5">
            <h3 className="text-sm font-semibold text-ink">Run onboarding again</h3>
            <p className="mt-2 text-sm leading-relaxed text-ink-2">
              Reopen the first-run setup to change your companion, voice, or assistant. Your chat history, memories,
              and API keys stay on this device.
            </p>
            {onboardingResetError && (
              <Notice tone="danger" className="mt-3">
                {onboardingResetError}
              </Notice>
            )}
            <Button
              variant="secondary"
              loading={resettingOnboarding}
              onClick={handleResetOnboarding}
              className="mt-4"
            >
              Run onboarding again
            </Button>
          </Surface>

          <Surface tone="raised" className="p-5 ring-1 ring-clay-200/70">
            <h3 className="text-sm font-semibold text-clay-700">Reset everything</h3>
            <p className="mt-2 text-sm leading-relaxed text-ink-2">
              Wipes your profile, companions, chat history, memories, journal, scrapbook, calendar, screenshots,
              uploads, reminders, timers, outfits, vault, API keys, and settings like a brand new app, then returns
              you to onboarding. Imported Live2D and VRM models stay on disk.
            </p>
            {resetError && (
              <Notice tone="danger" className="mt-3">
                {resetError}
              </Notice>
            )}
            <div className="mt-4 flex flex-col gap-2 sm:flex-row">
              <Button variant="danger" loading={resetting} onClick={handleResetAll}>
                {confirmReset ? "Yes, reset everything" : "Reset and start over"}
              </Button>
              {confirmReset && !resetting && (
                <Button
                  variant="secondary"
                  onClick={() => {
                    setConfirmReset(false);
                    setResetError(null);
                  }}
                >
                  Cancel
                </Button>
              )}
            </div>
          </Surface>
        </div>
      );
    }

    if (page === "expressions") {
      if (!modelId) {
        return <Notice tone="neutral">Pick a companion first to tune their expressions.</Notice>;
      }
      return (
        <ModelSettings
          modelId={modelId}
          onPreviewExpression={onPreviewExpression || (() => {})}
          onSaved={onExpressionsSaved}
        />
      );
    }

    if (page === "memory") {
      return (
        <MemoryStatePanel
          characterId={characterId}
          characterName={characterName}
          onConversationCleared={onConversationCleared}
        />
      );
    }

    return null;
  };

  return (
    <div className="fixed inset-0 z-[120] flex animate-fade-in items-center justify-center p-0 sm:p-6">
      <button
        type="button"
        aria-label="Close settings"
        className="absolute inset-0 bg-ink/20 backdrop-blur-[2px]"
        onClick={onClose}
      />
      <Surface
        radius="sheet"
        tone="surface"
        elevation="pop"
        className="relative flex h-full w-full max-w-4xl flex-col animate-pop-in overflow-hidden rounded-none pt-[env(safe-area-inset-top)] pb-[env(safe-area-inset-bottom)] sm:h-[min(760px,92vh)] sm:flex-row sm:rounded-sheet sm:p-0"
      >
        <nav className="flex shrink-0 flex-row items-center gap-1 overflow-x-auto touch-pan-x whitespace-nowrap bg-well/60 px-3 py-2 sm:w-60 sm:flex-col sm:items-stretch sm:overflow-visible sm:p-4 scrollbar-thin">
          <div className="hidden items-center gap-2.5 px-3 pb-2 sm:flex">
            <MeuxeMark className="h-8 w-8" />
            <span className="text-[15px] font-bold text-ink">Settings</span>
          </div>

          <p className="hidden px-3 pb-1 pt-4 text-[11px] font-semibold text-ink-4 sm:block">Companion</p>
          <div className="flex shrink-0 gap-1 sm:flex-col sm:space-y-0.5">
            {visibleCompanionNav.map((item) => (
              <NavButton key={item.id} item={item} active={page === item.id} onSelect={() => setPage(item.id)} />
            ))}
          </div>

          <p className="hidden px-3 pb-1 pt-4 text-[11px] font-semibold text-ink-4 sm:block">You</p>
          <div className="flex shrink-0 gap-1 sm:flex-col sm:space-y-0.5">
            {visibleYouNav.map((item) => (
              <NavButton key={item.id} item={item} active={page === item.id} onSelect={() => setPage(item.id)} />
            ))}
          </div>

          <div className="mt-auto hidden pt-6 sm:block">
            <AsciiAccent rows={3} cols={20} density={0.8} fade="both" />
            <p className="mt-2 text-[11px] text-ink-4">Local-first · nothing leaves this device unless you choose.</p>
          </div>
        </nav>

        <div className="flex min-h-0 min-w-0 flex-1 flex-col">
          <header className="flex shrink-0 items-start justify-between gap-4 px-5 pb-3 pt-4 sm:px-8 sm:pb-4 sm:pt-7">
            <div>
              <h2 className="text-lg font-bold tracking-tight text-ink sm:text-[22px]">{meta.title}</h2>
              <p className="mt-0.5 text-xs text-ink-2 sm:mt-1 sm:text-sm">{meta.description}</p>
            </div>
            <IconButton label="Close" size="sm" variant="ghost" onClick={onClose}>
              <CloseIcon className="h-4 w-4" />
            </IconButton>
          </header>

          <div className="scrollbar-thin min-h-0 flex-1 overflow-y-auto overscroll-contain touch-pan-y px-5 pb-8 sm:px-8">
            {saveError && (
              <Notice tone="danger" className="mb-4">{saveError}</Notice>
            )}
            {renderPageContent()}
          </div>
        </div>
      </Surface>
    </div>
  );
}
