import { useRef, useCallback, useEffect } from "react";
import "../lib/installPixiUnsafeEval";
import * as PIXI from "pixi.js";
import { Live2DModel } from "pixi-live2d-display/cubism4";
import type { ModelMapping } from "../types";
import type { AudioLevels } from "./useAudioAnalyser";
import { withCacheBust } from "../lib/assetUrls";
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

function resolveExpressionParamTargets(expressionName: string): ExpressionParamTargets {
  const lower = expressionName.toLowerCase();
  if (LIVE2D_EXPRESSION_PARAMS[lower]) return LIVE2D_EXPRESSION_PARAMS[lower];
  for (const [key, val] of Object.entries(LIVE2D_EXPRESSION_PARAMS)) {
    if (lower.includes(key)) return val;
  }
  return LIVE2D_EXPRESSION_PARAMS.neutral;
}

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

// Easing functions
function lerp(a: number, b: number, t: number): number {
  return a + (b - a) * t;
}

/**
 * Drives a Live2D model inside `hostRef`. The hook creates and owns the <canvas>:
 * PIXI's destroy() loses the WebGL context and detaches the view, so it must
 * never be a React-rendered node (React would crash on its next insertBefore).
 */
export function useLive2D(hostRef: React.RefObject<HTMLElement | null>) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const appRef = useRef<PIXI.Application | null>(null);
  const modelRef = useRef<any>(null);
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

  // Animation state refs
  const lipSyncActiveRef = useRef(false);
  const lipSyncHandlerRef = useRef<(() => void) | null>(null);
  const idleHandlerRef = useRef<(() => void) | null>(null);
  const speakingHandlerRef = useRef<(() => void) | null>(null);
  const mouthValueRef = useRef(0);
  const mouthTargetRef = useRef(0);
  const lipSyncDriverRef = useRef(
    createLipSyncDriver({ attack: LIVE2D_LIP_ATTACK, release: LIVE2D_LIP_RELEASE })
  );
  const lastToggleRef = useRef(0);
  const breathPhaseRef = useRef(0);
  const breathSpeedRef = useRef(0.03); // Adjustable per emotion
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
  const audioLevelsGetterRef = useRef<(() => AudioLevels) | null>(null);
  const typingReactionRef = useRef<(() => void) | null>(null);
  const gazeTargetRef = useRef({ x: 0, y: 0 });
  const gazeCurrentRef = useRef({ x: 0, y: 0 });
  const lastPointerMoveRef = useRef(Date.now());
  const listeningRef = useRef(false);
  const thinkingRef = useRef(false);
  const userTypingRef = useRef(false);

  useEffect(() => {
    const onPointerMove = (e: PointerEvent) => {
      const w = Math.max(1, window.innerWidth);
      const h = Math.max(1, window.innerHeight);
      const nx = Math.max(-1, Math.min(1, (e.clientX / w) * 2 - 1));
      const ny = Math.max(-1, Math.min(1, -((e.clientY / h) * 2 - 1)));
      gazeTargetRef.current = { x: nx, y: ny };
      lastPointerMoveRef.current = Date.now();
    };
    window.addEventListener("pointermove", onPointerMove, { passive: true });
    return () => window.removeEventListener("pointermove", onPointerMove);
  }, []);
  const mouseCleanupRef = useRef<(() => void) | null>(null);
  const loadGenerationRef = useRef(0);
  const viewportRef = useRef({
    zoom: 1,
    framing: "full" as "full" | "half",
    offsetX: 0,
    offsetY: 0,
  });
  const applyModelLayoutRef = useRef<() => void>(() => undefined);

  const getParams = useCallback(() => {
    return mappingRef.current?.params || DEFAULT_PARAMS;
  }, []);

  const ensureCanvas = useCallback((): HTMLCanvasElement | null => {
    const host = hostRef.current;
    if (!host) return null;
    const existing = canvasRef.current;
    if (existing && existing.parentElement === host) return existing;
    existing?.remove();
    const canvas = document.createElement("canvas");
    canvas.className = "block h-full w-full cursor-default";
    canvas.style.touchAction = "none";
    host.appendChild(canvas);
    canvasRef.current = canvas;
    return canvas;
  }, [hostRef]);

  const disposeLive2DResources = useCallback(() => {
    // Abort any in-flight loadModel so it never touches the destroyed app.
    loadGenerationRef.current += 1;
    lipSyncActiveRef.current = false;
    mouseCleanupRef.current?.();
    mouseCleanupRef.current = null;

    const model = modelRef.current;
    if (model) {
      if (idleHandlerRef.current) {
        model.internalModel.off("beforeModelUpdate", idleHandlerRef.current);
        idleHandlerRef.current = null;
      }
      if (lipSyncHandlerRef.current) {
        model.internalModel.off("beforeModelUpdate", lipSyncHandlerRef.current);
        lipSyncHandlerRef.current = null;
      }
      if (speakingHandlerRef.current) {
        model.internalModel.off("beforeModelUpdate", speakingHandlerRef.current);
        speakingHandlerRef.current = null;
      }
      if (typingReactionRef.current) {
        model.internalModel.off("beforeModelUpdate", typingReactionRef.current);
        typingReactionRef.current = null;
      }
      model.destroy();
      modelRef.current = null;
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
      if (w > 0 && h > 0) {
        app.renderer.resize(w, h);
      }
    }

    const intrinsicW = modelSizeRef.current.width;
    const intrinsicH = modelSizeRef.current.height;
    if (intrinsicW <= 0 || intrinsicH <= 0) return;

    const scaleX = app.screen.width / intrinsicW;
    const scaleY = app.screen.height / intrinsicH;
    baseScaleRef.current = Math.min(scaleX, scaleY);

    const { zoom, framing, offsetX, offsetY } = viewportRef.current;
    const baseScale = baseScaleRef.current * zoom;
    const screenW = app.screen.width;
    const screenH = app.screen.height;

    let targetScale = baseScale;
    let targetY = screenH / 2 + offsetY;

    if (framing === "half") {
      const halfZoom = 1.65;
      const widthCap = (screenW * 0.96) / intrinsicW;
      targetScale = Math.min(baseScale * halfZoom, widthCap);
      const scaledH = intrinsicH * targetScale;
      const topMargin = screenH * 0.08;
      // Center anchor: align sprite top near top margin so head stays in frame
      targetY = topMargin + scaledH / 2 + offsetY;
    }

    model.scale.set(targetScale);
    model.x = screenW / 2 + offsetX;
    model.y = targetY;
  }, [hostRef]);

  applyModelLayoutRef.current = applyModelLayout;

  useEffect(() => {
    const parent = hostRef.current;
    if (!parent) return;

    const observer = new ResizeObserver(() => {
      requestAnimationFrame(() => {
        applyModelLayoutRef.current();
      });
    });
    observer.observe(parent);
    return () => observer.disconnect();
  }, [hostRef]);

  // ========================================
  // IDLE ANIMATION SYSTEM
  // ========================================
  const startIdleAnimations = useCallback((model: any) => {
    if (idleHandlerRef.current) {
      model.internalModel.off("beforeModelUpdate", idleHandlerRef.current);
    }

    const blinkScheduler = createBlinkScheduler({
      minIntervalMs: LIVE2D_BLINK_MIN_MS,
      maxIntervalMs: LIVE2D_BLINK_MAX_MS,
      durationMs: LIVE2D_BLINK_DURATION_MS,
      doubleBlinkChance: 0.2,
      doubleBlinkGapMinMs: 150,
      doubleBlinkGapMaxMs: 250,
      curve: "ease-hold",
    });
    blinkScheduler.reset(Date.now());

    // Eye saccade state: subtle micro eye movements
    let saccadeX = 0;
    let saccadeY = 0;
    let saccadeTargetX = 0;
    let saccadeTargetY = 0;
    let lastSaccadeTime = Date.now();
    let nextSaccadeDelay = 500 + Math.random() * 2000;

    // Random idle motion state
    let lastIdleMotionTime = Date.now();
    let nextIdleMotionDelay = 8000 + Math.random() * 15000; // 8-23 seconds

    // Body micro-movement + real-timer state (7.1, 7.3, 7.4, 7.5, 7.6)
    let bodyTargetX = 0;
    let bodyCurrentX = 0;
    let bodyTargetY = 0;
    let bodyCurrentY = 0;
    let lastBodyShiftTime = Date.now();
    let nextBodyShiftDelay = 3000 + Math.random() * 5000;
    let lastFrameMs = performance.now();
    let prevSleeping = isSleepingRef.current;

    // Idle fidget state (7.5 / 16.4): look_around, stretch, fix_hair, glance_clock, yawn, glance_camera
    type FidgetKind = "look_around" | "stretch" | "fix_hair" | "glance_clock" | "yawn" | "glance_camera";
    const fidgets: FidgetKind[] = ["look_around", "stretch", "fix_hair", "glance_clock", "yawn", "glance_camera"];
    let activeFidget: FidgetKind | null = null;
    let fidgetStartMs = 0;
    let fidgetDurationMs = 1600;
    let nextFidgetMs = Date.now() + 18000 + Math.random() * 14000;

    // Additive micro-expression pulse (7.4): half_smile, brow_lift, lip_press, eye_squint
    let microType: "half_smile" | "brow_lift" | "lip_press" | "eye_squint" | null = null;
    let microStartMs = 0;
    let microDurationMs = 950;
    let nextMicroMs = Date.now() + 7000 + Math.random() * 9000;

    const handler = () => {
      const now = Date.now();
      const perfNow = performance.now();
      const dt = Math.min(0.1, Math.max(0.001, (perfNow - lastFrameMs) / 1000));
      lastFrameMs = perfNow;

      const coreModel = model.internalModel.coreModel;
      const params = getParams();

      // Detect waking from sleep -> trigger gentle wake stretch (7.6)
      if (prevSleeping && !isSleepingRef.current) {
        activeFidget = "stretch";
        fidgetStartMs = now;
        fidgetDurationMs = 2000;
      }
      prevSleeping = isSleepingRef.current;

      // --- 7.1 Real-timer asymmetric inhale/exhale breathing cycle ---
      // breathSpeedRef ~0.03 per 60Hz frame ≈ 1.8 rad/s -> ~3.5s full breath
      const breathRateRadPerSec = breathSpeedRef.current * 55;
      breathPhaseRef.current = (breathPhaseRef.current + breathRateRadPerSec * dt) % (Math.PI * 2);
      const cycle = breathPhaseRef.current / (Math.PI * 2); // 0..1
      // Shorter inhale (0..0.40), longer smooth exhale (0.40..1.0)
      const breathVal =
        cycle < 0.4
          ? Math.pow(Math.sin((cycle / 0.4) * (Math.PI / 2)), 1.2)
          : Math.pow(Math.cos(((cycle - 0.4) / 0.6) * (Math.PI / 2)), 1.4);
      try {
        coreModel.setParameterValueById(params.breath, breathVal);
      } catch {}

      // Subtle shoulder motion linked to breathing
      try {
        const shoulderLift = (breathVal - 0.5) * 2.4;
        coreModel.setParameterValueById("ParamShoulderL", shoulderLift);
        coreModel.setParameterValueById("ParamShoulderR", shoulderLift);
      } catch {}

      // --- Body sway (breathing-linked + random shifts) ---
      if (now - lastBodyShiftTime > nextBodyShiftDelay) {
        lastBodyShiftTime = now;
        nextBodyShiftDelay = 3000 + Math.random() * 5000;
        bodyTargetX = (Math.random() - 0.5) * 4;
        bodyTargetY = (Math.random() - 0.5) * 3;
      }
      const swayAlpha = 1 - Math.exp(-1.5 * dt);
      bodyCurrentX = lerp(bodyCurrentX, bodyTargetX, swayAlpha);
      bodyCurrentY = lerp(bodyCurrentY, bodyTargetY, swayAlpha);

      try {
        const breathSway = Math.sin(breathPhaseRef.current * 0.7) * 1.4;
        coreModel.setParameterValueById(params.bodyAngleX, bodyCurrentX + breathSway);
        coreModel.setParameterValueById("ParamBodyAngleY", bodyCurrentY + (breathVal - 0.5) * 1.2);
        coreModel.setParameterValueById("ParamBodyAngleZ", Math.sin(breathPhaseRef.current * 0.3) * 0.5);
      } catch {}

      // --- Eye saccades (micro eye movements & soft cursor/focus gaze) ---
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

      // --- 3.2 & 3.3 Natural cursor gaze, shy aversion, typing & thinking ---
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
        coreModel.addParameterValueById("ParamEyeBallX", gazeCurrentRef.current.x);
        coreModel.addParameterValueById("ParamEyeBallY", gazeCurrentRef.current.y);
      } catch {}

      // --- 7.5 Idle Fidget Library ---
      if (!isSleepingRef.current && !lipSyncActiveRef.current) {
        if (!activeFidget && now >= nextFidgetMs) {
          activeFidget = fidgets[Math.floor(Math.random() * fidgets.length)];
          fidgetStartMs = now;
          fidgetDurationMs = activeFidget === "yawn" ? 2100 : activeFidget === "stretch" ? 2200 : 1700;
          nextFidgetMs = now + 22000 + Math.random() * 18000;
        }
      } else if (isSleepingRef.current) {
        activeFidget = null;
      }

      let fidAngleX = 0;
      let fidAngleY = 0;
      let fidAngleZ = 0;
      let fidEyeDelta = 0;
      let fidMouthOpen = 0;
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
            // 16.4 Look straight at the user with a subtle checking-in head tilt
            fidAngleX = 0;
            fidAngleY = 1.5 * env;
            fidAngleZ = 3.5 * env;
            fidEyeDelta = 0.08 * env;
          }
        }
      }

      // --- 7.4 Additive Micro-Expressions Layer ---
      if (!isSleepingRef.current && !microType && now >= nextMicroMs) {
        const pool: Array<"half_smile" | "brow_lift" | "lip_press" | "eye_squint"> = [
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

      let microMouthForm = 0;
      let microBrowY = 0;
      let microEyeDelta = 0;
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

      // --- 7.3 Smooth dt-based Expression Blending ---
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
      try {
        if (!lipSyncActiveRef.current) {
          coreModel.setParameterValueById(params.mouthForm, cur.mouthForm + microMouthForm);
          if (fidMouthOpen > 0.01) {
            coreModel.setParameterValueById(params.mouthOpen, fidMouthOpen);
          }
        }
      } catch {}
      try {
        coreModel.setParameterValueById("ParamBrowLY", cur.browY + microBrowY);
        coreModel.setParameterValueById("ParamBrowRY", cur.browY + microBrowY);
      } catch {}
      try {
        const tSec = now / 1000;
        const nod = listeningRef.current
          ? Math.pow(Math.max(0, Math.sin((tSec * Math.PI * 2) / 2.5)), 8) * 3.0
          : 0;
        const tilt = userTypingRef.current ? 3.5 : thinkingRef.current && !lipSyncActiveRef.current ? -2.8 : 0;
        coreModel.addParameterValueById("ParamAngleX", cur.angleX + fidAngleX + gazeCurrentRef.current.x * 7.5);
        coreModel.addParameterValueById("ParamAngleY", cur.angleY + fidAngleY + gazeCurrentRef.current.y * 5.0 - nod);
        coreModel.addParameterValueById("ParamAngleZ", cur.angleZ + fidAngleZ + tilt);
      } catch {}

      // --- Random blinking with occasional double blinks (disabled when sleeping) ---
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

      // --- Random idle motions (occasional pose shifts) ---
      if (now - lastIdleMotionTime > nextIdleMotionDelay) {
        lastIdleMotionTime = now;
        nextIdleMotionDelay = 10000 + Math.random() * 20000; // 10-30 seconds

        try {
          // Try to play a random idle or tap motion
          const hasIdle = model.internalModel.motionManager.definitions?.Idle;
          const hasTap = model.internalModel.motionManager.definitions?.TapBody;

          if (hasTap && Math.random() < 0.3) {
            const idx = Math.floor(Math.random() * hasTap.length);
            model.motion("TapBody", idx, 1); // IDLE priority so it doesn't override expressions
          } else if (hasIdle && hasIdle.length > 1) {
            const idx = Math.floor(Math.random() * hasIdle.length);
            model.motion("Idle", idx, 1);
          }
        } catch {}
      }
    };

    idleHandlerRef.current = handler;
    model.internalModel.on("beforeModelUpdate", handler);
  }, [getParams]);

  // ========================================
  // SPEAKING BODY ANIMATION
  // ========================================
  const startSpeakingAnimation = useCallback(() => {
    const model = modelRef.current;
    if (!model) return;

    if (speakingHandlerRef.current) {
      model.internalModel.off("beforeModelUpdate", speakingHandlerRef.current);
    }

    const startTime = Date.now();

    const handler = () => {
      const elapsed = (Date.now() - startTime) / 1000;
      const coreModel = model.internalModel.coreModel;
      const sway = speakingHeadSway(elapsed, LIVE2D_SPEAK_SWAY);

      try {
        coreModel.addParameterValueById("ParamAngleX", sway.x);
        coreModel.addParameterValueById("ParamAngleY", sway.y);
        coreModel.addParameterValueById("ParamAngleZ", sway.z);
      } catch {}
    };

    speakingHandlerRef.current = handler;
    model.internalModel.on("beforeModelUpdate", handler);
  }, []);

  const stopSpeakingAnimation = useCallback(() => {
    const model = modelRef.current;
    if (!model || !speakingHandlerRef.current) return;

    model.internalModel.off("beforeModelUpdate", speakingHandlerRef.current);
    speakingHandlerRef.current = null;
  }, []);

  // ========================================
  // MODEL LOADING
  // ========================================
  const loadModel = useCallback(
    async (modelPath: string, mapping?: ModelMapping) => {
      if (!hostRef.current) return;

      const generation = ++loadGenerationRef.current;

      if (mapping) {
        mappingRef.current = mapping;
        debugRef.current.mappingEmotions = [];
      }

      // Clean up previous model
      if (modelRef.current) {
        const oldModel = modelRef.current;
        if ((oldModel as any)._onMouseMove && (oldModel as any)._canvas) {
          (oldModel as any)._canvas.removeEventListener("mousemove", (oldModel as any)._onMouseMove);
        }
        if (idleHandlerRef.current) {
          oldModel.internalModel.off("beforeModelUpdate", idleHandlerRef.current);
          idleHandlerRef.current = null;
        }
        if (lipSyncHandlerRef.current) {
          oldModel.internalModel.off("beforeModelUpdate", lipSyncHandlerRef.current);
          lipSyncHandlerRef.current = null;
          lipSyncActiveRef.current = false;
        }
        if (speakingHandlerRef.current) {
          oldModel.internalModel.off("beforeModelUpdate", speakingHandlerRef.current);
          speakingHandlerRef.current = null;
        }
        if (typingReactionRef.current) {
          oldModel.internalModel.off("beforeModelUpdate", typingReactionRef.current);
          typingReactionRef.current = null;
        }
        if (appRef.current) {
          appRef.current.stage.removeChildren();
        }
        oldModel.destroy();
        modelRef.current = null;
        modelSizeRef.current = { width: 0, height: 0 };
      }

      let app = appRef.current;
      if (!app) {
        const canvas = ensureCanvas();
        if (!canvas) return;
        app = new PIXI.Application({
          view: canvas,
          width: canvas.clientWidth,
          height: canvas.clientHeight,
          backgroundAlpha: 0,
          resolution: Math.min(window.devicePixelRatio || 1, 2),
          autoDensity: true,
          resizeTo: hostRef.current,
        });
        // Cap PIXI ticker to 30 FPS
        app.ticker.maxFPS = 30;
        appRef.current = app;
      }

      try {
        // Probe Cubism + the model URL so a silent PIXI failure isn't a blank stage.
        const loadUrl = withCacheBust(modelPath);
        console.log("[Live2D] Loading from URL:", loadUrl);
        const cubism = (window as Window & { Live2DCubismCore?: unknown }).Live2DCubismCore;
        if (!cubism) {
          throw new Error("Live2D Cubism Core did not load. Check /vendor/live2d/live2dcubismcore.min.js");
        }
        let timeoutId: number | undefined;
        const model = await Promise.race([
          Live2DModel.from(loadUrl, {
            motionPreload: "IDLE" as any,
          }),
          new Promise<never>((_, reject) => {
            timeoutId = window.setTimeout(() => {
              reject(
                new Error(
                  "Timed out loading Live2D model (30s). The model textures may be too large or an asset failed to load.",
                ),
              );
            }, 30_000);
          }),
        ]).finally(() => {
          if (timeoutId !== undefined) window.clearTimeout(timeoutId);
        });

        if (generation !== loadGenerationRef.current) {
          model.destroy();
          return;
        }

        modelRef.current = model;

        model.scale.set(1);
        modelSizeRef.current = { width: model.width, height: model.height };

        model.anchor.set(0.5, 0.5);
        model.interactive = true;
        model.buttonMode = true;

        app.stage.addChild(model);
        applyModelLayoutRef.current();

        // Debug info
        debugRef.current.modelLoaded = true;
        const im = model.internalModel;

        const exprPaths = [
          im.motionManager?.expressionManager?.definitions,
          (im.motionManager?.expressionManager as any)?._definitions,
          (im as any).settings?.expressions,
        ];
        let exprDefs: any[] = [];
        for (const p of exprPaths) {
          if (Array.isArray(p) && p.length > 0) { exprDefs = p; break; }
        }
        debugRef.current.availableExpressions = exprDefs.map(
          (d: any) => d.Name || d.name || d.File || d.file || "unnamed"
        );

        const motionPaths = [
          im.motionManager?.definitions,
          (im.motionManager as any)?._definitions,
          (im as any).settings?.motions,
        ];
        let motionDefs: Record<string, any> | null = null;
        for (const p of motionPaths) {
          if (p && typeof p === "object" && Object.keys(p).length > 0) { motionDefs = p; break; }
        }
        debugRef.current.availableMotionGroups = motionDefs ? Object.keys(motionDefs) : [];

        console.log("[Live2D] Model loaded:", modelPath);
        console.log("[Live2D] Expressions:", debugRef.current.availableExpressions);
        console.log("[Live2D] Motion groups:", debugRef.current.availableMotionGroups);

        // Cursor tracking
        const canvas = canvasRef.current;
        if (!canvas) return;
        const onMouseMove = (e: MouseEvent) => {
          if (!modelRef.current || !canvas) return;
          try {
            const rect = canvas.getBoundingClientRect();
            modelRef.current.focus(e.clientX - rect.left, e.clientY - rect.top);
          } catch {}
        };
        canvas.addEventListener("mousemove", onMouseMove);
        mouseCleanupRef.current = () => canvas.removeEventListener("mousemove", onMouseMove);
        (model as any)._onMouseMove = onMouseMove;
        (model as any)._canvas = canvas;

        // Click interaction
        model.on("hit", (hitAreas: string[]) => {
          if (hitAreas.length > 0) {
            try {
              const defs = model.internalModel.motionManager.definitions;
              if (defs?.TapBody) {
                const idx = Math.floor(Math.random() * defs.TapBody.length);
                model.motion("TapBody", idx, 3);
              }
            } catch {}
          }
        });

        // Start idle system
        startIdleAnimations(model);
      } catch (err) {
        console.error("Failed to load Live2D model:", err);
        throw err;
      }
    },
    [hostRef, ensureCanvas, startIdleAnimations]
  );

  // ========================================
  // EXPRESSION + EMOTION-DRIVEN ANIMATION
  // ========================================
  const setExpression = useCallback((expressionName: string) => {
    const model = modelRef.current;
    if (!model) return;

    debugRef.current.currentEmotion = expressionName;
    debugRef.current.expressionId = expressionName;

    // Adjust breathing speed & Cubism parameter targets based on emotion intensity
    const fastEmotions = ["excited", "angry", "surprised", "生气"];
    const slowEmotions = ["sad", "thinking", "sleepy", "sleep", "sleeping", "伤心"];
    const name = expressionName.toLowerCase();

    isSleepingRef.current = name.includes("sleep");
    exprTargetRef.current = resolveExpressionParamTargets(expressionName);

    if (name.includes("sleep")) {
      breathSpeedRef.current = 0.014; // Deep sleeping breath
    } else if (fastEmotions.some(e => name.includes(e))) {
      breathSpeedRef.current = 0.06; // Fast breathing
    } else if (slowEmotions.some(e => name.includes(e))) {
      breathSpeedRef.current = 0.02; // Slow, deep breathing
    } else {
      breathSpeedRef.current = 0.03; // Normal
    }

    // Set the expression (match the model's registered name, not just the requested string)
    const available = debugRef.current.availableExpressions;
    const resolved =
      available.find((item) => item.toLowerCase() === expressionName.toLowerCase()) ??
      expressionName;
    try {
      model.expression(resolved);
      console.log(`[Live2D] Expression: "${resolved}"`);
    } catch (e) {
      debugRef.current.lastError = `Expression "${resolved}" failed: ${e}`;
      try { model.expression(0); } catch {}
    }

    // Emotion-driven body reaction (brief)
    try {
      const coreModel = model.internalModel.coreModel;
      if (fastEmotions.some(e => name.includes(e))) {
        // Quick body jolt for surprise/excitement
        coreModel.addParameterValueById("ParamAngleX", (Math.random() - 0.5) * 8);
        coreModel.addParameterValueById("ParamAngleY", 5);
      } else if (slowEmotions.some(e => name.includes(e))) {
        // Slight head drop for sad/thinking
        coreModel.addParameterValueById("ParamAngleY", -3);
      }
    } catch {}

    // Eyebrow reaction
    try {
      const coreModel = model.internalModel.coreModel;
      if (fastEmotions.some(e => name.includes(e))) {
        coreModel.setParameterValueById("ParamBrowLY", 0.5);
        coreModel.setParameterValueById("ParamBrowRY", 0.5);
      } else if (slowEmotions.some(e => name.includes(e))) {
        coreModel.setParameterValueById("ParamBrowLY", -0.5);
        coreModel.setParameterValueById("ParamBrowRY", -0.5);
      }
    } catch {}
  }, []);

  // ========================================
  // LIP SYNC (audio-driven or fallback)
  // ========================================
  const startLipSync = useCallback((getAudioLevels?: () => AudioLevels) => {
    const model = modelRef.current;
    if (!model) return;

    if (lipSyncHandlerRef.current) {
      model.internalModel.off("beforeModelUpdate", lipSyncHandlerRef.current);
    }

    lipSyncActiveRef.current = true;
    debugRef.current.lipSyncActive = true;
    lipSyncDriverRef.current.reset();
    mouthValueRef.current = 0;
    mouthTargetRef.current = 0;

    if (getAudioLevels) {
      audioLevelsGetterRef.current = getAudioLevels;
    }

    // Also start speaking body animation
    startSpeakingAnimation();

    const handler = () => {
      if (!lipSyncActiveRef.current) return;

      const params = getParams();
      const getter = audioLevelsGetterRef.current;

      if (getter) {
        const levels = getter();
        mouthValueRef.current = lipSyncDriverRef.current.update(levels.mouthOpen, 33);
        debugRef.current.mouthValue = Math.round(mouthValueRef.current * 100) / 100;

        try {
          const coreModel = model.internalModel.coreModel;
          coreModel.setParameterValueById(params.mouthOpen, mouthValueRef.current);
          coreModel.setParameterValueById(params.mouthForm, levels.mouthForm * 0.5);
        } catch {}
      } else {
        // Fallback random lip sync
        const now = Date.now();
        if (now - lastToggleRef.current > 80 + Math.random() * 80) {
          lastToggleRef.current = now;
          const r = Math.random();
          if (r < 0.25) mouthTargetRef.current = 0;
          else if (r < 0.5) mouthTargetRef.current = 0.3 + Math.random() * 0.3;
          else mouthTargetRef.current = 0.6 + Math.random() * 0.4;
        }
        mouthValueRef.current += (mouthTargetRef.current - mouthValueRef.current) * 0.35;
        debugRef.current.mouthValue = Math.round(mouthValueRef.current * 100) / 100;

        try {
          const coreModel = model.internalModel.coreModel;
          coreModel.setParameterValueById(params.mouthOpen, mouthValueRef.current);
        } catch {}
      }
    };

    lipSyncHandlerRef.current = handler;
    model.internalModel.on("beforeModelUpdate", handler);
  }, [getParams, startSpeakingAnimation]);

  const stopLipSync = useCallback(() => {
    lipSyncActiveRef.current = false;
    debugRef.current.lipSyncActive = false;
    debugRef.current.mouthValue = 0;
    lipSyncDriverRef.current.reset();
    mouthValueRef.current = 0;
    mouthTargetRef.current = 0;
    audioLevelsGetterRef.current = null;

    stopSpeakingAnimation();

    const model = modelRef.current;
    if (!model) return;

    if (lipSyncHandlerRef.current) {
      model.internalModel.off("beforeModelUpdate", lipSyncHandlerRef.current);
      lipSyncHandlerRef.current = null;
    }

    try {
      const params = getParams();
      const coreModel = model.internalModel.coreModel;
      coreModel.setParameterValueById(params.mouthOpen, 0);
      coreModel.setParameterValueById(params.mouthForm, 0);
    } catch {}
  }, [getParams, stopSpeakingAnimation]);

  // ========================================
  // OTHER CONTROLS
  // ========================================
  const setViewport = useCallback((zoom: number, framing: "full" | "half", offsetX: number = 0, offsetY: number = 0) => {
    viewportRef.current = { zoom, framing, offsetX, offsetY };
    applyModelLayout();
  }, [applyModelLayout]);

  // Typing awareness
  const setTypingReaction = useCallback((isTyping: boolean) => {
    userTypingRef.current = isTyping;
    const model = modelRef.current;
    if (!model) return;

    if (typingReactionRef.current) {
      model.internalModel.off("beforeModelUpdate", typingReactionRef.current);
      typingReactionRef.current = null;
    }

    if (isTyping) {
      const startTime = Date.now();
      const handler = () => {
        try {
          const elapsed = (Date.now() - startTime) / 1000;
          const coreModel = model.internalModel.coreModel;
          coreModel.setParameterValueById("ParamAngleZ", Math.sin(elapsed * 2) * 3 + 3.5);
          coreModel.setParameterValueById("ParamBrowLY", 0.25);
          coreModel.setParameterValueById("ParamBrowRY", 0.25);
        } catch {}
      };
      typingReactionRef.current = handler;
      model.internalModel.on("beforeModelUpdate", handler);
    }
  }, []);

  const setAttentionState = useCallback((opts: { listening?: boolean; thinking?: boolean }) => {
    if (opts.listening !== undefined) listeningRef.current = opts.listening;
    if (opts.thinking !== undefined) thinkingRef.current = opts.thinking;
  }, []);

  return {
    loadModel,
    setExpression,
    startLipSync,
    stopLipSync,
    setViewport,
    setTypingReaction,
    setAttentionState,
  };
}
