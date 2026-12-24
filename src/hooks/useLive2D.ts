import { useRef, useCallback, useEffect, useMemo } from "react";
import "../lib/installPixiUnsafeEval";
import * as PIXI from "pixi.js";
import { Live2DModel } from "pixi-live2d-display/cubism4";
import type { ModelMapping } from "../types";
import type { AudioLevels } from "./useAudioAnalyser";
import { withCacheBust } from "../lib/assetUrls";
import type { PetMotionState } from "../lib/companionActions";
import {
  extractLive2DCatalog,
  normalizeExpressionStem,
  type ChoreographyMode,
  type ImpulseKind,
  type Live2DCatalog,
  type Live2DClip,
  type Live2DClipCurve,
  type Live2DController,
} from "../lib/live2dCatalog";
import { LIVE2D_GESTURES } from "../lib/live2dGestures";
import {
  clampParamToCatalog,
  computeClipEnvelope,
  motion3JsonToLive2DClip,
  type Motion3Json,
} from "../lib/live2dClipEngine";
import {
  createBlinkScheduler,
  createLipSyncDriver,
  speakingHeadSway,
} from "../utils/avatarAnimation";

const LIVE2D_BLINK_MIN_MS = 2000;
const LIVE2D_BLINK_MAX_MS = 6000;
const LIVE2D_BLINK_DURATION_MS = 150;
const LIVE2D_LIP_ATTACK = 0.4;
const LIVE2D_LIP_RELEASE = 0.35;
const LIVE2D_SPEAK_SWAY = {
  xFreq: 1.8,
  xAmp: 2,
  xSecondaryFreq: 3.1,
  xSecondaryAmp: 1,
  yFreq: 2.3,
  yAmp: 1.5,
  ySecondaryFreq: 1.5,
  ySecondaryAmp: 0.8,
  zFreq: 1.2,
  zAmp: 1.5,
};

const HIT_BINDINGS_STORAGE_KEY = "asuna.live2d.hit_bindings.v1";

// Expose PIXI globally for pixi-live2d-display
(window as any).PIXI = PIXI;

const DEFAULT_PARAMS = {
  mouthOpen: "ParamMouthOpenY",
  mouthForm: "ParamMouthForm",
  eyeLeftOpen: "ParamEyeLOpen",
  eyeRightOpen: "ParamEyeROpen",
  breath: "ParamBreath",
  bodyAngleX: "ParamBodyAngleX",
};

type ExpressionParamTargets = {
  angleX?: number;
  angleY?: number;
  angleZ?: number;
  eyeOpen?: number;
  mouthForm?: number;
  cheek?: number;
  browY?: number;
};

const LIVE2D_EXPRESSION_PARAMS: Record<string, ExpressionParamTargets> = {
  neutral:     { angleX: 0, angleY: 0, angleZ: 0, eyeOpen: 1.0, mouthForm: 0.0, cheek: 0.0, browY: 0.0 },
  happy:       { angleX: 2, angleY: 3, angleZ: 2, eyeOpen: 0.92, mouthForm: 0.85, cheek: 0.35, browY: 0.25 },
  excited:     { angleX: 0, angleY: 5, angleZ: 4, eyeOpen: 1.0, mouthForm: 1.0, cheek: 0.5, browY: 0.4 },
  blush:       { angleX: -4, angleY: -2, angleZ: 3, eyeOpen: 0.85, mouthForm: 0.35, cheek: 1.0, browY: -0.1 },
  embarrassed: { angleX: -6, angleY: -4, angleZ: -3, eyeOpen: 0.72, mouthForm: -0.15, cheek: 1.0, browY: -0.25 },
  shy:         { angleX: -5, angleY: -3, angleZ: 3, eyeOpen: 0.78, mouthForm: 0.2, cheek: 0.85, browY: -0.15 },
  smirk:       { angleX: 4, angleY: 1, angleZ: -3, eyeOpen: 0.78, mouthForm: 0.65, cheek: 0.1, browY: 0.15 },
  sleepy:      { angleX: 0, angleY: -5, angleZ: 5, eyeOpen: 0.22, mouthForm: -0.1, cheek: 0.05, browY: -0.2 },
  sleeping:    { angleX: 0, angleY: -8, angleZ: 7, eyeOpen: 0.0, mouthForm: 0.0, cheek: 0.1, browY: -0.25 },
  sleep:       { angleX: 0, angleY: -8, angleZ: 7, eyeOpen: 0.0, mouthForm: 0.0, cheek: 0.1, browY: -0.25 },
  angry:       { angleX: 0, angleY: -2, angleZ: -2, eyeOpen: 0.85, mouthForm: -0.7, cheek: 0.25, browY: -0.6 },
  sad:         { angleX: 0, angleY: -6, angleZ: 3, eyeOpen: 0.65, mouthForm: -0.6, cheek: 0.0, browY: -0.45 },
  surprised:   { angleX: 0, angleY: 4, angleZ: 0, eyeOpen: 1.0, mouthForm: -0.2, cheek: 0.2, browY: 0.55 },
  thinking:    { angleX: 5, angleY: 3, angleZ: 4, eyeOpen: 0.85, mouthForm: -0.1, cheek: 0.0, browY: 0.1 },
  curious:     { angleX: 4, angleY: 2, angleZ: 6, eyeOpen: 0.95, mouthForm: 0.2, cheek: 0.05, browY: 0.2 },
};

const EXPRESSION_ALIASES: Record<string, string[]> = {
  happy: ["smile", "joy", "cheer", "laugh", "fun", "glad", "grin", "笑", "开心", "高兴", "喜", "乐", "微笑", "嬉", "楽"],
  blush: ["shy", "fluster", "embarrass", "tere", "pink", "cheek", "害羞", "脸红", "羞", "照れ", "赤面", "红脸"],
  smirk: ["tease", "wink", "smug", "playful", "doya", "evil", "眯眯眼", "坏笑", "得意", "调皮", "眨眼"],
  angry: ["mad", "pout", "annoy", "grumpy", "tsun", "oko", "puff", "生气", "愤怒", "怒", "不满", "气鼓鼓", "鼓脸"],
  sad: ["cry", "tear", "sorrow", "down", "hurt", "gloom", "泪珠", "眼泪", "哭", "伤心", "难过", "委屈", "泪", "泣"],
  surprised: ["shock", "gasp", "wow", "bikkuri", "amaze", "惊讶", "吃惊", "惊", "震惊", "呆", "驚"],
  sleepy: ["sleep", "tired", "drowsy", "yawn", "zzz", "nemui", "困", "睡", "累", "打哈欠", "眠"],
  thinking: ["think", "wonder", "hmm", "curious", "confuse", "question", "思考", "疑惑", "问号", "迷茫", "想"],
};

function resolveExpressionParamTargets(expressionName: string): ExpressionParamTargets {
  const lower = expressionName.toLowerCase();
  if (LIVE2D_EXPRESSION_PARAMS[lower]) return LIVE2D_EXPRESSION_PARAMS[lower];
  for (const [key, val] of Object.entries(LIVE2D_EXPRESSION_PARAMS)) {
    if (lower.includes(key)) return val;
  }
  for (const [canonical, aliases] of Object.entries(EXPRESSION_ALIASES)) {
    if (aliases.some((a) => lower.includes(a)) && LIVE2D_EXPRESSION_PARAMS[canonical]) {
      return LIVE2D_EXPRESSION_PARAMS[canonical];
    }
  }
  return LIVE2D_EXPRESSION_PARAMS.neutral;
}

function matchCatalogExpression(
  requested: string,
  catalog: Live2DCatalog | null,
  mapping?: ModelMapping | null,
): string | null {
  if (!catalog || catalog.expressions.length === 0) return null;
  const lower = requested.trim().toLowerCase();
  if (!lower) return null;

  // 1. User-saved mapping (if present on extended mapping object)
  const exprMap = (mapping as unknown as { expressions?: Record<string, string> } | null)?.expressions;
  if (exprMap && exprMap[requested]) {
    const mapped = exprMap[requested];
    const hit = catalog.expressions.find((e) => e.name.toLowerCase() === mapped.toLowerCase());
    if (hit) return hit.name;
  }

  // 2. Exact case-insensitive match
  const exact = catalog.expressions.find((e) => e.name.toLowerCase() === lower);
  if (exact) return exact.name;

  // 3. Normalized stem match (e.g. f01_blush -> blush)
  const stem = normalizeExpressionStem(requested);
  const stemHit = catalog.expressions.find(
    (e) => e.normalized === stem || e.normalized.includes(stem) || stem.includes(e.normalized),
  );
  if (stemHit) return stemHit.name;

  // 4. Keyword / alias table
  const candidates = [lower, stem];
  for (const [canonical, aliases] of Object.entries(EXPRESSION_ALIASES)) {
    const allTerms = [canonical, ...aliases];
    if (allTerms.some((t) => candidates.some((c) => c.includes(t)))) {
      const aliasHit = catalog.expressions.find((e) =>
        allTerms.some((t) => e.normalized.includes(t) || e.name.toLowerCase().includes(t)),
      );
      if (aliasHit) return aliasHit.name;
    }
  }

  // 5. No match -> return null so procedural face takes over cleanly
  return null;
}

function sampleClipCurve(curve: Live2DClipCurve, t: number): number {
  const keys = curve.keys;
  if (keys.length === 0) return 0;
  if (t <= keys[0].t) return keys[0].v;
  if (t >= keys[keys.length - 1].t) return keys[keys.length - 1].v;
  for (let i = 0; i < keys.length - 1; i++) {
    const a = keys[i];
    const b = keys[i + 1];
    if (t >= a.t && t <= b.t) {
      const span = Math.max(1e-5, b.t - a.t);
      const u = (t - a.t) / span;
      const eased = u * u * (3 - 2 * u); // smoothstep
      return a.v + (b.v - a.v) * eased;
    }
  }
  return keys[keys.length - 1].v;
}

const BUILTIN_GESTURES: Record<string, Live2DClip> = {
  headpat_melt: {
    name: "headpat_melt",
    durationSec: 1.4,
    curves: [
      { paramId: "ParamAngleZ", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.35, v: 7 }, { t: 1.0, v: 5 }, { t: 1.4, v: 0 }] },
      { paramId: "ParamAngleY", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.35, v: 4 }, { t: 1.4, v: 0 }] },
      { paramId: "ParamCheek", mode: "override", keys: [{ t: 0, v: 0.3 }, { t: 0.3, v: 0.9 }, { t: 1.4, v: 0.2 }] },
    ],
  },
  shy_lookaway: {
    name: "shy_lookaway",
    durationSec: 1.3,
    curves: [
      { paramId: "ParamAngleX", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.3, v: -9 }, { t: 1.0, v: -7 }, { t: 1.3, v: 0 }] },
      { paramId: "ParamAngleY", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.3, v: -5 }, { t: 1.3, v: 0 }] },
      { paramId: "ParamCheek", mode: "override", keys: [{ t: 0, v: 0.4 }, { t: 0.3, v: 1.0 }, { t: 1.3, v: 0.4 }] },
    ],
  },
  wave: {
    name: "wave",
    durationSec: 1.5,
    curves: [
      { paramId: "ParamAngleZ", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.25, v: 6 }, { t: 0.55, v: -5 }, { t: 0.85, v: 5 }, { t: 1.15, v: -4 }, { t: 1.5, v: 0 }] },
      { paramId: "ParamAngleY", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.3, v: 4 }, { t: 1.5, v: 0 }] },
    ],
  },
  surprised_jump: {
    name: "surprised_jump",
    durationSec: 0.9,
    curves: [
      { paramId: "ParamAngleY", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.14, v: 9 }, { t: 0.45, v: -2 }, { t: 0.9, v: 0 }] },
      { paramId: "ParamBodyAngleY", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.14, v: 5 }, { t: 0.9, v: 0 }] },
    ],
  },
  pout: {
    name: "pout",
    durationSec: 1.4,
    curves: [
      { paramId: "ParamAngleX", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.3, v: 8 }, { t: 1.1, v: 8 }, { t: 1.4, v: 0 }] },
      { paramId: "ParamBrowLY", mode: "override", keys: [{ t: 0, v: 0 }, { t: 0.2, v: -0.6 }, { t: 1.4, v: 0 }] },
      { paramId: "ParamBrowRY", mode: "override", keys: [{ t: 0, v: 0 }, { t: 0.2, v: -0.6 }, { t: 1.4, v: 0 }] },
    ],
  },
};

export interface DebugInfo {
  modelLoaded: boolean;
  currentEmotion: string;
  expressionId: string;
  motionPlaying: string;
  lipSyncActive: boolean;
  mouthValue: number;
  mappingEmotions: string[];
  availableExpressions: string[];
  availableMotionGroups: string[];
  lastError: string;
}

interface ParamOverride {
  target: number;
  current: number;
  blendMs: number;
}

interface ActiveClipState {
  clip: Live2DClip;
  startMs: number;
  loop: boolean;
  speed: number;
}

function lerp(a: number, b: number, t: number): number {
  return a + (b - a) * t;
}

function loadHitBindings(): Record<string, string> {
  try {
    const raw = localStorage.getItem(HIT_BINDINGS_STORAGE_KEY);
    return raw ? (JSON.parse(raw) as Record<string, string>) : {};
  } catch {
    return {};
  }
}

/**
 * Drives a Live2D model inside `hostRef` with a single deterministic 8-layer
 * `beforeModelUpdate` pipeline and a full imperative `Live2DController` API.
 */
export function useLive2D(hostRef: React.RefObject<HTMLElement | null>) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const appRef = useRef<PIXI.Application | null>(null);
  const modelRef = useRef<any>(null);
  const catalogRef = useRef<Live2DCatalog | null>(null);
  const baseScaleRef = useRef(1);
  const modelSizeRef = useRef({ width: 0, height: 0 });
  const mappingRef = useRef<ModelMapping | null>(null);
  const debugRef = useRef<DebugInfo>({
    modelLoaded: false,
    currentEmotion: "",
    expressionId: "",
    motionPlaying: "",
    lipSyncActive: false,
    mouthValue: 0,
    mappingEmotions: [],
    availableExpressions: [],
    availableMotionGroups: [],
    lastError: "",
  });

  // Single unified pipeline listener ref (1.3)
  const unifiedHandlerRef = useRef<(() => void) | null>(null);
  const choreographyModeRef = useRef<ChoreographyMode>("auto");

  // Lip sync & speaking state
  const lipSyncActiveRef = useRef(false);
  const speakStartRef = useRef(0);
  const mouthValueRef = useRef(0);
  const mouthTargetRef = useRef(0);
  const lastToggleRef = useRef(0);
  const audioLevelsGetterRef = useRef<(() => AudioLevels) | null>(null);
  const lipSyncDriverRef = useRef(
    createLipSyncDriver({ attack: LIVE2D_LIP_ATTACK, release: LIVE2D_LIP_RELEASE }),
  );

  // Breath, expression, gaze, attention & impulse state
  const breathPhaseRef = useRef(0);
  const breathSpeedRef = useRef(0.03);
  const exprTargetRef = useRef<ExpressionParamTargets>(LIVE2D_EXPRESSION_PARAMS.neutral);
  const exprCurrentRef = useRef({
    angleX: 0,
    angleY: 0,
    angleZ: 0,
    eyeOpen: 1.0,
    mouthForm: 0.0,
    cheek: 0.0,
    browY: 0.0,
  });
  const isSleepingRef = useRef(false);
  const gazeTargetRef = useRef({ x: 0, y: 0 });
  const gazeCurrentRef = useRef({ x: 0, y: 0 });
  const lastPointerMoveRef = useRef(Date.now());
  const eyeDwellMsRef = useRef(0);
  const shyGlanceUntilRef = useRef(0);
  const shyCooldownUntilRef = useRef(0);
  const shyGlanceDirRef = useRef(1);
  const listeningRef = useRef(false);
  const thinkingRef = useRef(false);
  const userTypingRef = useRef(false);
  // Pet mode procedural locomotion state (ITEM 0)
  const petMotionRef = useRef<PetMotionState>({
    walking: false,
    facing: "right",
    sleeping: false,
    speed: 0,
  });
  const walkPhaseRef = useRef(0);
  const walkBlendRef = useRef(0);
  const prevWalkOffsetYRef = useRef(0);

  // Layer 3: active clip player
  const clipPlayerRef = useRef<ActiveClipState | null>(null);
  // Layer 6: smooth spring/impulse FX
  const impulseRef = useRef<{ kind: ImpulseKind; startMs: number; durMs: number } | null>(null);
  // Layer 7 & 8: parameter & part opacity overrides
  const overridesRef = useRef<Map<string, ParamOverride>>(new Map());
  const partOverridesRef = useRef<Map<string, ParamOverride>>(new Map());
  // FIX-5: track custom blob URLs (revoked on reload/unmount) and decoded clips
  const customBlobUrlsRef = useRef<string[]>([]);
  const customClipsRef = useRef<Map<string, Live2DClip>>(new Map());

  // Tap tempo state (1.5)
  const tapTempoRef = useRef<{ zone: string; count: number; lastMs: number }>({
    zone: "",
    count: 0,
    lastMs: 0,
  });

  const loadGenerationRef = useRef(0);
  const viewportRef = useRef({
    zoom: 1,
    framing: "full" as "full" | "half",
    offsetX: 0,
    offsetY: 0,
  });
  const applyModelLayoutRef = useRef<() => void>(() => undefined);

  // 1.2a Global cursor tracking relative to avatar canvas center
  useEffect(() => {
    const onPointerMove = (e: PointerEvent) => {
      const canvas = canvasRef.current;
      let nx = 0;
      let ny = 0;
      if (canvas) {
        const rect = canvas.getBoundingClientRect();
        if (rect.width > 0 && rect.height > 0) {
          const cx = rect.left + rect.width * 0.5;
          const cy = rect.top + rect.height * 0.42;
          nx = Math.max(-1, Math.min(1, (e.clientX - cx) / (rect.width * 0.6)));
          ny = Math.max(-1, Math.min(1, -((e.clientY - cy) / (rect.height * 0.6))));
        }
      } else {
        const w = Math.max(1, window.innerWidth);
        const h = Math.max(1, window.innerHeight);
        nx = Math.max(-1, Math.min(1, (e.clientX / w) * 2 - 1));
        ny = Math.max(-1, Math.min(1, -((e.clientY / h) * 2 - 1)));
      }
      gazeTargetRef.current = { x: nx, y: ny };
      lastPointerMoveRef.current = Date.now();
    };
    window.addEventListener("pointermove", onPointerMove, { passive: true });
    return () => window.removeEventListener("pointermove", onPointerMove);
  }, []);

  const getParams = useCallback(() => {
    return mappingRef.current?.params || DEFAULT_PARAMS;
  }, []);

  const ensureCanvas = useCallback((): HTMLCanvasElement | null => {
    const host = hostRef.current;
    if (!host) return null;
    if (canvasRef.current && canvasRef.current.parentNode === host) {
      return canvasRef.current;
    }
    const canvas = document.createElement("canvas");
    canvas.className = "block h-full w-full cursor-default";
    canvas.style.touchAction = "none";
    host.appendChild(canvas);
    canvasRef.current = canvas;
    return canvas;
  }, [hostRef]);

  const disposeLive2DResources = useCallback(() => {
    loadGenerationRef.current += 1;
    lipSyncActiveRef.current = false;
    for (const url of customBlobUrlsRef.current) {
      try {
        URL.revokeObjectURL(url);
      } catch {}
    }
    customBlobUrlsRef.current = [];
    customClipsRef.current.clear();
    const model = modelRef.current;
    if (model) {
      if (unifiedHandlerRef.current) {
        model.internalModel.off("beforeModelUpdate", unifiedHandlerRef.current);
        unifiedHandlerRef.current = null;
      }
      model.destroy();
      modelRef.current = null;
      catalogRef.current = null;
      modelSizeRef.current = { width: 0, height: 0 };
    }
    const canvas = canvasRef.current;
    if (appRef.current) {
      appRef.current.destroy(true, { children: true, texture: true, baseTexture: true });
      appRef.current = null;
    }
    if (canvas) {
      const gl = canvas.getContext("webgl") || canvas.getContext("webgl2");
      gl?.getExtension("WEBGL_lose_context")?.loseContext();
      canvas.remove();
    }
    canvasRef.current = null;
  }, []);

  useEffect(() => {
    return () => {
      disposeLive2DResources();
    };
  }, [disposeLive2DResources]);

  const applyModelLayout = useCallback(() => {
    const model = modelRef.current;
    const app = appRef.current;
    if (!model || !app) return;

    const parent = hostRef.current;
    if (parent) {
      const w = parent.clientWidth;
      const h = parent.clientHeight;
      const curW = app.renderer.width / app.renderer.resolution;
      const curH = app.renderer.height / app.renderer.resolution;
      if (w > 0 && h > 0 && (Math.abs(w - curW) > 0.5 || Math.abs(h - curH) > 0.5)) {
        app.renderer.resize(w, h);
      }
    }

    const { zoom, framing, offsetX, offsetY } = viewportRef.current;
    const viewW = app.renderer.width / app.renderer.resolution;
    const viewH = app.renderer.height / app.renderer.resolution;
    if (viewW <= 0 || viewH <= 0) return;

    const { width: modelW, height: modelH } = modelSizeRef.current;
    if (modelW <= 0 || modelH <= 0) return;

    const fitScale = Math.min((viewW * 0.9) / modelW, (viewH * 0.92) / modelH);
    const framingMultiplier = framing === "half" ? 1.55 : 1.0;
    const finalScale = fitScale * framingMultiplier * zoom;
    baseScaleRef.current = fitScale;
    model.scale.set(finalScale);

    model.x = viewW / 2 + offsetX;
    if (framing === "half") {
      model.y = viewH * 0.62 + offsetY;
    } else {
      model.y = viewH / 2 + offsetY;
    }
  }, [hostRef]);

  applyModelLayoutRef.current = applyModelLayout;

  useEffect(() => {
    const onResize = () => applyModelLayoutRef.current();
    window.addEventListener("resize", onResize);
    const host = hostRef.current;
    let observer: ResizeObserver | undefined;
    if (host && typeof ResizeObserver !== "undefined") {
      observer = new ResizeObserver(() => {
        applyModelLayoutRef.current();
      });
      observer.observe(host);
    }
    return () => {
      window.removeEventListener("resize", onResize);
      observer?.disconnect();
    };
  }, [hostRef]);

  // ========================================
  // 1.3 UNIFIED 8-LAYER PIPELINE
  // ========================================
  const startUnifiedLoop = useCallback(
    (model: any) => {
      if (unifiedHandlerRef.current) {
        model.internalModel.off("beforeModelUpdate", unifiedHandlerRef.current);
      }

      const blinkScheduler = createBlinkScheduler({
        minIntervalMs: LIVE2D_BLINK_MIN_MS,
        maxIntervalMs: LIVE2D_BLINK_MAX_MS,
        durationMs: LIVE2D_BLINK_DURATION_MS,
        doubleBlinkChance: 0.25,
        doubleBlinkGapMinMs: 120,
        doubleBlinkGapMaxMs: 220,
        curve: "ease-hold",
      });

      let lastFrameMs = Date.now();
      let lastSaccadeTime = 0;
      let nextSaccadeDelay = 2000;
      let saccadeTargetX = 0;
      let saccadeTargetY = 0;
      let saccadeX = 0;
      let saccadeY = 0;

      let lastBodyShiftTime = 0;
      let nextBodyShiftDelay = 4000;
      let bodyTargetX = 0;
      let bodyTargetY = 0;
      let bodyCurrentX = 0;
      let bodyCurrentY = 0;

      let lastIdleMotionTime = Date.now();
      let nextIdleMotionDelay = 12000;

      type MicroKind = "half_smile" | "brow_lift" | "lip_press" | "eye_squint";
      type FidgetKind = "look_around" | "stretch" | "fix_hair" | "glance_clock" | "yawn" | "glance_camera";
      let nextMicroMs = Date.now() + 8000;
      let microStartMs = 0;
      let microDurationMs = 900;
      let microType: MicroKind | null = null;

      let nextFidgetMs = Date.now() + 20000;
      let fidgetStartMs = 0;
      let fidgetDurationMs = 1800;
      let activeFidget: FidgetKind | null = null;
      const fidgets: FidgetKind[] = [
        "look_around",
        "stretch",
        "fix_hair",
        "glance_clock",
        "yawn",
        "glance_camera",
      ];
      let prevSleeping = isSleepingRef.current;

      const handler = () => {
        const now = Date.now();
        const tSec = now / 1000;
        const dt = Math.min(0.1, Math.max(0.001, (now - lastFrameMs) / 1000));
        lastFrameMs = now;
        const coreModel = model.internalModel.coreModel;
        const params = getParams();
        const mode = choreographyModeRef.current;

        // ── Layer 1: Native motion mixer already ran before this hook. ──

        // ── Layer 2: Smooth procedural expression blend ──
        const tgt = exprTargetRef.current;
        const cur = exprCurrentRef.current;
        const blendFast = 1 - Math.exp(-5.0 * dt);
        const blendSoft = 1 - Math.exp(-3.6 * dt);
        cur.angleX = lerp(cur.angleX, tgt.angleX ?? 0, blendSoft);
        cur.angleY = lerp(cur.angleY, tgt.angleY ?? 0, blendSoft);
        cur.angleZ = lerp(cur.angleZ, tgt.angleZ ?? 0, blendSoft);
        cur.eyeOpen = lerp(cur.eyeOpen, tgt.eyeOpen ?? 1.0, blendFast);
        cur.mouthForm = lerp(cur.mouthForm, tgt.mouthForm ?? 0.0, blendFast);
        cur.cheek = lerp(cur.cheek, tgt.cheek ?? 0.0, blendSoft);
        cur.browY = lerp(cur.browY, tgt.browY ?? 0.0, blendFast);

        try {
          coreModel.setParameterValueById("ParamCheek", cur.cheek);
        } catch {}

        // ── Layer 5: Living idle layer (skipped in manual mode) ──
        let fidAngleX = 0;
        let fidAngleY = 0;
        let fidAngleZ = 0;
        let fidEyeDelta = 0;
        let fidMouthOpen = 0;
        let microMouthForm = 0;
        let microBrowY = 0;
        let microEyeDelta = 0;

        if (mode !== "manual") {
          const idleScale = mode === "subtle" ? 0.45 : 1.0;

          if (prevSleeping && !isSleepingRef.current) {
            activeFidget = "stretch";
            fidgetStartMs = now;
            fidgetDurationMs = 2000;
          }
          prevSleeping = isSleepingRef.current;

          const breathRateRadPerSec = breathSpeedRef.current * 55;
          breathPhaseRef.current = (breathPhaseRef.current + breathRateRadPerSec * dt) % (Math.PI * 2);
          const cycle = breathPhaseRef.current / (Math.PI * 2);
          const breathVal =
            cycle < 0.4
              ? Math.pow(Math.sin((cycle / 0.4) * (Math.PI / 2)), 1.2)
              : Math.pow(Math.cos(((cycle - 0.4) / 0.6) * (Math.PI / 2)), 1.4);
          try {
            coreModel.setParameterValueById(params.breath, breathVal);
            const shoulderLift = (breathVal - 0.5) * 2.4 * idleScale;
            coreModel.setParameterValueById("ParamShoulderL", shoulderLift);
            coreModel.setParameterValueById("ParamShoulderR", shoulderLift);
          } catch {}

          if (now - lastBodyShiftTime > nextBodyShiftDelay) {
            lastBodyShiftTime = now;
            nextBodyShiftDelay = 3000 + Math.random() * 5000;
            bodyTargetX = (Math.random() - 0.5) * 4 * idleScale;
            bodyTargetY = (Math.random() - 0.5) * 3 * idleScale;
          }
          const swayAlpha = 1 - Math.exp(-1.5 * dt);
          bodyCurrentX = lerp(bodyCurrentX, bodyTargetX, swayAlpha);
          bodyCurrentY = lerp(bodyCurrentY, bodyTargetY, swayAlpha);
          try {
            const breathSway = Math.sin(breathPhaseRef.current * 0.7) * 1.4 * idleScale;
            coreModel.setParameterValueById(params.bodyAngleX, bodyCurrentX + breathSway);
            coreModel.setParameterValueById("ParamBodyAngleY", bodyCurrentY + (breathVal - 0.5) * 1.2 * idleScale);
            coreModel.setParameterValueById("ParamBodyAngleZ", Math.sin(breathPhaseRef.current * 0.3) * 0.5 * idleScale);
          } catch {}

          if (now - lastSaccadeTime > nextSaccadeDelay) {
            lastSaccadeTime = now;
            nextSaccadeDelay = 300 + Math.random() * 2000;
            const intensity = Math.random() < 0.3 ? 0.4 : 0.15;
            saccadeTargetX = (Math.random() - 0.5) * intensity;
            saccadeTargetY = (Math.random() - 0.5) * intensity * 0.5;
          }
          const sacAlpha = 1 - Math.exp(-9 * dt);
          saccadeX = lerp(saccadeX, saccadeTargetX, sacAlpha);
          saccadeY = lerp(saccadeY, saccadeTargetY, sacAlpha);

          const rawExpr = (debugRef.current.currentEmotion || "").toLowerCase();
          let gx = gazeTargetRef.current.x;
          let gy = gazeTargetRef.current.y;
          if (thinkingRef.current && !lipSyncActiveRef.current) {
            gx = 0.45;
            gy = 0.38;
          } else if (userTypingRef.current) {
            gx *= 0.25;
            gy = -0.35;
          } else if (now - lastPointerMoveRef.current > 4000) {
            gx = saccadeX;
            gy = saccadeY;
          }
          if (rawExpr.includes("blush") || rawExpr.includes("embarrass") || rawExpr.includes("shy")) {
            gx = Math.min(1, gx + 0.35);
            gy = Math.max(-1, gy - 0.2);
          }
          const gazeAlpha = 1 - Math.exp(-4.0 * dt);
          gazeCurrentRef.current.x = lerp(gazeCurrentRef.current.x, gx, gazeAlpha);
          gazeCurrentRef.current.y = lerp(gazeCurrentRef.current.y, gy, gazeAlpha);

          try {
            coreModel.setParameterValueById("ParamEyeBallX", gazeCurrentRef.current.x);
            coreModel.setParameterValueById("ParamEyeBallY", gazeCurrentRef.current.y);
          } catch {}

          // Fidgets (yield to active gesture clip)
          if (!clipPlayerRef.current && !isSleepingRef.current && !lipSyncActiveRef.current && mode === "auto") {
            if (!activeFidget && now >= nextFidgetMs) {
              activeFidget = fidgets[Math.floor(Math.random() * fidgets.length)];
              fidgetStartMs = now;
              fidgetDurationMs = activeFidget === "yawn" ? 2100 : activeFidget === "stretch" ? 2200 : 1700;
              nextFidgetMs = now + 22000 + Math.random() * 18000;
            }
          } else if (isSleepingRef.current || clipPlayerRef.current) {
            activeFidget = null;
          }

          if (activeFidget) {
            const p = (now - fidgetStartMs) / fidgetDurationMs;
            if (p >= 1) {
              activeFidget = null;
            } else {
              const env = Math.sin(p * Math.PI);
              if (activeFidget === "look_around") {
                fidAngleX = Math.sin(p * Math.PI * 2) * 10 * env;
                fidAngleY = Math.sin(p * Math.PI) * 3;
              } else if (activeFidget === "stretch") {
                fidAngleY = 6 * env;
                fidAngleZ = Math.sin(p * Math.PI * 2) * 4;
                fidEyeDelta = -0.35 * env;
              } else if (activeFidget === "fix_hair") {
                fidAngleZ = 5 * env;
                fidAngleX = -4 * env;
              } else if (activeFidget === "glance_clock") {
                fidAngleX = 9 * env;
                fidAngleY = -5 * env;
              } else if (activeFidget === "yawn") {
                fidAngleY = 4 * env;
                fidEyeDelta = -0.65 * env;
                fidMouthOpen = 0.55 * env;
              } else if (activeFidget === "glance_camera") {
                fidAngleY = 1.5 * env;
                fidAngleZ = 3.5 * env;
                fidEyeDelta = 0.08 * env;
              }
            }
          }

          if (!isSleepingRef.current && !microType && now >= nextMicroMs && mode === "auto") {
            const pool: MicroKind[] = [
              "half_smile",
              "brow_lift",
              "lip_press",
              "eye_squint",
            ];
            microType = pool[Math.floor(Math.random() * pool.length)];
            microStartMs = now;
            microDurationMs = 700 + Math.random() * 600;
            nextMicroMs = now + 9000 + Math.random() * 12000;
          }
          if (microType) {
            const mp = (now - microStartMs) / microDurationMs;
            if (mp >= 1) {
              microType = null;
            } else {
              const env = Math.sin(mp * Math.PI);
              if (microType === "half_smile") microMouthForm = 0.35 * env;
              else if (microType === "brow_lift") microBrowY = 0.3 * env;
              else if (microType === "lip_press") microMouthForm = -0.25 * env;
              else if (microType === "eye_squint") microEyeDelta = -0.22 * env;
            }
          }

          // Random idle native motion shifts
          if (mode === "auto" && now - lastIdleMotionTime > nextIdleMotionDelay) {
            lastIdleMotionTime = now;
            nextIdleMotionDelay = 12000 + Math.random() * 18000;
            try {
              const hasIdle = model.internalModel.motionManager.definitions?.Idle;
              if (hasIdle && hasIdle.length > 1) {
                const idx = Math.floor(Math.random() * hasIdle.length);
                model.motion("Idle", idx, 1);
              }
            } catch {}
          }
        }

        // Compose brows + head angles
        const typingBrow = userTypingRef.current ? 0.25 : 0;
        const nod = listeningRef.current
          ? Math.pow(Math.max(0, Math.sin((tSec * Math.PI * 2) / 2.5)), 8) * 3.0
          : 0;
        const tilt = userTypingRef.current
          ? 3.5
          : thinkingRef.current && !lipSyncActiveRef.current
            ? -2.8
            : 0;

        // ── Layer 4: Speaking head sway + audio-reactive lip-sync ──
        let speakX = 0;
        let speakY = 0;
        let speakZ = 0;
        let speakBrow = 0;
        if (lipSyncActiveRef.current) {
          const speakElapsed = (now - speakStartRef.current) / 1000;
          const sway = speakingHeadSway(speakElapsed, LIVE2D_SPEAK_SWAY);
          speakX = sway.x;
          speakY = sway.y;
          speakZ = sway.z;

          const getter = audioLevelsGetterRef.current;
          if (getter) {
            const levels = getter();
            mouthValueRef.current = lipSyncDriverRef.current.update(levels.mouthOpen, dt * 1000);
            debugRef.current.mouthValue = Math.round(mouthValueRef.current * 100) / 100;
            speakBrow = Math.min(0.25, mouthValueRef.current * 0.22);
            try {
              coreModel.setParameterValueById(params.mouthOpen, mouthValueRef.current);
              coreModel.setParameterValueById(params.mouthForm, levels.mouthForm * 0.5);
            } catch {}
          } else {
            if (now - lastToggleRef.current > 80 + Math.random() * 80) {
              lastToggleRef.current = now;
              const r = Math.random();
              mouthTargetRef.current = r < 0.25 ? 0 : r < 0.5 ? 0.3 + Math.random() * 0.3 : 0.6 + Math.random() * 0.4;
            }
            mouthValueRef.current += (mouthTargetRef.current - mouthValueRef.current) * 0.35;
            debugRef.current.mouthValue = Math.round(mouthValueRef.current * 100) / 100;
            try {
              coreModel.setParameterValueById(params.mouthOpen, mouthValueRef.current);
            } catch {}
          }
        } else {
          try {
            coreModel.setParameterValueById(params.mouthForm, cur.mouthForm + microMouthForm);
            if (fidMouthOpen > 0.01) {
              coreModel.setParameterValueById(params.mouthOpen, fidMouthOpen);
            }
          } catch {}
        }

        try {
          coreModel.setParameterValueById("ParamBrowLY", cur.browY + microBrowY + typingBrow + speakBrow);
          coreModel.setParameterValueById("ParamBrowRY", cur.browY + microBrowY + typingBrow + speakBrow);
        } catch {}

        // ── Layer 6: Smooth spring/impulse FX (1.2b) ──
        let impX = 0;
        let impY = 0;
        let impZ = 0;
        let impBodyY = 0;
        const imp = impulseRef.current;
        if (imp) {
          const p = (now - imp.startMs) / imp.durMs;
          if (p >= 1) {
            impulseRef.current = null;
          } else {
            const decay = Math.exp(-3.6 * p);
            const env = Math.sin(p * Math.PI);
            if (imp.kind === "jolt") {
              impY = 7 * decay * Math.sin(p * Math.PI * 2);
              impBodyY = 4 * decay * Math.sin(p * Math.PI * 1.5);
            } else if (imp.kind === "nod") {
              impY = -6 * Math.sin(p * Math.PI * 2) * decay;
            } else if (imp.kind === "shake") {
              impX = 9 * Math.sin(p * Math.PI * 4) * decay;
            } else if (imp.kind === "bounce") {
              impBodyY = 6 * env;
              impY = 4 * env;
            } else if (imp.kind === "pat_melt") {
              impZ = 6 * env;
              impY = 2.5 * env;
            } else if (imp.kind === "wince") {
              impZ = -5 * decay;
              impY = -4 * decay;
            } else if (imp.kind === "drag_wobble") {
              impZ = 10 * Math.sin(p * Math.PI * 5) * decay;
            }
          }
        }

        try {
          coreModel.addParameterValueById(
            "ParamAngleX",
            cur.angleX + fidAngleX + gazeCurrentRef.current.x * 7.5 + speakX + impX,
          );
          coreModel.addParameterValueById(
            "ParamAngleY",
            cur.angleY + fidAngleY + gazeCurrentRef.current.y * 5.0 - nod + speakY + impY,
          );
          coreModel.addParameterValueById("ParamAngleZ", cur.angleZ + fidAngleZ + tilt + speakZ + impZ);
          if (Math.abs(impBodyY) > 0.01) {
            coreModel.addParameterValueById("ParamBodyAngleY", impBodyY);
          }
        } catch {}

        // Blinking (+ late-night 01:00–05:00 cozy eye cap)
        const rawExpr = (debugRef.current.currentEmotion || "").toLowerCase();
        if (isSleepingRef.current) {
          try {
            coreModel.setParameterValueById(params.eyeLeftOpen, cur.eyeOpen);
            coreModel.setParameterValueById(params.eyeRightOpen, cur.eyeOpen);
          } catch {}
        } else {
          const hour = new Date().getHours();
          const isLate = hour >= 1 && hour < 5 && !rawExpr.includes("excited") && !rawExpr.includes("angry");
          const blinkClose = blinkScheduler.update(now);
          const lateCap = isLate ? 0.88 : 1.0;
          const baseEye = Math.max(0.05, Math.min(lateCap, cur.eyeOpen + fidEyeDelta + microEyeDelta));
          const eyeOpen = blinkClose > 0 ? Math.max(0, baseEye * (1 - blinkClose)) : baseEye;
          if (blinkClose > 0 || Math.abs(baseEye - 1.0) > 0.04) {
            try {
              coreModel.setParameterValueById(params.eyeLeftOpen, eyeOpen);
              coreModel.setParameterValueById(params.eyeRightOpen, eyeOpen);
            } catch {}
          }
        }

        // ── Layer 3: Active procedural/custom keyframe clip (smooth fade + safe clamp) ──
        const clipState = clipPlayerRef.current;
        if (clipState) {
          const elapsedSec = ((now - clipState.startMs) / 1000) * clipState.speed;
          const dur = Math.max(0.05, clipState.clip.durationSec);
          if (!clipState.loop && elapsedSec >= dur) {
            clipPlayerRef.current = null;
          } else {
            const sampleT = clipState.loop ? elapsedSec % dur : elapsedSec;
            const env = computeClipEnvelope(elapsedSec, dur, 0.15, 0.2, clipState.loop);
            for (const curve of clipState.clip.curves) {
              const raw = sampleClipCurve(curve, sampleT);
              if (curve.target === "PartOpacity") {
                const clamped = Math.max(0, Math.min(1, raw));
                try {
                  const curOp = Number(coreModel.getPartOpacityById(curve.paramId) ?? 1);
                  coreModel.setPartOpacityById(curve.paramId, lerp(curOp, clamped, env));
                } catch {}
                continue;
              }
              const v = clampParamToCatalog(catalogRef.current, curve.paramId, raw);
              try {
                if (curve.mode === "override") {
                  const curVal = Number(coreModel.getParameterValueById(curve.paramId) ?? 0);
                  coreModel.setParameterValueById(curve.paramId, lerp(curVal, v, env));
                } else {
                  coreModel.addParameterValueById(curve.paramId, v * env);
                }
              } catch {}
            }
          }
        }

        // ── Layer 7: Manual parameter overrides & accessory toggles ──
        for (const [id, ov] of overridesRef.current) {
          const alpha = ov.blendMs <= 0 ? 1 : Math.min(1, (dt * 1000) / ov.blendMs);
          ov.current = lerp(ov.current, ov.target, alpha);
          try {
            coreModel.setParameterValueById(id, ov.current);
          } catch {}
        }

        // ── Layer 8: Part opacity overrides ──
        for (const [id, ov] of partOverridesRef.current) {
          const alpha = ov.blendMs <= 0 ? 1 : Math.min(1, (dt * 1000) / ov.blendMs);
          ov.current = lerp(ov.current, ov.target, alpha);
          try {
            coreModel.setPartOpacityById(id, ov.current);
          } catch {}
        }

        // ── Item 0: Pet mode real side-to-side stride, turn & physics-friendly arm sway ──
        if (prevWalkOffsetYRef.current !== 0) {
          model.y -= prevWalkOffsetYRef.current;
          prevWalkOffsetYRef.current = 0;
        }
        const catalog = catalogRef.current;
        const pm = petMotionRef.current;
        // Playful eye-contact shyness blush bump when cursor dwells near eyes
        if (Math.hypot(gazeTargetRef.current.x, gazeTargetRef.current.y) < 0.22 && now - lastPointerMoveRef.current < 12000) {
          eyeDwellMsRef.current += dt * 1000;
          if (eyeDwellMsRef.current > 3500 && now >= shyCooldownUntilRef.current) {
            shyGlanceDirRef.current = Math.random() < 0.5 ? -1 : 1;
            shyGlanceUntilRef.current = now + 1400;
            shyCooldownUntilRef.current = now + 45_000;
            eyeDwellMsRef.current = 0;
          }
        } else {
          eyeDwellMsRef.current = Math.max(0, eyeDwellMsRef.current - dt * 1000);
        }
        if (now < shyGlanceUntilRef.current) {
          try {
            coreModel.addParameterValueById("ParamAngleX", shyGlanceDirRef.current * 10);
            coreModel.addParameterValueById("ParamAngleY", -3);
            coreModel.addParameterValueById("ParamCheek", 0.35);
          } catch {}
        }
        const targetWalk = pm.walking && !pm.sleeping ? (pm.speed ?? 1) : 0;
        walkBlendRef.current = lerp(walkBlendRef.current, targetWalk, Math.min(1, dt * 6));
        const wb = walkBlendRef.current;
        if (wb > 0.01) {
          walkPhaseRef.current += dt * 7.0 * wb;
          const s = Math.sin(walkPhaseRef.current);
          const s2 = Math.abs(Math.sin(walkPhaseRef.current));
          const dir = pm.facing === "right" ? 1 : -1;
          const hasParam = (id: string) =>
            !catalog || catalog.parameters.some((p) => p.id === id);
          const addSafe = (id: string, delta: number) => {
            if (!hasParam(id)) return;
            try {
              coreModel.addParameterValueById(id, delta);
            } catch {}
          };

          addSafe("ParamBodyAngleX", dir * 14 * wb + s * 4.5 * wb);
          addSafe("ParamBodyAngleZ", s * 5.0 * wb);
          addSafe("ParamBodyAngleY", (s2 - 0.5) * 6.0 * wb);
          addSafe("ParamAngleX", dir * 9 * wb - s * 3.0 * wb);
          addSafe("ParamAngleZ", -s * 3.2 * wb);
          addSafe("ParamAngleY", (s2 - 0.5) * 4.0 * wb);

          // Physics-friendly arm swing (only when rigged in the model's .moc3)
          addSafe("ParamArmLA", s * 12 * wb);
          addSafe("ParamArmRA", -s * 12 * wb);
          addSafe("ParamArmLB", -s * 8 * wb);
          addSafe("ParamArmRB", s * 8 * wb);
          addSafe("ParamHandL", s * 6 * wb);
          addSafe("ParamHandR", -s * 6 * wb);
          addSafe("ParamShoulderY", (s2 - 0.5) * 4 * wb);

          // Full-body leg step params when rigged
          addSafe("ParamLegL", s * 10 * wb);
          addSafe("ParamLegR", -s * 10 * wb);

          const offY = -s2 * 7 * wb;
          model.y += offY;
          prevWalkOffsetYRef.current = offY;
          model.skew.x = dir * -0.025 * wb;
        } else {
          model.skew.x = lerp(model.skew.x, 0, Math.min(1, dt * 8));
        }
      };

      unifiedHandlerRef.current = handler;
      model.internalModel.on("beforeModelUpdate", handler);
    },
    [getParams],
  );

  // ========================================
  // IMPERATIVE CONTROLS (1.4)
  // ========================================
  const triggerImpulse = useCallback((kind: ImpulseKind) => {
    const durMap: Record<ImpulseKind, number> = {
      jolt: 480,
      nod: 600,
      shake: 650,
      bounce: 520,
      pat_melt: 1100,
      wince: 450,
      drag_wobble: 700,
    };
    impulseRef.current = { kind, startMs: Date.now(), durMs: durMap[kind] };
  }, []);

  const playClip = useCallback((clip: Live2DClip, options?: { loop?: boolean; speed?: number }) => {
    clipPlayerRef.current = {
      clip,
      startMs: Date.now(),
      loop: Boolean(options?.loop),
      speed: options?.speed && options.speed > 0 ? options.speed : 1,
    };
  }, []);

  const stopClip = useCallback(() => {
    clipPlayerRef.current = null;
  }, []);

  const playGesture = useCallback(
    (name: string) => {
      const lower = name.toLowerCase();
      const clip =
        LIVE2D_GESTURES[lower] ??
        customClipsRef.current.get(lower) ??
        BUILTIN_GESTURES[lower];
      if (clip) {
        playClip(clip, { loop: false, speed: 1 });
      }
      if (lower === "headpat_melt") triggerImpulse("pat_melt");
      else if (lower === "surprised_jump") triggerImpulse("jolt");
      else if (lower === "error_wince") triggerImpulse("wince");
      else if (lower === "victory_cheer" || lower === "excited_jump") triggerImpulse("bounce");
      else if (lower === "nod" || lower === "double_nod") triggerImpulse("nod");
      else if (lower === "head_shake") triggerImpulse("shake");
    },
    [playClip, triggerImpulse],
  );

  const playMotion = useCallback((group: string, index?: number, priority: 1 | 2 | 3 = 2): boolean => {
    const model = modelRef.current;
    if (!model) return false;
    try {
      const defs = model.internalModel.motionManager?.definitions;
      const list = defs?.[group];
      if (!Array.isArray(list) || list.length === 0) return false;
      const idx = index !== undefined ? Math.max(0, Math.min(list.length - 1, index)) : Math.floor(Math.random() * list.length);
      model.motion(group, idx, priority);
      debugRef.current.motionPlaying = `${group}[${idx}]`;
      return true;
    } catch {
      return false;
    }
  }, []);

  const playMotionByFile = useCallback(
    (fileOrName: string): boolean => {
      const cat = catalogRef.current;
      if (!cat) return false;
      const lower = fileOrName.toLowerCase();
      const hit = cat.motions.find(
        (m) => m.file.toLowerCase().includes(lower) || m.label.toLowerCase().includes(lower),
      );
      if (!hit) return false;
      return playMotion(hit.group, hit.index, 3);
    },
    [playMotion],
  );

  const stopMotion = useCallback(() => {
    try {
      modelRef.current?.internalModel?.motionManager?.stopAllMotions?.();
      debugRef.current.motionPlaying = "";
    } catch {}
  }, []);

  const clearExpression = useCallback(() => {
    const model = modelRef.current;
    exprTargetRef.current = LIVE2D_EXPRESSION_PARAMS.neutral;
    isSleepingRef.current = false;
    breathSpeedRef.current = 0.03;
    debugRef.current.currentEmotion = "neutral";
    debugRef.current.expressionId = "";
    try {
      model?.internalModel?.motionManager?.expressionManager?.restoreExpression?.();
    } catch {}
  }, []);

  const setExpression = useCallback(
    (expressionName: string) => {
      const model = modelRef.current;
      if (!model) return;

      debugRef.current.currentEmotion = expressionName;
      debugRef.current.expressionId = expressionName;

      const fastEmotions = ["excited", "angry", "surprised", "生气"];
      const slowEmotions = ["sad", "thinking", "sleepy", "sleep", "sleeping", "伤心"];
      const lower = expressionName.toLowerCase();

      isSleepingRef.current = lower.includes("sleep");
      exprTargetRef.current = resolveExpressionParamTargets(expressionName);

      if (lower.includes("sleep")) breathSpeedRef.current = 0.014;
      else if (fastEmotions.some((e) => lower.includes(e))) breathSpeedRef.current = 0.06;
      else if (slowEmotions.some((e) => lower.includes(e))) breathSpeedRef.current = 0.02;
      else breathSpeedRef.current = 0.03;

      // 1.2c Priority matching — NEVER fall back to model.expression(0)!
      const matched = matchCatalogExpression(expressionName, catalogRef.current, mappingRef.current);
      if (matched) {
        try {
          model.expression(matched);
          console.log(`[Live2D] Expression: "${matched}"`);
        } catch (e) {
          debugRef.current.lastError = `Expression "${matched}" failed: ${e}`;
        }
      } else {
        try {
          model.internalModel?.motionManager?.expressionManager?.restoreExpression?.();
        } catch {}
      }

      // 1.2b Smooth impulse instead of one-frame coreModel poke
      if (lower.includes("surpris")) triggerImpulse("jolt");
      else if (lower.includes("excit")) triggerImpulse("bounce");
      else if (lower.includes("sad")) triggerImpulse("nod");
    },
    [triggerImpulse],
  );

  const setParameter = useCallback((id: string, value: number, blendMs = 180) => {
    const existing = overridesRef.current.get(id);
    if (existing) {
      existing.target = value;
      existing.blendMs = blendMs;
      return;
    }
    let current = value;
    try {
      const val = modelRef.current?.internalModel?.coreModel?.getParameterValueById?.(id);
      if (typeof val === "number" && Number.isFinite(val)) current = val;
    } catch {}
    overridesRef.current.set(id, { target: value, current, blendMs });
  }, []);

  const toggleProp = useCallback(
    (id: string, on: boolean, blendMs = 200) => {
      const cat = catalogRef.current;
      const p = cat?.parameters.find((x) => x.id === id);
      const val = on ? (p ? p.max : 1) : p ? p.min : 0;
      setParameter(id, val, blendMs);
    },
    [setParameter],
  );

  const setPartOpacity = useCallback((id: string, opacity: number, blendMs = 200) => {
    const clamped = Math.max(0, Math.min(1, opacity));
    const existing = partOverridesRef.current.get(id);
    if (existing) {
      existing.target = clamped;
      existing.blendMs = blendMs;
      return;
    }
    partOverridesRef.current.set(id, { target: clamped, current: clamped, blendMs });
  }, []);

  const resetOverrides = useCallback(() => {
    overridesRef.current.clear();
    partOverridesRef.current.clear();
  }, []);

  const resetRig = useCallback(() => {
    stopMotion();
    stopClip();
    resetOverrides();
    clearExpression();
    impulseRef.current = null;
    const core = modelRef.current?.internalModel?.coreModel;
    const cat = catalogRef.current;
    if (core && cat) {
      for (const p of cat.parameters) {
        try {
          core.setParameterValueById(p.id, p.defaultValue);
        } catch {}
      }
    }
  }, [stopMotion, stopClip, resetOverrides, clearExpression]);

  const registerCustomMotion = useCallback((group: string, name: string, motion3Json: object) => {
    const model = modelRef.current;
    if (!model) return;
    try {
      // Store decoded clip directly so playback never depends on fetching a blob: URL
      customClipsRef.current.set(
        name.toLowerCase(),
        motion3JsonToLive2DClip(name, motion3Json as Motion3Json, "additive"),
      );

      const blob = new Blob([JSON.stringify(motion3Json)], { type: "application/json" });
      const url = URL.createObjectURL(blob);
      customBlobUrlsRef.current.push(url);

      const defs = model.internalModel.motionManager?.definitions;
      if (defs) {
        if (!Array.isArray(defs[group])) defs[group] = [];
        const existingIdx = defs[group].findIndex((d: any) => d?.Name === name);
        if (existingIdx >= 0) {
          const oldUrl = defs[group][existingIdx]?.File;
          if (typeof oldUrl === "string" && oldUrl.startsWith("blob:")) {
            try { URL.revokeObjectURL(oldUrl); } catch {}
            customBlobUrlsRef.current = customBlobUrlsRef.current.filter((u) => u !== oldUrl);
          }
          defs[group][existingIdx] = { File: url, Name: name };
        } else {
          defs[group].push({ File: url, Name: name });
        }
        if (catalogRef.current) {
          catalogRef.current.motionGroups[group] = defs[group].length;
          const existingCatIdx = catalogRef.current.motions.findIndex(
            (m) => m.group === group && m.label === name,
          );
          if (existingCatIdx >= 0) {
            catalogRef.current.motions[existingCatIdx] = {
              group,
              index: existingIdx >= 0 ? existingIdx : defs[group].length - 1,
              file: url,
              label: name,
            };
          } else {
            catalogRef.current.motions.push({
              group,
              index: defs[group].length - 1,
              file: url,
              label: name,
            });
          }
        }
      }
    } catch {}
  }, []);

  const registerCustomExpression = useCallback((name: string, exp3Json: object) => {
    const model = modelRef.current;
    if (!model) return;
    try {
      const blob = new Blob([JSON.stringify(exp3Json)], { type: "application/json" });
      const url = URL.createObjectURL(blob);
      customBlobUrlsRef.current.push(url);

      const exprMgr = model.internalModel.motionManager?.expressionManager;
      if (Array.isArray(exprMgr?.definitions)) {
        const existingIdx = exprMgr.definitions.findIndex((d: any) => d?.Name === name);
        if (existingIdx >= 0) {
          const oldUrl = exprMgr.definitions[existingIdx]?.File;
          if (typeof oldUrl === "string" && oldUrl.startsWith("blob:")) {
            try { URL.revokeObjectURL(oldUrl); } catch {}
            customBlobUrlsRef.current = customBlobUrlsRef.current.filter((u) => u !== oldUrl);
          }
          exprMgr.definitions[existingIdx] = { Name: name, File: url };
        } else {
          exprMgr.definitions.push({ Name: name, File: url });
        }
      }
      if (catalogRef.current) {
        const exists = catalogRef.current.expressions.some(
          (e) => e.name.toLowerCase() === name.toLowerCase(),
        );
        if (!exists) {
          catalogRef.current.expressions.push({
            name,
            file: url,
            normalized: normalizeExpressionStem(name),
          });
        }
      }
    } catch {}
  }, []);

  const setChoreographyMode = useCallback((mode: ChoreographyMode) => {
    choreographyModeRef.current = mode;
  }, []);

  const getCatalog = useCallback(() => catalogRef.current, []);

  // ========================================
  // MODEL LOADING (+ 1.5 SMART HIT AREAS)
  // ========================================
  const loadModel = useCallback(
    async (modelPath: string, mapping?: ModelMapping): Promise<Live2DCatalog | null> => {
      if (!hostRef.current) return null;
      const generation = ++loadGenerationRef.current;

      if (mapping) {
        mappingRef.current = mapping;
        debugRef.current.mappingEmotions = [];
      }

      if (modelRef.current) {
        const oldModel = modelRef.current;
        for (const url of customBlobUrlsRef.current) {
          try {
            URL.revokeObjectURL(url);
          } catch {}
        }
        customBlobUrlsRef.current = [];
        customClipsRef.current.clear();
        if (unifiedHandlerRef.current) {
          oldModel.internalModel.off("beforeModelUpdate", unifiedHandlerRef.current);
          unifiedHandlerRef.current = null;
        }
        if (appRef.current) {
          appRef.current.stage.removeChildren();
        }
        try {
          oldModel.destroy({ children: true, texture: true, baseTexture: true });
        } catch {
          oldModel.destroy();
        }
        modelRef.current = null;
        catalogRef.current = null;
        modelSizeRef.current = { width: 0, height: 0 };
      }

      let app = appRef.current;
      if (!app) {
        const canvas = ensureCanvas();
        if (!canvas) return null;
        app = new PIXI.Application({
          view: canvas,
          width: canvas.clientWidth,
          height: canvas.clientHeight,
          backgroundAlpha: 0,
          resolution: Math.min(window.devicePixelRatio || 1, 2),
          autoDensity: true,
          resizeTo: hostRef.current,
        });
        app.ticker.maxFPS = 30;
        appRef.current = app;
      }

      try {
        const loadUrl = withCacheBust(modelPath);
        const cubism = (window as Window & { Live2DCubismCore?: unknown }).Live2DCubismCore;
        if (!cubism) {
          throw new Error("Live2D Cubism Core did not load. Check /vendor/live2d/live2dcubismcore.min.js");
        }
        let timeoutId: number | undefined;
        const model = await Promise.race([
          Live2DModel.from(loadUrl, { motionPreload: "IDLE" as any }),
          new Promise<never>((_, reject) => {
            timeoutId = window.setTimeout(() => {
              reject(new Error("Timed out loading Live2D model (30s)."));
            }, 30_000);
          }),
        ]).finally(() => {
          if (timeoutId !== undefined) window.clearTimeout(timeoutId);
        });

        if (generation !== loadGenerationRef.current) {
          try {
            model.destroy({ children: true, texture: true, baseTexture: true });
          } catch {
            model.destroy();
          }
          return null;
        }

        modelRef.current = model;
        model.scale.set(1);
        modelSizeRef.current = { width: model.width, height: model.height };
        model.anchor.set(0.5, 0.5);
        model.interactive = true;
        model.buttonMode = true;

        app.stage.addChild(model);
        applyModelLayoutRef.current();

        // Build full catalog (1.1)
        const stemName = modelPath.replace(/^.*[\\/]/, "").replace(/\.model3\.json$/i, "") || "Live2D";
        const catalog = extractLive2DCatalog(model, modelPath, stemName);
        catalogRef.current = catalog;
        debugRef.current.modelLoaded = true;
        debugRef.current.availableExpressions = catalog.expressions.map((e) => e.name);
        debugRef.current.availableMotionGroups = Object.keys(catalog.motionGroups);

        // 1.5 Smart Hit-Area Routing with tap-tempo tracking
        model.on("hit", (hitAreas: string[]) => {
          if (!hitAreas || hitAreas.length === 0) return;
          const raw = hitAreas[0];
          const lower = raw.toLowerCase();
          const now = Date.now();
          const bindings = loadHitBindings();
          const customBinding = bindings[raw] ?? bindings[lower];

          if (customBinding) {
            if (!playMotion(customBinding, undefined, 3)) {
              playGesture(customBinding);
            }
            return;
          }

          let zone: "head" | "face" | "hand" | "body" = "body";
          if (/head|hair|top|crown|ear/.test(lower)) zone = "head";
          else if (/face|cheek|nose|mouth/.test(lower)) zone = "face";
          else if (/hand|arm|sleeve/.test(lower)) zone = "hand";

          const tempo = tapTempoRef.current;
          if (tempo.zone === zone && now - tempo.lastMs < 1100) {
            tempo.count += 1;
          } else {
            tempo.zone = zone;
            tempo.count = 1;
          }
          tempo.lastMs = now;

          const groups = Object.keys(catalog.motionGroups);
          const pickGroup = (re: RegExp) => groups.find((g) => re.test(g));

          if (zone === "head") {
            const g = pickGroup(/taphead|head|pat/i);
            if (!g || !playMotion(g, undefined, 3)) playGesture("headpat_melt");
            setExpression(tempo.count >= 3 ? "blush" : "happy");
          } else if (zone === "face") {
            const g = pickGroup(/tapface|face|cheek/i);
            if (!g || !playMotion(g, undefined, 3)) playGesture(tempo.count >= 3 ? "pout" : "shy_lookaway");
            setExpression(tempo.count >= 3 ? "angry" : "blush");
          } else if (zone === "hand") {
            const g = pickGroup(/taphand|hand|wave/i);
            if (!g || !playMotion(g, undefined, 3)) playGesture("wave");
            setExpression("excited");
          } else {
            const g = pickGroup(/tapbody|body|flick/i);
            if (!g || !playMotion(g, undefined, 3)) playGesture("surprised_jump");
            setExpression(tempo.count >= 3 ? "angry" : "surprised");
          }
        });

        startUnifiedLoop(model);
        return catalog;
      } catch (err) {
        console.error("Failed to load Live2D model:", err);
        throw err;
      }
    },
    [hostRef, ensureCanvas, startUnifiedLoop, playMotion, playGesture, setExpression],
  );

  // Lip sync simply toggles state — Layer 4 inside the unified loop runs it!
  const startLipSync = useCallback((getAudioLevels?: () => AudioLevels) => {
    lipSyncActiveRef.current = true;
    speakStartRef.current = Date.now();
    debugRef.current.lipSyncActive = true;
    lipSyncDriverRef.current.reset();
    mouthValueRef.current = 0;
    mouthTargetRef.current = 0;
    if (getAudioLevels) audioLevelsGetterRef.current = getAudioLevels;
  }, []);

  const stopLipSync = useCallback(() => {
    lipSyncActiveRef.current = false;
    debugRef.current.lipSyncActive = false;
    debugRef.current.mouthValue = 0;
    lipSyncDriverRef.current.reset();
    mouthValueRef.current = 0;
    mouthTargetRef.current = 0;
    audioLevelsGetterRef.current = null;
    try {
      const params = getParams();
      const coreModel = modelRef.current?.internalModel?.coreModel;
      coreModel?.setParameterValueById(params.mouthOpen, 0);
      coreModel?.setParameterValueById(params.mouthForm, 0);
    } catch {}
  }, [getParams]);

  const setViewport = useCallback(
    (zoom: number, framing: "full" | "half", offsetX: number = 0, offsetY: number = 0) => {
      viewportRef.current = { zoom, framing, offsetX, offsetY };
      applyModelLayout();
    },
    [applyModelLayout],
  );

  const setTypingReaction = useCallback((isTyping: boolean) => {
    userTypingRef.current = isTyping;
  }, []);

  const setAttentionState = useCallback((opts: { listening?: boolean; thinking?: boolean }) => {
    if (opts.listening !== undefined) listeningRef.current = opts.listening;
    if (opts.thinking !== undefined) thinkingRef.current = opts.thinking;
  }, []);

  const setPetMotion = useCallback((motion: PetMotionState) => {
    petMotionRef.current = motion;
    isSleepingRef.current = motion.sleeping;
  }, []);

  const controller = useMemo<Live2DController>(
    () => ({
      getCatalog,
      playMotion,
      playMotionByFile,
      stopMotion,
      setExpression,
      clearExpression,
      setParameter,
      toggleProp,
      setPartOpacity,
      resetOverrides,
      resetRig,
      playGesture,
      playClip,
      stopClip,
      triggerImpulse,
      registerCustomMotion,
      registerCustomExpression,
      setChoreographyMode,
    }),
    [
      getCatalog,
      playMotion,
      playMotionByFile,
      stopMotion,
      setExpression,
      clearExpression,
      setParameter,
      toggleProp,
      setPartOpacity,
      resetOverrides,
      resetRig,
      playGesture,
      playClip,
      stopClip,
      triggerImpulse,
      registerCustomMotion,
      registerCustomExpression,
      setChoreographyMode,
    ],
  );

  return {
    loadModel,
    setExpression,
    startLipSync,
    stopLipSync,
    setViewport,
    setTypingReaction,
    setAttentionState,
    setPetMotion,
    controller,
  };
}
