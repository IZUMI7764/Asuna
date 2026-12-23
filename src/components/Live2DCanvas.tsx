import { useRef, useEffect, useState, memo, useMemo } from "react";
import { useLive2D } from "../hooks/useLive2D";
import type { Live2DCatalog, Live2DController } from "../lib/live2dCatalog";
import {
  live2dGetOverrides,
  live2dListCustomAssets,
  live2dSaveCatalog,
  live2dSetActiveModel,
} from "../api/tauri";
import type { ModelMapping } from "../types";
import { LoadingOverlay } from "./LoadingOverlay";
import { Notice } from "./ui";

interface Props {
  modelPath: string | null;
  modelMapping: ModelMapping | null;
  expression: string;
  speaking: boolean;
  userTyping: boolean;
  listening?: boolean;
  thinking?: boolean;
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
  getAudioLevels?: () => { volume: number; mouthOpen: number; mouthForm: number };
}

export const Live2DCanvas = memo(function Live2DCanvas({
  modelPath,
  modelMapping,
  expression,
  speaking,
  userTyping,
  listening = false,
  thinking = false,
  uiMode = "full",
  background,
  zoom,
  framing,
  onControllerReady,
  onCatalogReady,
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
    controller,
  } = useLive2D(hostRef);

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
  const [modelLoading, setModelLoading] = useState(false);
  const [loadError, setLoadError] = useState<string | null>(null);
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
      .then((catalog) => {
        if (cancelled) return;
        if (catalog) {
          // Stable studioId from parent folder + stem to avoid collisions on generic filenames (e.g. model.model3.json)
          const pathParts = modelPath.replace(/\\/g, "/").split("/").filter(Boolean);
          const stem = (pathParts.pop() || catalog.modelName || "live2d").replace(/\.model3\.json$/i, "");
          const folder = pathParts.pop() || "";
          const studioId = (folder ? `${folder}_${stem}` : stem).replace(/[^a-zA-Z0-9_-]/g, "_");
          catalog.modelId = studioId;
          onCatalogReady?.(catalog);
          void live2dSetActiveModel(studioId).catch(() => {});
          void live2dSaveCatalog(studioId, catalog).catch(() => {});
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
    </div>
  );
});
