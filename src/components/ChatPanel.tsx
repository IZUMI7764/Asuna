import { useState, useRef, useEffect, memo, useMemo, useCallback } from "react";
import type { ChatTimelineItem } from "../types";
import { openExternalUrl } from "../lib/openExternal";
import {
  CHAT_TIMELINE_WINDOW,
  shouldShowEarlierControl,
  sliceWindow,
} from "../lib/chatTimelineWindow";
import { ToolCallBubble } from "./ToolCallBubble";
import { ChatComposer } from "./chat/ChatComposer";
import { RichChatContent } from "./chat/RichChatContent";
import { relativeTime } from "../lib/relativeTime";
import { deriveThinkingLabel } from "../lib/thinkingStatus";
import {
  QUICK_REACTIONS,
  loadPinnedMessages,
  loadReactionsMap,
  parseReplyMessage,
  toggleMessageReaction,
  togglePinnedMessage,
  type ReplyTarget,
} from "../lib/chatExtras";
import {
  AsciiAccent,
  Button,
  Dots,
  Mascot,
  Pill,
} from "./ui";

interface Props {
  timeline: ChatTimelineItem[];
  loading: boolean;
  streamingText: string;
  characterName: string;
  characterId?: string;
  onSend: (text: string) => void;
  onTypingChange: (isTyping: boolean) => void;
  listening: boolean;
  onMicToggle: () => void;
  onToolConfirm?: (permissionId: string, approved: boolean) => void;
  onCancel?: () => void;
  onReplayVoice?: (text: string, expression?: string) => void;
  onSlashAction?: (id: import("./chat/SlashCommandMenu").SlashCommandDef["id"], arg?: string) => void;
  inputRef?: React.RefObject<HTMLTextAreaElement | null>;
  /** Timeline only: for sidebar layout with external input bar */
  hideInput?: boolean;
  appearance?: "light" | "dark";
  showSearch?: boolean;
}

// Markdown component config: shared between messages and streaming
const ALLOWED_LINK_PROTOCOLS = /^(https?:|mailto:)/i;

function SafeMarkdownLink({
  href,
  children,
}: {
  href?: string;
  children?: React.ReactNode;
}) {
  const safeHref = href?.trim() ?? "";
  const isAllowed = ALLOWED_LINK_PROTOCOLS.test(safeHref);

  if (!isAllowed) {
    return <span>{children}</span>;
  }

  return (
    <a
      href={safeHref}
      className="text-accent-600 underline decoration-accent-300 underline-offset-2 hover:text-accent-700"
      onClick={(event) => {
        event.preventDefault();
        void openExternalUrl(safeHref);
      }}
    >
      {children}
    </a>
  );
}

const markdownComponents = {
  p: ({ children }: { children?: React.ReactNode }) => (
    <p className="mb-2 last:mb-0 leading-relaxed">{children}</p>
  ),
  strong: ({ children }: { children?: React.ReactNode }) => (
    <strong className="font-semibold text-ink">{children}</strong>
  ),
  em: ({ children }: { children?: React.ReactNode }) => (
    <em className="text-ink-2">{children}</em>
  ),
  ul: ({ children }: { children?: React.ReactNode }) => (
    <ul className="list-disc list-inside mb-2 space-y-1 text-ink">{children}</ul>
  ),
  ol: ({ children }: { children?: React.ReactNode }) => (
    <ol className="list-decimal list-inside mb-2 space-y-1 text-ink">{children}</ol>
  ),
  li: ({ children }: { children?: React.ReactNode }) => (
    <li className="leading-relaxed">{children}</li>
  ),
  code: ({ children, className }: { children?: React.ReactNode; className?: string }) => {
    const isBlock = className?.includes("language-");
    if (isBlock) {
      return (
        <div className="my-2 overflow-hidden rounded-card bg-well">
          <div className="px-4 py-1 font-mono text-[10px] text-ink-4">
            {className?.replace("language-", "") || "code"}
          </div>
          <pre className="overflow-x-auto px-4 pb-3 font-mono text-[13px] leading-relaxed text-ink-2">
            <code>{children}</code>
          </pre>
        </div>
      );
    }
    return (
      <code className="rounded-[6px] bg-well px-1.5 py-0.5 font-mono text-[13px] text-ink-2">
        {children}
      </code>
    );
  },
  pre: ({ children }: { children?: React.ReactNode }) => <>{children}</>,
  blockquote: ({ children }: { children?: React.ReactNode }) => (
    <blockquote className="border-l-2 border-accent-200 pl-3 my-2 text-ink-2 italic">
      {children}
    </blockquote>
  ),
  a: SafeMarkdownLink,
  h1: ({ children }: { children?: React.ReactNode }) => (
    <h1 className="text-lg font-bold text-ink mb-2 mt-3 first:mt-0">{children}</h1>
  ),
  h2: ({ children }: { children?: React.ReactNode }) => (
    <h2 className="text-base font-bold text-ink mb-1.5 mt-2.5 first:mt-0">{children}</h2>
  ),
  h3: ({ children }: { children?: React.ReactNode }) => (
    <h3 className="text-sm font-bold text-ink mb-1 mt-2 first:mt-0">{children}</h3>
  ),
  hr: () => <hr className="my-3 border-line" />,
  table: ({ children }: { children?: React.ReactNode }) => (
    <div className="overflow-x-auto my-2">
      <table className="min-w-full text-[13px]">{children}</table>
    </div>
  ),
  th: ({ children }: { children?: React.ReactNode }) => (
    <th className="bg-well px-3 py-1.5 text-left font-semibold text-ink-2 border-b border-line">
      {children}
    </th>
  ),
  td: ({ children }: { children?: React.ReactNode }) => (
    <td className="px-3 py-1.5 border-b border-line text-ink-2">{children}</td>
  ),
};

const MarkdownContent = memo(({ content }: { content: string }) => (
  <RichChatContent content={content} markdownComponents={markdownComponents} />
));

// ⚡ Bolt: Destructuring props to primitives ensures React.memo's shallow comparison
// works properly. Previously, passing a newly created `msg` object on every render
// defeated memoization, causing O(N) re-renders of the chat history on every token.
const MessageBubble = memo(function MessageBubble({
  id,
  role,
  text,
  expression,
  timestamp,
  characterName,
  sameSenderPrev,
  sameSenderNext,
  reactions,
  pinned,
  onCopy,
  onReply,
  onPin,
  onToggleReaction,
  onRegenerate,
  onReplayVoice,
}: {
  id: string;
  role: "user" | "assistant";
  text: string;
  expression?: string;
  timestamp?: string;
  characterName: string;
  dark?: boolean;
  sameSenderPrev?: boolean;
  sameSenderNext?: boolean;
  reactions?: string[];
  pinned?: boolean;
  onCopy?: (text: string) => void;
  onReply?: (target: ReplyTarget) => void;
  onPin?: (id: string, speaker: string, text: string, timestamp?: string) => void;
  onToggleReaction?: (id: string, emoji: string) => void;
  onRegenerate?: () => void;
  onReplayVoice?: (text: string, expression?: string) => void;
}) {
  const isUser = role === "user";
  const [copied, setCopied] = useState(false);
  const { quote, body } = parseReplyMessage(text);
  const speaker = isUser ? "You" : characterName;

  const handleCopy = () => {
    void navigator.clipboard?.writeText(body);
    onCopy?.(body);
    setCopied(true);
    window.setTimeout(() => setCopied(false), 1500);
  };

  const cornerCls = isUser
    ? `${sameSenderPrev ? "rounded-tr-md" : "rounded-tr-[10px]"} ${sameSenderNext ? "rounded-br-md" : ""}`
    : `${sameSenderPrev ? "rounded-tl-md" : "rounded-tl-[10px]"} ${sameSenderNext ? "rounded-bl-md" : ""}`;

  return (
    <div
      className={`group flex flex-col ${isUser ? "items-end" : "items-start"} ${sameSenderPrev ? "!mt-1" : ""} animate-in fade-in slide-in-from-bottom-1 duration-200`}
    >
      <div
        className={`relative max-w-[88%] rounded-card px-4 py-3 ${cornerCls} ${
          isUser
            ? "bg-peach-100 text-ink"
            : "bg-surface-2 shadow-soft text-ink"
        }`}
      >
        {!isUser && !sameSenderPrev && (
          <div className="mb-1.5 flex items-center gap-2">
            <span className="text-[12px] font-semibold text-ink-3">
              {characterName}
            </span>
            {expression && expression !== "neutral" && (
              <Pill size="xs">{expression}</Pill>
            )}
          </div>
        )}
        {quote && (
          <div className="mb-1.5 border-l-2 border-accent-300 bg-well/60 px-2.5 py-1 text-[11px] italic text-ink-2 rounded-r-md">
            {quote}
          </div>
        )}
        <div className="text-[14px] leading-relaxed break-words">
          {isUser ? (
            <p>{body}</p>
          ) : (
            <MarkdownContent content={body} />
          )}
        </div>
        {onToggleReaction && (
          <div
            className={`pointer-events-none absolute -top-3 z-10 flex items-center gap-0.5 rounded-full bg-surface-2 px-1 py-0.5 opacity-0 shadow-pop transition-opacity group-hover:pointer-events-auto group-hover:opacity-100 ${
              isUser ? "right-2" : "left-2"
            }`}
          >
            {QUICK_REACTIONS.map((emoji) => (
              <button
                key={emoji}
                type="button"
                onClick={() => onToggleReaction(id, emoji)}
                className="rounded-full px-1 text-xs leading-5 transition-transform hover:scale-125"
                aria-label={`React ${emoji}`}
              >
                {emoji}
              </button>
            ))}
          </div>
        )}
      </div>
      {reactions && reactions.length > 0 && (
        <div className={`mt-1 flex flex-wrap gap-1 px-1 ${isUser ? "justify-end" : "justify-start"}`}>
          {reactions.map((emoji) => (
            <button
              key={emoji}
              type="button"
              onClick={() => onToggleReaction?.(id, emoji)}
              className="rounded-full bg-accent-50 px-1.5 py-0.5 text-[11px] leading-none shadow-soft transition hover:bg-accent-100"
            >
              {emoji}
            </button>
          ))}
        </div>
      )}
      <div
        className={`mt-1 flex items-center gap-2 px-1 text-[11px] text-ink-3 opacity-0 transition-opacity group-hover:opacity-100 ${
          isUser ? "justify-end" : "justify-start"
        }`}
      >
        {timestamp && <span>{relativeTime(timestamp)}</span>}
        {onReply && (
          <button
            type="button"
            onClick={() => onReply({ id, speaker, preview: body.slice(0, 90) })}
            title="Reply"
            className="rounded px-1 py-0.5 transition-colors hover:bg-well hover:text-ink"
          >
            Reply
          </button>
        )}
        {onPin && (
          <button
            type="button"
            onClick={() => onPin(id, speaker, body, timestamp)}
            title={pinned ? "Unpin" : "Pin favorite"}
            className={`rounded px-1 py-0.5 transition-colors hover:bg-well hover:text-ink ${pinned ? "text-accent-600 font-medium" : ""}`}
          >
            {pinned ? "Pinned" : "Pin"}
          </button>
        )}
        <button
          type="button"
          onClick={handleCopy}
          title="Copy message"
          className="rounded px-1 py-0.5 transition-colors hover:bg-well hover:text-ink"
        >
          {copied ? "✓ Copied" : "Copy"}
        </button>
        {!isUser && onReplayVoice && (
          <button
            type="button"
            onClick={() => onReplayVoice(body, expression)}
            title="Replay voice"
            className="rounded px-1 py-0.5 transition-colors hover:bg-well hover:text-ink"
          >
            Play
          </button>
        )}
        {!isUser && onRegenerate && (
          <button
            type="button"
            onClick={onRegenerate}
            title="Regenerate reply"
            className="rounded px-1 py-0.5 transition-colors hover:bg-well hover:text-ink"
          >
            Retry
          </button>
        )}
      </div>
    </div>
  );
});

// Extracted to isolate frequent state updates (text input) from the main chat list.
const ChatInput = memo(function ChatInput({
  isProcessing,
  isStreaming,
  onSend,
  onStop,
  onTypingChange,
  listening,
  onMicToggle,
  inputRef,
  floating = false,
  replyTarget,
  onClearReply,
  onSlashAction,
}: {
  isProcessing: boolean;
  isStreaming?: boolean;
  onSend: (text: string) => void;
  onStop?: () => void;
  onTypingChange: (isTyping: boolean) => void;
  listening: boolean;
  onMicToggle: () => void;
  inputRef: React.RefObject<HTMLTextAreaElement | null>;
  floating?: boolean;
  replyTarget?: ReplyTarget | null;
  onClearReply?: () => void;
  onSlashAction?: (id: import("./chat/SlashCommandMenu").SlashCommandDef["id"], arg?: string) => void;
}) {
  const [input, setInput] = useState("");

  return (
    <div className={floating ? "w-full" : "w-full bg-transparent pb-2 pt-1"}>
      <ChatComposer
        value={input}
        onChange={setInput}
        onSend={onSend}
        onStop={onStop}
        isStreaming={!!isStreaming}
        disabled={isProcessing}
        onTypingChange={onTypingChange}
        inputRef={inputRef}
        replyTarget={replyTarget}
        onClearReply={onClearReply}
        onSlashAction={onSlashAction}
        voice={{ isRecording: listening, onToggle: onMicToggle }}
        placeholder="Say something..."
        className={floating ? "shadow-float" : `shadow-soft ${floating ? "" : "mx-4"}`}
      />
    </div>
  );
});

function timelineItemToBubble(item: ChatTimelineItem) {
  if (item.kind === "tool") return null;
  if (item.kind === "user") {
    return { role: "user" as const, text: item.text, timestamp: item.timestamp };
  }
  return {
    role: "assistant" as const,
    text: item.text,
    expression: item.expression,
    timestamp: item.timestamp,
  };
}

export function ChatPanel({
  timeline,
  loading,
  streamingText,
  characterName,
  characterId = "default",
  onSend,
  onTypingChange,
  listening,
  onMicToggle,
  onToolConfirm,
  onCancel,
  onReplayVoice,
  onSlashAction,
  inputRef: externalInputRef,
  hideInput = false,
  appearance = "light",
  showSearch = false,
}: Props) {
  const dark = appearance === "dark";
  const messagesEndRef = useRef<HTMLDivElement>(null);
  const scrollContainerRef = useRef<HTMLDivElement>(null);
  const internalInputRef = useRef<HTMLTextAreaElement>(null);
  const inputRef = externalInputRef || internalInputRef;
  const scrollRafRef = useRef<number | null>(null);
  const [windowSize, setWindowSize] = useState(CHAT_TIMELINE_WINDOW);
  const [searchQuery, setSearchQuery] = useState("");
  const [showJumpToLatest, setShowJumpToLatest] = useState(false);
  const [hasUnreadBelow, setHasUnreadBelow] = useState(false);
  const [replyTarget, setReplyTarget] = useState<ReplyTarget | null>(null);
  const [reactionsMap, setReactionsMap] = useState<Record<string, string[]>>(() => loadReactionsMap());
  const [pinnedIds, setPinnedIds] = useState<Set<string>>(
    () => new Set(loadPinnedMessages(characterId).map((p) => p.id)),
  );
  const prevLenRef = useRef(timeline.length);

  useEffect(() => {
    const syncPins = () => setPinnedIds(new Set(loadPinnedMessages(characterId).map((p) => p.id)));
    syncPins();
    window.addEventListener("asuna:pinned-change", syncPins);
    return () => window.removeEventListener("asuna:pinned-change", syncPins);
  }, [characterId]);

  const handleToggleReaction = useCallback((id: string, emoji: string) => {
    setReactionsMap(toggleMessageReaction(id, emoji));
  }, []);

  const handlePin = useCallback(
    (id: string, speaker: string, text: string, timestamp?: string) => {
      const next = togglePinnedMessage(characterId, { id, speaker, text, timestamp });
      setPinnedIds(new Set(next.map((p) => p.id)));
    },
    [characterId],
  );

  const isNearBottom = useCallback(() => {
    const el = scrollContainerRef.current;
    if (!el) return true;
    return el.scrollHeight - el.scrollTop - el.clientHeight < 120;
  }, []);

  const handleScroll = useCallback(() => {
    const near = isNearBottom();
    setShowJumpToLatest(!near);
    if (near) setHasUnreadBelow(false);
  }, [isNearBottom]);

  useEffect(() => {
    if (timeline.length > prevLenRef.current && !isNearBottom()) {
      setHasUnreadBelow(true);
    }
    prevLenRef.current = timeline.length;
  }, [timeline.length, isNearBottom]);

  const jumpToLatest = useCallback(() => {
    messagesEndRef.current?.scrollIntoView({ behavior: "smooth" });
    setShowJumpToLatest(false);
    setHasUnreadBelow(false);
  }, []);

  useEffect(() => {
    if (timeline.length === 0) {
      setWindowSize(CHAT_TIMELINE_WINDOW);
    }
  }, [timeline.length]);

  const filteredTimeline = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    if (!q) return timeline;
    return timeline.filter(
      (item) => item.kind !== "tool" && item.text.toLowerCase().includes(q),
    );
  }, [timeline, searchQuery]);

  const { visible: visibleTimeline, hiddenCount } = useMemo(
    () => sliceWindow(filteredTimeline, windowSize),
    [filteredTimeline, windowSize],
  );

  const showEarlier = shouldShowEarlierControl(hiddenCount, filteredTimeline.length, windowSize);

  const handleShowEarlier = useCallback(() => {
    const container = scrollContainerRef.current;
    const previousHeight = container?.scrollHeight ?? 0;
    setWindowSize((current) => current + CHAT_TIMELINE_WINDOW);
    requestAnimationFrame(() => {
      if (!container) return;
      container.scrollTop += container.scrollHeight - previousHeight;
    });
  }, []);

  useEffect(() => {
    if (isNearBottom()) {
      messagesEndRef.current?.scrollIntoView({ behavior: "smooth" });
    }
  }, [timeline, isNearBottom]);

  useEffect(() => {
    if (!streamingText || !isNearBottom()) return;
    if (scrollRafRef.current !== null) {
      cancelAnimationFrame(scrollRafRef.current);
    }
    scrollRafRef.current = requestAnimationFrame(() => {
      scrollRafRef.current = null;
      messagesEndRef.current?.scrollIntoView({ behavior: "instant" });
    });
    return () => {
      if (scrollRafRef.current !== null) {
        cancelAnimationFrame(scrollRafRef.current);
      }
    };
  }, [streamingText, isNearBottom]);

  const isProcessing = loading;

  // ⚡ Bolt: Wrap O(N) array operations on the timeline in useMemo to prevent
  // traversing the entire history on every single streaming text update.
  const { hasRunningTool, thinkingLabel } = useMemo(() => {
    const toolCalls = timeline
      .filter((item): item is Extract<ChatTimelineItem, { kind: "tool" }> => item.kind === "tool")
      .map((item) => item.call);
    const anyTool = toolCalls.length > 0;
    return {
      hasRunningTool: toolCalls.some((call) => call.status === "running"),
      hasAnyTool: anyTool,
      thinkingLabel: deriveThinkingLabel(toolCalls, anyTool),
    };
  }, [timeline]);

  // ⚡ Bolt: Memoize the mapping of the timeline to prevent O(N) React element
  // recreation on every streaming token update.
  const renderedTimeline = useMemo(() => {
    return visibleTimeline.map((item, idx) => {
      if (item.kind === "tool") {
        return (
          <ToolCallBubble key={item.id} call={item.call} onConfirm={onToolConfirm} />
        );
      }

      const bubble = timelineItemToBubble(item);
      if (!bubble) return null;

      const isCloseInTime = (a?: string, b?: string) => {
        if (!a || !b) return true;
        const da = Date.parse(a);
        const db = Date.parse(b);
        return Number.isFinite(da) && Number.isFinite(db) && Math.abs(db - da) < 5 * 60 * 1000;
      };
      const prevItem = idx > 0 ? visibleTimeline[idx - 1] : null;
      const nextItem = idx + 1 < visibleTimeline.length ? visibleTimeline[idx + 1] : null;
      const sameSenderPrev =
        !!prevItem && prevItem.kind === item.kind && isCloseInTime(prevItem.timestamp, item.timestamp);
      const sameSenderNext =
        !!nextItem && nextItem.kind === item.kind && isCloseInTime(item.timestamp, nextItem.timestamp);

      let prevUserText: string | undefined;
      if (bubble.role === "assistant") {
        for (let i = idx - 1; i >= 0; i--) {
          const prev = visibleTimeline[i];
          if (prev.kind === "user") {
            prevUserText = prev.text;
            break;
          }
        }
      }

      return (
        <MessageBubble
          key={item.id}
          id={item.id}
          role={bubble.role}
          text={bubble.text}
          expression={bubble.expression}
          timestamp={bubble.timestamp}
          characterName={characterName}
          dark={dark}
          sameSenderPrev={sameSenderPrev}
          sameSenderNext={sameSenderNext}
          reactions={reactionsMap[item.id]}
          pinned={pinnedIds.has(item.id)}
          onReply={(target) => {
            setReplyTarget(target);
            inputRef.current?.focus();
          }}
          onPin={handlePin}
          onToggleReaction={handleToggleReaction}
          onReplayVoice={onReplayVoice}
          onRegenerate={prevUserText ? () => onSend(prevUserText!) : undefined}
        />
      );
    });
  }, [
    visibleTimeline,
    onToolConfirm,
    characterName,
    dark,
    reactionsMap,
    pinnedIds,
    handlePin,
    handleToggleReaction,
    inputRef,
    onReplayVoice,
    onSend,
  ]);

  return (
    <div className="flex-1 flex flex-col bg-transparent relative h-full">
      {showSearch && (
        <div className="px-4 pb-2">
          <input
            type="search"
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
            placeholder="Search messages…"
            className="w-full rounded-full bg-well px-3.5 py-1.5 text-xs text-ink outline-none placeholder:text-ink-3"
          />
        </div>
      )}
      {/* Messages */}
      <div
        ref={scrollContainerRef}
        onScroll={handleScroll}
        className="flex-1 overflow-y-auto px-5 py-5 space-y-4 scrollbar-thin"
      >
        {showEarlier && (
          <div className="flex justify-center pb-1">
            <Button variant="ghost" size="sm" onClick={handleShowEarlier}>
              Show earlier messages ({hiddenCount} earlier messages)
            </Button>
          </div>
        )}

        {timeline.length === 0 && !streamingText && (
          <div className="mt-16 flex flex-col items-center text-center">
            <Mascot mood="neutral" className="h-16 w-16" />
            <p className="mt-4 text-sm font-semibold text-ink">Say hello to {characterName}</p>
            <p className="mt-1 max-w-xs text-xs leading-relaxed text-ink-3">
              Share what&apos;s on your mind: a small update, a worry, or just because you want to talk.
            </p>
            <AsciiAccent rows={3} cols={18} density={0.7} className="mt-4" />
          </div>
        )}

        {renderedTimeline}

        {/* Streaming text: always the latest assistant turn */}
        {streamingText && (
          <div className="flex flex-col items-start animate-in fade-in duration-150">
            <div className="max-w-[88%] rounded-card rounded-tl-[10px] bg-surface-2 px-4 py-3 text-ink shadow-soft">
              <div className="mb-1.5 flex items-center gap-2">
                <span className="text-[12px] font-semibold text-ink-3">
                  {characterName}
                </span>
                <Dots size="sm" />
              </div>
              <div className="text-[14px] leading-relaxed whitespace-pre-wrap break-words">
                {streamingText}
              </div>
            </div>
          </div>
        )}

        {/* Loading indicator: after tools finish, before the next assistant reply */}
        {loading && !streamingText && !hasRunningTool && (
          <div className="flex justify-start animate-in fade-in duration-200">
            <div className="max-w-[88%] rounded-card rounded-tl-[10px] bg-surface-2 px-4 py-3 shadow-soft">
              <div className="flex items-center gap-3">
                <Dots />
                <span className="text-xs font-medium text-ink-3">
                  {thinkingLabel}
                </span>
              </div>
            </div>
          </div>
        )}

        <div ref={messagesEndRef} className="h-6" />
      </div>

      {showJumpToLatest && (
        <div className="pointer-events-none absolute inset-x-0 bottom-3 flex justify-center">
          <button
            type="button"
            onClick={jumpToLatest}
            className="pointer-events-auto inline-flex items-center gap-1.5 rounded-full bg-surface-2 px-3 py-1.5 text-xs font-medium text-ink shadow-float transition hover:bg-accent-100 hover:text-accent-700"
          >
            {hasUnreadBelow && <span className="h-2 w-2 rounded-full bg-accent-500" />}
            ↓ Jump to latest
          </button>
        </div>
      )}

      {!hideInput && (
        <ChatInput
          isProcessing={isProcessing}
          isStreaming={loading}
          onSend={onSend}
          onStop={onCancel}
          onTypingChange={onTypingChange}
          listening={listening}
          onMicToggle={onMicToggle}
          replyTarget={replyTarget}
          onClearReply={() => setReplyTarget(null)}
          onSlashAction={onSlashAction}
          inputRef={inputRef as React.RefObject<HTMLTextAreaElement | null>}
        />
      )}
    </div>
  );
}
