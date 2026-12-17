import { useEffect, useRef, useState } from "react";
import type { PointerEvent as ReactPointerEvent, ReactNode } from "react";
import { currentMonitor, getCurrentWindow, LogicalPosition } from "@tauri-apps/api/window";
import { listDesktopItems, openDesktopItem, type DesktopItem } from "../api/tauri";
import { useWindow } from "../hooks/useWindow";
import { Button, ExpandIcon, IconButton, Pill } from "./ui";

interface FreeroamPetProps {
  avatarComponent: ReactNode;
  listening: boolean;
  speaking: boolean;
  isStreaming: boolean;
  caption?: string | null;
  onSend: (text: string) => void;
  onMicToggle: () => void;
}

export function FreeroamPet({
  avatarComponent,
  listening,
  speaking,
  isStreaming,
  caption,
  onSend,
  onMicToggle,
}: FreeroamPetProps) {
  const { expand } = useWindow();
  const [roaming, setRoaming] = useState(true);
  const [hovered, setHovered] = useState(false);
  const [chatOpen, setChatOpen] = useState(false);
  const [input, setInput] = useState("");
  const [desktopItems, setDesktopItems] = useState<DesktopItem[]>([]);
  const [spottedItem, setSpottedItem] = useState<DesktopItem | null>(null);
  const [bubbleText, setBubbleText] = useState<string | null>(null);

  const draggingRef = useRef(false);
  const dragStartRef = useRef({ x: 0, y: 0, moved: false });
  const posRef = useRef<{ x: number; y: number; vx: number }>({ x: 400, y: 400, vx: 1.8 });

  useEffect(() => {
    void listDesktopItems()
      .then((items) => setDesktopItems(items))
      .catch(() => {});
  }, []);

  // Initialize window position near bottom-right of current monitor
  useEffect(() => {
    let mounted = true;
    (async () => {
      try {
        const win = getCurrentWindow();
        const pos = await win.outerPosition();
        const mon = await currentMonitor();
        const scale = mon?.scaleFactor ?? 1;
        posRef.current.x = pos.x / scale;
        posRef.current.y = pos.y / scale;
        if (!mounted) return;
      } catch {
        // ignore
      }
    })();
    return () => {
      mounted = false;
    };
  }, []);

  // Autonomous roaming loop along the screen
  useEffect(() => {
    if (!roaming || hovered || chatOpen || listening || speaking || isStreaming) return;

    let cancelled = false;
    let pausedUntil = 0;

    const tick = async () => {
      if (cancelled || draggingRef.current) return;
      const now = Date.now();
      if (now < pausedUntil) return;

      try {
        const win = getCurrentWindow();
        const mon = await currentMonitor();
        if (!mon) return;
        const scale = mon.scaleFactor || 1;
        const screenW = mon.size.width / scale;
        const screenH = mon.size.height / scale;

        let { x, y, vx } = posRef.current;
        x += vx;
        if (x <= 12) {
          x = 12;
          vx = Math.abs(vx);
        } else if (x >= screenW - 252) {
          x = screenW - 252;
          vx = -Math.abs(vx);
        }

        // Keep comfortably near the lower part of the screen unless user dragged elsewhere
        y = Math.max(20, Math.min(screenH - 330, y));
        posRef.current = { x, y, vx };
        await win.setPosition(new LogicalPosition(Math.round(x), Math.round(y)));

        // Occasionally pause & comment on a desktop icon
        if (Math.random() < 0.012) {
          pausedUntil = now + 5000;
          if (desktopItems.length > 0) {
            const pick = desktopItems[Math.floor(Math.random() * desktopItems.length)];
            setSpottedItem(pick);
            setBubbleText(`I spotted "${pick.name}" on your desktop!`);
          }
        }
      } catch {
        // ignore window move errors
      }
    };

    const id = window.setInterval(() => {
      void tick();
    }, 60);

    return () => {
      cancelled = true;
      window.clearInterval(id);
    };
  }, [roaming, hovered, chatOpen, listening, speaking, isStreaming, desktopItems]);

  const handlePointerDown = (e: ReactPointerEvent<HTMLDivElement>) => {
    if ((e.target as HTMLElement).closest("[data-pet-ui='true']")) return;
    draggingRef.current = true;
    dragStartRef.current = { x: e.clientX, y: e.clientY, moved: false };
  };

  const handlePointerMove = (e: ReactPointerEvent<HTMLDivElement>) => {
    if (!draggingRef.current || dragStartRef.current.moved) return;
    const dx = e.clientX - dragStartRef.current.x;
    const dy = e.clientY - dragStartRef.current.y;
    if (Math.hypot(dx, dy) > 5) {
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

  const handlePointerUp = () => {
    draggingRef.current = false;
  };

  const triggerInteract = () => {
    if (desktopItems.length > 0) {
      const pick = desktopItems[Math.floor(Math.random() * desktopItems.length)];
      setSpottedItem(pick);
      setBubbleText(`Want me to open "${pick.name}"?`);
    } else {
      setSpottedItem(null);
      setBubbleText("Roaming your desktop!");
    }
  };

  const submitChat = () => {
    const trimmed = input.trim();
    if (!trimmed) return;
    onSend(trimmed);
    setInput("");
    setChatOpen(false);
  };

  const activeText = caption || bubbleText;

  return (
    <div
      onMouseEnter={() => setHovered(true)}
      onMouseLeave={() => setHovered(false)}
      onPointerDownCapture={handlePointerDown}
      onPointerMoveCapture={handlePointerMove}
      onPointerUpCapture={handlePointerUp}
      className="relative h-screen w-screen overflow-hidden select-none"
      style={{ background: "transparent" }}
    >
      {avatarComponent}

      {(listening || speaking || isStreaming) && (
        <div className="pointer-events-none absolute right-2 top-2 z-20">
          <Pill tone={listening ? "peach" : isStreaming ? "honey" : "accent"} dot pulse className="bg-surface-2/95 shadow-soft">
            {listening ? "Listening" : isStreaming ? "Thinking" : "Speaking"}
          </Pill>
        </div>
      )}

      {activeText && (
        <div
          data-pet-ui="true"
          className="absolute bottom-14 left-2 right-2 z-20 rounded-card bg-surface-2/95 px-3 py-2 text-xs text-ink shadow-float backdrop-blur"
        >
          <p className="leading-snug">{activeText}</p>
          {spottedItem && !caption && (
            <div className="mt-1.5 flex gap-1.5">
              <Button
                size="sm"
                variant="primary"
                onClick={() => {
                  void openDesktopItem(spottedItem.path);
                  setBubbleText(`Opened ${spottedItem.name}!`);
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

      {chatOpen && (
        <div
          data-pet-ui="true"
          className="absolute bottom-12 left-2 right-2 z-30 flex gap-1.5 rounded-card bg-surface-2/95 p-1.5 shadow-float"
        >
          <input
            type="text"
            value={input}
            onChange={(e) => setInput(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") submitChat();
              if (e.key === "Escape") setChatOpen(false);
            }}
            placeholder="Ask Asuna..."
            autoFocus
            className="min-w-0 flex-1 rounded-field bg-well px-2.5 py-1 text-xs text-ink outline-none"
          />
          <Button size="sm" variant="primary" onClick={submitChat}>
            Send
          </Button>
        </div>
      )}

      <div
        data-pet-ui="true"
        className={`absolute bottom-2 left-2 right-2 z-20 flex items-center justify-center gap-1 rounded-full bg-surface-2/90 px-2 py-1 shadow-soft backdrop-blur transition-opacity ${
          hovered || chatOpen ? "opacity-100" : "opacity-0 pointer-events-none"
        }`}
      >
        <Button size="sm" variant="ghost" onClick={() => setRoaming((r) => !r)}>
          {roaming ? "Pause" : "Walk"}
        </Button>
        <Button size="sm" variant="ghost" onClick={triggerInteract}>
          Icons
        </Button>
        <Button size="sm" variant="ghost" onClick={() => setChatOpen((o) => !o)}>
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
