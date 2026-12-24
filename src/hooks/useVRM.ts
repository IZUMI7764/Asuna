import { useRef, useCallback, useEffect, useState } from "react";
import * as THREE from "three";
import { ACESFilmicToneMapping, SRGBColorSpace } from "three";
import { GLTFLoader } from "three/examples/jsm/loaders/GLTFLoader.js";
import { FBXLoader } from "three/examples/jsm/loaders/FBXLoader.js";
import { VRMLoaderPlugin, VRM, VRMExpressionPresetName, VRMUtils } from "@pixiv/three-vrm";
import { VRMAnimationLoaderPlugin, createVRMAnimationClip } from "@pixiv/three-vrm-animation";
import { mixamoVRMRigMap } from "../utils/mixamoRigMap";
import { resolveAssetUrl } from "../api/tauri";
import { withCacheBust } from "../lib/assetUrls";
import { withHtmlImageTextures, patchGltfImageBitmapLoader } from "../lib/gltfTextures";
import { VrmAnimationPlayer } from "../lib/vrmAnimations";
import { ANIMATION_MAPPING_PREFIX } from "../lib/vrmAnimationOptions";
import { resolveVrmExpressionName } from "../utils/vrmExpressions";
import type { PetMotionState } from "../lib/companionActions";
import {
  applyVrmCamera,
  clientToNdc,
  focusYForHit,
  raycastVrmHitY,
  zoomVrmTowardHit,
  VRM_CAMERA_FOV_DEG,
  type VrmViewState,
} from "../lib/vrmCursorZoom";
import {
  createBlinkScheduler,
  createLipSyncDriver,
  speakingHeadSway,
} from "../utils/avatarAnimation";
import type { AudioLevels } from "./useAudioAnalyser";
import type { AnimationInfo } from "../types";

const VRM_BLINK_MIN_MS = 2000;
const VRM_BLINK_MAX_MS = 6000;
/** Matches legacy delta * 15 blink ramp (0 → 2 in ~133 ms). */
const VRM_BLINK_DURATION_MS = 2000 / 15;
const VRM_LIP_ATTACK = 0.4;
const VRM_LIP_RELEASE = 0.3;
const VRM_SPEAK_SWAY = {
  yFreq: 1.8,
  yAmp: 0.02,
  xFreq: 2.3,
  xAmp: 0.015,
};

function lerp(a: number, b: number, t: number): number {
  return a + (b - a) * t;
}

function isOpaqueBackground(bg: string): boolean {
  const trimmed = bg.trim();
  if (!trimmed || trimmed === "transparent") return false;
  if (/^#[0-9a-fA-F]{6}$/.test(trimmed) || /^#[0-9a-fA-F]{3}$/.test(trimmed)) return true;
  const rgba = trimmed.match(/^rgba?\(([^)]+)\)$/);
  if (rgba) {
    const parts = rgba[1].split(",").map((s) => s.trim());
    if (parts.length === 4) {
      const alpha = parseFloat(parts[3]);
      return !Number.isNaN(alpha) && alpha >= 1;
    }
    return true;
  }
  return false;
}

const EMOTION_PRESETS = [
  VRMExpressionPresetName.Happy,
  VRMExpressionPresetName.Angry,
  VRMExpressionPresetName.Sad,
  VRMExpressionPresetName.Relaxed,
  VRMExpressionPresetName.Surprised,
  VRMExpressionPresetName.Neutral,
];

function computeTargetWeights(presetName: string, rawName: string): Record<string, number> {
  const weights: Record<string, number> = {};
  for (const p of EMOTION_PRESETS) weights[p] = 0;

  const lower = (rawName || "").toLowerCase();
  if (!presetName) {
    weights[VRMExpressionPresetName.Neutral] = 1;
    return weights;
  }

  // Blend softer moods so transitions feel natural instead of stark 0/1 snaps
  if (lower.includes("smirk")) {
    weights[VRMExpressionPresetName.Happy] = 0.45;
    weights[VRMExpressionPresetName.Relaxed] = 0.35;
  } else if (lower.includes("blush") || lower.includes("shy") || lower.includes("embarrass")) {
    weights[VRMExpressionPresetName.Happy] = 0.3;
    weights[VRMExpressionPresetName.Relaxed] = 0.35;
  } else {
    weights[presetName] = 1;
  }
  return weights;
}

function isLateNightCozy(rawEmotion: string): boolean {
  const hour = new Date().getHours();
  if (hour < 1 || hour >= 5) return false;
  const lower = (rawEmotion || "").toLowerCase();
  return !lower.includes("excited") && !lower.includes("angry");
}

function isShyEmotion(rawEmotion: string): boolean {
  const lower = (rawEmotion || "").toLowerCase();
  return lower.includes("blush") || lower.includes("embarrass") || lower.includes("shy");
}

const ORBIT_ROTATE_SPEED = 0.005;
const _headWorld = new THREE.Vector3();

export function useVRM(
  canvasRef: React.RefObject<HTMLCanvasElement | null>,
  containerRef?: React.RefObject<HTMLElement | null>,
) {
  const rendererRef = useRef<THREE.WebGLRenderer | null>(null);
  const sceneRef = useRef<THREE.Scene | null>(null);
  const cameraRef = useRef<THREE.PerspectiveCamera | null>(null);
  const vrmRef = useRef<VRM | null>(null);
  const pivotRef = useRef<THREE.Group | null>(null);
  const orbitYawRef = useRef(0);
  const dragRef = useRef({ active: false, pointerId: -1, lastX: 0, lastY: 0 });
  const clockRef = useRef<THREE.Clock | null>(null);
  const animFrameRef = useRef<number>(0);
  const animatingRef = useRef(false);
  const loopGenerationRef = useRef(0);
  const loadGenerationRef = useRef(0);
  const viewportRef = useRef({
    zoom: 1,
    framing: "full" as "full" | "half",
    offsetX: 0,
    offsetY: 0,
    panX: 0,
    panY: 0,
  });
  const applyViewportRef = useRef<() => void>(() => undefined);

  // Animation mixer
  const mixerRef = useRef<THREE.AnimationMixer | null>(null);
  const animationPlayerRef = useRef<VrmAnimationPlayer | null>(null);

  // Lip sync / expression state
  const lipSyncActiveRef = useRef(false);
  const audioLevelsGetterRef = useRef<(() => AudioLevels) | null>(null);
  const speakingRef = useRef(false);
  const speakStartRef = useRef(0);
  const headBaseRotationRef = useRef<{ x: number; y: number; z: number } | null>(null);
  const currentEmotionRef = useRef("");
  const rawEmotionRef = useRef("neutral");
  const targetWeightsRef = useRef<Record<string, number>>({ [VRMExpressionPresetName.Neutral]: 1 });
  const currentWeightsRef = useRef<Record<string, number>>({ [VRMExpressionPresetName.Neutral]: 1 });

  // Cursor gaze / attention state (3.2 & 3.3)
  const gazeTargetRef = useRef({ x: 0, y: 0 });
  const gazeCurrentRef = useRef({ x: 0, y: 0 });
  const lastPointerMoveRef = useRef(Date.now());
  const eyeDwellMsRef = useRef(0);
  const shyGlanceUntilRef = useRef(0);
  const shyCooldownUntilRef = useRef(0);
  const shyGlanceDirRef = useRef(1);
  const lookTargetObjRef = useRef<THREE.Object3D | null>(null);
  const userTypingRef = useRef(false);
  const listeningRef = useRef(false);
  const thinkingRef = useRef(false);

  // Breathing & weight shift state (3.4)
  const weightShiftRef = useRef({ x: 0, targetX: 0, nextMs: Date.now() + 9000 });
  // Previous frame's additive bone offsets (undone before mixer.update to prevent runaway += accumulation)
  const prevBoneOffsetsRef = useRef<Record<string, { x: number; y: number; z: number }>>({});
  // Pet mode procedural locomotion state (ITEM 0)
  const petMotionRef = useRef<PetMotionState>({
    walking: false,
    facing: "right",
    sleeping: false,
    speed: 0,
  });
  const walkPhaseRef = useRef(0);
  const walkYawRef = useRef(0);
  const walkBlendRef = useRef(0);
  const prevHipsBobYRef = useRef(0);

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
  const blinkSchedulerRef = useRef(
    createBlinkScheduler({
      minIntervalMs: VRM_BLINK_MIN_MS,
      maxIntervalMs: VRM_BLINK_MAX_MS,
      durationMs: VRM_BLINK_DURATION_MS,
      doubleBlinkChance: 0.2,
      doubleBlinkGapMinMs: 150,
      doubleBlinkGapMaxMs: 250,
      curve: "triangle",
    })
  );
  const lipSyncDriverRef = useRef(
    createLipSyncDriver({ attack: VRM_LIP_ATTACK, release: VRM_LIP_RELEASE })
  );

  // Debug cache
  const availableExpressionsRef = useRef<string[]>([]);
  const availableMotionGroupsRef = useRef<string[]>([]);
  const lastErrorRef = useRef("");
  const [lastError, setLastError] = useState("");

  const disposeSceneResources = useCallback(() => {
    // Abort any in-flight loadModel so it never touches the disposed scene/renderer.
    loadGenerationRef.current += 1;
    loopGenerationRef.current += 1;
    animatingRef.current = false;
    if (animFrameRef.current) {
      cancelAnimationFrame(animFrameRef.current);
      animFrameRef.current = 0;
    }

    if (vrmRef.current) {
      VRMUtils.deepDispose(vrmRef.current.scene);
      vrmRef.current.scene.removeFromParent();
      vrmRef.current = null;
    }

    if (rendererRef.current) {
      // Soft dispose only — forceContextLoss can poison the next WebGL context on
      // software/GL drivers with a low context limit (blank VRM preview after main unmount).
      rendererRef.current.dispose();
      rendererRef.current = null;
    }

    sceneRef.current = null;
    cameraRef.current = null;
    pivotRef.current = null;
    clockRef.current = null;
    mixerRef.current = null;
    animationPlayerRef.current?.dispose();
    animationPlayerRef.current = null;
    headBaseRotationRef.current = null;
  }, []);

  useEffect(() => {
    return () => {
      disposeSceneResources();
    };
  }, [disposeSceneResources]);

  const applyViewport = useCallback(() => {
    if (!cameraRef.current) return;

    const { offsetX, offsetY } = viewportRef.current;
    applyVrmCamera(cameraRef.current, viewportRef.current);

    if (vrmRef.current) {
      vrmRef.current.scene.position.x = offsetX * 0.0025;
      vrmRef.current.scene.position.y = -offsetY * 0.0025;
    }
  }, []);

  const readCanvasSize = useCallback(() => {
    const container = containerRef?.current ?? canvasRef.current?.parentElement ?? null;
    if (container) {
      const rect = container.getBoundingClientRect();
      if (rect.width > 1 && rect.height > 1) {
        return { w: Math.floor(rect.width), h: Math.floor(rect.height) };
      }
    }

    const canvas = canvasRef.current;
    if (!canvas) return { w: 0, h: 0 };
    return {
      w: canvas.clientWidth || 0,
      h: canvas.clientHeight || 0,
    };
  }, [canvasRef, containerRef]);

  const waitForCanvasLayout = useCallback((): Promise<{ w: number; h: number }> => {
    const measure = () => readCanvasSize();

    return new Promise((resolve) => {
      const initial = measure();
      if (initial.w > 0 && initial.h > 0) {
        resolve(initial);
        return;
      }

      const canvas = canvasRef.current;
      if (!canvas) {
        resolve({ w: 0, h: 0 });
        return;
      }

      console.log("[VRM] Waiting for canvas layout before load…");

      let settled = false;
      const finish = (size: { w: number; h: number }) => {
        if (settled) return;
        settled = true;
        observer?.disconnect();
        resolve(size);
      };

      let observer: ResizeObserver | undefined;
      const parent = canvas.parentElement;
      if (parent) {
        observer = new ResizeObserver(() => {
          const size = measure();
          if (size.w > 0 && size.h > 0) finish(size);
        });
        observer.observe(parent);
        observer.observe(canvas);
      }

      const startedAt = performance.now();
      const LAYOUT_TIMEOUT_MS = 2000;

      const poll = () => {
        const size = measure();
        if (size.w > 0 && size.h > 0) {
          finish(size);
          return;
        }
        if (performance.now() - startedAt >= LAYOUT_TIMEOUT_MS) {
          console.warn("[VRM] Canvas layout wait timed out after 2s; using last measured size");
          finish(size);
          return;
        }
        requestAnimationFrame(poll);
      };
      requestAnimationFrame(poll);
    });
  }, [canvasRef, readCanvasSize]);

  const layoutRendererSize = useCallback(() => {
    if (!cameraRef.current || !rendererRef.current || !canvasRef.current) return;
    const { w, h } = readCanvasSize();
    if (w <= 0 || h <= 0) return;
    const camera = cameraRef.current;
    const renderer = rendererRef.current;
    if (camera.aspect !== w / h) {
      camera.aspect = w / h;
      camera.updateProjectionMatrix();
    }
    const size = new THREE.Vector2();
    renderer.getSize(size);
    if (size.x !== w || size.y !== h) {
      // false = don't overwrite CSS; absolute inset-0 + h/w-full owns layout.
      renderer.setSize(w, h, false);
    }
  }, [canvasRef, readCanvasSize]);

  const syncStageLayout = useCallback(() => {
    layoutRendererSize();
    applyViewport();
  }, [layoutRendererSize, applyViewport]);

  applyViewportRef.current = syncStageLayout;

  const resetPan = useCallback(() => {
    viewportRef.current.panX = 0;
    viewportRef.current.panY = 0;
    syncStageLayout();
  }, [syncStageLayout]);

  const applyOrbitRotation = useCallback(() => {
    const pivot = pivotRef.current;
    if (!pivot) return;
    pivot.rotation.y = orbitYawRef.current;
  }, []);

  const resetOrbitRotation = useCallback(() => {
    orbitYawRef.current = 0;
    applyOrbitRotation();
  }, [applyOrbitRotation]);

  useEffect(() => {
    const canvas = canvasRef.current;
    const parent = canvas?.parentElement;
    if (!canvas || !parent) return;

    const observer = new ResizeObserver(() => {
      requestAnimationFrame(() => {
        applyViewportRef.current();
      });
    });
    observer.observe(parent);
    observer.observe(canvas);
    // Catch late layout after modal/grid height settles.
    requestAnimationFrame(() => applyViewportRef.current());
    const timeout = window.setTimeout(() => applyViewportRef.current(), 50);
    return () => {
      observer.disconnect();
      window.clearTimeout(timeout);
    };
  }, [canvasRef]);

  // Retarget Mixamo FBX animation to VRM skeleton
  const loadVrmaClip = useCallback(async (url: string, vrm: VRM): Promise<THREE.AnimationClip | null> => {
    const gltfLoader = new GLTFLoader();
    gltfLoader.register((parser) => new VRMAnimationLoaderPlugin(parser));
    const gltf = await withHtmlImageTextures(() => gltfLoader.loadAsync(url));
    const vrmAnimations = gltf.userData.vrmAnimations as unknown[] | undefined;
    if (!vrmAnimations?.length) {
      return null;
    }
    return createVRMAnimationClip(vrmAnimations[0] as Parameters<typeof createVRMAnimationClip>[0], vrm);
  }, []);

  const retargetAnimation = useCallback(
    (fbxScene: THREE.Group, vrm: VRM, clipName: string): THREE.AnimationClip | null => {
      const clip = fbxScene.animations[0];
      if (!clip) return null;

      const tracks: THREE.KeyframeTrack[] = [];

      // Capture rest pose quaternions from the FBX skeleton
      const restRotations = new Map<string, THREE.Quaternion>();
      fbxScene.traverse((obj) => {
        if ((obj as THREE.Bone).isBone) {
          restRotations.set(obj.name, obj.quaternion.clone());
        }
      });

      clip.tracks.forEach((track) => {
        const splitTrack = track.name.split(".");
        const mixamoName = splitTrack[0];
        const property = splitTrack[1];

        const vrmBoneName = mixamoVRMRigMap[mixamoName];
        if (!vrmBoneName) return;

        const vrmBoneNode = vrm.humanoid?.getNormalizedBoneNode(vrmBoneName as any);
        if (!vrmBoneNode) return;

        // Skip position tracks except for hips
        if (property === "position" && vrmBoneName !== "hips") return;

        if (property === "quaternion") {
          // Get the Mixamo rest pose for this bone
          const restQuat = restRotations.get(mixamoName);

          if (restQuat) {
            // Convert absolute Mixamo rotations to deltas from rest pose,
            // then apply to VRM's identity rest pose
            const restQuatInv = restQuat.clone().invert();
            const values = new Float32Array(track.values.length);

            for (let i = 0; i < track.values.length; i += 4) {
              // Get the animated quaternion
              const animQuat = new THREE.Quaternion(
                track.values[i],
                track.values[i + 1],
                track.values[i + 2],
                track.values[i + 3]
              );

              // Compute delta: delta = restInverse * animated
              const delta = restQuatInv.clone().multiply(animQuat);

              values[i] = delta.x;
              values[i + 1] = delta.y;
              values[i + 2] = delta.z;
              values[i + 3] = delta.w;
            }

            tracks.push(
              new THREE.QuaternionKeyframeTrack(
                `${vrmBoneNode.name}.quaternion`,
                track.times as any,
                values as any
              )
            );
          } else {
            // No rest pose found: use raw values (fallback)
            tracks.push(
              new THREE.QuaternionKeyframeTrack(
                `${vrmBoneNode.name}.quaternion`,
                track.times as any,
                track.values as any
              )
            );
          }
        } else if (property === "position" && vrmBoneName === "hips") {
          // Scale from Mixamo cm to VRM meters
          const scaledValues = new Float32Array(track.values.length);
          for (let i = 0; i < track.values.length; i++) {
            scaledValues[i] = track.values[i] * 0.01;
          }
          tracks.push(
            new THREE.VectorKeyframeTrack(
              `${vrmBoneNode.name}.position`,
              track.times as any,
              scaledValues as any
            )
          );
        }
      });

      if (tracks.length === 0) return null;

      return new THREE.AnimationClip(clipName, clip.duration, tracks);
    },
    []
  );

  const startAnimationLoop = useCallback(() => {
    if (animFrameRef.current) {
      cancelAnimationFrame(animFrameRef.current);
      animFrameRef.current = 0;
    }
    const generation = ++loopGenerationRef.current;
    animatingRef.current = true;

    const TARGET_FPS = 30;
    let lastFrameTime = 0;

    const tick = (timestamp: number) => {
      if (!animatingRef.current || loopGenerationRef.current !== generation) return;

      const targetFps = walkBlendRef.current > 0.01 ? 60 : TARGET_FPS;
      const interval = 1000 / targetFps;
      const elapsed = timestamp - lastFrameTime;
      if (elapsed < interval) {
        animFrameRef.current = requestAnimationFrame(tick);
        return;
      }
      lastFrameTime = timestamp - (elapsed % interval);

      const renderer = rendererRef.current;
      const scene = sceneRef.current;
      const camera = cameraRef.current;
      const vrm = vrmRef.current;
      const clock = clockRef.current;

      if (!renderer || !scene || !camera || !vrm || !clock) {
        animFrameRef.current = requestAnimationFrame(tick);
        return;
      }

      const delta = clock.getDelta();
      const dt = Math.min(0.1, delta);
      const now = Date.now();
      const tSec = now / 1000;

      // Undo previous frame's additive bone offsets BEFORE mixer.update so static
      // or untracked bones never accumulate runaway rotations across frames.
      const prevOffsets = prevBoneOffsetsRef.current;
      if (vrm.humanoid) {
        for (const [boneName, off] of Object.entries(prevOffsets)) {
          const bone = vrm.humanoid.getNormalizedBoneNode(boneName as any);
          if (bone) {
            bone.rotation.x -= off.x;
            bone.rotation.y -= off.y;
            bone.rotation.z -= off.z;
          }
        }
        if (prevHipsBobYRef.current !== 0) {
          const hipsUndo = vrm.humanoid.getNormalizedBoneNode("hips");
          if (hipsUndo) hipsUndo.position.y -= prevHipsBobYRef.current;
          prevHipsBobYRef.current = 0;
        }
      }
      prevBoneOffsetsRef.current = {};

      // Update animation mixer
      mixerRef.current?.update(delta);

      // ========== 3.1 SMOOTH EXPRESSION CROSS-FADING ==========
      if (vrm.expressionManager) {
        const tgt = targetWeightsRef.current;
        const cur = currentWeightsRef.current;
        const returningNeutral = !currentEmotionRef.current;
        const rate = returningNeutral ? 3.2 : 8.0; // ~450ms decay to neutral, ~180-250ms ease
        const alpha = Math.min(1, dt * rate);

        const keys = new Set([...Object.keys(tgt), ...Object.keys(cur)]);
        for (const name of keys) {
          const targetVal = tgt[name] ?? 0;
          const prevVal = cur[name] ?? 0;
          const nextVal = prevVal + (targetVal - prevVal) * alpha;
          cur[name] = Math.abs(nextVal - targetVal) < 0.002 ? targetVal : nextVal;
          vrm.expressionManager.setValue(name, cur[name]);
        }
      }

      // Post-animation arm correction: bring arms down from T-pose
      // The animation delta may be near-zero for arms in breathing idle,
      // so we blend in a natural resting arm rotation
      if (vrm.humanoid) {
        const leftUpperArm = vrm.humanoid.getNormalizedBoneNode("leftUpperArm");
        const rightUpperArm = vrm.humanoid.getNormalizedBoneNode("rightUpperArm");
        // Blend arms toward rest position (absolute, not additive)
        if (leftUpperArm) {
          leftUpperArm.rotation.z = lerp(leftUpperArm.rotation.z, 0.6, 0.1);
        }
        if (rightUpperArm) {
          rightUpperArm.rotation.z = lerp(rightUpperArm.rotation.z, -0.6, 0.1);
        }

        // ========== 3.4 BREATHING, WEIGHT SHIFT & LISTENING LEAN-IN ==========
        const chest = vrm.humanoid.getNormalizedBoneNode("chest");
        const spine = vrm.humanoid.getNormalizedBoneNode("spine");
        const hips = vrm.humanoid.getNormalizedBoneNode("hips");
        const pm = petMotionRef.current;
        const breathPeriod = pm.sleeping ? 6.0 : 4.2;
        const breathSine = Math.sin((tSec * Math.PI * 2) / breathPeriod);
        const nextOffsets = prevBoneOffsetsRef.current;
        if (chest) {
          const dx = breathSine * 0.015;
          chest.rotation.x += dx;
          nextOffsets.chest = { x: dx, y: 0, z: 0 };
        }
        if (spine) {
          const leanIn = listeningRef.current ? 0.04 : 0;
          const dx = breathSine * 0.008 + leanIn;
          spine.rotation.x += dx;
          nextOffsets.spine = { x: dx, y: 0, z: 0 };
        }
        if (hips) {
          const ws = weightShiftRef.current;
          if (now >= ws.nextMs) {
            ws.targetX = (Math.random() - 0.5) * 0.025;
            ws.nextMs = now + 8000 + Math.random() * 6000;
          }
          ws.x = lerp(ws.x, ws.targetX, Math.min(1, dt * 1.2));
          hips.rotation.z += ws.x;
          nextOffsets.hips = { x: 0, y: 0, z: ws.x };
        }

        // ========== ITEM 0: REAL 3D PROCEDURAL WALK CYCLE & TURN-YAW ==========
        const targetBlend = pm.walking && !pm.sleeping ? (pm.speed ?? 1) : 0;
        walkBlendRef.current = lerp(walkBlendRef.current, targetBlend, Math.min(1, dt * 6));
        const wb = walkBlendRef.current;

        const baseYaw = vrm.meta?.metaVersion === "1" ? 0 : Math.PI;
        const targetYawOffset = wb > 0.02 ? (pm.facing === "right" ? 0.95 : -0.95) : 0;
        walkYawRef.current = lerp(walkYawRef.current, targetYawOffset, Math.min(1, dt * 5));
        vrm.scene.rotation.y = baseYaw + walkYawRef.current;

        const addBone = (name: string, x = 0, y = 0, z = 0) => {
          const bone = vrm.humanoid?.getNormalizedBoneNode(name as any);
          if (!bone) return;
          bone.rotation.x += x;
          bone.rotation.y += y;
          bone.rotation.z += z;
          const prev = nextOffsets[name] ?? { x: 0, y: 0, z: 0 };
          nextOffsets[name] = { x: prev.x + x, y: prev.y + y, z: prev.z + z };
        };

        if (wb > 0.01) {
          walkPhaseRef.current += dt * 7.2 * wb;
          const p = walkPhaseRef.current;
          const s = Math.sin(p);
          const c = Math.cos(p);

          // Opposite-phase legs + knee bend on swing phase
          addBone("leftUpperLeg", s * 0.48 * wb, 0, 0);
          addBone("rightUpperLeg", -s * 0.48 * wb, 0, 0);
          addBone("leftLowerLeg", Math.max(0, -s) * 0.58 * wb, 0, 0);
          addBone("rightLowerLeg", Math.max(0, s) * 0.58 * wb, 0, 0);
          addBone("leftFoot", Math.max(0, s) * 0.18 * wb, 0, 0);
          addBone("rightFoot", Math.max(0, -s) * 0.18 * wb, 0, 0);

          // Counter-phase arm swing + soft natural elbow bend
          addBone("leftUpperArm", -s * 0.42 * wb, 0, 0.08 * wb);
          addBone("rightUpperArm", s * 0.42 * wb, 0, -0.08 * wb);
          addBone("leftLowerArm", (-0.25 - Math.max(0, -s) * 0.28) * wb, 0, 0);
          addBone("rightLowerArm", (-0.25 - Math.max(0, s) * 0.28) * wb, 0, 0);

          // Torso counter-twist, hip sway, head stabilization
          addBone("hips", 0, s * 0.12 * wb, c * 0.04 * wb);
          addBone("spine", 0.06 * wb, -s * 0.1 * wb, 0);
          addBone("chest", 0, -s * 0.08 * wb, 0);
          addBone("head", 0, -walkYawRef.current * 0.32, Math.sin(p * 2) * 0.018 * wb);

          // Vertical double-frequency stride bob (undone before mixer.update)
          if (hips) {
            const bobY = Math.abs(s) * 0.028 * wb;
            hips.position.y += bobY;
            prevHipsBobYRef.current = bobY;
          }
        } else if (pm.sleeping) {
          addBone("head", -0.28, 0, 0.08);
          vrm.expressionManager?.setValue(VRMExpressionPresetName.Blink, 1);
        }
      }

      // ========== 3.2 & 3.3 GAZE TRACKING, SHY AVERSION, TYPING & THINKING ==========
      let gx = gazeTargetRef.current.x;
      let gy = gazeTargetRef.current.y;
      if (thinkingRef.current && !speakingRef.current) {
        // Classic human thinking glance upward-right
        gx = 0.45;
        gy = 0.38;
      } else if (userTypingRef.current) {
        // Attentive glance down toward composer
        gx *= 0.25;
        gy = -0.35;
      } else if (now - lastPointerMoveRef.current > 12000) {
        // Gentle idle drift when user stops moving mouse / reading
        gx = Math.sin(tSec * 0.42) * 0.18 + Math.sin(tSec * 0.95) * 0.06;
        gy = Math.sin(tSec * 0.29) * 0.1;
      } else if (now - lastPointerMoveRef.current > 4000) {
        // Subtle idle living saccades
        gx = Math.sin(tSec * 0.47) * 0.22 + Math.sin(tSec * 1.13) * 0.08;
        gy = Math.sin(tSec * 0.31) * 0.12;
      }
      // Playful eye-contact shyness: dwell > 3.5s inside central eye radius triggers a 45s-cooldown glance away
      if (Math.hypot(gx, gy) < 0.22 && now - lastPointerMoveRef.current < 12000 && !speakingRef.current) {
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
        gx = shyGlanceDirRef.current * 0.65;
        gy = -0.18;
      }
      if (isShyEmotion(rawEmotionRef.current)) {
        gx = Math.min(1, gx + 0.35);
        gy = Math.max(-1, gy - 0.2);
      }
      const gazeAlpha = Math.min(1, dt * 4.0);
      gazeCurrentRef.current.x = lerp(gazeCurrentRef.current.x, gx, gazeAlpha);
      gazeCurrentRef.current.y = lerp(gazeCurrentRef.current.y, gy, gazeAlpha);

      if (vrm.lookAt) {
        if (!lookTargetObjRef.current) {
          const obj = new THREE.Object3D();
          scene.add(obj);
          lookTargetObjRef.current = obj;
        }
        const lt = lookTargetObjRef.current;
        lt.position.set(
          gazeCurrentRef.current.x * 1.4,
          1.35 + gazeCurrentRef.current.y * 0.7,
          camera.position.z * 0.85,
        );
        vrm.lookAt.target = lt;
      }

      if (vrm.humanoid) {
        const head = vrm.humanoid.getNormalizedBoneNode("head");
        const neck = vrm.humanoid.getNormalizedBoneNode("neck");
        const tilt = userTypingRef.current
          ? 0.06
          : thinkingRef.current && !speakingRef.current
            ? -0.05
            : 0;
        const microNod = listeningRef.current
          ? Math.pow(Math.max(0, Math.sin((tSec * Math.PI * 2) / 2.5)), 8) * 0.05
          : 0;
        const nextOffsets = prevBoneOffsetsRef.current;
        if (neck) {
          const dy = gazeCurrentRef.current.x * 0.05;
          const dx = -gazeCurrentRef.current.y * 0.04;
          neck.rotation.y += dy;
          neck.rotation.x += dx;
          nextOffsets.neck = { x: dx, y: dy, z: 0 };
        }
        if (head && !speakingRef.current) {
          const dy = gazeCurrentRef.current.x * 0.14;
          const dx = -gazeCurrentRef.current.y * 0.1 + microNod;
          const dz = tilt;
          head.rotation.y += dy;
          head.rotation.x += dx;
          head.rotation.z += dz;
          nextOffsets.head = { x: dx, y: dy, z: dz };
        }
      }

      // ========== BLINKING (+ 3.4 LATE-NIGHT COZY SOFTENING) ==========
      const cozyLate = isLateNightCozy(rawEmotionRef.current);
      const blinkWeight = blinkSchedulerRef.current.update(now);
      const restBlinkFloor = cozyLate ? 0.12 : 0;
      vrm.expressionManager?.setValue(
        VRMExpressionPresetName.Blink,
        Math.max(restBlinkFloor, blinkWeight),
      );

      // ========== LIP SYNC ==========
      const lipDriver = lipSyncDriverRef.current;
      const dtMs = delta * 1000;
      if (lipSyncActiveRef.current) {
        const getter = audioLevelsGetterRef.current;
        if (getter) {
          const levels = getter();
          const mouth = lipDriver.update(levels.mouthOpen, dtMs);
          const form = levels.mouthForm;

          vrm.expressionManager?.setValue(VRMExpressionPresetName.Aa, Math.min(1, mouth * Math.max(0, 1 - Math.abs(form)) * 0.8));
          vrm.expressionManager?.setValue(VRMExpressionPresetName.Oh, Math.min(1, mouth * Math.max(0, -form) * 0.6));
          vrm.expressionManager?.setValue(VRMExpressionPresetName.Ee, Math.min(1, mouth * Math.max(0, form) * 0.5));
          vrm.expressionManager?.setValue(VRMExpressionPresetName.Ih, Math.min(1, mouth * 0.3));
        }

        // Speaking head overlay
        if (speakingRef.current) {
          const head = vrm.humanoid?.getNormalizedBoneNode("head");
          if (head) {
            if (!headBaseRotationRef.current) {
              headBaseRotationRef.current = {
                x: head.rotation.x,
                y: head.rotation.y,
                z: head.rotation.z,
              };
            }
            const elapsed = (now - speakStartRef.current) / 1000;
            const base = headBaseRotationRef.current;
            const sway = speakingHeadSway(elapsed, VRM_SPEAK_SWAY);
            head.rotation.y = base.y + sway.y;
            head.rotation.x = base.x + sway.x;
            delete prevBoneOffsetsRef.current.head;
          }
        }
      } else {
        lipDriver.update(0, dtMs);
        vrm.expressionManager?.setValue(VRMExpressionPresetName.Aa, 0);
        vrm.expressionManager?.setValue(VRMExpressionPresetName.Oh, 0);
        vrm.expressionManager?.setValue(VRMExpressionPresetName.Ee, 0);
        vrm.expressionManager?.setValue(VRMExpressionPresetName.Ih, 0);
      }

      vrm.update(delta);
      // Keep picking up late modal/grid layout after h-full settles.
      applyViewportRef.current();
      renderer.render(scene, camera);
      animFrameRef.current = requestAnimationFrame(tick);
    };

    animFrameRef.current = requestAnimationFrame(tick);
  }, []);

  const loadModel = useCallback(
    async (modelPath: string, animations?: AnimationInfo[], background = "transparent") => {
      if (!canvasRef.current) return;

      const generation = ++loadGenerationRef.current;

      const layout = await waitForCanvasLayout();
      if (generation !== loadGenerationRef.current) return;
      console.log(`[VRM] Load starting (${layout.w}x${layout.h}):`, modelPath);
      if (layout.w <= 0 || layout.h <= 0) {
        const message = "Canvas has zero size";
        lastErrorRef.current = message;
        setLastError(message);
        console.warn("[VRM] Load aborted:", message);
        return;
      }

      // Stop animation (invalidate any in-flight RAF loop)
      loopGenerationRef.current += 1;
      animatingRef.current = false;
      if (animFrameRef.current) {
        cancelAnimationFrame(animFrameRef.current);
        animFrameRef.current = 0;
      }

      lastErrorRef.current = "";
      setLastError("");
      if (vrmRef.current) {
        VRMUtils.deepDispose(vrmRef.current.scene);
        vrmRef.current.scene.removeFromParent();
        vrmRef.current = null;
      }
      mixerRef.current = null;
      animationPlayerRef.current?.dispose();
      animationPlayerRef.current = null;
      headBaseRotationRef.current = null;
      prevBoneOffsetsRef.current = {};
      currentEmotionRef.current = "";
      rawEmotionRef.current = "";
      targetWeightsRef.current = {};
      currentWeightsRef.current = {};
      lookTargetObjRef.current = null;
      blinkSchedulerRef.current.reset(Date.now());
      lipSyncDriverRef.current.reset();

      const opaqueBg = isOpaqueBackground(background);

      // Create renderer once
      if (!rendererRef.current) {
        try {
          const renderer = new THREE.WebGLRenderer({
            canvas: canvasRef.current,
            alpha: !opaqueBg,
            antialias: false,
            powerPreference: "low-power",
          });
          if (!renderer.getContext()) {
            const message = "WebGL context unavailable";
            lastErrorRef.current = message;
            setLastError(message);
            return;
          }
          const { w, h } = readCanvasSize();
          renderer.setSize(Math.max(w, 1), Math.max(h, 1), false);
          renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
          renderer.outputColorSpace = SRGBColorSpace;
          renderer.toneMapping = ACESFilmicToneMapping;
          renderer.toneMappingExposure = 1.15;
          if (opaqueBg) {
            renderer.setClearColor(new THREE.Color(background));
          }
          rendererRef.current = renderer;
        } catch (err) {
          const message = err instanceof Error ? err.message : String(err);
          lastErrorRef.current = message;
          setLastError(message);
          return;
        }
      } else if (opaqueBg) {
        rendererRef.current.setClearColor(new THREE.Color(background));
      }

      // Create scene once
      if (!sceneRef.current) {
        const scene = new THREE.Scene();

        // Hemisphere + key/fill (brighter than flat ambient for MToon / VRM on light UI backgrounds)
        const hemi = new THREE.HemisphereLight(0xffffff, 0xfff0e8, 1.5);
        hemi.position.set(0, 1, 0);
        scene.add(hemi);

        const keyLight = new THREE.DirectionalLight(0xffffff, 1.75);
        keyLight.position.set(-0.6, 1.4, 1.4);
        scene.add(keyLight);

        const fillLight = new THREE.DirectionalLight(0xeaf2ff, 0.65);
        fillLight.position.set(1.2, 0.5, 1.0);
        scene.add(fillLight);

        const rimLight = new THREE.DirectionalLight(0xffffff, 0.4);
        rimLight.position.set(0.2, 0.8, -1.2);
        scene.add(rimLight);

        const pivot = new THREE.Group();
        scene.add(pivot);
        pivotRef.current = pivot;

        sceneRef.current = scene;
      }

      // Create camera once
      if (!cameraRef.current) {
        const { w, h } = readCanvasSize();
        const camera = new THREE.PerspectiveCamera(
          VRM_CAMERA_FOV_DEG,
          w > 0 && h > 0 ? w / h : 1,
          0.1,
          20,
        );
        camera.position.set(0, 1.3, 4.5);
        camera.lookAt(0, 1.0, 0);
        cameraRef.current = camera;
      }

      // Load VRM
      patchGltfImageBitmapLoader();
      const gltfLoader = new GLTFLoader();
      gltfLoader.register((parser) => new VRMLoaderPlugin(parser));

      try {
        const gltf = await withHtmlImageTextures(() =>
          gltfLoader.loadAsync(withCacheBust(modelPath)),
        );
        const vrm = gltf.userData.vrm as VRM;

        if (generation !== loadGenerationRef.current) {
          if (vrm) {
            VRMUtils.deepDispose(vrm.scene);
          }
          return;
        }

        if (!vrm || !sceneRef.current || !rendererRef.current) {
          const message = "Failed to load: scene or renderer destroyed";
          console.error(`[VRM] ${message}`);
          lastErrorRef.current = message;
          setLastError(message);
          return;
        }

        const version = vrm.meta?.metaVersion === "1" ? "1" : "0";
        vrm.scene.rotation.y = version === "1" ? 0 : Math.PI;
        pivotRef.current?.add(vrm.scene);
        resetOrbitRotation();
        resetPan();
        vrmRef.current = vrm;

        // Create animation mixer
        const mixer = new THREE.AnimationMixer(vrm.scene);
        mixerRef.current = mixer;
        const animationPlayer = new VrmAnimationPlayer(mixer);
        animationPlayer.setSpeaking(speakingRef.current);
        animationPlayerRef.current = animationPlayer;

        clockRef.current = new THREE.Clock();
        availableExpressionsRef.current = Object.keys(vrm.expressionManager?.expressionMap || {});
        availableMotionGroupsRef.current = [];

        // Paint the mesh immediately; load clips in the background so preview/main
        // aren't blocked on large VRMA batches (utsuwa ships many files).
        applyViewportRef.current();
        startAnimationLoop();

        if (animations && animations.length > 0) {
          const fbxLoader = new FBXLoader();
          void Promise.allSettled(
            animations.map(async (anim) => {
              try {
                const assetUrl = await resolveAssetUrl(anim.path);
                const animUrl = withCacheBust(assetUrl);
                const lower = anim.path.toLowerCase();
                let clip: THREE.AnimationClip | null = null;

                if (lower.endsWith(".vrma")) {
                  clip = await loadVrmaClip(animUrl, vrm);
                } else if (lower.endsWith(".fbx")) {
                  const fbx = await fbxLoader.loadAsync(animUrl);
                  clip = retargetAnimation(fbx, vrm, anim.name);
                }

                if (generation !== loadGenerationRef.current || vrmRef.current !== vrm) {
                  return;
                }

                if (clip) {
                  animationPlayer.clips.set(anim.name, clip);
                  availableMotionGroupsRef.current = [...animationPlayer.clips.keys()];
                  console.log(`[VRM] Loaded animation: "${anim.name}" (${clip.duration.toFixed(1)}s)`);
                }
              } catch (err) {
                console.warn(`[VRM] Failed to load animation "${anim.name}":`, err);
              }
            }),
          ).then(() => {
            if (generation !== loadGenerationRef.current || vrmRef.current !== vrm) {
              return;
            }

            animationPlayer.start();
            availableMotionGroupsRef.current = [...animationPlayer.clips.keys()];
            console.log("[VRM] Animations:", availableMotionGroupsRef.current);
          });
        }

        if (generation !== loadGenerationRef.current) {
          VRMUtils.deepDispose(vrm.scene);
          vrm.scene.removeFromParent();
          vrmRef.current = null;
          return;
        }

        console.log("[VRM] Model loaded:", modelPath);
        console.log("[VRM] Expressions:", availableExpressionsRef.current);
      } catch (err) {
        const message = err instanceof Error ? err.message : String(err);
        lastErrorRef.current = message;
        setLastError(message);
        console.error("[VRM] Failed to load model:", err);
      }
    },
    [
      canvasRef,
      startAnimationLoop,
      retargetAnimation,
      resetOrbitRotation,
      resetPan,
      loadVrmaClip,
      readCanvasSize,
      waitForCanvasLayout,
    ],
  );

  const handlePointerDown = useCallback((event: React.PointerEvent<HTMLCanvasElement>) => {
    if (!vrmRef.current) return;
    dragRef.current = {
      active: true,
      pointerId: event.pointerId,
      lastX: event.clientX,
      lastY: event.clientY,
    };
    event.currentTarget.setPointerCapture(event.pointerId);
  }, []);

  const handlePointerMove = useCallback(
    (event: React.PointerEvent<HTMLCanvasElement>) => {
      const drag = dragRef.current;
      if (!drag.active || event.pointerId !== drag.pointerId) return;

      const dx = event.clientX - drag.lastX;
      drag.lastX = event.clientX;
      drag.lastY = event.clientY;

      orbitYawRef.current += dx * ORBIT_ROTATE_SPEED;
      applyOrbitRotation();
    },
    [applyOrbitRotation]
  );

  const endPointerDrag = useCallback((event: React.PointerEvent<HTMLCanvasElement>) => {
    const drag = dragRef.current;
    if (!drag.active || event.pointerId !== drag.pointerId) return;
    dragRef.current.active = false;
    dragRef.current.pointerId = -1;
    if (event.currentTarget.hasPointerCapture(event.pointerId)) {
      event.currentTarget.releasePointerCapture(event.pointerId);
    }
  }, []);

  const setExpression = useCallback((expressionName: string) => {
    const vrm = vrmRef.current;
    if (!vrm) return;

    const preset = expressionName.startsWith(ANIMATION_MAPPING_PREFIX)
      ? "" : resolveVrmExpressionName(expressionName, availableExpressionsRef.current);
    rawEmotionRef.current = expressionName;
    currentEmotionRef.current = preset;
    targetWeightsRef.current = computeTargetWeights(preset, expressionName);
    animationPlayerRef.current?.setExpression(expressionName);

    console.log(`[VRM] Expression: "${expressionName}"${preset && preset !== expressionName ? ` → "${preset}"` : ""}`);
  }, []);

  const startLipSync = useCallback((getAudioLevels?: () => AudioLevels) => {
    lipSyncActiveRef.current = true;
    speakingRef.current = true;
    speakStartRef.current = Date.now();
    headBaseRotationRef.current = null;
    if (getAudioLevels) audioLevelsGetterRef.current = getAudioLevels;

    animationPlayerRef.current?.setSpeaking(true);
  }, []);

  const stopLipSync = useCallback(() => {
    lipSyncActiveRef.current = false;
    speakingRef.current = false;
    audioLevelsGetterRef.current = null;
    lipSyncDriverRef.current.reset();

    const head = vrmRef.current?.humanoid?.getNormalizedBoneNode("head");
    if (head && headBaseRotationRef.current) {
      head.rotation.x = headBaseRotationRef.current.x;
      head.rotation.y = headBaseRotationRef.current.y;
      head.rotation.z = headBaseRotationRef.current.z;
    }
    headBaseRotationRef.current = null;

    animationPlayerRef.current?.setSpeaking(false);
  }, []);

  const setViewport = useCallback((zoom: number, framing: "full" | "half", offsetX: number = 0, offsetY: number = 0) => {
    const prev = viewportRef.current;
    const framingChanged = prev.framing !== framing;
    viewportRef.current = {
      zoom,
      framing,
      offsetX,
      offsetY,
      panX: framingChanged ? 0 : prev.panX,
      panY: framingChanged ? 0 : prev.panY,
    };
    syncStageLayout();
  }, [syncStageLayout]);

  const zoomAtClientPoint = useCallback(
    (factor: number, clientX: number, clientY: number): number | null => {
      const camera = cameraRef.current;
      const canvas = canvasRef.current;
      const vrm = vrmRef.current;
      if (!camera || !canvas || !vrm) return null;

      const ndc = clientToNdc(clientX, clientY, canvas.getBoundingClientRect());
      const { zoom, framing, offsetX, offsetY, panX, panY } = viewportRef.current;
      const viewState: VrmViewState = { zoom, framing, panX, panY };
      applyVrmCamera(camera, viewState);
      const hitY = raycastVrmHitY(camera, ndc, vrm.scene);
      if (hitY === null) return null;
      const head = vrm.humanoid?.getNormalizedBoneNode("head");
      const headY = head ? head.getWorldPosition(_headWorld).y : null;
      const next = zoomVrmTowardHit(viewState, focusYForHit(hitY, headY), factor);
      if (next === viewState) return null;
      viewportRef.current = {
        zoom: next.zoom,
        framing,
        offsetX,
        offsetY,
        panX: 0,
        panY: next.panY,
      };
      syncStageLayout();
      return next.zoom;
    },
    [canvasRef, syncStageLayout],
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
  }, []);

  return {
    loadModel,
    setExpression,
    startLipSync,
    stopLipSync,
    setViewport,
    zoomAtClientPoint,
    resetPan,
    resetOrbit: resetOrbitRotation,
    setTypingReaction,
    setAttentionState,
    setPetMotion,
    handlePointerDown,
    handlePointerMove,
    handlePointerUp: endPointerDrag,
    handlePointerCancel: endPointerDrag,
    lastError,
  };
}
