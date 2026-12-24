import type { Live2DModelBundle } from "./live2dBundle";

type Live2DMotionEntry = { File?: string };
type Live2DExpressionEntry = { Name?: string; File?: string; FadeInTime?: number; FadeOutTime?: number };
type Live2DGroupEntry = { Target?: string; Name?: string; Ids?: string[] };
type Live2DFileReferences = {
  Moc?: string;
  Textures?: string[];
  Physics?: string;
  Pose?: string;
  DisplayInfo?: string;
  UserData?: string;
  Expressions?: Live2DExpressionEntry[];
  Motions?: Record<string, Live2DMotionEntry[]>;
};

export type Live2DModelSettings = {
  FileReferences?: Live2DFileReferences;
  Groups?: Live2DGroupEntry[];
};

function rewriteRef(rel: string | undefined, toAbsoluteUrl: (relative: string) => string): string | undefined {
  if (!rel) return rel;
  return toAbsoluteUrl(rel);
}

/**
 * convertFileSrc encodes the whole filesystem path as one URL segment, so Live2D
 * relative moc/texture paths resolve to the wrong file. Rewrite them to absolute
 * asset URLs before handing the settings JSON to pixi-live2d-display.
 */
export function rewriteLive2DFileReferences<T extends Live2DModelSettings>(
  settings: T,
  toAbsoluteUrl: (relative: string) => string,
): T {
  const refs = settings.FileReferences;
  if (!refs) return settings;

  const next: Live2DFileReferences = { ...refs };
  next.Moc = rewriteRef(refs.Moc, toAbsoluteUrl);
  if (refs.Textures) {
    next.Textures = refs.Textures.map((texture) => toAbsoluteUrl(texture));
  }
  next.Physics = rewriteRef(refs.Physics, toAbsoluteUrl);
  next.Pose = rewriteRef(refs.Pose, toAbsoluteUrl);
  next.DisplayInfo = rewriteRef(refs.DisplayInfo, toAbsoluteUrl);
  next.UserData = rewriteRef(refs.UserData, toAbsoluteUrl);
  if (refs.Expressions) {
    next.Expressions = refs.Expressions.map((expression) => ({
      ...expression,
      File: rewriteRef(expression.File, toAbsoluteUrl),
    }));
  }
  if (refs.Motions) {
    next.Motions = Object.fromEntries(
      Object.entries(refs.Motions).map(([group, motions]) => [
        group,
        motions.map((motion) => ({
          ...motion,
          File: rewriteRef(motion.File, toAbsoluteUrl),
        })),
      ]),
    );
  }

  return { ...settings, FileReferences: next };
}

export function mergeBundleIntoModelSettings<T extends Live2DModelSettings>(
  settings: T,
  bundle: Live2DModelBundle,
): T {
  const refs: Live2DFileReferences = { ...(settings.FileReferences ?? {}) };
  if (bundle.textures.length > 0) refs.Textures = bundle.textures;
  if (!refs.Physics && bundle.physicsFile) refs.Physics = bundle.physicsFile;
  if (!refs.Pose && bundle.poseFile) refs.Pose = bundle.poseFile;
  if (!refs.DisplayInfo && bundle.cdiFile) refs.DisplayInfo = bundle.cdiFile;
  if (!refs.UserData && bundle.userdataFile) refs.UserData = bundle.userdataFile;

  // Replace/merge Expressions with full model3 + vtube + loose list
  if (bundle.expressions.length > 0) {
    refs.Expressions = bundle.expressions.map((e) => ({
      Name: e.name,
      File: e.file,
      ...(e.fadeSec != null ? { FadeInTime: e.fadeSec, FadeOutTime: e.fadeSec } : {}),
    }));
  }

  // Merge Motions grouped by group name
  if (bundle.motions.length > 0) {
    const grouped: Record<string, Live2DMotionEntry[]> = {};
    for (const m of bundle.motions) {
      if (!grouped[m.group]) grouped[m.group] = [];
      grouped[m.group].push({ File: m.file });
    }
    refs.Motions = grouped;
  }

  // Fill empty LipSync / EyeBlink Groups from vtube.json!
  const groups: Live2DGroupEntry[] = Array.isArray(settings.Groups) ? [...settings.Groups] : [];
  const ensureGroup = (name: string, ids: string[]) => {
    if (ids.length === 0) return;
    const idx = groups.findIndex((g) => g.Name?.toLowerCase() === name.toLowerCase());
    if (idx === -1) {
      groups.push({ Target: "Parameter", Name: name, Ids: ids });
    } else if (!groups[idx].Ids || groups[idx].Ids!.length === 0) {
      groups[idx] = { ...groups[idx], Ids: ids };
    }
  };
  ensureGroup("LipSync", bundle.lipSyncParams);
  ensureGroup("EyeBlink", bundle.eyeBlinkParams);

  return { ...settings, FileReferences: refs, Groups: groups };
}

export function dirnamePath(filePath: string): string {
  const normalized = filePath.replace(/\\/g, "/");
  const index = normalized.lastIndexOf("/");
  return index <= 0 ? normalized : normalized.slice(0, index);
}

export function joinDir(dir: string, relative: string): string {
  const base = dir.replace(/\\/g, "/").replace(/\/+$/, "");
  const parts = `${base}/${relative.replace(/\\/g, "/")}`.split("/");
  const normalized: string[] = [];
  for (let i = 0; i < parts.length; i++) {
    const part = parts[i];
    if (part === "" && i > 0) continue;
    if (part === ".") continue;
    if (part === ".." && normalized.length > 0 && normalized[normalized.length - 1] !== "..") {
      normalized.pop();
      continue;
    }
    normalized.push(part);
  }
  return normalized.join("/");
}
