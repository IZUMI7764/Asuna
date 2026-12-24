import { useEffect, useRef, useState } from "react";
import type { PointerEvent as ReactPointerEvent, ReactNode } from "react";
import { availableMonitors, currentMonitor, getCurrentWindow, LogicalPosition, LogicalSize } from "@tauri-apps/api/window";
import { useWindow } from "../hooks/useWindow";
import {
  clampWindowPos,
  loadSavedWindowPos,
  monitorSignature,
  saveWindowPos,
} from "../lib/winPosition";
import { ChatComposer } from "./chat/ChatComposer";
import { MiniToolPills } from "./MiniToolPill";
import { deriveThinkingLabel } from "../lib/thinkingStatus";
import type { ToolCallStatus } from "../types";
import { hasSeenHint, markHintSeen } from "../lib/firstRunHints";
import {
  Button,
  ExpandIcon,
  IconButton,
  Pill,
  Surface,
} from "./ui";

interface MiniWidgetProps {
  avatarComponent: ReactNode;
  listening: boolean;
  speaking: boolean;
  isStreaming: boolean;
  speechSessionActive: boolean;
  caption?: string | null;
  captionSpeaker?: string;
  toolCalls: ToolCallStatus[];
  onSend: (text: string) => void;
  onMicToggle: () => void;
  onToolConfirm: (permissionId: string, approved: boolean) => void;
  onCancel?: () => void;
  pendingConfirmation: boolean;
  openComposerTrigger?: number; // increment to open composer from outside
}

const MINI_WINDOW_PRESETS = [
  { label: "S", width: 260, height: 400 },
  { label: "M", width: 300, height: 460 },
  { label: "L", width: 340, height: 540 },
  { label: "XL", width: 380, height: 620 },
] as const;

export function MiniWidget({
  avatarComponent,
  listening,
  speaking,
  isStreaming,
  speechSessionActive,
  caption,
  captionSpeaker,
  toolCalls,
  onSend,
  onMicToggle,
  onToolConfirm,
  onCancel,
  pendingConfirmation,
  openComposerTrigger = 0,
}: MiniWidgetProps) {
  const { expand } = useWindow();
  const pointerStateRef = useRef<{ x: number; y: number; dragged: boolean; active: boolean }>({
    x: 0,
    y: 0,
    dragged: false,
    active: false,
  });
  const [input, setInput] = useState("");
  const [sizePresetIndex, setSizePresetIndex] = useState(1);
  const [bottomDockHover, setBottomDockHover] = useState(false);
  const [inputFocused, setInputFocused] = useState(false);
  const [autoTuck, setAutoTuck] = useState(false);
  const [dockEdge, setDockEdge] = useState<"left" | "right" | null>(null);
  const [tucked, setTucked] = useState(false);
  const [showHint, setShowHint] = useState(() => !hasSeenHint("miniChat"));
  const inputRef = useRef<HTMLTextAreaElement>(null);
  const tuckTimerRef = useRef<number | null>(null);
  const saveTimerRef = useRef<number | null>(null);

  // Restore DPI-aware position inside connected monitor bounds
  useEffect(() => {
    let mounted = true;
    (async () => {
      try {
        const win = getCurrentWindow();
        const mon = await currentMonitor();
        const mons = await availableMonitors();
        if (!mon || !mounted) return;
        const scale = mon.scaleFactor || 1;
        const sig = monitorSignature(mon.size.width, mon.size.height, scale);
        const saved = loadSavedWindowPos("mini", sig);
        if (!saved) return;
        const sz = await win.outerSize();
        const clamped = clampWindowPos(
          saved,
          sz.width / scale,
          sz.height / scale,
          mons.map((m) => ({
            x: m.position.x / (m.scaleFactor || 1),
            y: m.position.y / (m.scaleFactor || 1),
            width: m.size.width / (m.scaleFactor || 1),
            height: m.size.height / (m.scaleFactor || 1),
          })),
        );
        await win.setPosition(new LogicalPosition(clamped.x, clamped.y));
      } catch {
        // ignore
      }
    })();
    return () => {
      mounted = false;
      if (tuckTimerRef.current) window.clearTimeout(tuckTimerRef.current);
      if (saveTimerRef.current) window.clearTimeout(saveTimerRef.current);
    };
  }, []);

  // Magnetic edge-snap + debounced position persistence after window move
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    (async () => {
      try {
        const win = getCurrentWindow();
        unlisten = await win.onMoved(async () => {
          if (saveTimerRef.current) window.clearTimeout(saveTimerRef.current);
          saveTimerRef.current = window.setTimeout(async () => {
            try {
              const mon = await currentMonitor();
              if (!mon) return;
              const scale = mon.scaleFactor || 1;
              const pos = await win.outerPosition();
              const sz = await win.outerSize();
              let x = pos.x / scale;
              const y = pos.y / scale;
              const w = sz.width / scale;
              const monX = mon.position.x / scale;
              const monW = mon.size.width / scale;
              let snapped = false;
              if (x - monX < 28 && Math.abs(x - monX) >= 1) {
                x = monX;
                snapped = true;
                setDockEdge("left");
              } else if (x - monX < 1) {
                setDockEdge("left");
              } else if (monX + monW - (x + w) < 28 && Math.abs(monX + monW - (x + w)) >= 1) {
                x = monX + monW - w;
                snapped = true;
                setDockEdge("right");
              } else if (monX + monW - (x + w) < 1) {
                setDockEdge("right");
              } else {
                setDockEdge(null);
              }
              if (snapped) {
                await win.setPosition(new LogicalPosition(Math.round(x), Math.round(y)));
              }
              saveWindowPos("mini", monitorSignature(mon.size.width, mon.size.height, scale), { x, y });
            } catch {
              // ignore
            }
          }, 400);
        });
      } catch {
        // ignore
      }
    })();
    return () => {
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    if (!autoTuck || !dockEdge || inputFocused || speaking) {
      setTucked(false);
    }
  }, [autoTuck, dockEdge, inputFocused, speaking]);

  // Sync preset with actual window size on mount
  useEffect(() => {
    const syncPresetWithWindow = async () => {
      try {
        const size = await getCurrentWindow().innerSize();
        const idx = MINI_WINDOW_PRESETS.findIndex(
          (p) => Math.abs(p.width - size.width) <= 20 && Math.abs(p.height - size.height) <= 20,
        );
        if (idx >= 0) setSizePresetIndex(idx);
      } catch {}
    };
    void syncPresetWithWindow();
  }, []);

  // Open composer when triggered externally (via global shortcut in App.tsx)
  useEffect(() => {
    if (openComposerTrigger > 0) {
      setTucked(false);
      if (sizePresetIndex === 0) {
        void getCurrentWindow().setSize(
          new LogicalSize(MINI_WINDOW_PRESETS[1].width, MINI_WINDOW_PRESETS[1].height),
        );
        setSizePresetIndex(1);
      }
      setBottomDockHover(true);
      inputRef.current?.focus();
    }
  }, [openComposerTrigger]);

  // Drag handling
  const isInteractiveTarget = (target: EventTarget | null) =>
    target instanceof Element && target.closest("[data-mini-interactive='true']");

  const handlePointerDownCapture = (event: ReactPointerEvent<HTMLDivElement>) => {
    if (isInteractiveTarget(event.target)) {
      pointerStateRef.current.active = false;
      return;
    }
    pointerStateRef.current = { x: event.clientX, y: event.clientY, dragged: false, active: true };
  };

  const handlePointerMoveCapture = async (event: ReactPointerEvent<HTMLDivElement>) => {
    const state = pointerStateRef.current;
    if (!state.active || state.dragged) return;
    if (Math.hypot(event.clientX - state.x, event.clientY - state.y) < 6) return;
    state.dragged = true;
    try {
      await getCurrentWindow().startDragging();
    } catch {}
  };

  const handlePointerUpCapture = () => {
    pointerStateRef.current = { x: 0, y: 0, dragged: false, active: false };
  };

  // Track auto-tuck hover state cleanly (leaves 36px peek tab when docked)
  const scheduleTuck = () => {
    if (!autoTuck || !dockEdge || inputFocused || speaking) return;
    if (tuckTimerRef.current) window.clearTimeout(tuckTimerRef.current);
    tuckTimerRef.current = window.setTimeout(() => setTucked(true), 900);
  };
  const cancelTuck = () => {
    if (tuckTimerRef.current) window.clearTimeout(tuckTimerRef.current);
    setTucked(false);
  };

  const applyWindowPreset = async (nextIndex: number) => {
    const preset = MINI_WINDOW_PRESETS[nextIndex];
    setSizePresetIndex(nextIndex);
    try {
      await getCurrentWindow().setSize(new LogicalSize(preset.width, preset.height));
    } catch {}
  };

  const cycleWindowSize = () => {
    void applyWindowPreset((sizePresetIndex + 1) % MINI_WINDOW_PRESETS.length);
  };

  const handleSubmit = (text: string) => {
    onSend(text);
    setInput("");
  };

  const handleExpand = async () => {
    await expand();
  };

  const focusInput = () => {
    if (sizePresetIndex === 0) {
      void applyWindowPreset(1);
    }
    setBottomDockHover(true);
    inputRef.current?.focus();
  };

  const handleRootKeyDown = (event: React.KeyboardEvent<HTMLDivElement>) => {
    if (event.key === "Escape") {
      setInput("");
      inputRef.current?.blur();
    }
  };

  const pendingTool = pendingConfirmation
    ? toolCalls.find((tc) => tc.status === "awaiting_confirmation")
    : null;

  const showBottomChrome = bottomDockHover || inputFocused || input.trim().length > 0;

  const showThinkingStatus = !caption && (isStreaming || (speechSessionActive && !speaking));
  const thinkingLabel = deriveThinkingLabel(toolCalls, toolCalls.length > 0);

  return (
    <div
      onMouseEnter={cancelTuck}
      onMouseLeave={scheduleTuck}
      onPointerDownCapture={handlePointerDownCapture}
      onPointerMoveCapture={handlePointerMoveCapture}
      onPointerUpCapture={handlePointerUpCapture}
      onPointerCancelCapture={handlePointerUpCapture}
      onKeyDown={handleRootKeyDown}
      tabIndex={-1}
      className="relative"
      style={{
        width: "100vw",
        height: "100vh",
        cursor: "default",
        background: "transparent",
        overflow: "hidden",
      }}
    >
      {/* Avatar canvas */}
      <div
        className="h-full w-full transition-transform duration-200 ease-out"
        style={{
          transform:
            tucked && dockEdge
              ? dockEdge === "left"
                ? "translateX(calc(-100% + 36px))"
                : "translateX(calc(100% - 36px))"
              : "translateX(0px)",
        }}
      >
        {avatarComponent}
      </div>

      {/* Auto-tuck peek tab when docked off-edge */}
      {tucked && dockEdge && (
        <button
          type="button"
          data-mini-interactive="true"
          onMouseEnter={cancelTuck}
          onClick={cancelTuck}
          aria-label="Expand mini widget"
          className={`absolute top-1/2 z-40 flex h-20 w-9 -translate-y-1/2 items-center justify-center rounded-2xl border border-line bg-surface-2/85 text-xs font-semibold text-ink-2 shadow-float backdrop-blur-md transition hover:bg-surface-2 ${
            dockEdge === "left" ? "left-0 rounded-l-none" : "right-0 rounded-r-none"
          }`}
        >
          {dockEdge === "left" ? "›" : "‹"}
        </button>
      )}

      {/* Subtle Auto-tuck toggle pin when docked to screen edge */}
      {dockEdge && !tucked && (
        <button
          type="button"
          data-mini-interactive="true"
          onClick={() => setAutoTuck((v) => !v)}
          title={autoTuck ? "Auto-tuck ON (click to keep pinned)" : "Enable auto-tuck on unhover"}
          className={`absolute left-3 top-3 z-20 rounded-full border border-line/70 px-2 py-0.5 text-[10px] font-medium shadow-soft backdrop-blur transition ${
            autoTuck
              ? "bg-accent-100 text-accent-700"
              : "bg-surface-2/80 text-ink-3 hover:text-ink"
          }`}
        >
          {autoTuck ? "Tuck: on" : "Tuck"}
        </button>
      )}

      {/* Status pill: top right, subtle */}
      {(listening || showThinkingStatus || (speaking && !caption)) && (
        <div className="pointer-events-none absolute right-3 top-3 z-20">
          <Pill
            tone={listening ? "peach" : showThinkingStatus ? "honey" : "accent"}
            dot
            pulse
            className="bg-surface-2/95 shadow-soft"
          >
            {listening ? "Listening" : showThinkingStatus ? thinkingLabel : "Speaking"}
          </Pill>
        </div>
      )}

      {/* Running tool pills */}
      <MiniToolPills toolCalls={toolCalls} />

      {/* Spoken sentence subtitle */}
      {caption && !pendingTool && (
        <div className="pointer-events-none absolute bottom-[4.75rem] left-3 right-3 z-10">
          <div className="rounded-card bg-surface-2/95 px-3.5 py-2.5 shadow-float">
            {captionSpeaker && (
              <p className="mb-0.5 text-[11px] font-semibold text-ink-3">{captionSpeaker}</p>
            )}
            <p className="text-[13px] leading-snug text-ink">{caption}</p>
          </div>
        </div>
      )}

      {/* Tool confirmation overlay: compact card */}
      {pendingTool && (
        <div
          className="absolute bottom-[4.75rem] left-3 right-3 z-20"
          data-mini-interactive="true"
        >
          <Surface tone="raised" elevation="float" className="bg-honey-50/95 px-3.5 py-3">
            <div className="mb-2 flex items-center gap-2">
              <Pill tone="honey" dot pulse size="xs">
                Needs approval
              </Pill>
              <span className="text-[12px] font-semibold text-ink">
                Allow {pendingTool.toolName.replace(/_/g, " ")}?
              </span>
            </div>
            <div className="flex gap-2">
              <Button
                size="sm"
                variant="primary"
                className="flex-1"
                onClick={() => onToolConfirm(pendingTool.permissionId!, true)}
              >
                Allow
              </Button>
              <Button
                size="sm"
                variant="secondary"
                className="flex-1"
                onClick={() => onToolConfirm(pendingTool.permissionId!, false)}
              >
                Deny
              </Button>
            </div>
          </Surface>
        </div>
      )}

      {showHint && !showBottomChrome && (
        <div className="pointer-events-none absolute bottom-4 left-0 right-0 z-20 flex justify-center">
          <p className="rounded-full bg-surface-2/90 px-3 py-1.5 text-[11px] font-medium text-ink-2 shadow-soft">
            Hover the bottom edge to chat
          </p>
        </div>
      )}

      {/* Bottom hover zone: input + utilities appear on hover (or while typing / focused) */}
      <div
        className="absolute bottom-0 left-0 right-0 z-30 flex justify-center pb-3 pt-12"
        data-mini-interactive="true"
        onMouseEnter={() => {
          setBottomDockHover(true);
          if (showHint) {
            markHintSeen("miniChat");
            setShowHint(false);
          }
        }}
        onMouseLeave={() => {
          if (!inputFocused && !input.trim()) setBottomDockHover(false);
        }}
      >
        <div
          className={`flex w-[min(92vw,340px)] flex-col gap-2 transition-opacity duration-200 ${
            showBottomChrome ? "opacity-100" : "pointer-events-none opacity-0"
          }`}
        >
          <div className="flex items-center justify-between px-1">
            <Button
              type="button"
              size="sm"
              variant="secondary"
              className="min-w-9 px-2.5 text-[11px] font-bold"
              onClick={cycleWindowSize}
              title="Window size"
            >
              {MINI_WINDOW_PRESETS[sizePresetIndex].label}
            </Button>
            <IconButton label="Open full app" size="sm" variant="secondary" onClick={handleExpand}>
              <ExpandIcon className="h-4 w-4" />
            </IconButton>
          </div>

          <ChatComposer
            value={input}
            onChange={setInput}
            onSend={handleSubmit}
            onStop={onCancel}
            isStreaming={isStreaming}
            disabled={isStreaming}
            placeholder="Type a message..."
            compact
            inputRef={inputRef}
            voice={{ isRecording: listening, onToggle: onMicToggle }}
            onFocus={() => {
              focusInput();
              setInputFocused(true);
            }}
            onBlur={() => setInputFocused(false)}
            className="pointer-events-auto shadow-float"
          />
        </div>
      </div>
    </div>
  );
}
