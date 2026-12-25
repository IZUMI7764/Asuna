import { useState, type ReactNode } from "react";
import { CloseIcon, IconButton } from "../ui";

export function HistoryDrawer({
  open,
  onClose,
  title,
  bondContent,
  children,
}: {
  open: boolean;
  onClose: () => void;
  title: string;
  bondContent?: ReactNode;
  children: ReactNode;
}) {
  const [tab, setTab] = useState<"chat" | "bond">("chat");

  if (!open) return null;

  return (
    <aside className="squircle fixed inset-0 z-40 flex w-full shrink-0 flex-col overflow-hidden bg-surface pt-[env(safe-area-inset-top)] pb-[env(safe-area-inset-bottom)] shadow-soft animate-rise-in sm:static sm:z-auto sm:w-[380px] sm:rounded-panel sm:p-0">
      <div className="flex items-center justify-between gap-2 px-5 pt-4 pb-3">
        {bondContent ? (
          <div className="flex items-center gap-1 rounded-full bg-well p-0.5">
            <button
              type="button"
              onClick={() => setTab("chat")}
              className={`rounded-full px-3 py-1 text-xs font-semibold transition-colors ${
                tab === "chat"
                  ? "bg-surface-2 text-ink shadow-soft"
                  : "text-ink-3 hover:text-ink"
              }`}
            >
              Chat
            </button>
            <button
              type="button"
              onClick={() => setTab("bond")}
              className={`rounded-full px-3 py-1 text-xs font-semibold transition-colors ${
                tab === "bond"
                  ? "bg-surface-2 text-ink shadow-soft"
                  : "text-ink-3 hover:text-ink"
              }`}
            >
              Bond
            </button>
          </div>
        ) : (
          <span className="text-sm font-semibold text-ink">{title}</span>
        )}
        <IconButton label="Close" size="sm" onClick={onClose}>
          <CloseIcon className="h-4 w-4" />
        </IconButton>
      </div>
      <div className="flex min-h-0 flex-1 flex-col overflow-hidden">
        {bondContent && tab === "bond" ? bondContent : children}
      </div>
    </aside>
  );
}
