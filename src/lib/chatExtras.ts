export interface PinnedMessage {
  id: string;
  speaker: string;
  text: string;
  timestamp?: string;
}

export interface ReplyTarget {
  id: string;
  speaker: string;
  preview: string;
}

const PINNED_KEY = "asuna.pinned_moments.v1";
const REACTIONS_KEY = "asuna.msg_reactions.v1";
const REPLY_PREFIX_RE = /^\[Replying to "([^"]{1,160})"\]\s*/;

export const QUICK_REACTIONS = ["❤️", "😂", "😳", "🔨", "✨", "🔥"] as const;

export function formatReplyMessage(reply: ReplyTarget | null, text: string): string {
  if (!reply) return text;
  const clean = reply.preview.replace(/"/g, "'").replace(/\s+/g, " ").trim().slice(0, 120);
  if (!clean) return text;
  return `[Replying to "${clean}"] ${text}`;
}

export function parseReplyMessage(raw: string): { quote: string | null; body: string } {
  const m = REPLY_PREFIX_RE.exec(raw);
  if (!m) return { quote: null, body: raw };
  return { quote: m[1], body: raw.slice(m[0].length) };
}

export function loadPinnedMessages(characterId: string): PinnedMessage[] {
  try {
    const all = JSON.parse(localStorage.getItem(PINNED_KEY) || "{}") as Record<string, PinnedMessage[]>;
    return Array.isArray(all[characterId]) ? all[characterId] : [];
  } catch {
    return [];
  }
}

export function togglePinnedMessage(characterId: string, item: PinnedMessage): PinnedMessage[] {
  try {
    const all = JSON.parse(localStorage.getItem(PINNED_KEY) || "{}") as Record<string, PinnedMessage[]>;
    const cur = Array.isArray(all[characterId]) ? all[characterId] : [];
    const exists = cur.some((p) => p.id === item.id);
    const next = exists ? cur.filter((p) => p.id !== item.id) : [item, ...cur].slice(0, 50);
    all[characterId] = next;
    localStorage.setItem(PINNED_KEY, JSON.stringify(all));
    window.dispatchEvent(new CustomEvent("asuna:pinned-change", { detail: { characterId } }));
    return next;
  } catch {
    return [];
  }
}

export function unpinMessage(characterId: string, id: string): PinnedMessage[] {
  try {
    const all = JSON.parse(localStorage.getItem(PINNED_KEY) || "{}") as Record<string, PinnedMessage[]>;
    const cur = Array.isArray(all[characterId]) ? all[characterId] : [];
    const next = cur.filter((p) => p.id !== id);
    all[characterId] = next;
    localStorage.setItem(PINNED_KEY, JSON.stringify(all));
    window.dispatchEvent(new CustomEvent("asuna:pinned-change", { detail: { characterId } }));
    return next;
  } catch {
    return [];
  }
}

export function loadReactionsMap(): Record<string, string[]> {
  try {
    const parsed = JSON.parse(localStorage.getItem(REACTIONS_KEY) || "{}");
    return parsed && typeof parsed === "object" ? (parsed as Record<string, string[]>) : {};
  } catch {
    return {};
  }
}

export function toggleMessageReaction(msgId: string, emoji: string): Record<string, string[]> {
  const map = loadReactionsMap();
  const cur = Array.isArray(map[msgId]) ? map[msgId] : [];
  const next = cur.includes(emoji) ? cur.filter((e) => e !== emoji) : [...cur, emoji];
  if (next.length === 0) {
    delete map[msgId];
  } else {
    map[msgId] = next;
  }
  try {
    localStorage.setItem(REACTIONS_KEY, JSON.stringify(map));
  } catch {
    // ignore storage errors
  }
  return map;
}
