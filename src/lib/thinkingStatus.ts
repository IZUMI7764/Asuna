import type { ToolCallStatus } from "../types";

export function deriveThinkingLabel(toolCalls: ToolCallStatus[], hasAnyTool: boolean): string {
  const active = [...toolCalls].reverse().find((t) => t.status === "running");
  if (active) {
    const name = active.toolName.toLowerCase();
    if (name.includes("screen") || name.includes("ocr") || name.includes("vision") || name.includes("capture")) {
      return "Looking at your screen…";
    }
    if (name.includes("music") || name.includes("song") || name.includes("media") || name.includes("play")) {
      return "Picking the track…";
    }
    if (name.includes("image") || name.includes("gen_") || name.includes("draw")) {
      return "Sketching something for you…";
    }
    if (
      name.includes("window") ||
      name.includes("mouse") ||
      name.includes("click") ||
      name.includes("app") ||
      name.includes("hotkey") ||
      name.includes("type") ||
      name.includes("dm")
    ) {
      return "Handling that for you…";
    }
    return "Working on it…";
  }
  return hasAnyTool ? "Continuing…" : "Forming a thought…";
}
