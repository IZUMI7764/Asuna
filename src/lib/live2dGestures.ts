import type { Live2DClip } from "./live2dCatalog";

/**
 * 20 ready-to-use procedural additive Live2D gesture clips.
 * Gracefully skips any parameter ID missing on a specific model.
 */
export const LIVE2D_GESTURES: Record<string, Live2DClip> = {
  wave: {
    name: "wave",
    durationSec: 1.6,
    curves: [
      { paramId: "ParamAngleZ", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.25, v: 6 }, { t: 0.55, v: -5 }, { t: 0.85, v: 5 }, { t: 1.15, v: -4 }, { t: 1.6, v: 0 }] },
      { paramId: "ParamAngleY", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.3, v: 4 }, { t: 1.6, v: 0 }] },
      { paramId: "ParamBodyAngleX", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.4, v: 3 }, { t: 0.9, v: -3 }, { t: 1.6, v: 0 }] },
    ],
  },
  nod: {
    name: "nod",
    durationSec: 0.6,
    curves: [
      { paramId: "ParamAngleY", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.22, v: -9 }, { t: 0.6, v: 0 }] },
    ],
  },
  double_nod: {
    name: "double_nod",
    durationSec: 1.0,
    curves: [
      { paramId: "ParamAngleY", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.18, v: -8 }, { t: 0.4, v: 1 }, { t: 0.62, v: -7 }, { t: 1.0, v: 0 }] },
    ],
  },
  head_shake: {
    name: "head_shake",
    durationSec: 0.9,
    curves: [
      { paramId: "ParamAngleX", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.18, v: -10 }, { t: 0.42, v: 10 }, { t: 0.66, v: -6 }, { t: 0.9, v: 0 }] },
    ],
  },
  curious_tilt: {
    name: "curious_tilt",
    durationSec: 1.4,
    curves: [
      { paramId: "ParamAngleZ", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.35, v: 11 }, { t: 1.05, v: 10 }, { t: 1.4, v: 0 }] },
      { paramId: "ParamBrowLY", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.3, v: 0.3 }, { t: 1.4, v: 0 }] },
      { paramId: "ParamBrowRY", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.3, v: 0.3 }, { t: 1.4, v: 0 }] },
    ],
  },
  shy_lookaway: {
    name: "shy_lookaway",
    durationSec: 1.8,
    curves: [
      { paramId: "ParamAngleX", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.4, v: -11 }, { t: 1.4, v: -9 }, { t: 1.8, v: 0 }] },
      { paramId: "ParamAngleY", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.4, v: -5 }, { t: 1.8, v: 0 }] },
      { paramId: "ParamCheek", mode: "override", keys: [{ t: 0, v: 0.25 }, { t: 0.4, v: 1.0 }, { t: 1.4, v: 0.8 }, { t: 1.8, v: 0.2 }] },
    ],
  },
  pout: {
    name: "pout",
    durationSec: 1.7,
    curves: [
      { paramId: "ParamAngleX", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.3, v: 10 }, { t: 1.3, v: 9 }, { t: 1.7, v: 0 }] },
      { paramId: "ParamBrowLY", mode: "override", keys: [{ t: 0, v: 0 }, { t: 0.25, v: -0.6 }, { t: 1.7, v: 0 }] },
      { paramId: "ParamBrowRY", mode: "override", keys: [{ t: 0, v: 0 }, { t: 0.25, v: -0.6 }, { t: 1.7, v: 0 }] },
      { paramId: "ParamMouthForm", mode: "override", keys: [{ t: 0, v: 0 }, { t: 0.25, v: -0.7 }, { t: 1.7, v: 0 }] },
    ],
  },
  smirk_lean: {
    name: "smirk_lean",
    durationSec: 1.5,
    curves: [
      { paramId: "ParamAngleY", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.35, v: -4 }, { t: 1.1, v: -3 }, { t: 1.5, v: 0 }] },
      { paramId: "ParamAngleZ", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.35, v: -6 }, { t: 1.5, v: 0 }] },
      { paramId: "ParamMouthForm", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.3, v: 0.5 }, { t: 1.5, v: 0 }] },
    ],
  },
  laugh_bounce: {
    name: "laugh_bounce",
    durationSec: 1.4,
    curves: [
      { paramId: "ParamBodyAngleY", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.2, v: 4 }, { t: 0.4, v: -1 }, { t: 0.6, v: 4 }, { t: 0.8, v: -1 }, { t: 1.0, v: 3 }, { t: 1.4, v: 0 }] },
      { paramId: "ParamAngleY", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.25, v: 5 }, { t: 0.55, v: -1 }, { t: 0.85, v: 4 }, { t: 1.4, v: 0 }] },
      { paramId: "ParamEyeLOpen", mode: "override", keys: [{ t: 0, v: 0.9 }, { t: 0.25, v: 0.2 }, { t: 1.0, v: 0.25 }, { t: 1.4, v: 0.95 }] },
      { paramId: "ParamEyeROpen", mode: "override", keys: [{ t: 0, v: 0.9 }, { t: 0.25, v: 0.2 }, { t: 1.0, v: 0.25 }, { t: 1.4, v: 0.95 }] },
    ],
  },
  excited_jump: {
    name: "excited_jump",
    durationSec: 1.1,
    curves: [
      { paramId: "ParamBodyAngleY", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.18, v: 7 }, { t: 0.45, v: -2 }, { t: 0.7, v: 4 }, { t: 1.1, v: 0 }] },
      { paramId: "ParamAngleY", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.18, v: 6 }, { t: 1.1, v: 0 }] },
      { paramId: "ParamBrowLY", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.2, v: 0.45 }, { t: 1.1, v: 0 }] },
      { paramId: "ParamBrowRY", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.2, v: 0.45 }, { t: 1.1, v: 0 }] },
    ],
  },
  sleepy_droop: {
    name: "sleepy_droop",
    durationSec: 2.2,
    curves: [
      { paramId: "ParamAngleY", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.8, v: -9 }, { t: 1.6, v: -6 }, { t: 2.2, v: 0 }] },
      { paramId: "ParamEyeLOpen", mode: "override", keys: [{ t: 0, v: 0.8 }, { t: 0.7, v: 0.15 }, { t: 1.6, v: 0.15 }, { t: 2.2, v: 0.8 }] },
      { paramId: "ParamEyeROpen", mode: "override", keys: [{ t: 0, v: 0.8 }, { t: 0.7, v: 0.15 }, { t: 1.6, v: 0.15 }, { t: 2.2, v: 0.8 }] },
    ],
  },
  yawn_stretch: {
    name: "yawn_stretch",
    durationSec: 2.3,
    curves: [
      { paramId: "ParamAngleY", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.6, v: 7 }, { t: 1.4, v: 5 }, { t: 2.3, v: 0 }] },
      { paramId: "ParamMouthOpenY", mode: "override", keys: [{ t: 0, v: 0 }, { t: 0.55, v: 0.75 }, { t: 1.35, v: 0.7 }, { t: 2.3, v: 0 }] },
      { paramId: "ParamEyeLOpen", mode: "override", keys: [{ t: 0, v: 0.9 }, { t: 0.5, v: 0.1 }, { t: 1.5, v: 0.1 }, { t: 2.3, v: 0.9 }] },
      { paramId: "ParamEyeROpen", mode: "override", keys: [{ t: 0, v: 0.9 }, { t: 0.5, v: 0.1 }, { t: 1.5, v: 0.1 }, { t: 2.3, v: 0.9 }] },
    ],
  },
  surprised_jump: {
    name: "surprised_jump",
    durationSec: 0.8,
    curves: [
      { paramId: "ParamAngleY", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.12, v: 10 }, { t: 0.35, v: -2 }, { t: 0.8, v: 0 }] },
      { paramId: "ParamBodyAngleY", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.12, v: 6 }, { t: 0.8, v: 0 }] },
      { paramId: "ParamBrowLY", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.12, v: 0.6 }, { t: 0.8, v: 0 }] },
      { paramId: "ParamBrowRY", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.12, v: 0.6 }, { t: 0.8, v: 0 }] },
    ],
  },
  headpat_melt: {
    name: "headpat_melt",
    durationSec: 2.0,
    curves: [
      { paramId: "ParamAngleZ", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.45, v: 8 }, { t: 1.4, v: 6 }, { t: 2.0, v: 0 }] },
      { paramId: "ParamAngleY", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.45, v: 4 }, { t: 2.0, v: 0 }] },
      { paramId: "ParamCheek", mode: "override", keys: [{ t: 0, v: 0.2 }, { t: 0.4, v: 0.95 }, { t: 1.5, v: 0.8 }, { t: 2.0, v: 0.2 }] },
      { paramId: "ParamEyeLOpen", mode: "override", keys: [{ t: 0, v: 0.9 }, { t: 0.35, v: 0.12 }, { t: 1.5, v: 0.12 }, { t: 2.0, v: 0.95 }] },
      { paramId: "ParamEyeROpen", mode: "override", keys: [{ t: 0, v: 0.9 }, { t: 0.35, v: 0.12 }, { t: 1.5, v: 0.12 }, { t: 2.0, v: 0.95 }] },
    ],
  },
  angry_huff: {
    name: "angry_huff",
    durationSec: 1.3,
    curves: [
      { paramId: "ParamAngleX", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.2, v: -12 }, { t: 0.95, v: -10 }, { t: 1.3, v: 0 }] },
      { paramId: "ParamBrowLY", mode: "override", keys: [{ t: 0, v: 0 }, { t: 0.2, v: -0.75 }, { t: 1.3, v: 0 }] },
      { paramId: "ParamBrowRY", mode: "override", keys: [{ t: 0, v: 0 }, { t: 0.2, v: -0.75 }, { t: 1.3, v: 0 }] },
      { paramId: "ParamBreath", mode: "override", keys: [{ t: 0, v: 0.2 }, { t: 0.3, v: 1.0 }, { t: 0.85, v: 0.1 }, { t: 1.3, v: 0.3 }] },
    ],
  },
  happy_sway: {
    name: "happy_sway",
    durationSec: 2.2,
    curves: [
      { paramId: "ParamBodyAngleX", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.55, v: 5 }, { t: 1.1, v: 0 }, { t: 1.65, v: -5 }, { t: 2.2, v: 0 }] },
      { paramId: "ParamAngleZ", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.55, v: 5 }, { t: 1.65, v: -5 }, { t: 2.2, v: 0 }] },
    ],
  },
  victory_cheer: {
    name: "victory_cheer",
    durationSec: 1.8,
    curves: [
      { paramId: "ParamBodyAngleY", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.22, v: 7 }, { t: 0.5, v: 0 }, { t: 0.78, v: 6 }, { t: 1.8, v: 0 }] },
      { paramId: "ParamAngleZ", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.3, v: 7 }, { t: 0.9, v: -6 }, { t: 1.8, v: 0 }] },
      { paramId: "ParamShoulderL", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.25, v: 2.5 }, { t: 1.8, v: 0 }] },
      { paramId: "ParamShoulderR", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.25, v: 2.5 }, { t: 1.8, v: 0 }] },
    ],
  },
  error_wince: {
    name: "error_wince",
    durationSec: 1.2,
    curves: [
      { paramId: "ParamAngleZ", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.16, v: -7 }, { t: 1.2, v: 0 }] },
      { paramId: "ParamAngleY", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.16, v: -5 }, { t: 1.2, v: 0 }] },
      { paramId: "ParamEyeLOpen", mode: "override", keys: [{ t: 0, v: 0.9 }, { t: 0.14, v: 0.2 }, { t: 0.75, v: 0.35 }, { t: 1.2, v: 0.95 }] },
      { paramId: "ParamEyeROpen", mode: "override", keys: [{ t: 0, v: 0.9 }, { t: 0.14, v: 0.2 }, { t: 0.75, v: 0.35 }, { t: 1.2, v: 0.95 }] },
    ],
  },
  glance_camera: {
    name: "glance_camera",
    durationSec: 1.3,
    curves: [
      { paramId: "ParamAngleY", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.3, v: 2.5 }, { t: 1.0, v: 2 }, { t: 1.3, v: 0 }] },
      { paramId: "ParamAngleZ", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.3, v: 4.5 }, { t: 1.0, v: 4 }, { t: 1.3, v: 0 }] },
    ],
  },
  thinking_chin: {
    name: "thinking_chin",
    durationSec: 1.8,
    curves: [
      { paramId: "ParamEyeBallX", mode: "override", keys: [{ t: 0, v: 0 }, { t: 0.35, v: 0.55 }, { t: 1.4, v: 0.5 }, { t: 1.8, v: 0 }] },
      { paramId: "ParamEyeBallY", mode: "override", keys: [{ t: 0, v: 0 }, { t: 0.35, v: 0.45 }, { t: 1.4, v: 0.4 }, { t: 1.8, v: 0 }] },
      { paramId: "ParamAngleZ", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.35, v: -5 }, { t: 1.4, v: -4 }, { t: 1.8, v: 0 }] },
      { paramId: "ParamBrowLY", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.3, v: -0.2 }, { t: 1.8, v: 0 }] },
      { paramId: "ParamBrowRY", mode: "additive", keys: [{ t: 0, v: 0 }, { t: 0.3, v: 0.25 }, { t: 1.8, v: 0 }] },
    ],
  },
};
