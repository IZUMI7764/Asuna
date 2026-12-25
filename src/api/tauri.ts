import { invoke, convertFileSrc } from "@tauri-apps/api/core";
import type { AgentConfig, AppConfig, CharacterSummary, MemoryFact, MemorySnapshot, ModelInfo, SessionMessage } from "../types";
import { isViteDevHost, withCacheBust } from "../lib/assetUrls";
import { dirnamePath, joinDir, mergeBundleIntoModelSettings, rewriteLive2DFileReferences } from "../lib/live2dSettings";
import { inspectLive2DModelBundle } from "../lib/live2dBundle";

// Asset paths: in the Tauri app, resolve to convertFileSrc URLs via the backend.
// In browser-only / tauri-dev Vite, use /static/ middleware (same origin, relative URLs work).
export function toAssetUrl(relativePath: string): string {
  const clean = relativePath.replace(/^\/+/, "");
  return `/static/${clean}`;
}

export interface ResolvedAssetPath {
  path: string;
  root: "app_data" | "resources" | "dev";
}

export async function resolveAssetUrl(relativePath: string): Promise<string> {
  const clean = relativePath.replace(/^\/+/, "");
  if (isViteDevHost()) {
    return withCacheBust(toAssetUrl(clean));
  }
  try {
    const resolved = await invoke<ResolvedAssetPath>("resolve_asset_path", { path: clean });
    if (resolved.root === "app_data" || resolved.root === "resources") {
      return convertFileSrc(resolved.path);
    }
    if (resolved.root === "dev") {
      return toAssetUrl(clean);
    }
    console.warn("[assets] Unknown asset root; using /static/ fallback:", clean, resolved.root);
    return toAssetUrl(clean);
  } catch (err) {
    if (clean.startsWith("models/")) {
      return `/${clean}`;
    }
    console.warn("[assets] Falling back to /static/ URL for", clean, err);
    return toAssetUrl(clean);
  }
}

/** Live2D settings JSON plus moc/textures must share a directory in the URL path. */
export async function resolveLive2DModelUrl(
  relativePath: string,
  modelId?: string,
): Promise<string> {
  const clean = relativePath.replace(/^\/+/, "");
  if (isViteDevHost()) {
    return withCacheBust(toAssetUrl(clean));
  }
  try {
    const [resolved, json] = await Promise.all([
      invoke<ResolvedAssetPath>("resolve_asset_path", { path: clean }),
      invoke<string>("read_asset_text", { path: clean }),
    ]);
    let settings = JSON.parse(
      json.replace(/^\uFEFF/, ""),
    ) as Parameters<typeof rewriteLive2DFileReferences>[0];
    const model3Dir = dirnamePath(resolved.path);
    let dir = model3Dir;
    let mocOverride: string | undefined;

    if (modelId) {
      try {
        const bundle = await inspectLive2DModelBundle(modelId);
        // Resolve Moc against model3Dir in case .model3.json sits in a nested subfolder
        if (settings.FileReferences?.Moc) {
          mocOverride = convertFileSrc(joinDir(model3Dir, settings.FileReferences.Moc));
        }
        settings = mergeBundleIntoModelSettings(settings, bundle);
        // Bundle paths are relative to rootDir so resolve merged refs against rootDir
        dir = bundle.rootDir;
      } catch (bundleErr) {
        console.warn("[assets] Bundle inspect skipped:", modelId, bundleErr);
      }
    }

    const rewritten = rewriteLive2DFileReferences(settings, (rel) =>
      convertFileSrc(joinDir(dir, rel)),
    );
    if (mocOverride && rewritten.FileReferences) {
      rewritten.FileReferences.Moc = mocOverride;
    }
    return URL.createObjectURL(new Blob([JSON.stringify(rewritten)], { type: "application/json" }));
  } catch (err) {
    if (clean.startsWith("models/")) {
      return withCacheBust(`/${clean}`);
    }
    if (typeof window !== "undefined" && "__TAURI_INTERNALS__" in window) {
      const reason = err instanceof Error ? err.message : String(err);
      throw new Error(`Failed to resolve Live2D model (${clean}): ${reason}`);
    }
    console.warn("[assets] Live2D rewrite failed; using /static/ fallback:", clean, err);
    return withCacheBust(toAssetUrl(clean));
  }
}

// Config
export async function getConfig(): Promise<AppConfig> {
  return invoke<AppConfig>("config_get");
}

export async function saveConfig(config: Partial<AppConfig>) {
  return invoke("config_save", { config });
}

export async function setActiveCharacter(characterId: string) {
  return invoke("config_set_active_character", { characterId });
}

export async function resetAllAppData() {
  return invoke("config_reset_all");
}

export async function resetOnboarding() {
  return invoke("config_reset_onboarding");
}

export interface AgentSetupStatusResponse {
  prerequisites: {
    node_available: boolean;
    npx_available: boolean;
    node_version: string | null;
    npx_version: string | null;
  };
  agent: {
    preset: string;
    ready: boolean;
    system_path: boolean;
    needs_node: boolean;
    detail: string;
    install_source: "system" | "npx" | "none";
    system_command: string | null;
    cli_command?: string | null;
  };
}

export async function getAgentSetupStatus(preset: string, program?: string | null) {
  return invoke<AgentSetupStatusResponse>("agent_setup_status", {
    preset,
    program: program ?? null,
  });
}

export async function installAgentSetup(preset: string) {
  return invoke<AgentSetupStatusResponse>("agent_setup_install", { preset });
}

export interface AgentModelsResponse {
  models: { id: string; name: string; description: string | null; group: string | null }[];
  current_model: string | null;
  supported: boolean;
}

export async function getAgentModels(config: AgentConfig) {
  return invoke<AgentModelsResponse>("agent_models_list", { config });
}

// Characters
export async function listCharacters() {
  return invoke<CharacterSummary[]>("characters_list");
}

export async function createCharacter(data: {
  name: string;
  personality: string;
  modelId: string;
  voice: string;
  vibe: string;
  relationshipStyle: string;
  speechStyle: string;
  userName: string;
  userAbout: string;
}) {
  return invoke<string>("characters_create", {
    name: data.name,
    personality: data.personality,
    modelId: data.modelId,
    voice: data.voice,
    vibe: data.vibe,
    relationshipStyle: data.relationshipStyle,
    speechStyle: data.speechStyle,
    userName: data.userName,
    userAbout: data.userAbout,
  });
}

export async function deleteCharacter(id: string) {
  return invoke<void>("characters_delete", { id });
}

// Models
export async function listModels() {
  return invoke<ModelInfo[]>("models_list");
}

export async function importLive2DModel() {
  return invoke<ModelInfo | null>("models_import_live2d_dialog");
}

export async function importVRMModel() {
  return invoke<ModelInfo | null>("models_import_vrm_dialog");
}

export async function installMarketplaceModel(modelId: string, url: string) {
  return invoke<ModelInfo>("models_install_from_url", { modelId, url });
}

export async function deleteModel(modelId: string, modelType: string) {
  return invoke<void>("models_delete", { modelId, modelType });
}

// Chat
export async function sendChat(characterId: string, message: string, requestId: string) {
  return invoke("chat_send", { characterId, message, requestId });
}

export async function saveChatAttachment(filename: string, dataBase64: string) {
  return invoke<string>("chat_save_attachment", { filename, dataBase64 });
}

export async function cancelChat() {
  return invoke("chat_cancel");
}

export async function confirmToolCall(permissionId: string, approved: boolean) {
  return invoke("chat_tool_confirm", { permissionId, approved });
}

export async function getChatHistory(characterId: string) {
  return invoke<SessionMessage[]>("chat_history", { characterId });
}

export async function clearChat(characterId: string) {
  return invoke("chat_clear", { characterId });
}

export async function transcribeVoice(audioBase64: string, mimeType: string) {
  return invoke<string>("voice_transcribe", { audioBase64, mimeType });
}

export async function transcribeVoiceLocal(pcmBase64: string) {
  return invoke<string>("voice_transcribe_local", { pcmBase64 });
}

// Memory
export async function getMemorySnapshot(characterId: string): Promise<MemorySnapshot> {
  return invoke<MemorySnapshot>("memory_snapshot", { characterId });
}

export async function addMemoryFact(characterId: string, text: string): Promise<MemoryFact> {
  return invoke<MemoryFact>("memory_add_fact", { characterId, text });
}

export async function updateMemoryFact(
  characterId: string,
  factId: string,
  text: string,
): Promise<MemoryFact> {
  return invoke<MemoryFact>("memory_update_fact", { characterId, factId, text });
}

export async function forgetMemoryFact(characterId: string, factId: string): Promise<void> {
  return invoke("memory_forget_fact", { characterId, factId });
}

export async function forgetMemoryMoment(characterId: string, momentId: string): Promise<void> {
  return invoke("memory_forget_moment", { characterId, momentId });
}

export async function resetMemory(characterId: string): Promise<void> {
  return invoke("memory_reset", { characterId });
}

// Expressions
export async function getSupportedExpressions() {
  return invoke<string[]>("expressions_supported");
}

export async function getModelExpressions(modelId: string) {
  return invoke<string[]>("expressions_model_list", { modelId });
}

export async function getExpressions(modelId: string) {
  return invoke<Record<string, string>>("expressions_get", { modelId });
}

export async function saveExpressions(
  modelId: string,
  mapping: Record<string, string>,
) {
  return invoke("expressions_save", { modelId, mapping });
}

// TTS
export async function getVoices(provider: string) {
  return invoke<{ id: string; name: string }[]>("tts_voices", { provider });
}

export async function previewVoice(provider: string, voice: string, apiKey?: string, text?: string) {
  return invoke<number[]>("tts_preview", { provider, voice, apiKey: apiKey || null, text: text || null });
}

// Window
export async function toggleMiniMode(selectedCharacterId?: string) {
  return invoke("window_toggle_mini", {
    selectedCharacterId: selectedCharacterId || null,
  });
}

export async function expandWindow() {
  return invoke("window_expand");
}

export async function toggleFreeroamMode(selectedCharacterId?: string) {
  return invoke("window_toggle_freeroam", {
    selectedCharacterId: selectedCharacterId || null,
  });
}

export async function setAlwaysOnTop(enabled: boolean) {
  return invoke("window_set_always_on_top", { enabled });
}

export interface DesktopItem {
  name: string;
  path: string;
  is_dir: boolean;
}

export async function listDesktopItems() {
  return invoke<DesktopItem[]>("desktop_list_items");
}

export async function openDesktopItem(path: string) {
  return invoke("desktop_open_item", { path });
}

// Multi-Monitor Awareness
export interface MonitorInfo {
  name: string;
  x: number;
  y: number;
  width: number;
  height: number;
}

export async function listMonitors() {
  return invoke<MonitorInfo[]>("window_list_monitors");
}

export async function rememberMonitor() {
  return invoke<MonitorInfo | null>("window_remember_monitor");
}

export async function moveToMonitor(monitorName: string) {
  return invoke<boolean>("window_move_to_monitor", { monitorName });
}

// Offline / AFK Auto-Reply & Reactions
export interface AutoReplyConfig {
  enabled: boolean;
  platform: string;
  contact_filter: string;
  mode: "reply" | "react" | "both";
  reply_text: string;
  reaction: "heart" | "like" | "laugh" | "wow" | "sad";
  poll_interval_secs: number;
}

export interface AutoReplyLog {
  timestamp: number;
  platform: string;
  target: string;
  action: string;
  detail: string;
}

export interface AutoReplyStatus {
  config: AutoReplyConfig;
  logs: AutoReplyLog[];
}

export async function autoReplyGet() {
  return invoke<AutoReplyStatus>("auto_reply_get");
}

export async function autoReplySet(config: AutoReplyConfig) {
  return invoke<AutoReplyStatus>("auto_reply_set", { config });
}

// Private Banter Vault
export interface BanterEntry {
  id: string;
  kind: "joke" | "milestone" | "tease";
  text: string;
  created_at: number;
  times_recalled: number;
}

export async function banterList() {
  return invoke<BanterEntry[]>("banter_list");
}

export async function banterAdd(kind: BanterEntry["kind"], text: string) {
  return invoke<BanterEntry>("banter_add", { kind, text });
}

export async function banterDelete(id: string) {
  return invoke<boolean>("banter_delete", { id });
}

// Sandboxed Mischief Protocol
export async function mischiefDropNote(customText?: string) {
  return invoke<string>("mischief_drop_note", { customText: customText || null });
}

export async function mischiefFakeAlert(customMessage?: string) {
  return invoke<{ title: string; message: string; expression: string; is_playful_fake: boolean; timestamp: number }>(
    "mischief_fake_alert",
    { customMessage: customMessage || null },
  );
}

// Long-Term Episodic, Entity, Firsts, Journal, Grudge, Boundary & Ritual Memory
export async function longMemoryGet() {
  return invoke<Record<string, unknown>>("long_memory_get");
}

export async function longMemoryWriteJournal(summary: string, mood: string) {
  return invoke("long_memory_write_journal", { summary, mood });
}

export async function longMemoryAddFirst(category: string, description: string) {
  return invoke("long_memory_add_first", { category, description });
}

export async function longMemoryAddBoundary(kind: "dislike" | "avoid" | "style", text: string) {
  return invoke("long_memory_add_boundary", { kind, text });
}

export async function longMemoryCompleteRitual(id: string) {
  return invoke<boolean>("long_memory_complete_ritual", { id });
}

// Habit Learning & Wellness Nudges
export async function habitsGet() {
  return invoke<Record<string, unknown>>("habits_get");
}

export async function habitsRecord(hour: number, label: string) {
  return invoke("habits_record", { hour, label });
}

export async function habitsSnoozeWellness(minutes?: number) {
  return invoke<number>("habits_snooze_wellness", { minutes: minutes ?? 90 });
}

// Phase 11 Context Awareness
export async function contextActiveProfile() {
  return invoke<{ category: string; tone: string; overlay_scale: number; allow_interruptions: boolean; process: string; title: string }>(
    "context_active_profile",
  );
}

export async function contextNowPlaying() {
  return invoke<{ active: boolean; source: string; title: string }>("context_now_playing");
}

export async function contextDescribeScene() {
  return invoke<string>("context_describe_scene");
}

export async function contextNotificationDigest() {
  return invoke<string>("context_notification_digest");
}

export async function contextClipboardSafe() {
  return invoke<string | null>("context_clipboard_safe");
}

export async function contextScheduleImportIcs(icsText: string) {
  return invoke<number>("context_schedule_import_ics", { icsText });
}

// Phase 12 Soul Engine (opinions, daily mood seed, disagreement budget, encrypted vault, milestones, snapshot, privacy lock)
export async function soulGetStatus() {
  return invoke<Record<string, unknown>>("soul_get_status");
}

export async function soulSetOpinion(topic: string, stance: string, reason: string) {
  return invoke("soul_set_opinion", { topic, stance, reason });
}

export async function soulPrivacyLock(locked: boolean) {
  return invoke<boolean>("soul_privacy_lock", { locked });
}

export async function soulVaultList(currentCloseness: number) {
  return invoke<Array<{ id: string; title: string; required_closeness: number; unlocked: boolean; content: string }>>(
    "soul_vault_list",
    { currentCloseness },
  );
}

export async function soulVaultAdd(title: string, content: string, requiredCloseness: number) {
  return invoke("soul_vault_add", { title, content, requiredCloseness });
}

export async function soulMilestones(currentCloseness: number) {
  return invoke<Array<{ level: number; title: string; unlocked: boolean; reward: string }>>(
    "soul_milestones",
    { currentCloseness },
  );
}

export async function soulSaveSnapshot(mood: string, expression: string, lastNote: string) {
  return invoke("soul_save_snapshot", { mood, expression, lastNote });
}

export async function soulEnsureDaemon() {
  return invoke<boolean>("soul_ensure_daemon");
}

export async function getActiveWindowRect() {
  return invoke<{ left: number; top: number; width: number; height: number } | null>(
    "get_active_window_rect",
  );
}

// Phase 13 Heart & Presence Engine
export async function heartGetStatus() {
  return invoke<Record<string, unknown>>("heart_get_status");
}

export async function heartClearUnfinished() {
  return invoke("heart_clear_unfinished");
}

export async function heartAnswerDailyQuestion(answer: string) {
  return invoke("heart_answer_daily_question", { answer });
}

export async function heartSetCareMode(active: boolean, reason?: string) {
  return invoke<boolean>("heart_set_care_mode", { active, reason: reason ?? null });
}

export async function heartReactSong(reaction: "loved" | "liked" | "meh" | "skipped") {
  return invoke<Record<string, unknown> | null>("heart_react_song", { reaction });
}

export async function heartAddKeepsake(title: string, icon: string, story: string) {
  return invoke<Record<string, unknown>>("heart_add_keepsake", { title, icon, story });
}

export async function heartSetNickname(nickname: string, stuck: boolean) {
  return invoke<string>("heart_set_nickname", { nickname, stuck });
}

export async function heartStartRepair(reason: string) {
  return invoke<Record<string, unknown>>("heart_start_repair", { reason });
}

export async function heartRepairStep(reset?: boolean) {
  return invoke<Record<string, unknown>>("heart_repair_step", { reset: reset ?? false });
}

export async function heartSetSharedSilence(active: boolean) {
  return invoke<boolean>("heart_set_shared_silence", { active });
}

export async function heartWorkComment(windowTitle: string) {
  return invoke<string | null>("heart_work_comment", { windowTitle });
}

// Phase 14 Presence, Wake-Word, Tray-First, Global Hotkey & Auto-Start
export interface PresenceConfig {
  wake_names: string[];
  tray_first: boolean;
  overlay_enabled: boolean;
  global_hotkey: string;
  auto_start: boolean;
}

export async function presenceGetConfig() {
  return invoke<PresenceConfig>("presence_get_config");
}

export async function presenceSetWakeNames(names: string[]) {
  return invoke<PresenceConfig>("presence_set_wake_names", { names });
}

export async function presenceSetTrayFirst(enabled: boolean) {
  return invoke<PresenceConfig>("presence_set_tray_first", { enabled });
}

export async function presenceSetOverlayEnabled(enabled: boolean) {
  return invoke<PresenceConfig>("presence_set_overlay_enabled", { enabled });
}

export async function presenceSetHotkey(hotkey: string) {
  return invoke<PresenceConfig>("presence_set_hotkey", { hotkey });
}

export async function presenceSetAutostart(enabled: boolean) {
  return invoke<PresenceConfig>("presence_set_autostart", { enabled });
}

export async function presenceWakeSummon() {
  return invoke("presence_wake_summon");
}

// Phase 15 Voice Identity, Wake Ack, Speaker ID, Tone Sensing & User-Voice Drafting
export async function voiceIdentityGet() {
  return invoke<Record<string, unknown>>("voice_identity_get");
}

export async function voiceIdentitySet(identity: Record<string, unknown>) {
  return invoke<Record<string, unknown>>("voice_identity_set", { identity });
}

export async function voiceIdentityAckPhrase() {
  return invoke<string | null>("voice_identity_ack_phrase");
}

export async function voiceSpeakerEnroll(rms: number, zcr: number, pitchHz: number, label?: string) {
  return invoke<Record<string, unknown>>("voice_speaker_enroll", {
    label: label ?? null,
    rms,
    zcr,
    pitchHz,
  });
}

export async function voiceSpeakerVerify(rms: number, zcr: number, pitchHz: number) {
  return invoke<{ enrolled: boolean; matched: boolean; confidence: number; label: string }>(
    "voice_speaker_verify",
    { rms, zcr, pitchHz },
  );
}

export async function voiceToneAnalyze(rms: number, zcr: number, pitchHz: number, wpm: number) {
  return invoke<{ tone: string; confidence: number; guidance: string; updated_at: number }>(
    "voice_tone_analyze",
    { rms, zcr, pitchHz, wpm },
  );
}

export async function voiceStyleLearn(sample: string, defaultSignoff?: string) {
  return invoke<Record<string, unknown>>("voice_style_learn", {
    sample,
    defaultSignoff: defaultSignoff ?? null,
  });
}

export async function voiceDraftReply(recipientKind: string, incomingMessage: string, intent: string) {
  return invoke<string>("voice_draft_reply", { recipientKind, incomingMessage, intent });
}

// Phase 16 Body & Stage Presence (drag reactions, wardrobe/outfits, screen events, camera glance, victory cheer)
export interface BodyReactionEvent {
  gesture: string;
  expression: string;
  message: string;
  duration_ms: number;
}

export interface OutfitPreset {
  id: string;
  name: string;
  vibe: string;
  description: string;
  default_pose: string;
  accessory: string;
  best_hours: string;
}

export async function bodyDragReaction(speed: number) {
  return invoke<BodyReactionEvent>("body_drag_reaction", { speed });
}

export async function bodyGetWardrobe() {
  return invoke<{ active: OutfitPreset; auto_outfit: boolean; outfits: OutfitPreset[] }>(
    "body_get_wardrobe",
  );
}

export async function bodySetOutfit(outfitId: string, autoOutfit: boolean) {
  return invoke<OutfitPreset>("body_set_outfit", { outfitId, autoOutfit });
}

export async function bodyAddCustomOutfit(outfit: OutfitPreset) {
  return invoke<OutfitPreset[]>("body_add_custom_outfit", { outfit });
}

export async function bodyReactScreenEvent(kind: string, title: string) {
  return invoke<BodyReactionEvent>("body_react_screen_event", { kind, title });
}

export async function bodyTriggerGesture(gesture: "victory_cheer" | "glance_camera", reason?: string) {
  return invoke<BodyReactionEvent>("body_trigger_gesture", { gesture, reason: reason ?? null });
}

// Phase 17 Shared Moments & Rituals (watch-along, focus buddy, bedtime story, "Us" calendar, scrapbook, surprises)
export async function momentsGetStatus() {
  return invoke<Record<string, unknown>>("moments_get_status");
}

export async function momentsStartWatch(title: string) {
  return invoke<Record<string, unknown>>("moments_start_watch", { title });
}

export async function momentsWatchReact(note: string) {
  return invoke("moments_watch_react", { note });
}

export async function momentsEndWatch(summaryNote?: string) {
  return invoke("moments_end_watch", { summaryNote: summaryNote ?? null });
}

export async function momentsSetFocusBuddy(active: boolean) {
  return invoke<boolean>("moments_set_focus_buddy", { active });
}

export async function setWatchAlongEnabled(enabled: boolean) {
  return invoke<void>("set_watch_along", { enabled });
}

export async function momentsTellStory() {
  return invoke<{ title: string; story: string }>("moments_tell_story");
}

export async function momentsCalendarList() {
  return invoke<Array<Record<string, unknown>>>("moments_calendar_list");
}

export async function momentsCalendarAdd(title: string, dateMmdd: string, kind: string, note: string) {
  return invoke<Record<string, unknown>>("moments_calendar_add", { title, dateMmdd, kind, note });
}

export async function momentsScrapbookList() {
  return invoke<Array<Record<string, unknown>>>("moments_scrapbook_list");
}

export async function momentsScrapbookAdd(
  kind: string,
  title: string,
  caption: string,
  imagePath?: string,
) {
  return invoke<Record<string, unknown>>("moments_scrapbook_add", {
    kind,
    title,
    caption,
    imagePath: imagePath ?? null,
  });
}

export async function momentsSurprisePlan(kind?: "themed_day" | "chosen_song" | "note") {
  return invoke<Record<string, unknown>>("moments_surprise_plan", { kind: kind ?? null });
}

export async function momentsSurpriseReveal(id: string) {
  return invoke<Record<string, unknown> | null>("moments_surprise_reveal", { id });
}

// Phase 18 Assistant & Silent Guard (handoff summary, reminders, guard mode, recap, quiet alarm/timer)
export async function assistGetStatus() {
  return invoke<{ guard_enabled: boolean; reminders: unknown[]; timers: unknown[] }>(
    "assist_get_status",
  );
}

export async function assistHandoffSummary(beforeText: string, afterText: string) {
  return invoke<string>("assist_handoff_summary", { beforeText, afterText });
}

export async function assistAddReminder(message: string, delaySeconds: number) {
  return invoke<Record<string, unknown>>("assist_add_reminder", { message, delaySeconds });
}

export async function assistAckReminder(id: string) {
  return invoke<boolean>("assist_ack_reminder", { id });
}

export async function assistListReminders() {
  return invoke<Array<Record<string, unknown>>>("assist_list_reminders");
}

export async function assistSetGuardMode(enabled: boolean) {
  return invoke<boolean>("assist_set_guard_mode", { enabled });
}

export async function assistCheckErrorText(screenText: string) {
  return invoke<string | null>("assist_check_error_text", { screenText });
}

export async function assistConversationRecap() {
  return invoke<string>("assist_conversation_recap");
}

export async function assistSetTimer(
  label: string,
  durationSeconds: number,
  kind?: "timer" | "alarm",
) {
  return invoke<Record<string, unknown>>("assist_set_timer", {
    label,
    durationSeconds,
    kind: kind ?? null,
  });
}

export async function assistCancelTimer(id: string) {
  return invoke<boolean>("assist_cancel_timer", { id });
}

export async function assistListTimers() {
  return invoke<Array<Record<string, unknown>>>("assist_list_timers");
}

// OS-level Wake-Word Launcher & Auto-Play Song on YouTube
export async function presenceGetWakeLauncher() {
  return invoke<boolean>("presence_get_wake_launcher");
}

export async function presenceSetWakeLauncher(enabled: boolean) {
  return invoke<boolean>("presence_set_wake_launcher", { enabled });
}

export async function mediaPlaySong(query?: string) {
  return invoke<string>("media_play_song", { query: query ?? null });
}

export async function mediaGenerateImage(prompt: string) {
  return invoke<{ prompt: string; path: string; filename: string; data_uri: string }>(
    "media_generate_image",
    { prompt },
  );
}

export async function mediaProxyUrl(url: string) {
  return invoke<string>("media_proxy_url", { url });
}

// Live Agent / API Usage & Health Monitor
export interface AgentMetrics {
  total_turns: number;
  turns_today: number;
  errors_today: number;
  rate_limits_today: number;
  last_latency_ms: number;
  avg_latency_ms: number;
  last_error: string | null;
  last_used_at: number;
}

export interface AgentUsageStatus {
  preset: string;
  model: string;
  rate_limited: boolean;
  last_error: string | null;
  recent_errors: number;
  turns_today: number;
  total_turns: number;
  avg_latency_ms: number;
  all_agents: Record<string, AgentMetrics>;
  daemon_online: boolean;
  daemon_queue_len: number;
  generated_images_count: number;
  generated_images_mb: number;
  log_path: string | null;
}

export async function agentUsageStatus() {
  return invoke<AgentUsageStatus>("agent_usage_status");
}

export async function cdpGetStatus() {
  return invoke<boolean>("cdp_get_status");
}

export async function cdpLaunchBrowser(url?: string) {
  return invoke<boolean>("cdp_launch_browser", { url: url ?? null });
}

// Live2D Studio (catalog, overrides, custom motions & expressions)
export interface CustomAssetEntry {
  name: string;
  json: Record<string, unknown>;
}

export interface CustomAssetsList {
  motions: CustomAssetEntry[];
  expressions: CustomAssetEntry[];
}

export async function live2dSaveCatalog(modelId: string, catalogJson: unknown) {
  return invoke<void>("live2d_save_catalog", { modelId, catalogJson });
}

export async function live2dGetCatalog(modelId: string) {
  return invoke<Record<string, unknown> | null>("live2d_get_catalog", { modelId });
}

export async function live2dSaveOverrides(modelId: string, overridesJson: unknown) {
  return invoke<void>("live2d_save_overrides", { modelId, overridesJson });
}

export async function live2dGetOverrides(modelId: string) {
  return invoke<Record<string, unknown> | null>("live2d_get_overrides", { modelId });
}

export async function live2dListCustomAssets(modelId: string) {
  return invoke<CustomAssetsList>("live2d_list_custom_assets", { modelId });
}

export async function live2dSaveCustomMotion(modelId: string, name: string, json: unknown) {
  return invoke<void>("live2d_save_custom_motion", { modelId, name, json });
}

export async function live2dSaveCustomExpression(modelId: string, name: string, json: unknown) {
  return invoke<void>("live2d_save_custom_expression", { modelId, name, json });
}

export async function live2dDeleteCustomAsset(
  modelId: string,
  kind: "motion" | "expression",
  name: string,
) {
  return invoke<void>("live2d_delete_custom_asset", { modelId, kind, name });
}

export async function live2dSetActiveModel(modelId: string) {
  return invoke<void>("live2d_set_active_model", { modelId });
}
