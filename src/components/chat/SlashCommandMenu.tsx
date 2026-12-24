export interface SlashCommandDef {
  id: "mini" | "pet" | "focus" | "mood" | "studio" | "bond" | "clear" | "play";
  cmd: string;
  label: string;
  desc: string;
  hasArg?: boolean;
}

export const SLASH_COMMANDS: SlashCommandDef[] = [
  { id: "mini", cmd: "/mini", label: "Mini mode", desc: "Toggle floating compact widget" },
  { id: "pet", cmd: "/pet", label: "Pet mode", desc: "Toggle freeroam desktop pet" },
  { id: "focus", cmd: "/focus", label: "Focus sprint", desc: "Start a 25m focus session" },
  { id: "mood", cmd: "/mood", label: "Vibe / mood", desc: "Open quick modes & outfit popover" },
  { id: "studio", cmd: "/studio", label: "Live2D Studio", desc: "Open Live2D motions & expressions" },
  { id: "bond", cmd: "/bond", label: "Bond panel", desc: "Open memories & pinned favorites" },
  { id: "clear", cmd: "/clear", label: "Clear chat", desc: "Clear current conversation" },
  { id: "play", cmd: "/play", label: "Play song", desc: "Ask Asuna to play a track", hasArg: true },
];

export function filterSlashCommands(input: string): SlashCommandDef[] {
  if (!input.startsWith("/") || input.includes("\n")) return [];
  const lower = input.toLowerCase();
  if (lower.startsWith("/play ")) return [];
  if (input.includes(" ")) return [];
  return SLASH_COMMANDS.filter((c) => c.cmd.startsWith(lower));
}

export function SlashCommandMenu({
  items,
  activeIndex,
  onSelect,
}: {
  items: SlashCommandDef[];
  activeIndex: number;
  onSelect: (cmd: SlashCommandDef) => void;
}) {
  if (items.length === 0) return null;
  return (
    <div
      role="listbox"
      aria-label="Slash commands"
      className="mb-1.5 overflow-hidden rounded-2xl border border-line bg-surface-2/95 p-1 shadow-float backdrop-blur-md"
    >
      {items.map((item, idx) => {
        const active = idx === activeIndex;
        return (
          <button
            key={item.id}
            type="button"
            role="option"
            aria-selected={active}
            onMouseDown={(e) => {
              e.preventDefault();
              onSelect(item);
            }}
            className={`flex w-full items-center justify-between gap-3 rounded-xl px-3 py-1.5 text-left text-xs transition-colors ${
              active ? "bg-accent-100 text-accent-700" : "text-ink hover:bg-well"
            }`}
          >
            <span className="flex items-center gap-2">
              <code className="font-mono font-semibold">{item.cmd}</code>
              <span className="text-ink-2">{item.label}</span>
            </span>
            <span className="truncate text-[11px] text-ink-3">{item.desc}</span>
          </button>
        );
      })}
    </div>
  );
}
