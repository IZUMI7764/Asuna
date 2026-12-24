import { invoke } from "@tauri-apps/api/core";

export interface BundleFileInfo {
  relativePath: string;
  kind: string;
  sizeBytes: number;
  status: "active" | "merged" | "display" | "metadata" | "unsupported" | "unused";
  note: string;
}

export interface BundleExpression {
  name: string;
  file: string;
  source: "model3" | "vtube" | "loose";
  hotkey?: string | null;
  fadeSec?: number | null;
}

export interface BundleMotion {
  group: string;
  file: string;
  source: "model3" | "loose";
}

export interface BundleCdiEntry {
  id: string;
  groupId: string;
  name: string;
}

export interface BundleCdiGroup {
  id: string;
  name: string;
}

export interface BundleDisplayInfo {
  parameters: BundleCdiEntry[];
  parameterGroups: BundleCdiGroup[];
  parts: BundleCdiEntry[];
}

export interface BundleVTubeHotkey {
  id: string;
  name: string;
  action: string;
  file: string;
  trigger: string;
  fadeSec: number;
}

export interface BundleVTubeConfig {
  name: string;
  iconFile?: string | null;
  position?: { x: number; y: number; z: number; scale: number } | null;
  physics?: {
    enabled: boolean;
    fps?: number | null;
    strength?: number | null;
    wind?: number | null;
    dragStrength?: number | null;
  } | null;
  hotkeys: BundleVTubeHotkey[];
  lipSyncOutputs: string[];
  eyeBlinkOutputs: string[];
}

export interface Live2DModelBundle {
  modelId: string;
  rootDir: string;
  model3File: string;
  displayName: string;
  iconFile?: string | null;
  isVtsBundle: boolean;
  files: BundleFileInfo[];
  expressions: BundleExpression[];
  motions: BundleMotion[];
  cdi?: BundleDisplayInfo | null;
  vtube?: BundleVTubeConfig | null;
  physicsFile?: string | null;
  poseFile?: string | null;
  cdiFile?: string | null;
  userdataFile?: string | null;
  textures: string[];
  lipSyncParams: string[];
  eyeBlinkParams: string[];
}

const bundleCache = new Map<string, Live2DModelBundle>();

export async function inspectLive2DModelBundle(
  modelId: string,
  forceRefresh = false,
): Promise<Live2DModelBundle> {
  if (!forceRefresh && bundleCache.has(modelId)) {
    return bundleCache.get(modelId)!;
  }
  const bundle = await invoke<Live2DModelBundle>("inspect_live2d_model_bundle", { modelId });
  bundleCache.set(modelId, bundle);
  return bundle;
}

export function clearLive2DBundleCache(modelId?: string): void {
  if (modelId) bundleCache.delete(modelId);
  else bundleCache.clear();
}

export async function autoMapLive2DModel(
  modelId: string,
  overwrite = true,
): Promise<Record<string, string>> {
  return invoke<Record<string, string>>("auto_map_live2d_model", { modelId, overwrite });
}

export function isDividerParam(id: string, displayName?: string): boolean {
  if (/^ParamDivider/i.test(id)) return true;
  if (!displayName) return false;
  return /^[■□─━═\-_\s*]+$/.test(displayName.trim());
}
