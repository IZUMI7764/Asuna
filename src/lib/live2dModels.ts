import { invoke } from "@tauri-apps/api/core";

export interface Live2DModelEntry {
  id: string;
  displayName: string;
  entryPath: string;
  previewImage: string | null;
  expressionCount: number;
  hasMapping: boolean;
  isBuiltin: boolean;
  isActive: boolean;
  usedBy: string[];
  sizeBytes: number;
}

export interface DeleteLive2DModelResult {
  deleted: string;
  cleanedStudioDirs: string[];
}

export async function listLive2DModels(companionId?: string): Promise<Live2DModelEntry[]> {
  return invoke<Live2DModelEntry[]>("list_live2d_models", {
    activeCompanionId: companionId || null,
  });
}

export async function importLive2DModel(
  sourcePath: string,
  preferredName?: string,
): Promise<Live2DModelEntry> {
  return invoke<Live2DModelEntry>("import_live2d_model", {
    sourcePath,
    preferredName: preferredName || null,
  });
}

export async function setCompanionLive2DModel(
  companionId: string,
  modelId: string,
): Promise<Live2DModelEntry> {
  return invoke<Live2DModelEntry>("set_companion_live2d_model", {
    companionId,
    modelId,
  });
}

export async function deleteLive2DModel(
  modelId: string,
  deleteStudioData = true,
): Promise<DeleteLive2DModelResult> {
  return invoke<DeleteLive2DModelResult>("delete_live2d_model", {
    modelId,
    deleteStudioData,
  });
}

export async function openLive2DModelsFolder(): Promise<void> {
  return invoke<void>("open_live2d_models_folder");
}

/**
 * Shared native picker helper reused by Add Companion and Studio.
 */
export async function pickLive2DModelSource(
  mode: "folder" | "file" = "folder",
): Promise<string | null> {
  return invoke<string | null>("pick_live2d_model_source", { mode });
}
