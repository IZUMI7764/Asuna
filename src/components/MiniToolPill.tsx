import { useEffect, useState } from "react";
import type { ToolCallStatus } from "../types";
import { CheckIcon, Pill } from "./ui";

const TOOL_LABELS: Record<string, string> = {
  read_file: "Reading",
  write_file: "Writing",
  list_directory: "Listing",
  summarize_file: "Summarizing",
  find_files: "Searching",
  move_file: "Moving",
  delete_file: "Deleting",
  run_command: "Running",
  open_application: "Opening",
  open_url: "Opening",
  organize_desktop: "Organizing",
  clipboard_read: "Clipboard",
  clipboard_write: "Clipboard",
  "cdp-read-dom": "Reading inbox",
  "cdp-url": "Checking tab",
  "cdp-navigate": "Opening page",
  "cdp-click": "Clicking element",
  "cdp-type": "Typing text",
  "cdp-scroll": "Scrolling page",
  "ui-find": "Finding button",
  "ui-click": "Clicking button",
  "screen-read": "Checking screen",
  "ocr-find": "Reading text",
  "ocr-click": "Clicking text",
  mouse: "Moving cursor",
  hotkey: "Pressing shortcut",
  type: "Typing",
  "hash-diff": "Checking screen",
  "send-dm": "Sending message",
  "check-dm": "Checking messages",
  "react-dm": "Reacting",
};

function resolveToolLabel(toolName: string): string {
  const lower = toolName.trim().toLowerCase();
  if (TOOL_LABELS[toolName]) return TOOL_LABELS[toolName];
  if (TOOL_LABELS[lower]) return TOOL_LABELS[lower];
  return toolName.replace(/[_-]+/g, " ");
}

function statusTone(status: ToolCallStatus["status"]) {
  switch (status) {
    case "running":
      return { tone: "honey" as const, pulse: true, dot: true };
    case "completed":
      return { tone: "sage" as const, pulse: false, dot: false };
    case "failed":
      return { tone: "clay" as const, pulse: false, dot: true };
    case "awaiting_confirmation":
      return { tone: "honey" as const, pulse: true, dot: true };
    default:
      return { tone: "neutral" as const, pulse: false, dot: false };
  }
}

interface Props {
  toolCalls: ToolCallStatus[];
}

export function MiniToolPills({ toolCalls }: Props) {
  const [hiddenIds, setHiddenIds] = useState<Set<string>>(() => new Set());
  const [expandedId, setExpandedId] = useState<string | null>(null);

  useEffect(() => {
    const timers: number[] = [];
    for (const tc of toolCalls) {
      if (tc.status === "completed" && !hiddenIds.has(tc.toolCallId)) {
        timers.push(
          window.setTimeout(() => {
            setHiddenIds((prev) => {
              const next = new Set(prev);
              next.add(tc.toolCallId);
              return next;
            });
          }, 3500),
        );
      }
    }
    return () => {
      for (const t of timers) window.clearTimeout(t);
    };
  }, [toolCalls, hiddenIds]);

  const visible = toolCalls.filter((tc) => !hiddenIds.has(tc.toolCallId));
  if (visible.length === 0) return null;

  return (
    <div className="pointer-events-none absolute bottom-14 left-2 right-2 z-15 flex flex-wrap gap-1">
      {visible.map((tc) => {
        const label = resolveToolLabel(tc.toolName);
        const { tone, pulse, dot } = statusTone(tc.status);
        const isConfirm = tc.status === "awaiting_confirmation";
        const expanded = expandedId === tc.toolCallId;

        return (
          <div key={tc.toolCallId} className="relative pointer-events-auto">
            <button
              type="button"
              onClick={() => setExpandedId((cur) => (cur === tc.toolCallId ? null : tc.toolCallId))}
              className="text-left"
            >
              <Pill
                tone={tone}
                dot={dot}
                pulse={pulse}
                size="xs"
                className={`shadow-soft backdrop-blur transition-opacity duration-300 ${
                  isConfirm ? "bg-honey-50/95" : "bg-surface-2/95"
                }`}
              >
                {label}
                {tc.status === "completed" && (
                  <CheckIcon className="ml-0.5 h-2.5 w-2.5 text-sage-500" strokeWidth={2.4} />
                )}
              </Pill>
            </button>
            {expanded && (
              <div className="absolute bottom-7 left-0 z-30 w-52 rounded-xl border border-line bg-surface-2/95 p-2 text-[11px] text-ink shadow-pop backdrop-blur-md">
                <p className="font-semibold">{tc.toolName}</p>
                <p className="mt-0.5 capitalize text-ink-3">{tc.status.replace(/_/g, " ")}</p>
              </div>
            )}
          </div>
        );
      })}
    </div>
  );
}
