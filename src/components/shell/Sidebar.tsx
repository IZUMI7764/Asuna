import { isMobilePlatform } from "../../lib/platform";
import {
  AsciiAccent,
  ChatIcon,
  CropIcon,
  IconButton,
  MeuxeMark,
  MiniIcon,
  PeopleIcon,
  SettingsIcon,
} from "../ui";

export function Sidebar({
  historyOpen,
  onHistoryToggle,
  onMini,
  onFreeroam,
  alwaysOnTop,
  onToggleAlwaysOnTop,
  onSettings,
  settingsOpen,
  onCharacters,
  charSelectOpen,
  framing,
  onFramingChange,
}: {
  historyOpen: boolean;
  onHistoryToggle: () => void;
  onMini: () => void;
  onFreeroam?: () => void;
  alwaysOnTop?: boolean;
  onToggleAlwaysOnTop?: () => void;
  onSettings: () => void;
  settingsOpen: boolean;
  onCharacters: () => void;
  charSelectOpen: boolean;
  framing: "full" | "half";
  onFramingChange: (framing: "full" | "half") => void;
}) {
  const mobile = isMobilePlatform();

  return (
    <nav className="flex w-12 shrink-0 flex-col items-center py-2 pt-[max(0.5rem,env(safe-area-inset-top))] pb-[max(0.5rem,env(safe-area-inset-bottom))] sm:w-16">
      <MeuxeMark bare className="mb-2 h-9 w-9 sm:h-10 sm:w-10" />

      <div className="flex flex-col items-center gap-1">
        <IconButton
          label="Conversation"
          variant="ghost"
          size="md"
          active={historyOpen}
          onClick={onHistoryToggle}
        >
          <ChatIcon />
        </IconButton>
        <IconButton
          label="Companions"
          variant="ghost"
          size="md"
          active={charSelectOpen}
          onClick={onCharacters}
        >
          <PeopleIcon />
        </IconButton>
        {!mobile && (
          <IconButton label="Mini mode" variant="ghost" size="md" onClick={onMini}>
            <MiniIcon />
          </IconButton>
        )}
        {!mobile && onFreeroam && (
          <IconButton label="Free-roam pet mode" variant="ghost" size="md" onClick={onFreeroam}>
            <svg viewBox="0 0 24 24" className="h-5 w-5" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round">
              <circle cx="12" cy="5" r="2.2" />
              <path d="M9 21l2-7 3 2 2 5M7 13l4-4 3 2 3-2" />
            </svg>
          </IconButton>
        )}
        {!mobile && onToggleAlwaysOnTop && (
          <IconButton
            label={alwaysOnTop ? "Always on top: ON" : "Always on top: OFF"}
            variant="ghost"
            size="md"
            active={alwaysOnTop}
            onClick={onToggleAlwaysOnTop}
          >
            <svg viewBox="0 0 24 24" className="h-5 w-5" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round">
              <path d="M12 17v5M9 3h6l-1 7 3 3v2H7v-2l3-3-1-7z" />
            </svg>
          </IconButton>
        )}
      </div>

      <div className="flex min-h-0 flex-1 flex-col items-center justify-center py-3">
        <AsciiAccent rows={10} cols={3} density={0.8} />
      </div>

      <div className="flex flex-col items-center gap-1">
        <IconButton
          label={framing === "full" ? "Half body" : "Full body"}
          variant="ghost"
          size="md"
          active={framing === "half"}
          onClick={() => onFramingChange(framing === "full" ? "half" : "full")}
        >
          <CropIcon />
        </IconButton>
        <IconButton
          label="Settings"
          variant="ghost"
          size="md"
          active={settingsOpen}
          onClick={onSettings}
        >
          <SettingsIcon />
        </IconButton>
      </div>
    </nav>
  );
}
