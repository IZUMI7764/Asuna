import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import {
  live2dDeleteCustomAsset,
  live2dGetOverrides,
  live2dListCustomAssets,
  live2dSaveCustomExpression,
  live2dSaveCustomMotion,
  live2dSaveOverrides,
  type CustomAssetEntry,
} from "../../api/tauri";
import {
  deleteLive2DModel,
  importLive2DModel,
  listLive2DModels,
  openLive2DModelsFolder,
  pickLive2DModelSource,
  setCompanionLive2DModel,
  type Live2DModelEntry,
} from "../../lib/live2dModels";
import { autoMapLive2DModel, clearLive2DBundleCache } from "../../lib/live2dBundle";
import type {
  ChoreographyMode,
  Live2DCatalog,
  Live2DController,
  Live2DParamCategory,
} from "../../lib/live2dCatalog";
import { LIVE2D_GESTURES } from "../../lib/live2dGestures";
import { motion3JsonToLive2DClip, type Motion3Json } from "../../lib/live2dClipEngine";
import { buildExp3Json, buildMotion3Json, type SimpleKeyframe } from "../../lib/motion3Builder";
import { CloseIcon, IconButton } from "../ui";
import {
  WardrobeStrip,
  loadWardrobePresets,
  saveWardrobePreset,
  type WardrobePreset,
} from "./WardrobeStrip";
import { KeyframeTimeline, type TimelineKeyframe } from "./KeyframeTimeline";

type StudioTab = "models" | "motions" | "expressions" | "params" | "creator" | "hits" | "files";

function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(0)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

const HIT_BINDINGS_STORAGE_KEY = "asuna.live2d.hit_bindings.v1";

const FRIENDLY_EXPRESSIONS = [
  "happy",
  "blush",
  "smirk",
  "sad",
  "angry",
  "surprised",
  "sleepy",
  "thinking",
  "excited",
  "embarrassed",
  "neutral",
];

const PARAM_CATEGORIES: Array<{ id: Live2DParamCategory | "all" | "parts"; label: string }> = [
  { id: "all", label: "All" },
  { id: "eyes", label: "Eyes" },
  { id: "brows", label: "Brows" },
  { id: "mouth", label: "Mouth" },
  { id: "head", label: "Head" },
  { id: "body", label: "Body" },
  { id: "arms", label: "Arms" },
  { id: "physics", label: "Physics" },
  { id: "prop", label: "Props" },
  { id: "parts", label: "Parts" },
];

export function Live2DStudioDrawer({
  open,
  onClose,
  controller,
  catalog,
  activeCompanionId,
  onModelChanged,
  onOpenExpressionMapping,
  choreographyMode,
  onChoreographyModeChange,
  debugHudEnabled,
  onToggleDebugHud,
}: {
  open: boolean;
  onClose: () => void;
  controller: Live2DController | null;
  catalog: Live2DCatalog | null;
  activeCompanionId?: string;
  onModelChanged?: (modelId: string) => void;
  onOpenExpressionMapping?: () => void;
  choreographyMode: ChoreographyMode;
  onChoreographyModeChange: (mode: ChoreographyMode) => void;
  debugHudEnabled: boolean;
  onToggleDebugHud: () => void;
}) {
  const [tab, setTab] = useState<StudioTab>("motions");
  const [modelsList, setModelsList] = useState<Live2DModelEntry[]>([]);
  const [modelsLoading, setModelsLoading] = useState(false);
  const [importingModel, setImportingModel] = useState(false);
  const [switchingModelId, setSwitchingModelId] = useState<string | null>(null);
  const [switchAfterImport, setSwitchAfterImport] = useState(true);
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);
  const [deleteStudioData, setDeleteStudioData] = useState(true);
  const [deletingModelId, setDeletingModelId] = useState<string | null>(null);
  const [modelsError, setModelsError] = useState<string | null>(null);
  const [modelsSuccess, setModelsSuccess] = useState<string | null>(null);
  const [modelsDragOver, setModelsDragOver] = useState(false);
  const [customMotions, setCustomMotions] = useState<CustomAssetEntry[]>([]);
  const [customExprs, setCustomExprs] = useState<CustomAssetEntry[]>([]);
  const [pinnedProps, setPinnedProps] = useState<Record<string, boolean>>({});
  const [wardrobePresets, setWardrobePresets] = useState<WardrobePreset[]>([]);
  const [paramValues, setParamValues] = useState<Record<string, number>>({});
  const [partValues, setPartValues] = useState<Record<string, number>>({});
  const [paramSearch, setParamSearch] = useState("");
  const [paramCategory, setParamCategory] = useState<Live2DParamCategory | "all" | "parts">("all");
  const [showAllParams, setShowAllParams] = useState(false);
  const [showAllParts, setShowAllParts] = useState(false);
  const [showAllProps, setShowAllProps] = useState(false);
  const [autoMapping, setAutoMapping] = useState(false);
  const [statusMsg, setStatusMsg] = useState<string | null>(null);

  // Motion controls
  const [loopClip, setLoopClip] = useState(false);
  const [clipSpeed, setClipSpeed] = useState(1);

  // Creator state
  const [clipName, setClipName] = useState("custom_wave");
  const [clipDuration, setClipDuration] = useState(1.8);
  const [clipLoop, setClipLoop] = useState(false);
  const [creatorParam, setCreatorParam] = useState("ParamAngleZ");
  const [creatorKeys, setCreatorKeys] = useState<SimpleKeyframe[]>([
    { time: 0, value: 0, easing: "smooth" },
    { time: 0.6, value: 8, easing: "smooth" },
    { time: 1.2, value: -8, easing: "smooth" },
    { time: 1.8, value: 0, easing: "smooth" },
  ]);
  const [playheadSec, setPlayheadSec] = useState(0);
  const [importJsonText, setImportJsonText] = useState("");

  // Hit area bindings
  const [hitBindings, setHitBindings] = useState<Record<string, string>>(() => {
    try {
      const raw = localStorage.getItem(HIT_BINDINGS_STORAGE_KEY);
      return raw ? (JSON.parse(raw) as Record<string, string>) : {};
    } catch {
      return {};
    }
  });

  const studioId = catalog?.modelId || catalog?.modelName || "";

  const flash = (msg: string) => {
    setStatusMsg(msg);
    window.setTimeout(() => setStatusMsg(null), 2000);
  };

  const loadModels = useCallback(async () => {
    setModelsLoading(true);
    setModelsError(null);
    try {
      const list = await listLive2DModels(activeCompanionId);
      setModelsList(list);
    } catch (err) {
      setModelsError(err instanceof Error ? err.message : String(err));
    } finally {
      setModelsLoading(false);
    }
  }, [activeCompanionId]);

  useEffect(() => {
    if (!open) return;
    if (tab === "models" || modelsList.length === 0) {
      void loadModels();
    }
  }, [open, tab, activeCompanionId, loadModels]);

  useEffect(() => {
    setParamValues({});
    setPartValues({});
    setPlayheadSec(0);
    setPinnedProps({});
    setCustomMotions([]);
    setCustomExprs([]);
    setShowAllParams(false);
    setShowAllParts(false);
    setShowAllProps(false);
    setWardrobePresets(studioId ? loadWardrobePresets(studioId) : []);
    if (!open || !studioId) return;
    live2dListCustomAssets(studioId)
      .then((res) => {
        setCustomMotions(res.motions || []);
        setCustomExprs(res.expressions || []);
      })
      .catch(() => {});
    live2dGetOverrides(studioId)
      .then((ov) => {
        if (!ov) return;
        if (ov.pinnedProps && typeof ov.pinnedProps === "object") {
          setPinnedProps(ov.pinnedProps as Record<string, boolean>);
        }
      })
      .catch(() => {});
  }, [open, studioId]);

  useEffect(() => {
    if (!catalog?.parameters.length) return;
    const firstReal = catalog.parameters.find((p) => !p.isDivider) ?? catalog.parameters[0];
    setCreatorParam((cur) =>
      catalog.parameters.some((p) => p.id === cur && !p.isDivider) ? cur : firstReal.id,
    );
  }, [catalog?.parameters]);

  const visibleCategories = useMemo(() => {
    if (!catalog) return [];
    const counts = new Map<string, number>();
    for (const p of catalog.parameters) {
      if (p.isDivider) continue;
      counts.set(p.category, (counts.get(p.category) ?? 0) + 1);
    }
    return PARAM_CATEGORIES.filter((c) => {
      if (c.id === "all") return true;
      if (c.id === "parts") return catalog.parts.length > 0;
      return (counts.get(c.id) ?? 0) > 0;
    });
  }, [catalog]);

  const filteredParams = useMemo(() => {
    if (!catalog || paramCategory === "parts") return [];
    const q = paramSearch.trim().toLowerCase();
    return catalog.parameters.filter((p) => {
      if (p.isDivider) return false;
      if (paramCategory !== "all" && p.category !== paramCategory) return false;
      if (q) {
        const hay = `${p.id} ${p.displayName ?? ""} ${p.groupName ?? ""}`.toLowerCase();
        if (!hay.includes(q)) return false;
      }
      return true;
    });
  }, [catalog, paramCategory, paramSearch]);

  const filteredParts = useMemo(() => {
    if (!catalog || paramCategory !== "parts") return [];
    const q = paramSearch.trim().toLowerCase();
    return catalog.parts.filter((p) => {
      if (!q) return true;
      return `${p.id} ${p.displayName ?? ""}`.toLowerCase().includes(q);
    });
  }, [catalog, paramCategory, paramSearch]);

  const handleImportFromPath = useCallback(async (sourcePath: string) => {
    setImportingModel(true);
    setModelsError(null);
    setModelsSuccess(null);
    try {
      const imported = await importLive2DModel(sourcePath);
      clearLive2DBundleCache(imported.id);
      if (switchAfterImport && activeCompanionId) {
        await setCompanionLive2DModel(activeCompanionId, imported.id);
        onModelChanged?.(imported.id);
        setModelsSuccess(`Imported and switched to "${imported.displayName}".`);
      } else {
        setModelsSuccess(`Imported "${imported.displayName}".`);
      }
      await loadModels();
    } catch (err) {
      setModelsError(err instanceof Error ? err.message : String(err));
    } finally {
      setImportingModel(false);
    }
  }, [switchAfterImport, activeCompanionId, onModelChanged, loadModels]);

  const importFromPathRef = useRef(handleImportFromPath);
  importFromPathRef.current = handleImportFromPath;

  useEffect(() => {
    if (!open || tab !== "models") return;
    let active = true;
    const unlistenPromise = getCurrentWebviewWindow().onDragDropEvent((event) => {
      if (!active) return;
      if (event.payload.type === "over" || event.payload.type === "enter") {
        setModelsDragOver(true);
      } else if (event.payload.type === "leave") {
        setModelsDragOver(false);
      } else if (event.payload.type === "drop") {
        setModelsDragOver(false);
        const dropped = event.payload.paths?.[0];
        if (dropped) {
          void importFromPathRef.current(dropped);
        }
      }
    });
    return () => {
      active = false;
      void unlistenPromise.then((fn) => fn());
    };
  }, [open, tab]);

  if (!open) return null;

  const persistOverrides = async (nextProps: Record<string, boolean>, nextMode = choreographyMode) => {
    if (!studioId) return;
    await live2dSaveOverrides(studioId, {
      pinnedProps: nextProps,
      choreographyMode: nextMode,
    });
  };

  const handleToggleProp = (paramId: string, next: boolean) => {
    controller?.toggleProp(paramId, next, 180);
    const updated = { ...pinnedProps, [paramId]: next };
    setPinnedProps(updated);
    void persistOverrides(updated).catch(() => {});
  };

  const handleSaveWardrobe = () => {
    if (!studioId) return;
    const name = window.prompt("Name this look:", "Cozy Focus");
    if (!name?.trim()) return;
    const preset: WardrobePreset = {
      id: `${Date.now()}`,
      name: name.trim(),
      moodTag: "custom",
      overrides: { ...pinnedProps },
      params: { ...paramValues },
    };
    setWardrobePresets(saveWardrobePreset(studioId, preset));
    flash(`Saved look "${preset.name}"`);
  };

  const handleApplyWardrobe = (preset: WardrobePreset) => {
    if (!controller || !catalog) return;
    const validParams = new Set(catalog.parameters.map((p) => p.id));
    for (const [id, on] of Object.entries(preset.overrides)) {
      controller.toggleProp(id, Boolean(on), 160);
    }
    for (const [id, value] of Object.entries(preset.params)) {
      if (validParams.has(id)) {
        controller.setParameter(id, value, 160);
      }
    }
    if (preset.defaultExpression) {
      controller.setExpression(preset.defaultExpression);
    }
    const nextProps = { ...preset.overrides };
    setPinnedProps(nextProps);
    setParamValues((prev) => ({ ...prev, ...preset.params }));
    void persistOverrides(nextProps).catch(() => {});
    flash(`Applied look "${preset.name}"`);
  };

  const handleSaveExpressionRecipe = async () => {
    if (!studioId) return;
    const name = window.prompt("Name this custom expression:", "custom_expr");
    if (!name?.trim()) return;
    const params = Object.entries(paramValues).map(([id, value]) => ({
      id,
      value,
      blend: "Overwrite" as const,
    }));
    if (params.length === 0) {
      flash("Move at least one slider first.");
      return;
    }
    const json = buildExp3Json(params);
    try {
      await live2dSaveCustomExpression(studioId, name.trim(), json);
      controller?.registerCustomExpression(name.trim(), json);
      const res = await live2dListCustomAssets(studioId);
      setCustomExprs(res.expressions || []);
      flash(`Saved expression "${name.trim()}"`);
    } catch (err) {
      flash(err instanceof Error ? err.message : String(err));
    }
  };

  const buildCurrentMotion = () =>
    buildMotion3Json({
      duration: clipDuration,
      loop: clipLoop,
      tracks: [{ target: "Parameter", id: creatorParam, keys: creatorKeys }],
    });

  const handlePreviewMotion = () => {
    const json = buildCurrentMotion();
    controller?.playClip(motion3JsonToLive2DClip(clipName, json, "additive"), {
      loop: clipLoop,
      speed: clipSpeed,
    });
  };

  const handleSaveMotion = async () => {
    if (!studioId) return;
    const json = buildCurrentMotion();
    try {
      await live2dSaveCustomMotion(studioId, clipName.trim() || "custom_motion", json);
      controller?.registerCustomMotion("Custom", clipName.trim() || "custom_motion", json);
      const res = await live2dListCustomAssets(studioId);
      setCustomMotions(res.motions || []);
      flash(`Saved "${clipName.trim()}"`);
    } catch (err) {
      flash(err instanceof Error ? err.message : String(err));
    }
  };

  const handleDeleteMotion = async (name: string) => {
    if (!studioId) return;
    await live2dDeleteCustomAsset(studioId, "motion", name);
    const res = await live2dListCustomAssets(studioId);
    setCustomMotions(res.motions || []);
    flash(`Deleted "${name}"`);
  };

  const handleHitBindingChange = (area: string, action: string) => {
    const next = { ...hitBindings, [area]: action };
    if (!action) delete next[area];
    setHitBindings(next);
    try {
      localStorage.setItem(HIT_BINDINGS_STORAGE_KEY, JSON.stringify(next));
    } catch {
      /* ignore */
    }
  };

  const handleSwitchModel = async (modelId: string) => {
    if (!activeCompanionId) {
      setModelsError("No active companion selected.");
      return;
    }
    setSwitchingModelId(modelId);
    setModelsError(null);
    setModelsSuccess(null);
    try {
      await setCompanionLive2DModel(activeCompanionId, modelId);
      setModelsSuccess(`Switched to "${modelId}".`);
      onModelChanged?.(modelId);
      await loadModels();
    } catch (err) {
      setModelsError(err instanceof Error ? err.message : String(err));
    } finally {
      setSwitchingModelId(null);
    }
  };

  const handleImportModelClick = async (mode: "folder" | "file" = "folder") => {
    try {
      const picked = await pickLive2DModelSource(mode);
      if (!picked) return;
      await handleImportFromPath(picked);
    } catch (err) {
      setModelsError(err instanceof Error ? err.message : String(err));
    }
  };

  const handleConfirmDeleteModel = async (modelId: string) => {
    setDeletingModelId(modelId);
    setModelsError(null);
    setModelsSuccess(null);
    try {
      await deleteLive2DModel(modelId, deleteStudioData);
      clearLive2DBundleCache(modelId);
      setConfirmDeleteId(null);
      setModelsSuccess(`Deleted "${modelId}".`);
      await loadModels();
    } catch (err) {
      setModelsError(err instanceof Error ? err.message : String(err));
    } finally {
      setDeletingModelId(null);
    }
  };

  const tabs: Array<{ id: StudioTab; label: string }> = [
    { id: "models", label: "Models" },
    { id: "motions", label: "Motions" },
    { id: "expressions", label: "Expr" },
    { id: "params", label: "Props" },
    { id: "creator", label: "Creator" },
    { id: "hits", label: "Hits" },
    { id: "files", label: "Files" },
  ];

  const activeCreatorParam = catalog?.parameters.find((p) => p.id === creatorParam);
  const scrubCreatorParam = (timeSec: number) => {
    setPlayheadSec(timeSec);
    if (!controller || creatorKeys.length === 0) return;
    const sorted = [...creatorKeys].sort((a, b) => a.time - b.time);
    let val = sorted[0].value;
    if (timeSec >= sorted[sorted.length - 1].time) {
      val = sorted[sorted.length - 1].value;
    } else {
      for (let i = 0; i < sorted.length - 1; i++) {
        const a = sorted[i];
        const b = sorted[i + 1];
        if (timeSec >= a.time && timeSec <= b.time) {
          const span = Math.max(0.0001, b.time - a.time);
          const t = (timeSec - a.time) / span;
          val = a.value + (b.value - a.value) * t;
          break;
        }
      }
    }
    controller.setParameter(creatorParam, val, 0);
  };

  return (
    <aside className="squircle fixed inset-0 z-40 flex w-full shrink-0 flex-col overflow-hidden bg-surface pt-[env(safe-area-inset-top)] pb-[env(safe-area-inset-bottom)] shadow-soft animate-rise-in sm:static sm:z-auto sm:w-[410px] sm:rounded-panel sm:p-0">
      <div className="flex items-center justify-between gap-2 px-4 pt-4 pb-2">
        <div>
          <p className="text-sm font-semibold text-ink">Live2D Studio</p>
          <p className="text-[11px] text-ink-3">{catalog?.modelName || "No Live2D model loaded"}</p>
        </div>
        <div className="flex items-center gap-1.5">
          <button
            type="button"
            onClick={onToggleDebugHud}
            className={`rounded-full px-2 py-0.5 text-[10px] font-semibold transition-colors ${
              debugHudEnabled ? "bg-accent-100 text-accent-700" : "bg-well text-ink-3 hover:text-ink"
            }`}
          >
            HUD
          </button>
          <IconButton label="Close Studio" size="sm" onClick={onClose}>
            <CloseIcon className="h-4 w-4" />
          </IconButton>
        </div>
      </div>

      <div className="flex items-center gap-1 px-4 pb-2">
        {(["auto", "subtle", "manual"] as ChoreographyMode[]).map((m) => (
          <button
            key={m}
            type="button"
            onClick={() => {
              onChoreographyModeChange(m);
              void persistOverrides(pinnedProps, m).catch(() => {});
            }}
            className={`flex-1 rounded-full px-2 py-1 text-[11px] font-medium capitalize transition-colors ${
              choreographyMode === m
                ? "bg-accent-100 text-accent-700"
                : "bg-well text-ink-3 hover:text-ink"
            }`}
          >
            {m}
          </button>
        ))}
      </div>

      <div className="flex flex-wrap gap-1 border-b border-line/60 px-4 pb-2">
        {tabs.map((t) => (
          <button
            key={t.id}
            type="button"
            onClick={() => setTab(t.id)}
            className={`rounded-full px-2 py-1 text-[11px] font-medium transition-colors ${
              tab === t.id ? "bg-ink text-white" : "bg-well text-ink-2 hover:bg-well-2"
            }`}
          >
            {t.label}
          </button>
        ))}
      </div>

      {statusMsg && (
        <div className="mx-4 mt-2 rounded-lg bg-accent-100 px-3 py-1.5 text-xs text-accent-700">
          {statusMsg}
        </div>
      )}

      <div className="flex-1 space-y-4 overflow-y-auto px-4 py-3 scrollbar-thin">
        {tab === "models" ? (
          <div
            className={`space-y-3 rounded-card transition ${
              modelsDragOver ? "ring-2 ring-accent-500 ring-offset-2 ring-offset-surface" : ""
            }`}
          >
            <div className="flex flex-wrap items-center gap-2">
              <button
                type="button"
                disabled={importingModel}
                onClick={() => void handleImportModelClick("folder")}
                className="rounded-full bg-ink px-3 py-1.5 text-xs font-semibold text-white transition hover:bg-ink-2 disabled:opacity-50"
              >
                {importingModel ? "Importing…" : "+ Import model"}
              </button>
              <button
                type="button"
                disabled={importingModel}
                onClick={() => void handleImportModelClick("file")}
                className="rounded-full bg-well px-2.5 py-1.5 text-[11px] font-medium text-ink-2 transition hover:bg-well-2 hover:text-ink disabled:opacity-50"
                title="Pick a .model3.json file directly"
              >
                Pick .model3.json
              </button>
              <button
                type="button"
                onClick={() => void loadModels()}
                disabled={modelsLoading}
                className="rounded-full bg-well px-2.5 py-1.5 text-[11px] font-medium text-ink-2 transition hover:bg-well-2 hover:text-ink disabled:opacity-50"
                title="Refresh models list"
              >
                Refresh
              </button>
              <button
                type="button"
                onClick={() => void openLive2DModelsFolder().catch((err) => setModelsError(String(err)))}
                className="rounded-full bg-well px-2.5 py-1.5 text-[11px] font-medium text-ink-2 transition hover:bg-well-2 hover:text-ink"
                title="Open models folder"
              >
                Folder
              </button>
            </div>

            <label className="flex items-center gap-1.5 text-[11px] text-ink-2">
              <input
                type="checkbox"
                checked={switchAfterImport}
                onChange={(e) => setSwitchAfterImport(e.target.checked)}
                className="accent-ink"
              />
              Switch to new model after import
            </label>

            {modelsError && (
              <div className="rounded-lg bg-danger-soft px-3 py-2 text-xs text-danger">
                {modelsError}
              </div>
            )}
            {modelsSuccess && (
              <div className="rounded-lg bg-accent-100 px-3 py-2 text-xs text-ink">
                {modelsSuccess}
              </div>
            )}

            {modelsLoading && modelsList.length === 0 ? (
              <p className="py-6 text-center text-xs text-ink-3">Scanning Live2D models…</p>
            ) : modelsList.length === 0 ? (
              <p className="py-6 text-center text-xs text-ink-3">
                No Live2D models found yet. Click &ldquo;+ Import model&rdquo; to add one.
              </p>
            ) : (
              <div className="space-y-2">
                {modelsList.map((m) => {
                  const thumb = m.previewImage ? convertFileSrc(m.previewImage) : null;
                  const initials = m.displayName.slice(0, 2).toUpperCase();
                  const isUsed = m.usedBy.length > 0;
                  const deleteDisabled = m.isActive || m.isBuiltin || isUsed;
                  const deleteReason = m.isActive
                    ? "Active model cannot be deleted"
                    : m.isBuiltin
                      ? "Built-in model cannot be deleted"
                      : isUsed
                        ? `Used by ${m.usedBy.join(", ")}`
                        : "Delete model";
                  const confirming = confirmDeleteId === m.id;
                  const switching = switchingModelId === m.id;
                  return (
                    <div
                      key={m.id}
                      className={`rounded-card border p-2.5 transition ${
                        m.isActive ? "border-ink/40 bg-accent-50" : "border-line bg-surface-2"
                      }`}
                    >
                      <div className="flex items-start gap-2.5">
                        {thumb ? (
                          <img
                            src={thumb}
                            alt={m.displayName}
                            className="h-11 w-11 shrink-0 rounded-lg object-cover bg-well"
                          />
                        ) : (
                          <div className="flex h-11 w-11 shrink-0 items-center justify-center rounded-lg bg-well text-xs font-bold text-ink-2">
                            {initials}
                          </div>
                        )}
                        <div className="min-w-0 flex-1">
                          <p className="truncate text-xs font-semibold text-ink">{m.displayName}</p>
                          <div className="mt-1 flex flex-wrap gap-1 text-[10px]">
                            {m.isActive && (
                              <span className="rounded-full bg-ink px-1.5 py-0.5 font-semibold text-white">
                                Active
                              </span>
                            )}
                            {m.isBuiltin && (
                              <span className="rounded-full bg-well px-1.5 py-0.5 font-medium text-ink-2">
                                Built-in
                              </span>
                            )}
                            {!m.hasMapping && (
                              <span className="rounded-full bg-accent-200 px-1.5 py-0.5 font-medium text-ink">
                                Unmapped
                              </span>
                            )}
                            <span className="rounded-full bg-well px-1.5 py-0.5 text-ink-3">
                              {m.expressionCount} expr
                            </span>
                            <span className="rounded-full bg-well px-1.5 py-0.5 text-ink-3">
                              {formatBytes(m.sizeBytes)}
                            </span>
                          </div>
                          <div className="mt-2 flex flex-wrap items-center gap-1.5">
                            <button
                              type="button"
                              disabled={m.isActive || switching}
                              onClick={() => void handleSwitchModel(m.id)}
                              className={`rounded-full px-2.5 py-0.5 text-[11px] font-semibold transition ${
                                m.isActive
                                  ? "bg-well text-ink-3"
                                  : "bg-ink text-white hover:bg-ink-2 disabled:opacity-50"
                              }`}
                            >
                              {m.isActive ? "Active" : switching ? "Switching…" : "Use"}
                            </button>
                            {m.isActive && !m.hasMapping && (
                              <button
                                type="button"
                                onClick={() =>
                                  onOpenExpressionMapping
                                    ? onOpenExpressionMapping()
                                    : setTab("expressions")
                                }
                                className="rounded-full bg-accent-200 px-2 py-0.5 text-[10px] font-semibold text-ink transition hover:bg-accent-300"
                              >
                                Map faces
                              </button>
                            )}
                            <button
                              type="button"
                              disabled={deleteDisabled}
                              title={deleteReason}
                              onClick={() => {
                                setConfirmDeleteId(confirming ? null : m.id);
                                setDeleteStudioData(true);
                              }}
                              className="ml-auto rounded-full bg-well px-2 py-0.5 text-[10px] font-medium text-ink-2 transition hover:bg-danger-soft hover:text-danger disabled:opacity-40"
                            >
                              Delete
                            </button>
                          </div>
                        </div>
                      </div>
                      {confirming && (
                        <div className="mt-2 space-y-2 rounded-lg bg-well p-2 text-[11px]">
                          <label className="flex items-center gap-1.5 text-ink-2">
                            <input
                              type="checkbox"
                              checked={deleteStudioData}
                              onChange={(e) => setDeleteStudioData(e.target.checked)}
                              className="accent-ink"
                            />
                            Also delete saved Studio presets &amp; expression map
                          </label>
                          <div className="flex items-center gap-2">
                            <button
                              type="button"
                              disabled={deletingModelId === m.id}
                              onClick={() => void handleConfirmDeleteModel(m.id)}
                              className="rounded-full bg-danger px-2.5 py-0.5 text-[11px] font-semibold text-white disabled:opacity-50"
                            >
                              {deletingModelId === m.id ? "Deleting…" : "Confirm delete"}
                            </button>
                            <button
                              type="button"
                              onClick={() => setConfirmDeleteId(null)}
                              className="rounded-full bg-surface-2 px-2.5 py-0.5 text-[11px] font-medium text-ink-2"
                            >
                              Cancel
                            </button>
                          </div>
                        </div>
                      )}
                    </div>
                  );
                })}
              </div>
            )}
          </div>
        ) : !catalog ? (
          <p className="py-10 text-center text-xs text-ink-3">
            Load a Live2D model on the stage to inspect and animate it here.
          </p>
        ) : tab === "motions" ? (
          <>
            <div className="flex items-center gap-2 rounded-card bg-surface-2 p-2.5 text-xs shadow-soft">
              <button
                type="button"
                onClick={() => {
                  controller?.stopMotion();
                  controller?.stopClip();
                }}
                className="rounded-full bg-well px-2.5 py-1 font-medium text-ink hover:bg-well-2"
              >
                Stop
              </button>
              <label className="flex items-center gap-1 text-ink-2">
                <input
                  type="checkbox"
                  checked={loopClip}
                  onChange={(e) => setLoopClip(e.target.checked)}
                  className="accent-accent-500"
                />
                Loop
              </label>
              <div className="ml-auto flex items-center gap-1.5">
                <span className="text-[11px] text-ink-3">{clipSpeed.toFixed(1)}x</span>
                <input
                  type="range"
                  min={0.5}
                  max={1.8}
                  step={0.1}
                  value={clipSpeed}
                  onChange={(e) => setClipSpeed(Number(e.target.value))}
                  className="h-1.5 w-20 accent-accent-500"
                />
              </div>
            </div>

            <div>
              <p className="mb-1.5 text-[11px] font-semibold uppercase tracking-wide text-ink-3">
                Model Motion Groups
              </p>
              {Object.keys(catalog.motionGroups).length === 0 ? (
                <p className="text-xs text-ink-3">No embedded or loose motion files in this model.</p>
              ) : (
                <div className="flex flex-wrap gap-1.5">
                  {Object.entries(catalog.motionGroups).map(([group, count]) => (
                    <button
                      key={group}
                      type="button"
                      onClick={() => controller?.playMotion(group, undefined, 3)}
                      className="rounded-full bg-surface-2 px-2.5 py-1 text-xs font-medium text-ink shadow-soft hover:bg-peach-100"
                    >
                      {group} ({count})
                    </button>
                  ))}
                </div>
              )}
            </div>

            <details className="rounded-card bg-surface-2/60 p-2.5">
              <summary className="cursor-pointer select-none text-[11px] font-semibold uppercase tracking-wide text-ink-3">
                App Procedural Gestures ({Object.keys(LIVE2D_GESTURES).length})
              </summary>
              <div className="mt-2 flex flex-wrap gap-1.5">
                {Object.keys(LIVE2D_GESTURES).map((name) => (
                  <button
                    key={name}
                    type="button"
                    onClick={() => {
                      controller?.playClip(LIVE2D_GESTURES[name], { loop: loopClip, speed: clipSpeed });
                    }}
                    className="rounded-full bg-well px-2.5 py-1 text-xs font-medium text-ink-2 transition-colors hover:bg-accent-100 hover:text-accent-700"
                  >
                    {name.replace(/_/g, " ")}
                  </button>
                ))}
              </div>
            </details>

            <div>
              <p className="mb-1.5 text-[11px] font-semibold uppercase tracking-wide text-ink-3">
                Custom Motions ({customMotions.length})
              </p>
              {customMotions.length === 0 ? (
                <p className="text-xs text-ink-3">Use the Creator tab or ask Asuna to invent one!</p>
              ) : (
                <div className="space-y-1.5">
                  {customMotions.map((m) => (
                    <div
                      key={m.name}
                      className="flex items-center justify-between rounded-lg bg-surface-2 px-3 py-1.5 text-xs shadow-soft"
                    >
                      <button
                        type="button"
                        onClick={() =>
                          controller?.playClip(
                            motion3JsonToLive2DClip(m.name, m.json as unknown as Motion3Json, "additive"),
                            { loop: loopClip, speed: clipSpeed },
                          )
                        }
                        className="font-medium text-ink hover:text-accent-700"
                      >
                        ▶ {m.name}
                      </button>
                      <button
                        type="button"
                        onClick={() => void handleDeleteMotion(m.name)}
                        className="text-[11px] text-clay-700 hover:underline"
                      >
                        Delete
                      </button>
                    </div>
                  ))}
                </div>
              )}
            </div>
          </>
        ) : tab === "expressions" ? (
          <>
            <div>
              <div className="mb-1.5 flex items-center justify-between gap-2">
                <p className="text-[11px] font-semibold uppercase tracking-wide text-ink-3">
                  Model Expressions ({catalog.expressions.length})
                </p>
                {catalog.bundle?.modelId && (
                  <button
                    type="button"
                    disabled={autoMapping}
                    onClick={() => {
                      const mid = catalog.bundle?.modelId;
                      if (!mid) return;
                      setAutoMapping(true);
                      void autoMapLive2DModel(mid, true)
                        .then((mapped) => {
                          const count = Object.keys(mapped).length;
                          if (count === 0) {
                            flash("No standard facial params matched — kept existing mapping");
                          } else {
                            onModelChanged?.(mid);
                            flash(`Auto-mapped ${count} expressions`);
                          }
                        })
                        .catch((err) => flash(err instanceof Error ? err.message : String(err)))
                        .finally(() => setAutoMapping(false));
                    }}
                    className="rounded-full bg-accent-100 px-2 py-0.5 text-[10px] font-semibold text-accent-700 hover:bg-accent-200 disabled:opacity-50"
                  >
                    {autoMapping ? "Mapping…" : "Auto-map from files"}
                  </button>
                )}
              </div>
              <div className="flex flex-wrap gap-1.5">
                <button
                  type="button"
                  onClick={() => controller?.clearExpression()}
                  className="rounded-full bg-well px-2.5 py-1 text-xs font-medium text-ink-2 hover:bg-well-2"
                >
                  Clear
                </button>
                {catalog.expressions.map((ex) => (
                  <button
                    key={ex.name}
                    type="button"
                    onClick={() => controller?.setExpression(ex.name)}
                    className="inline-flex items-center gap-1 rounded-full bg-surface-2 px-2.5 py-1 text-xs font-medium text-ink shadow-soft hover:bg-accent-100 hover:text-accent-700"
                  >
                    <span>{ex.name}</span>
                    {ex.hotkey && (
                      <span className="rounded bg-well px-1 font-mono text-[9px] text-ink-3">
                        {ex.hotkey}
                      </span>
                    )}
                    {ex.source && ex.source !== "model3" && (
                      <span className="text-[9px] uppercase text-ink-3">{ex.source}</span>
                    )}
                  </button>
                ))}
              </div>
            </div>

            <details className="rounded-card bg-surface-2/60 p-2.5">
              <summary className="cursor-pointer select-none text-[11px] font-semibold uppercase tracking-wide text-ink-3">
                App Procedural Fallbacks (not model files)
              </summary>
              <div className="mt-2 flex flex-wrap gap-1.5">
                {FRIENDLY_EXPRESSIONS.map((e) => (
                  <button
                    key={e}
                    type="button"
                    onClick={() => controller?.setExpression(e)}
                    className="rounded-full bg-well px-2.5 py-1 text-xs font-medium text-ink-2 hover:bg-peach-100 hover:text-peach-500"
                  >
                    {e}
                  </button>
                ))}
              </div>
            </details>

            {customExprs.length > 0 && (
              <div>
                <p className="mb-1.5 text-[11px] font-semibold uppercase tracking-wide text-ink-3">
                  Saved Custom Expressions
                </p>
                <div className="flex flex-wrap gap-1.5">
                  {customExprs.map((ex) => (
                    <button
                      key={ex.name}
                      type="button"
                      onClick={() => controller?.setExpression(ex.name)}
                      className="rounded-full bg-sage-100 px-2.5 py-1 text-xs font-medium text-sage-700"
                    >
                      {ex.name}
                    </button>
                  ))}
                </div>
              </div>
            )}

            <button
              type="button"
              onClick={() => void handleSaveExpressionRecipe()}
              className="w-full rounded-full bg-ink px-3 py-2 text-xs font-semibold text-white transition hover:bg-ink-2"
            >
              Save current sliders as .exp3.json
            </button>
          </>
        ) : tab === "params" ? (
          <>
            <div>
              <div className="mb-1.5 flex items-center justify-between gap-2">
                <p className="text-[11px] font-semibold uppercase tracking-wide text-ink-3">
                  Wardrobe Looks
                </p>
                <button
                  type="button"
                  onClick={handleSaveWardrobe}
                  className="rounded-full bg-well px-2.5 py-0.5 text-[10px] font-semibold text-ink-2 transition hover:bg-well-2 hover:text-ink"
                >
                  + Save look
                </button>
              </div>
              {wardrobePresets.length > 0 ? (
                <WardrobeStrip presets={wardrobePresets} onApply={handleApplyWardrobe} />
              ) : (
                <p className="text-[11px] text-ink-3">
                  Toggle props or tweak sliders, then save your look here.
                </p>
              )}
            </div>

            {catalog.detectedProps.length > 0 && (
              <div>
                <p className="mb-1.5 text-[11px] font-semibold uppercase tracking-wide text-ink-3">
                  Detected Props ({catalog.detectedProps.length})
                </p>
                <div className="flex flex-wrap gap-1.5">
                  {(showAllProps ? catalog.detectedProps : catalog.detectedProps.slice(0, 12)).map((p) => {
                    const on = Boolean(pinnedProps[p.id]);
                    return (
                      <button
                        key={p.id}
                        type="button"
                        onClick={() => handleToggleProp(p.id, !on)}
                        title={p.id}
                        className={`rounded-full px-2.5 py-1 text-[11px] font-medium transition-colors ${
                          on ? "bg-accent-100 text-accent-700" : "bg-well text-ink-2 hover:bg-well-2"
                        }`}
                      >
                        {p.displayName || p.id}
                      </button>
                    );
                  })}
                  {catalog.detectedProps.length > 12 && (
                    <button
                      type="button"
                      onClick={() => setShowAllProps((v) => !v)}
                      className="rounded-full bg-surface-2 px-2.5 py-1 text-[10px] font-semibold text-ink-3 hover:text-ink"
                    >
                      {showAllProps ? "Show less" : `Show all (${catalog.detectedProps.length})`}
                    </button>
                  )}
                </div>
              </div>
            )}

            <input
              type="search"
              value={paramSearch}
              onChange={(e) => setParamSearch(e.target.value)}
              placeholder="Search parameters, labels, groups…"
              className="w-full rounded-full bg-well px-3 py-1.5 text-xs text-ink outline-none placeholder:text-ink-3"
            />
            <div className="flex flex-wrap gap-1">
              {visibleCategories.map((c) => (
                <button
                  key={c.id}
                  type="button"
                  onClick={() => setParamCategory(c.id)}
                  className={`rounded-full px-2 py-0.5 text-[10px] font-medium ${
                    paramCategory === c.id ? "bg-accent-100 text-accent-700" : "bg-well text-ink-3"
                  }`}
                >
                  {c.label}
                </button>
              ))}
            </div>

            {paramCategory === "parts" ? (
              <div className="space-y-2">
                {(showAllParts ? filteredParts : filteredParts.slice(0, 50)).map((part) => {
                  const val = partValues[part.id] ?? part.opacity;
                  return (
                    <div key={part.id} className="rounded-lg bg-surface-2 px-3 py-2 text-xs shadow-soft">
                      <div className="mb-1 flex items-start justify-between gap-2">
                        <div className="min-w-0">
                          <span className="block truncate text-[11px] font-medium text-ink">
                            {part.displayName || part.id}
                          </span>
                          {part.displayName && (
                            <span className="block truncate font-mono text-[9px] text-ink-3">
                              {part.id}
                            </span>
                          )}
                        </div>
                        <span className="text-ink-3">{val.toFixed(2)}</span>
                      </div>
                      <input
                        type="range"
                        min={0}
                        max={1}
                        step={0.05}
                        value={val}
                        onChange={(e) => {
                          const v = Number(e.target.value);
                          setPartValues((prev) => ({ ...prev, [part.id]: v }));
                          controller?.setPartOpacity(part.id, v, 0);
                        }}
                        className="h-1.5 w-full accent-accent-500"
                      />
                    </div>
                  );
                })}
                {filteredParts.length > 50 && (
                  <button
                    type="button"
                    onClick={() => setShowAllParts((v) => !v)}
                    className="w-full rounded-full bg-well py-1.5 text-[11px] font-semibold text-ink-2 hover:bg-well-2"
                  >
                    {showAllParts ? "Show fewer parts" : `Show all (${filteredParts.length})`}
                  </button>
                )}
              </div>
            ) : (
              <div className="space-y-2">
                {(showAllParams ? filteredParams : filteredParams.slice(0, 60)).map((p) => {
                  const val = paramValues[p.id] ?? p.value;
                  return (
                    <div key={p.id} className="rounded-lg bg-surface-2 px-3 py-2 text-xs shadow-soft">
                      <div className="mb-1 flex items-start justify-between gap-2">
                        <div className="min-w-0">
                          <span className="block truncate text-[11px] font-medium text-ink">
                            {p.displayName || p.id}
                          </span>
                          {p.displayName && (
                            <span className="block truncate font-mono text-[9px] text-ink-3">
                              {p.groupName ? `${p.groupName} · ${p.id}` : p.id}
                            </span>
                          )}
                        </div>
                        <div className="flex shrink-0 items-center gap-1.5">
                          <span className="text-[11px] text-ink-3">{val.toFixed(2)}</span>
                          <button
                            type="button"
                            onClick={() => {
                              setParamValues((prev) => ({ ...prev, [p.id]: p.defaultValue }));
                              controller?.setParameter(p.id, p.defaultValue, 120);
                            }}
                            className="rounded bg-well px-1.5 py-0.5 text-[10px] text-ink-3 hover:text-ink"
                          >
                            Reset
                          </button>
                        </div>
                      </div>
                      <input
                        type="range"
                        min={p.min}
                        max={p.max}
                        step={(p.max - p.min) / 100 || 0.01}
                        value={val}
                        onChange={(e) => {
                          const v = Number(e.target.value);
                          setParamValues((prev) => ({ ...prev, [p.id]: v }));
                          controller?.setParameter(p.id, v, 0);
                        }}
                        className="h-1.5 w-full accent-accent-500"
                      />
                    </div>
                  );
                })}
                {filteredParams.length > 60 && (
                  <button
                    type="button"
                    onClick={() => setShowAllParams((v) => !v)}
                    className="w-full rounded-full bg-well py-1.5 text-[11px] font-semibold text-ink-2 hover:bg-well-2"
                  >
                    {showAllParams ? "Show fewer parameters" : `Show all (${filteredParams.length})`}
                  </button>
                )}
              </div>
            )}
          </>
        ) : tab === "creator" ? (
          <div className="space-y-3 text-xs">
            <div className="grid grid-cols-2 gap-2">
              <label className="space-y-1">
                <span className="text-[11px] text-ink-3">Clip Name</span>
                <input
                  value={clipName}
                  onChange={(e) => setClipName(e.target.value)}
                  className="w-full rounded-field bg-well px-2.5 py-1.5 text-ink outline-none"
                />
              </label>
              <label className="space-y-1">
                <span className="text-[11px] text-ink-3">Duration (s)</span>
                <input
                  type="number"
                  min={0.5}
                  max={12}
                  step={0.1}
                  value={clipDuration}
                  onChange={(e) => setClipDuration(Number(e.target.value))}
                  className="w-full rounded-field bg-well px-2.5 py-1.5 text-ink outline-none"
                />
              </label>
            </div>
            <label className="block space-y-1">
              <span className="text-[11px] text-ink-3">Parameter</span>
              <select
                value={creatorParam}
                onChange={(e) => setCreatorParam(e.target.value)}
                className="w-full rounded-field bg-well px-2.5 py-1.5 text-ink outline-none"
              >
                {catalog.parameters
                  .filter((p) => !p.isDivider)
                  .map((p) => (
                    <option key={p.id} value={p.id}>
                      {p.displayName || p.id} ({p.min}..{p.max})
                    </option>
                  ))}
              </select>
            </label>
            <label className="flex items-center gap-1.5 text-ink-2">
              <input
                type="checkbox"
                checked={clipLoop}
                onChange={(e) => setClipLoop(e.target.checked)}
                className="accent-accent-500"
              />
              Loop preview
            </label>

            <div className="space-y-1.5 rounded-card bg-surface-2 p-2.5 shadow-soft">
              <div className="flex items-center justify-between">
                <span className="text-[11px] font-semibold text-ink-3">Keyframes</span>
                <button
                  type="button"
                  onClick={() =>
                    setCreatorKeys((prev) => [
                      ...prev,
                      { time: Math.min(clipDuration, prev.length * 0.4), value: 0, easing: "smooth" },
                    ])
                  }
                  className="rounded bg-well px-2 py-0.5 text-[10px] font-medium text-ink"
                >
                  + Key
                </button>
              </div>
              <KeyframeTimeline
                paramId={creatorParam}
                durationSec={clipDuration}
                min={activeCreatorParam?.min ?? -30}
                max={activeCreatorParam?.max ?? 30}
                keyframes={creatorKeys.map((k) => ({ time: k.time, value: k.value }))}
                playheadSec={playheadSec}
                onScrub={scrubCreatorParam}
                onChange={(next: TimelineKeyframe[]) => {
                  setCreatorKeys((prev) =>
                    next.map((n, idx) => ({
                      time: n.time,
                      value: n.value,
                      easing: prev[idx]?.easing ?? "smooth",
                    })),
                  );
                }}
              />
              {creatorKeys.map((k, idx) => (
                <div key={idx} className="flex items-center gap-1.5">
                  <input
                    type="number"
                    step={0.1}
                    value={k.time}
                    onChange={(e) =>
                      setCreatorKeys((prev) =>
                        prev.map((item, i) => (i === idx ? { ...item, time: Number(e.target.value) } : item)),
                      )
                    }
                    className="w-14 rounded bg-well px-1.5 py-0.5 text-ink"
                  />
                  <input
                    type="number"
                    step={0.5}
                    value={k.value}
                    onChange={(e) =>
                      setCreatorKeys((prev) =>
                        prev.map((item, i) => (i === idx ? { ...item, value: Number(e.target.value) } : item)),
                      )
                    }
                    className="w-16 rounded bg-well px-1.5 py-0.5 text-ink"
                  />
                  <select
                    value={k.easing ?? "smooth"}
                    onChange={(e) =>
                      setCreatorKeys((prev) =>
                        prev.map((item, i) =>
                          i === idx ? { ...item, easing: e.target.value as SimpleKeyframe["easing"] } : item,
                        ),
                      )
                    }
                    className="flex-1 rounded bg-well px-1 py-0.5 text-ink"
                  >
                    <option value="smooth">smooth</option>
                    <option value="linear">linear</option>
                    <option value="stepped">stepped</option>
                  </select>
                </div>
              ))}
            </div>

            <div className="flex gap-2">
              <button
                type="button"
                onClick={handlePreviewMotion}
                className="flex-1 rounded-full bg-well py-1.5 font-medium text-ink hover:bg-well-2"
              >
                Preview
              </button>
              <button
                type="button"
                onClick={() => void handleSaveMotion()}
                className="flex-1 rounded-full bg-ink py-1.5 font-semibold text-white hover:bg-ink-2"
              >
                Save .motion3
              </button>
            </div>
            <div className="space-y-1.5 pt-1">
              <textarea
                rows={3}
                value={importJsonText}
                onChange={(e) => setImportJsonText(e.target.value)}
                placeholder="Paste motion3 JSON to import & preview…"
                className="w-full rounded-field bg-well p-2 font-mono text-[10px] text-ink outline-none"
              />
              <div className="flex gap-2">
                <button
                  type="button"
                  onClick={() => {
                    void navigator.clipboard?.writeText(JSON.stringify(buildCurrentMotion(), null, 2));
                    flash("Copied motion3 JSON");
                  }}
                  className="flex-1 rounded-full bg-well py-1 text-[11px] font-medium text-ink-2 hover:bg-well-2"
                >
                  Copy JSON
                </button>
                <button
                  type="button"
                  onClick={() => {
                    try {
                      const parsed = JSON.parse(importJsonText) as Motion3Json;
                      controller?.playClip(motion3JsonToLive2DClip("imported", parsed, "additive"), {
                        loop: clipLoop,
                        speed: clipSpeed,
                      });
                      flash("Playing imported JSON");
                    } catch {
                      flash("Invalid JSON");
                    }
                  }}
                  className="flex-1 rounded-full bg-well py-1 text-[11px] font-medium text-ink-2 hover:bg-well-2"
                >
                  Import &amp; Play
                </button>
              </div>
            </div>
          </div>
        ) : tab === "hits" ? (
          <div className="space-y-2">
            {catalog.hitAreas.length === 0 ? (
              <p className="rounded-card bg-surface-2 p-3 text-xs text-ink-3 shadow-soft">
                This model does not define any HitAreas in its model3.json.
              </p>
            ) : (
              catalog.hitAreas.map((area) => (
                <div
                  key={area}
                  className="flex items-center justify-between gap-2 rounded-card bg-surface-2 px-3 py-2 text-xs shadow-soft"
                >
                  <span className="font-medium text-ink">{area}</span>
                  <select
                    value={hitBindings[area] ?? ""}
                    onChange={(e) => handleHitBindingChange(area, e.target.value)}
                    className="rounded-field bg-well px-2 py-1 text-[11px] text-ink outline-none"
                  >
                    <option value="">Auto</option>
                    {Object.keys(LIVE2D_GESTURES).map((g) => (
                      <option key={g} value={g}>
                        {g}
                      </option>
                    ))}
                  </select>
                </div>
              ))
            )}
          </div>
        ) : (
          <div className="space-y-3 text-xs">
            <div className="flex items-center justify-between gap-2 rounded-card bg-surface-2 p-2.5 shadow-soft">
              <div className="min-w-0">
                <p className="truncate font-semibold text-ink">
                  {catalog.bundle?.displayName || catalog.modelName}
                </p>
                <span className="mt-0.5 inline-block rounded-full bg-well px-2 py-0.5 text-[10px] font-medium text-ink-2">
                  {catalog.bundle?.isVtsBundle ? "VTS Bundle" : "Cubism Bundle"}
                </span>
              </div>
              <button
                type="button"
                onClick={() => void openLive2DModelsFolder().catch((err) => flash(String(err)))}
                className="shrink-0 rounded-full bg-well px-2.5 py-1 text-[11px] font-medium text-ink-2 hover:bg-well-2 hover:text-ink"
              >
                Open folder
              </button>
            </div>
            {!catalog.bundle || catalog.bundle.files.length === 0 ? (
              <p className="py-6 text-center text-xs text-ink-3">
                No bundle manifest available for this model.
              </p>
            ) : (
              <div className="space-y-1.5">
                {catalog.bundle.files.map((f) => {
                  const badgeClass =
                    f.status === "active"
                      ? "bg-sage-100 text-sage-700"
                      : f.status === "merged"
                        ? "bg-accent-100 text-accent-700"
                        : f.status === "display"
                          ? "bg-well text-ink-2"
                          : f.status === "unsupported"
                            ? "bg-peach-100 text-peach-700"
                            : "bg-well text-ink-3";
                  return (
                    <div
                      key={f.relativePath}
                      className="rounded-lg bg-surface-2 px-3 py-2 shadow-soft"
                    >
                      <div className="flex items-center justify-between gap-2">
                        <span className="truncate font-mono text-[10px] text-ink">
                          {f.relativePath}
                        </span>
                        <span className="shrink-0 text-[10px] text-ink-3">
                          {formatBytes(f.sizeBytes)}
                        </span>
                      </div>
                      <div className="mt-1 flex items-center gap-2">
                        <span className={`rounded-full px-1.5 py-0.5 text-[9px] font-semibold uppercase ${badgeClass}`}>
                          {f.status}
                        </span>
                        <span className="truncate text-[10px] text-ink-3">{f.note}</span>
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </div>
        )}
      </div>

      <div className="border-t border-line/60 px-4 py-3">
        <button
          type="button"
          onClick={() => {
            controller?.resetRig();
            setParamValues({});
            setPartValues({});
            setPinnedProps({});
            void persistOverrides({}).catch(() => {});
            flash("Rig reset to defaults");
          }}
          className="w-full rounded-full bg-clay-100 py-2 text-xs font-semibold text-clay-700 transition hover:bg-clay-50"
        >
          Reset Rig (Panic Button)
        </button>
      </div>
    </aside>
  );
}
