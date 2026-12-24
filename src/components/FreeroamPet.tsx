import { useEffect, useRef, useState } from "react";
import type { PointerEvent as ReactPointerEvent, ReactNode } from "react";
import { currentMonitor, getCurrentWindow, LogicalPosition } from "@tauri-apps/api/window";
import { getActiveWindowRect, listDesktopItems, openDesktopItem, type DesktopItem } from "../api/tauri";
import {
  COMPANION_ACTIONS,
  getTouchReaction,
  type CompanionAction,
  type CompanionActionId,
  type PetMotionState,
} from "../lib/companionActions";
import { useWindow } from "../hooks/useWindow";
import { Button, ExpandIcon, IconButton, Pill } from "./ui";
import { ChatComposer } from "./chat/ChatComposer";

interface FreeroamPetProps {
  avatarComponent: ReactNode;
  characterName?: string;
  listening: boolean;
  speaking: boolean;
  isStreaming: boolean;
  caption?: string | null;
  onSend: (text: string) => void;
  onMicToggle: () => void;
  onExpressionChange?: (expression: string) => void;
  onMotionChange?: (motion: PetMotionState) => void;
}

export function FreeroamPet({
  avatarComponent,
  characterName = "companion",
  listening,
  speaking,
  isStreaming,
  caption,
  onSend,
  onMicToggle,
  onExpressionChange,
  onMotionChange,
}: FreeroamPetProps) {
  const { expand } = useWindow();
  const [roaming, setRoaming] = useState(true);
  const [facing, setFacing] = useState<"left" | "right">("right");
  const [isWalking, setIsWalking] = useState(false);
  const [hovered, setHovered] = useState(false);
  const [chatOpen, setChatOpen] = useState(false);
  const [actionsOpen, setActionsOpen] = useState(false);
  const [activeAction, setActiveAction] = useState<CompanionActionId>("idle");
  const [perching, setPerching] = useState(false);
  const [radialMenu, setRadialMenu] = useState<{ x: number; y: number } | null>(null);
  const [input, setInput] = useState("");
  const [desktopItems, setDesktopItems] = useState<DesktopItem[]>([]);
  const [spottedItem, setSpottedItem] = useState<DesktopItem | null>(null);
  const [bubbleText, setBubbleText] = useState<string | null>(null);

  const draggingRef = useRef(false);
  const dragStartRef = useRef({ x: 0, y: 0, moved: false });
  const posRef = useRef<{ x: number; y: number; vx: number }>({ x: 400, y: 400, vx: 2.0 });
  const bubbleTimerRef = useRef<number | null>(null);

  const showBubble = (text: string, durationMs = 4500) => {
    setBubbleText(text);
    if (bubbleTimerRef.current !== null) {
      window.clearTimeout(bubbleTimerRef.current);
    }
    if (durationMs > 0) {
      bubbleTimerRef.current = window.setTimeout(() => {
        setBubbleText(null);
        setSpottedItem(null);
      }, durationMs);
    }
  };

  useEffect(() => {
    void listDesktopItems()
      .then((items) => setDesktopItems(items))
      .catch(() => {});
    return () => {
      if (bubbleTimerRef.current !== null) window.clearTimeout(bubbleTimerRef.current);
    };
  }, []);

  useEffect(() => {
    let mounted = true;
    (async () => {
      try {
        const win = getCurrentWindow();
        const pos = await win.outerPosition();
        const mon = await currentMonitor();
        const scale = mon?.scaleFactor ?? 1;
        if (!mounted) return;
        posRef.current.x = pos.x / scale;
        posRef.current.y = pos.y / scale;
      } catch {
        // ignore
      }
    })();
    return () => {
      mounted = false;
    };
  }, []);

  const isSleeping = activeAction === "sleep";

  // 1s throttled perch onto active foreground window's top edge
  useEffect(() => {
    if (!perching || isSleeping) return;
    let cancelled = false;
    const perchTick = async () => {
      if (cancelled || draggingRef.current) return;
      try {
        const rect = await getActiveWindowRect();
        const mon = await currentMonitor();
        if (!rect || !mon || cancelled) return;
        const scale = mon.scaleFactor || 1;
        const monX = mon.position.x / scale;
        const monY = mon.position.y / scale;
        const screenW = mon.size.width / scale;
        const screenH = mon.size.height / scale;
        const top = rect.top / scale;
        const left = rect.left / scale;
        const winW = rect.width / scale;
        // Clamp inside current monitor & away from top-right close/min buttons
        const targetX = Math.max(
          monX + 12,
          Math.min(monX + screenW - 252, left + Math.min(Math.max(40, winW * 0.25), Math.max(40, winW - 320))),
        );
        const targetY = Math.max(monY + 12, Math.min(monY + screenH - 330, top - 300));
        posRef.current.x = targetX;
        posRef.current.y = targetY;
        setIsWalking(false);
        await getCurrentWindow().setPosition(new LogicalPosition(Math.round(targetX), Math.round(targetY)));
      } catch {
        // ignore
      }
    };
    void perchTick();
    const id = window.setInterval(() => void perchTick(), 1000);
    return () => {
      cancelled = true;
      window.clearInterval(id);
    };
  }, [perching, isSleeping]);

  useEffect(() => {
    if (!radialMenu) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setRadialMenu(null);
    };
    const onClick = () => setRadialMenu(null);
    window.addEventListener("keydown", onKey);
    window.addEventListener("pointerdown", onClick);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("pointerdown", onClick);
    };
  }, [radialMenu]);

  useEffect(() => {
    onMotionChange?.({
      walking: isWalking,
      facing,
      sleeping: isSleeping,
      speed: isWalking ? 1 : 0,
    });
  }, [isWalking, facing, isSleeping, onMotionChange]);

  useEffect(() => {
    return () => {
      onMotionChange?.({ walking: false, facing: "right", sleeping: false, speed: 0 });
    };
  }, [onMotionChange]);

  // Autonomous sideways roaming loop along the screen
  useEffect(() => {
    if (!roaming || perching || isSleeping || hovered || chatOpen || actionsOpen || listening || speaking || isStreaming) {
      setIsWalking(false);
      return;
    }

    let cancelled = false;
    let pausedUntil = 0;
    let lastTickMs = Date.now();

    const tick = async () => {
      if (cancelled || draggingRef.current) {
        lastTickMs = Date.now();
        return;
      }
      const now = Date.now();
      const dtSec = Math.min(0.1, Math.max(0.008, (now - lastTickMs) / 1000));
      lastTickMs = now;
      if (now < pausedUntil) {
        setIsWalking(false);
        return;
      }

      try {
        const win = getCurrentWindow();
        const mon = await currentMonitor();
        if (!mon) return;
        const scale = mon.scaleFactor || 1;
        const screenW = mon.size.width / scale;
        const screenH = mon.size.height / scale;

        let { x, y, vx } = posRef.current;
        // Scale velocity to dt so window travel matches real leg stride (~40 px/s per unit vx)
        x += vx * dtSec * 20;
        if (x <= 12) {
          x = 12;
          vx = Math.abs(vx);
        } else if (x >= screenW - 252) {
          x = screenW - 252;
          vx = -Math.abs(vx);
        }

        setFacing(vx < 0 ? "left" : "right");
        setIsWalking(true);

        y = Math.max(20, Math.min(screenH - 330, y));
        posRef.current = { x, y, vx };
        await win.setPosition(new LogicalPosition(Math.round(x), Math.round(y)));

        // Occasionally pause & interact with a desktop icon
        if (Math.random() < 0.005) {
          pausedUntil = now + 5000;
          setIsWalking(false);
          if (desktopItems.length > 0) {
            const pick = desktopItems[Math.floor(Math.random() * desktopItems.length)];
            setSpottedItem(pick);
            showBubble(`I spotted "${pick.name}" on your desktop!`, 5000);
          }
        }
      } catch {
        // ignore window move errors
      }
    };

    const id = window.setInterval(() => {
      void tick();
    }, 28);

    return () => {
      cancelled = true;
      setIsWalking(false);
      window.clearInterval(id);
    };
  }, [roaming, perching, isSleeping, hovered, chatOpen, actionsOpen, listening, speaking, isStreaming, desktopItems]);

  const handlePointerDown = (e: ReactPointerEvent<HTMLDivElement>) => {
    if ((e.target as HTMLElement).closest("[data-pet-ui='true']")) return;
    draggingRef.current = true;
    dragStartRef.current = { x: e.clientX, y: e.clientY, moved: false };
  };

  const handlePointerMove = (e: ReactPointerEvent<HTMLDivElement>) => {
    if (!draggingRef.current || dragStartRef.current.moved) return;
    const dx = e.clientX - dragStartRef.current.x;
    const dy = e.clientY - dragStartRef.current.y;
    if (Math.hypot(dx, dy) > 6) {
      dragStartRef.current.moved = true;
      void getCurrentWindow()
        .startDragging()
        .finally(async () => {
          draggingRef.current = false;
          try {
            const win = getCurrentWindow();
            const pos = await win.outerPosition();
            const mon = await currentMonitor();
            const scale = mon?.scaleFactor ?? 1;
            posRef.current.x = pos.x / scale;
            posRef.current.y = pos.y / scale;
          } catch {
            // ignore
          }
        });
    }
  };

  const handlePointerUp = (e: ReactPointerEvent<HTMLDivElement>) => {
    if (!draggingRef.current) return;
    const wasMoved = dragStartRef.current.moved;
    draggingRef.current = false;
    if (wasMoved || (e.target as HTMLElement).closest("[data-pet-ui='true']")) return;

    // Human-like touch interaction based on tap height
    const rect = e.currentTarget.getBoundingClientRect();
    const relY = rect.height > 0 ? (e.clientY - rect.top) / rect.height : 0.5;
    const reaction = getTouchReaction(relY);
    setActiveAction("idle");
    setSpottedItem(null);
    onExpressionChange?.(reaction.expression);
    showBubble(reaction.line, 4000);
  };

  const triggerAction = (action: CompanionAction) => {
    setActiveAction(action.id);
    setActionsOpen(false);
    setSpottedItem(null);
    onExpressionChange?.(action.expression);
    showBubble(action.line, action.id === "sleep" ? 0 : 4000);
  };

  const triggerInteract = () => {
    if (desktopItems.length > 0) {
      const pick = desktopItems[Math.floor(Math.random() * desktopItems.length)];
      setSpottedItem(pick);
      showBubble(`Want me to open "${pick.name}"?`, 6000);
    } else {
      setSpottedItem(null);
      showBubble("Roaming your desktop!", 3000);
    }
  };

  const activeText = caption || bubbleText;

  return (
    <div
      onMouseEnter={() => setHovered(true)}
      onMouseLeave={() => setHovered(false)}
      onContextMenu={(e) => {
        e.preventDefault();
        setRadialMenu({
          x: Math.max(60, Math.min(window.innerWidth - 60, e.clientX)),
          y: Math.max(60, Math.min(window.innerHeight - 60, e.clientY)),
        });
      }}
      onPointerDownCapture={handlePointerDown}
      onPointerMoveCapture={handlePointerMove}
      onPointerUpCapture={handlePointerUp}
      className="relative h-screen w-screen overflow-hidden select-none"
      style={{ background: "transparent" }}
    >
      <div className="relative h-full w-full">
        {isSleeping && (
          <div className="pointer-events-none absolute right-6 top-6 z-20 flex flex-col items-end gap-0.5 text-xs font-semibold text-accent-600/80 animate-pulse">
            <span className="text-sm">Z</span>
            <span className="mr-2 text-xs">z</span>
            <span className="mr-4 text-[10px]">z</span>
          </div>
        )}
        <div className={`h-full w-full ${isSleeping ? "freeroam-sleep" : ""}`}>
          {avatarComponent}
        </div>
      </div>

      {(listening || speaking || isStreaming || isSleeping) && (
        <div className="pointer-events-none absolute right-2 top-2 z-20">
          <Pill
            tone={listening ? "peach" : isStreaming ? "honey" : "accent"}
            dot
            pulse={!isSleeping}
            className="bg-surface-2/95 shadow-soft"
          >
            {listening ? "Listening" : isStreaming ? "Thinking" : isSleeping ? "Zzz..." : "Speaking"}
          </Pill>
        </div>
      )}

      {activeText && (
        <div
          data-pet-ui="true"
          className="absolute bottom-14 left-2 right-2 z-20 rounded-card bg-surface-2/95 px-3 py-2 text-xs text-ink shadow-float"
        >
          <p className="leading-snug">{activeText}</p>
          {spottedItem && !caption && (
            <div className="mt-1.5 flex gap-1.5">
              <Button
                size="sm"
                variant="primary"
                onClick={() => {
                  void openDesktopItem(spottedItem.path);
                  showBubble(`Opened ${spottedItem.name}!`, 3000);
                  setSpottedItem(null);
                }}
              >
                Open
              </Button>
              <Button
                size="sm"
                variant="ghost"
                onClick={() => {
                  setBubbleText(null);
                  setSpottedItem(null);
                }}
              >
                Dismiss
              </Button>
            </div>
          )}
        </div>
      )}

      {actionsOpen && (
        <div
          data-pet-ui="true"
          className="absolute bottom-12 left-2 right-2 z-30 flex flex-wrap justify-center gap-1 rounded-card bg-surface-2/95 p-1.5 shadow-float"
        >
          {COMPANION_ACTIONS.map((action) => (
            <button
              key={action.id}
              type="button"
              onClick={() => triggerAction(action)}
              className={`rounded-full px-2 py-1 text-[11px] font-medium transition-colors ${
                activeAction === action.id
                  ? "bg-accent-100 text-accent-700"
                  : "bg-well text-ink-2 hover:bg-well-2"
              }`}
            >
              {action.emoji} {action.label}
            </button>
          ))}
        </div>
      )}

      {chatOpen && (
        <div
          data-pet-ui="true"
          onKeyDown={(e) => {
            if (e.key === "Escape") setChatOpen(false);
          }}
          className="absolute bottom-12 left-2 right-2 z-30"
        >
          <ChatComposer
            compact
            autoFocus
            value={input}
            onChange={setInput}
            isStreaming={isStreaming}
            placeholder={`Ask ${characterName}...`}
            voice={{ isRecording: listening, onToggle: onMicToggle }}
            onSend={(text) => {
              onSend(text);
              setChatOpen(false);
            }}
          />
        </div>
      )}

      {radialMenu && (
        <div
          data-pet-ui="true"
          onPointerDown={(e) => e.stopPropagation()}
          className="fixed z-50"
          style={{ left: radialMenu.x, top: radialMenu.y }}
        >
          {[
            { label: "Chat", angle: -90, onClick: () => { setChatOpen(true); setActionsOpen(false); } },
            { label: "Headpat", angle: -30, onClick: () => { onExpressionChange?.("happy"); showBubble("Ehehe~ thanks for the headpat!", 3000); } },
            { label: isSleeping ? "Wake" : "Sleep", angle: 30, onClick: () => triggerAction(COMPANION_ACTIONS[isSleeping ? 0 : 1]) },
            { label: perching ? "Unperch" : "Perch", angle: 90, onClick: () => setPerching((p) => !p) },
            { label: roaming ? "Pause" : "Walk", angle: 150, onClick: () => setRoaming((r) => !r) },
            { label: "Stage", angle: 210, onClick: () => void expand() },
          ].map((item) => {
            const rad = (item.angle * Math.PI) / 180;
            const r = 54;
            return (
              <button
                key={item.label}
                type="button"
                onClick={() => {
                  item.onClick();
                  setRadialMenu(null);
                }}
                style={{
                  transform: `translate(-50%, -50%) translate(${Math.round(Math.cos(rad) * r)}px, ${Math.round(Math.sin(rad) * r)}px)`,
                }}
                className="absolute rounded-full border border-line bg-surface-2/95 px-2.5 py-1 text-[10px] font-semibold text-ink shadow-float backdrop-blur-md transition hover:bg-accent-100 hover:text-accent-700"
              >
                {item.label}
              </button>
            );
          })}
        </div>
      )}

      <div
        data-pet-ui="true"
        className={`absolute bottom-2 left-1 right-1 z-20 flex items-center justify-center gap-0.5 rounded-full bg-surface-2/90 px-1.5 py-1 shadow-soft transition-opacity ${
          hovered || chatOpen || actionsOpen ? "opacity-100" : "opacity-0 pointer-events-none"
        }`}
      >
        <Button size="sm" variant="ghost" onClick={() => setRoaming((r) => !r)}>
          {roaming ? "Pause" : "Walk"}
        </Button>
        <Button
          size="sm"
          variant={actionsOpen ? "primary" : "ghost"}
          onClick={() => {
            setActionsOpen((o) => !o);
            setChatOpen(false);
          }}
        >
          Mood
        </Button>
        <Button size="sm" variant="ghost" onClick={triggerInteract}>
          Icons
        </Button>
        <Button size="sm" variant="ghost" onClick={() => triggerAction(COMPANION_ACTIONS[isSleeping ? 0 : 1])}>
          {isSleeping ? "Wake" : "Sleep"}
        </Button>
        <Button
          size="sm"
          variant={chatOpen ? "primary" : "ghost"}
          onClick={() => {
            setChatOpen((o) => !o);
            setActionsOpen(false);
          }}
        >
          Chat
        </Button>
        <Button size="sm" variant={listening ? "primary" : "ghost"} onClick={onMicToggle}>
          Mic
        </Button>
        <IconButton label="Back to main window" size="sm" variant="ghost" onClick={() => void expand()}>
          <ExpandIcon className="h-3.5 w-3.5" />
        </IconButton>
      </div>
    </div>
  );
}
