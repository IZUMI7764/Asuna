import { isDividerParam, type Live2DModelBundle } from "./live2dBundle";

export type Live2DParamCategory =
  | "face"
  | "eyes"
  | "brows"
  | "mouth"
  | "head"
  | "body"
  | "arms"
  | "physics"
  | "prop"
  | "expression"
  | "other";

export interface Live2DParamInfo {
  id: string;
  displayName?: string;
  groupId?: string;
  groupName?: string;
  isDivider?: boolean;
  index: number;
  min: number;
  max: number;
  defaultValue: number;
  value: number;
  category: Live2DParamCategory;
}

export interface Live2DPartInfo {
  id: string;
  displayName?: string;
  index: number;
  opacity: number;
  isToggleLike: boolean;
}

export interface Live2DMotionInfo {
  group: string;
  index: number;
  file: string;
  label: string;
}

export interface Live2DExpressionInfo {
  name: string;
  file: string;
  normalized: string; // lowercased stem without .exp3.json / f01_ prefix
  source?: "model3" | "vtube" | "loose" | "custom";
  hotkey?: string | null;
  fadeSec?: number | null;
}

export interface Live2DCatalog {
  modelId: string;
  modelName: string;
  expressions: Live2DExpressionInfo[];
  motions: Live2DMotionInfo[];
  motionGroups: Record<string, number>;
  hitAreas: string[];
  parameters: Live2DParamInfo[];
  parts: Live2DPartInfo[];
  detectedProps: Live2DParamInfo[];
  bundle?: Live2DModelBundle | null;
}

export function enrichCatalogWithBundle(
  catalog: Live2DCatalog,
  bundle: Live2DModelBundle,
): Live2DCatalog {
  const paramMeta = new Map(bundle.cdi?.parameters.map((p) => [p.id, p]) ?? []);
  const groupNames = new Map(bundle.cdi?.parameterGroups.map((g) => [g.id, g.name || g.id]) ?? []);
  const partMeta = new Map(bundle.cdi?.parts.map((p) => [p.id, p]) ?? []);
  const exprMeta = new Map(bundle.expressions.map((e) => [e.name.toLowerCase(), e]));

  const parameters = catalog.parameters.map((p) => {
    const m = paramMeta.get(p.id);
    const displayName = m?.name?.trim() || undefined;
    const groupId = m?.groupId || undefined;
    const groupName = groupId ? groupNames.get(groupId) || groupId : undefined;
    return { ...p, displayName, groupId, groupName, isDivider: isDividerParam(p.id, displayName) };
  });

  const parts = catalog.parts.map((p) => ({
    ...p,
    displayName: partMeta.get(p.id)?.name?.trim() || undefined,
  }));

  const expressions = catalog.expressions.map((e) => {
    const b = exprMeta.get(e.name.toLowerCase());
    return b ? { ...e, source: b.source, hotkey: b.hotkey, fadeSec: b.fadeSec } : e;
  });

  return {
    ...catalog,
    modelName: bundle.displayName || catalog.modelName,
    parameters,
    parts,
    detectedProps: parameters.filter(
      (p) => !p.isDivider && catalog.detectedProps.some((d) => d.id === p.id),
    ),
    expressions,
    bundle,
  };
}

export type ImpulseKind =
  | "jolt"
  | "nod"
  | "shake"
  | "bounce"
  | "pat_melt"
  | "wince"
  | "drag_wobble";

export interface Live2DClipKeyframe {
  t: number; // seconds
  v: number;
}

export interface Live2DClipCurve {
  paramId: string;
  target?: "Parameter" | "PartOpacity";
  mode: "additive" | "override";
  keys: Live2DClipKeyframe[];
}

export interface Live2DClip {
  name: string;
  durationSec: number;
  curves: Live2DClipCurve[];
}

export type ChoreographyMode = "auto" | "subtle" | "manual";

export interface Live2DController {
  getCatalog(): Live2DCatalog | null;
  playMotion(group: string, index?: number, priority?: 1 | 2 | 3): boolean;
  playMotionByFile(fileOrName: string): boolean;
  stopMotion(): void;
  setExpression(name: string): void;
  clearExpression(): void;
  setParameter(id: string, value: number, blendMs?: number): void;
  toggleProp(id: string, on: boolean, blendMs?: number): void;
  setPartOpacity(id: string, opacity: number, blendMs?: number): void;
  resetOverrides(): void;
  resetRig(): void;
  playGesture(name: string): void;
  playClip(clip: Live2DClip, options?: { loop?: boolean; speed?: number }): void;
  stopClip(): void;
  triggerImpulse(kind: ImpulseKind): void;
  registerCustomMotion(group: string, name: string, motion3Json: object): void;
  registerCustomExpression(name: string, exp3Json: object): void;
  setChoreographyMode(mode: ChoreographyMode): void;
}

const PROP_REGEX =
  /glass|megane|bunny|fox|halo|wing|hood|jacket|coat|sweater|apron|phone|headset|weapon|sword|heart|star|tear|cry|sweat|angrymark|vein|dark|shadow|gloom|mask|scarf|clip|blush|cheek|switch|toggle|show|hide|(?:^|[_-])(ear|cat|hat|cap|bag|mic|bow|off|on)(?:$|[_-])/i;

const CORE_PARAM_IDS = new Set([
  "ParamAngleX",
  "ParamAngleY",
  "ParamAngleZ",
  "ParamEyeLOpen",
  "ParamEyeROpen",
  "ParamEyeLSmile",
  "ParamEyeRSmile",
  "ParamEyeBallX",
  "ParamEyeBallY",
  "ParamBrowLY",
  "ParamBrowRY",
  "ParamBrowLX",
  "ParamBrowRX",
  "ParamBrowLAngle",
  "ParamBrowRAngle",
  "ParamBrowLForm",
  "ParamBrowRForm",
  "ParamMouthForm",
  "ParamMouthOpenY",
  "ParamCheek",
  "ParamBodyAngleX",
  "ParamBodyAngleY",
  "ParamBodyAngleZ",
  "ParamBreath",
]);

function categorizeParam(id: string): Live2DParamCategory {
  const lower = id.toLowerCase();
  if (PROP_REGEX.test(lower)) return "prop";
  if (/(eye|blink|pupil|iris|lash|wink)/.test(lower)) return "eyes";
  if (/(brow|eyebrow)/.test(lower)) return "brows";
  if (/(mouth|lip|tongue|jaw|tooth)/.test(lower)) return "mouth";
  if (lower.includes("bodyangle")) return "body";
  if (/(angle|head|neck)/.test(lower)) return "head";
  if (/(body|breath|shoulder|hip|waist|bust)/.test(lower)) return "body";
  if (/(arm|hand|finger|elbow|wrist)/.test(lower)) return "arms";
  if (/(hair|skirt|ribbon|cloth|sleeve|tail|bang)/.test(lower)) return "physics";
  if (/(expr|mood|face)/.test(lower)) return "expression";
  return "other";
}

function fnv1aHex(input: string): string {
  const bytes = new TextEncoder().encode(input);
  let hash = 0x811c9dc5;
  for (let i = 0; i < bytes.length; i += 1) {
    hash ^= bytes[i];
    hash = Math.imul(hash, 0x01000193) >>> 0;
  }
  return hash.toString(16).padStart(8, "0");
}

export function computeLive2DStudioId(modelPath: string, fallback = "live2d"): string {
  const source = modelPath.startsWith("blob:") ? fallback : modelPath;
  const parts = source.replace(/\\/g, "/").split("/").filter(Boolean);
  const stem = (parts.pop() || fallback).replace(/\.model3\.json$/i, "");
  const folder = parts.pop() || "";
  const raw = folder ? `${folder}_${stem}` : stem;
  const sanitized = raw.replace(/[^a-zA-Z0-9_-]/g, "_");
  if (/[^a-zA-Z0-9_-]/.test(raw)) {
    const base = sanitized.replace(/^_+|_+$/g, "");
    const hash = fnv1aHex(raw.toLowerCase());
    return base ? `${base}_${hash}` : `l2d_${hash}`;
  }
  return sanitized;
}

export function normalizeExpressionStem(raw: string): string {
  return raw
    .toLowerCase()
    .replace(/^.*[\\/]/, "")
    .replace(/\.exp3\.json$/i, "")
    .replace(/\.json$/i, "")
    .replace(/^f\d+[_\-\s]*/i, "")
    .replace(/[_\-]+/g, " ")
    .trim();
}

function fileStemLabel(file: string, fallback: string): string {
  const clean = file
    .replace(/^.*[\\/]/, "")
    .replace(/\.motion3\.json$/i, "")
    .replace(/\.json$/i, "")
    .replace(/[_\-]+/g, " ")
    .trim();
  return clean || fallback;
}

export function extractLive2DCatalog(
  model: any,
  modelId: string,
  modelName: string,
): Live2DCatalog {
  const im = model?.internalModel;
  const coreModel = im?.coreModel;

  const parameters: Live2DParamInfo[] = [];
  const detectedProps: Live2DParamInfo[] = [];

  if (coreModel && typeof coreModel.getParameterCount === "function") {
    const count = Number(coreModel.getParameterCount()) || 0;
    for (let i = 0; i < count; i++) {
      try {
        const id = String(coreModel.getParameterId(i) ?? `Param_${i}`);
        const min = Number(coreModel.getParameterMinimumValue(i) ?? 0);
        const max = Number(coreModel.getParameterMaximumValue(i) ?? 1);
        const defaultValue = Number(coreModel.getParameterDefaultValue(i) ?? 0);
        const value = Number(coreModel.getParameterValueByIndex?.(i) ?? defaultValue);
        const category = categorizeParam(id);
        const info: Live2DParamInfo = { id, index: i, min, max, defaultValue, value, category };
        parameters.push(info);

        const isToggleRange = Math.abs(min) < 1e-4 && Math.abs(max - 1) < 1e-4;
        if (category === "prop" || (!CORE_PARAM_IDS.has(id) && isToggleRange && category !== "physics")) {
          detectedProps.push(info);
        }
      } catch {
        /* ignore unreadable parameter */
      }
    }
  }

  const parts: Live2DPartInfo[] = [];
  if (coreModel && typeof coreModel.getPartCount === "function") {
    const partCount = Number(coreModel.getPartCount()) || 0;
    for (let i = 0; i < partCount; i++) {
      try {
        const id = String(coreModel.getPartId(i) ?? `Part_${i}`);
        const opacity = Number(coreModel.getPartOpacity(i) ?? 1);
        const isToggleLike = PROP_REGEX.test(id);
        parts.push({ id, index: i, opacity, isToggleLike });
      } catch {
        /* ignore unreadable part */
      }
    }
  }

  // Expressions
  const exprSources = [
    im?.motionManager?.expressionManager?.definitions,
    im?.motionManager?.expressionManager?._definitions,
    im?.settings?.expressions,
  ];
  const exprSeen = new Set<string>();
  const expressions: Live2DExpressionInfo[] = [];
  for (const src of exprSources) {
    if (!Array.isArray(src)) continue;
    for (const def of src) {
      const name = String(def?.Name ?? def?.name ?? def?.File ?? def?.file ?? "").trim();
      const file = String(def?.File ?? def?.file ?? name).trim();
      if (!name && !file) continue;
      const key = (name || file).toLowerCase();
      if (exprSeen.has(key)) continue;
      exprSeen.add(key);
      expressions.push({
        name: name || file,
        file,
        normalized: normalizeExpressionStem(name || file),
      });
    }
    if (expressions.length > 0) break;
  }

  // Motions
  const motionSources = [
    im?.motionManager?.definitions,
    im?.motionManager?._definitions,
    im?.settings?.motions,
  ];
  const motions: Live2DMotionInfo[] = [];
  const motionGroups: Record<string, number> = {};
  for (const src of motionSources) {
    if (!src || typeof src !== "object" || Object.keys(src).length === 0) continue;
    for (const [group, list] of Object.entries(src)) {
      if (!Array.isArray(list)) continue;
      motionGroups[group] = list.length;
      list.forEach((def: any, index: number) => {
        const file = String(def?.File ?? def?.file ?? `${group}_${index}`).trim();
        motions.push({
          group,
          index,
          file,
          label: fileStemLabel(file, `${group} ${index + 1}`),
        });
      });
    }
    if (motions.length > 0) break;
  }

  // Hit areas
  const hitSet = new Set<string>();
  const settingsHits = im?.settings?.hitAreas;
  if (Array.isArray(settingsHits)) {
    for (const h of settingsHits) {
      const name = String(h?.Name ?? h?.name ?? "").trim();
      if (name) hitSet.add(name);
    }
  }
  const runtimeHits = im?.hitAreas;
  if (runtimeHits && typeof runtimeHits === "object") {
    for (const key of Object.keys(runtimeHits)) {
      if (key.trim()) hitSet.add(key.trim());
    }
  }

  return {
    modelId,
    modelName,
    expressions,
    motions,
    motionGroups,
    hitAreas: [...hitSet],
    parameters,
    parts,
    detectedProps,
  };
}

/** Token-friendly summary for LLM system prompt injection (omits raw physics/hair params). */
export function compactCatalogForPrompt(catalog: Live2DCatalog | null): string {
  if (!catalog) return "";
  const lines: string[] = [`Live2D model: ${catalog.modelName}`];
  if (catalog.expressions.length > 0) {
    lines.push(`Expressions: ${catalog.expressions.map((e) => e.name).slice(0, 24).join(", ")}`);
  }
  const groupKeys = Object.entries(catalog.motionGroups).map(([g, n]) => `${g}(${n})`);
  if (groupKeys.length > 0) {
    lines.push(`Motions: ${groupKeys.slice(0, 16).join(", ")}`);
  }
  if (catalog.hitAreas.length > 0) {
    lines.push(`Hit areas: ${catalog.hitAreas.join(", ")}`);
  }
  if (catalog.detectedProps.length > 0) {
    lines.push(`Props/toggles: ${catalog.detectedProps.map((p) => p.id).slice(0, 16).join(", ")}`);
  }
  return lines.join("\n");
}
