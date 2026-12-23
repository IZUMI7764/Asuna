import { useEffect, useRef, useState, useCallback, memo } from "react";
import type { ChangeEvent, ClipboardEvent, RefObject } from "react";
import { SendIcon, Spinner } from "../ui";
import { MicButton } from "../MicButton";
import { StickerPickerButton } from "./StickerPicker";
import {
  filesToPendingAttachments,
  formatMessageWithAttachments,
  uploadPendingAttachments,
  type PendingMediaAttachment,
} from "../../lib/mediaAttachments";

type Props = {
  isProcessing: boolean;
  isStreaming?: boolean;
  onSend: (text: string) => void;
  onCancel?: () => void;
  onTypingChange: (isTyping: boolean) => void;
  listening: boolean;
  onMicToggle: () => void;
  inputRef: RefObject<HTMLInputElement | null>;
  caption?: string | null;
  captionSpeaker?: string;
  placeholder?: string;
};

export const FloatingChatInput = memo(function FloatingChatInput({
  isProcessing,
  isStreaming,
  onSend,
  onCancel,
  onTypingChange,
  listening,
  onMicToggle,
  inputRef,
  caption,
  captionSpeaker,
  placeholder = "Type a message...",
}: Props) {
  const [input, setInput] = useState("");
  const [attachments, setAttachments] = useState<PendingMediaAttachment[]>([]);
  const [uploading, setUploading] = useState(false);
  const fileInputRef = useRef<HTMLInputElement>(null);
  const typingTimeoutRef = useRef<number | null>(null);

  useEffect(() => {
    return () => {
      if (typingTimeoutRef.current) clearTimeout(typingTimeoutRef.current);
    };
  }, []);

  const handleInputChange = (e: React.ChangeEvent<HTMLInputElement>) => {
    setInput(e.target.value);
    onTypingChange(true);
    if (typingTimeoutRef.current) clearTimeout(typingTimeoutRef.current);
    typingTimeoutRef.current = window.setTimeout(() => onTypingChange(false), 1500);
  };

  const handleFileChange = (e: ChangeEvent<HTMLInputElement>) => {
    if (e.target.files) {
      const next = filesToPendingAttachments(e.target.files);
      if (next.length > 0) setAttachments((prev) => [...prev, ...next]);
      e.target.value = "";
    }
  };

  const handlePaste = (e: ClipboardEvent<HTMLInputElement>) => {
    const files = e.clipboardData?.files;
    if (files && files.length > 0) {
      const next = filesToPendingAttachments(files);
      if (next.length > 0) {
        e.preventDefault();
        setAttachments((prev) => [...prev, ...next]);
      }
    }
  };

  const removeAttachment = (id: string) => {
    setAttachments((prev) => {
      const target = prev.find((a) => a.id === id);
      if (target?.previewUrl) URL.revokeObjectURL(target.previewUrl);
      return prev.filter((a) => a.id !== id);
    });
  };

  const handleSubmit = useCallback(
    async (e: React.FormEvent) => {
      e.preventDefault();
      if ((!input.trim() && attachments.length === 0) || isProcessing || uploading) return;
      onTypingChange(false);
      if (typingTimeoutRef.current) clearTimeout(typingTimeoutRef.current);

      let finalMessage = input.trim();
      if (attachments.length > 0) {
        setUploading(true);
        try {
          const uploaded = await uploadPendingAttachments(attachments);
          finalMessage = formatMessageWithAttachments(finalMessage, uploaded);
          attachments.forEach((a) => {
            if (a.previewUrl) URL.revokeObjectURL(a.previewUrl);
          });
          setAttachments([]);
        } finally {
          setUploading(false);
        }
      }

      onSend(finalMessage);
      setInput("");
      inputRef.current?.focus();
    },
    [input, attachments, isProcessing, uploading, onSend, onTypingChange, inputRef],
  );

  return (
    <div className="pointer-events-auto flex w-full max-w-xl flex-col items-center gap-2">
      {caption && (
        <div className="w-full rounded-card bg-surface-2/95 px-4 py-3 shadow-soft">
          {captionSpeaker && (
            <p className="mb-1 text-xs font-semibold text-ink-3">{captionSpeaker}</p>
          )}
          <p className="text-[15px] leading-snug text-ink">{caption}</p>
        </div>
      )}
      {attachments.length > 0 && (
        <div className="flex w-full flex-wrap gap-1.5 px-2">
          {attachments.map((att) => (
            <div
              key={att.id}
              className="flex items-center gap-1.5 rounded-xl bg-surface-2 px-2 py-1 text-xs text-ink shadow-soft"
            >
              {att.previewUrl ? (
                <img src={att.previewUrl} alt={att.file.name} className="h-6 w-6 rounded object-cover" />
              ) : (
                <span className="rounded bg-ink/10 px-1.5 py-0.5 text-[10px] font-medium">VIDEO</span>
              )}
              <span className="max-w-[140px] truncate">{att.file.name}</span>
              <button
                type="button"
                onClick={() => removeAttachment(att.id)}
                className="ml-0.5 rounded-full px-1 text-ink-3 hover:bg-ink/10 hover:text-ink"
                aria-label="Remove attachment"
              >
                ×
              </button>
            </div>
          ))}
        </div>
      )}
      <form
        onSubmit={handleSubmit}
        className="flex w-full items-center gap-1 rounded-full bg-surface-2 p-1.5 shadow-float"
      >
        <input
          ref={fileInputRef}
          type="file"
          accept="image/*,video/*"
          multiple
          className="hidden"
          onChange={handleFileChange}
        />
        <MicButton listening={listening} onToggle={onMicToggle} variant="stage" />
        <button
          type="button"
          onClick={() => fileInputRef.current?.click()}
          disabled={isProcessing || uploading}
          title="Attach image or video"
          aria-label="Attach image or video"
          className="flex h-9 w-9 shrink-0 items-center justify-center rounded-full text-ink-3 transition hover:bg-ink/10 hover:text-ink disabled:opacity-40"
        >
          <svg className="h-4 w-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
            <path d="M21.44 11.05l-9.19 9.19a6 6 0 0 1-8.49-8.49l9.19-9.19a4 4 0 0 1 5.66 5.66l-9.2 9.19a2 2 0 0 1-2.83-2.83l8.49-8.48" />
          </svg>
        </button>
        <StickerPickerButton
          disabled={isProcessing || uploading}
          onPick={(token) => onSend(token)}
        />
        <input
          ref={inputRef}
          type="text"
          value={input}
          onChange={handleInputChange}
          onPaste={handlePaste}
          placeholder={placeholder}
          disabled={isProcessing}
          className="companion-chat-input min-w-0 flex-1 bg-transparent px-2 py-2.5 text-[15px] text-ink outline-none placeholder:text-ink-4 focus:outline-none focus-visible:outline-none disabled:opacity-50"
        />
        <button
          type={isStreaming && onCancel ? "button" : "submit"}
          onClick={isStreaming && onCancel ? onCancel : undefined}
          disabled={isStreaming ? false : isProcessing || uploading || (!input.trim() && attachments.length === 0)}
          className={`flex h-9 w-9 shrink-0 items-center justify-center rounded-full transition-all ${
            isStreaming && onCancel
              ? "bg-clay-500 text-white hover:bg-clay-700"
              : "bg-ink text-white hover:bg-ink-2 disabled:opacity-30"
          }`}
          title={isStreaming && onCancel ? "Stop" : "Send"}
        >
          {isStreaming && onCancel ? (
            <span className="block h-3 w-3 rounded-[2px] bg-white" />
          ) : isProcessing || uploading ? (
            <Spinner className="h-4 w-4 border-white/40 border-t-white" />
          ) : (
            <SendIcon className="h-4 w-4" strokeWidth={2} />
          )}
        </button>
      </form>
    </div>
  );
});
