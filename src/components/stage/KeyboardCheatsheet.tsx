import {
  SHORTCUT_MIC,
  SHORTCUT_TEXT,
  SHORTCUT_TOGGLE,
} from "../../hooks/useGlobalShortcuts";

function formatShortcut(raw: string): string {
  return raw.replace("CommandOrControl", "Ctrl").replace(/\+/g, " + ");
}

export function KeyboardCheatsheet({
  open,
  onClose,
}: {
  open: boolean;
  onClose: () => void;
}) {
  if (!open) return null;

  const shortcuts = [
    { keys: formatShortcut(SHORTCUT_TEXT), desc: "Focus chat / summon composer" },
    { keys: formatShortcut(SHORTCUT_TOGGLE), desc: "Toggle mini mode" },
    { keys: formatShortcut(SHORTCUT_MIC), desc: "Toggle voice mic" },
    { keys: "Ctrl + /  or  ?", desc: "Show this cheatsheet" },
    { keys: "Esc", desc: "Close overlay / blur input" },
  ];

  return (
    <div
      onClick={onClose}
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/25 p-4"
    >
      <div
        onClick={(e) => e.stopPropagation()}
        className="w-full max-w-sm rounded-card bg-surface-2 p-5 shadow-float"
      >
        <div className="mb-3 flex items-center justify-between">
          <h3 className="text-sm font-semibold text-ink">Keyboard Shortcuts</h3>
          <button
            type="button"
            onClick={onClose}
            className="rounded-full bg-well px-2 py-0.5 text-xs text-ink-2 hover:bg-well-2"
          >
            Esc
          </button>
        </div>
        <div className="space-y-2">
          {shortcuts.map((s) => (
            <div key={s.keys} className="flex items-center justify-between text-xs">
              <span className="text-ink-2">{s.desc}</span>
              <kbd className="rounded bg-well px-2 py-0.5 font-mono text-[11px] font-medium text-ink">
                {s.keys}
              </kbd>
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}
