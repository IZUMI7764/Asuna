import { useRef, useEffect, useState, memo, useMemo } from "react";
import { useLive2D } from "../hooks/useLive2D";
import {
  computeLive2DStudioId,
  enrichCatalogWithBundle,
  type Live2DCatalog,
  type Live2DController,
} from "../lib/live2dCatalog";
import { inspectLive2DModelBundle } from "../lib/live2dBundle";
import {
  live2dGetOverrides,
  live2dListCustomAssets,
  live2dSaveCatalog,
  live2dSetActiveModel,
} from "../api/tauri";
import type { ModelMapping } from "../types";
import type { PetMotionState } from "../lib/companionActions";
import { LoadingOverlay } from "./LoadingOverlay";
import { TouchFeedbackLayer, type TouchBurst, type TouchParticleKind } from "./stage/TouchFeedbackLayer";
import { Notice } from "./ui";

interface Props {
  modelPath: string | null;
  studioSourcePath?: string | null;
  modelMapping: ModelMapping | null;
  expression: string;
  speaking: boolean;
  userTyping: boolean;
  listening?: boolean;
  thinking?: boolean;
  petMotion?: PetMotionState;
  uiMode?: "full" | "mini";
  background: string;
  zoom: number;
  framing: "full" | "half";
  /** VRM-only; accepted so stage canvas props can be shared. */
  viewResetTick?: number;
  onZoomChange?: (zoom: number) => void;
  onFramingChange?: (framing: "full" | "half") => void;
  onBackgroundChange?: (bg: string) => void;
  onControllerReady?: (ctrl: Live2DController | null) => void;
  onCatalogReady?: (catalog: Live2DCatalog | null) => void;
  onLoadError?: (message: string) => void;
  getAudioLevels?: () => { volume: number; mouthOpen: number; mouthForm: number };
}

export const Live2DCanvas = memo(function Live2DCanvas({
  modelPath,
  studioSourcePath,
  modelMapping,
  expression,
  speaking,
  userTyping,
  listening = false,
  thinking = false,
  petMotion,
  uiMode = "full",
  background,
  zoom,
  framing,
  onControllerReady,
  onCatalogReady,
  onLoadError,
  getAudioLevels,
}: Props) {
  const hostRef = useRef<HTMLDivElement>(null);
  const {
    loadModel,
    setExpression,
    startLipSync,
    stopLipSync,
    setViewport,
    setTypingReaction,
    setAttentionState,
    setPetMotion,
    controller,
  } = useLive2D(hostRef);

  useEffect(() => {
    setPetMotion(
      petMotion ?? { walking: false, facing: "right", sleeping: false, speed: 0 },
    );
  }, [petMotion, setPetMotion]);

  useEffect(() => {
    onControllerReady?.(controller);
    return () => {
      onControllerReady?.(null);
    };
  }, [controller, onControllerReady]);
  const prevModelPath = useRef<string | null>(null);
  const prevMappingKey = useRef<string>("");

  // The hook disposes its renderer on unmount; forget what was loaded so a remount
  // (including React StrictMode's simulated one in dev) loads the model again.
  useEffect(() => {
    return () => {
      prevModelPath.current = null;
      prevMappingKey.current = "";
    };
  }, []);
  const prevExpression = useRef<string>("");
  const expressionRef = useRef(expression);
  expressionRef.current = expression;
  const studioSourcePathRef = useRef(studioSourcePath);
  studioSourcePathRef.current = studioSourcePath;
  const [modelLoading, setModelLoading] = useState(false);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [bursts, setBursts] = useState<TouchBurst[]>([]);
  const tapStartRef = useRef<{ x: number; y: number } | null>(null);
  const burstSeqRef = useRef(0);
  const dragOffset = { x: 0, y: 0 };
  const mappingKey = useMemo(() => JSON.stringify(modelMapping), [modelMapping]);

  useEffect(() => {
    if (!modelPath) return;

    const pathChanged = modelPath !== prevModelPath.current;
    const mappingChanged = mappingKey !== prevMappingKey.current;
    if (!pathChanged && !mappingChanged) return;

    prevModelPath.current = modelPath;
    prevMappingKey.current = mappingKey;

    let cancelled = false;
    setModelLoading(true);
    setLoadError(null);
    loadModel(modelPath, modelMapping || undefined)
      .then(async (catalog) => {
        if (cancelled) return;
        if (catalog) {
          const idSource = studioSourcePathRef.current || modelPath;
          const studioId = computeLive2DStudioId(idSource, catalog.modelName || "live2d");
          catalog.modelId = studioId;
          const folderMatch = studioSourcePathRef.current
            ?.replace(/\\/g, "/")
            .match(/models\/live2d\/([^/]+)\//);
          const bundle = folderMatch
            ? await inspectLive2DModelBundle(folderMatch[1]).catch(() => null)
            : null;
          if (cancelled) return;
          const finalCatalog = bundle ? enrichCatalogWithBundle(catalog, bundle) : catalog;
          onCatalogReady?.(finalCatalog);
          void live2dSetActiveModel(studioId).catch(() => {});
          void live2dSaveCatalog(studioId, finalCatalog).catch(() => {});
          void live2dListCustomAssets(studioId)
            .then((assets) => {
              if (cancelled) return;
              for (const m of assets.motions) {
                controller.registerCustomMotion("Custom", m.name, m.json);
              }
              for (const ex of assets.expressions) {
                controller.registerCustomExpression(ex.name, ex.json);
              }
            })
            .catch(() => {});
          void live2dGetOverrides(studioId)
            .then((ov) => {
              if (cancelled || !ov) return;
              const props = ov.pinnedProps as Record<string, boolean> | undefined;
              if (props && typeof props === "object") {
                for (const [paramId, on] of Object.entries(props)) {
                  controller.toggleProp(paramId, Boolean(on), 0);
                }
              }
              const choreo = ov.choreographyMode;
              if (choreo === "auto" || choreo === "subtle" || choreo === "manual") {
                controller.setChoreographyMode(choreo);
              }
            })
            .catch(() => {});
        }
        setViewport(zoom, framing, dragOffset.x, dragOffset.y);
        const expr = expressionRef.current;
        if (expr) {
          prevExpression.current = expr;
          setExpression(expr);
        }
      })
      .catch((err) => {
        if (cancelled) return;
        let message = err instanceof Error ? err.message : String(err);
        const netErr = err as { url?: string; status?: number } | null;
        if (netErr && (netErr.url || typeof netErr.status === "number")) {
          const statusPart = typeof netErr.status === "number" ? ` (status ${netErr.status})` : "";
          const urlPart = netErr.url ? ` [${netErr.url}]` : "";
          message = `${message}${statusPart}${urlPart}`;
        }
        setLoadError(message);
        onLoadError?.(message);
      })
      .finally(() => {
        if (!cancelled) setModelLoading(false);
      });

    return () => {
      cancelled = true;
    };
  }, [modelPath, mappingKey, modelMapping, loadModel, setViewport, setExpression, zoom, framing]);

  useEffect(() => {
    if (expression && expression !== prevExpression.current) {
      prevExpression.current = expression;
      setExpression(expression);
    }
  }, [expression, setExpression]);

  useEffect(() => {
    if (speaking) {
      startLipSync(getAudioLevels);
    } else {
      stopLipSync();
    }
  }, [speaking, startLipSync, stopLipSync, getAudioLevels]);

  useEffect(() => {
    setViewport(zoom, framing, dragOffset.x, dragOffset.y);
  }, [zoom, framing, setViewport]);

  useEffect(() => {
    setTypingReaction(userTyping);
  }, [userTyping, setTypingReaction]);

  useEffect(() => {
    setAttentionState({ listening, thinking });
  }, [listening, thinking, setAttentionState]);

  const showMiniUi = uiMode === "mini";

  return (
    <div
      className="w-full h-full flex items-center justify-center relative overflow-hidden"
      style={{ background }}
      onPointerDownCapture={(e) => {
        tapStartRef.current = { x: e.clientX, y: e.clientY };
      }}
      onPointerUpCapture={(e) => {
        const start = tapStartRef.current;
        tapStartRef.current = null;
        if (!start) return;
        if (Math.hypot(e.clientX - start.x, e.clientY - start.y) > 8) return;
        const rect = e.currentTarget.getBoundingClientRect();
        const x = e.clientX - rect.left;
        const y = e.clientY - rect.top;
        const relY = rect.height > 0 ? y / rect.height : 0.5;
        const kind: TouchParticleKind = relY < 0.28 ? "heart" : relY < 0.45 ? "sparkle" : "ring";
        const id = ++burstSeqRef.current;
        setBursts((prev) => [...prev.slice(-12), { id, x, y, kind }]);
      }}
    >
      <LoadingOverlay
        visible={modelLoading}
        message="Loading model..."
        subMessage="Please wait"
        variant="model"
      />
      {loadError ? (
        <div className="pointer-events-none absolute inset-x-8 top-16 z-10">
          <Notice tone="danger" title="Could not show this look">
            {loadError}
          </Notice>
        </div>
      ) : null}
      {!modelPath && !showMiniUi && (
        <div className="px-6 text-center">
          <p className="text-lg font-medium text-ink-2">No Live2D model loaded</p>
          <p className="mt-2 text-sm text-ink-3">
            Add a model to <code className="rounded-[6px] bg-well px-1 font-mono text-[12px] text-ink-2">models/live2d/</code> and select a character
          </p>
        </div>
      )}
      {!modelPath && showMiniUi && (
        <div className="text-center">
          <p className="text-lg text-ink-3">No Live2D model loaded</p>
        </div>
      )}
      <div
        ref={hostRef}
        className="h-full w-full"
        style={{ display: modelPath ? "block" : "none" }}
      />
      <TouchFeedbackLayer
        bursts={bursts}
        expression={expression}
        onBurstDone={(id) => setBursts((prev) => prev.filter((b) => b.id !== id))}
      />
    </div>
  );
});
