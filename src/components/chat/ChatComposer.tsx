import {
  useCallback,
  useEffect,
  useRef,
  useState,
  type ChangeEvent,
  type ClipboardEvent,
  type FormEvent,
  type KeyboardEvent,
  type RefObject,
} from "react";
import { MicButton } from "../MicButton";
import { SendIcon, Spinner, Textarea } from "../ui";
import { StickerPickerButton } from "./StickerPicker";
import {
  filesToPendingAttachments,
  formatMessageWithAttachments,
  uploadPendingAttachments,
  type PendingMediaAttachment,
} from "../../lib/mediaAttachments";

export type ChatComposerProps = {
  value: string;
  onChange: (value: string) => void;
  onSend: (text: string) => void;
  onStop?: () => void;
  isStreaming: boolean;
  disabled?: boolean;
  placeholder?: string;
  voice?: {
    isRecording: boolean;
    onToggle: () => void;
    supported?: boolean;
  };
  compact?: boolean;
  autoFocus?: boolean;
  inputRef?: RefObject<HTMLTextAreaElement | null>;
  onTypingChange?: (isTyping: boolean) => void;
  onFocus?: () => void;
  onBlur?: () => void;
  className?: string;
};

export function ChatComposer({
  value,
  onChange,
  onSend,
  onStop,
  isStreaming,
  disabled = false,
  placeholder = "Say something...",
  voice,
  compact = false,
  autoFocus = false,
  inputRef,
  onTypingChange,
  onFocus,
  onBlur,
  className = "",
}: ChatComposerProps) {
  const internalRef = useRef<HTMLTextAreaElement>(null);
  const fileInputRef = useRef<HTMLInputElement>(null);
  const textareaRef = inputRef ?? internalRef;
  const composingRef = useRef(false);
  const typingTimeoutRef = useRef<number | null>(null);
  const [attachments, setAttachments] = useState<PendingMediaAttachment[]>([]);
  const [uploading, setUploading] = useState(false);

  useEffect(() => {
    return () => {
      if (typingTimeoutRef.current) clearTimeout(typingTimeoutRef.current);
    };
  }, []);

  useEffect(() => {
    const el = textareaRef.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.min(el.scrollHeight, compact ? 120 : 160)}px`;
  }, [value, compact, textareaRef]);

  const notifyTyping = useCallback(
    (typing: boolean) => {
      onTypingChange?.(typing);
    },
    [onTypingChange],
  );

  const handleChange = (next: string) => {
    onChange(next);
    notifyTyping(true);
    if (typingTimeoutRef.current) clearTimeout(typingTimeoutRef.current);
    typingTimeoutRef.current = window.setTimeout(() => notifyTyping(false), 1500);
  };

  const addFiles = useCallback((files: FileList | File[]) => {
    const next = filesToPendingAttachments(files);
    if (next.length > 0) {
      setAttachments((prev) => [...prev, ...next]);
    }
  }, []);

  const handleFileChange = (event: ChangeEvent<HTMLInputElement>) => {
    if (event.target.files) {
      addFiles(event.target.files);
      event.target.value = "";
    }
  };

  const handlePaste = (event: ClipboardEvent<HTMLTextAreaElement>) => {
    const files = event.clipboardData?.files;
    if (files && files.length > 0) {
      const media = filesToPendingAttachments(files);
      if (media.length > 0) {
        event.preventDefault();
        setAttachments((prev) => [...prev, ...media]);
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

  const submit = useCallback(async () => {
    const text = value.trim();
    if ((!text && attachments.length === 0) || disabled || isStreaming || uploading) return;
    notifyTyping(false);
    if (typingTimeoutRef.current) clearTimeout(typingTimeoutRef.current);

    let finalMessage = text;
    if (attachments.length > 0) {
      setUploading(true);
      try {
        const uploaded = await uploadPendingAttachments(attachments);
        finalMessage = formatMessageWithAttachments(text, uploaded);
        attachments.forEach((a) => {
          if (a.previewUrl) URL.revokeObjectURL(a.previewUrl);
        });
        setAttachments([]);
      } finally {
        setUploading(false);
      }
    }

    onSend(finalMessage);
    onChange("");
    textareaRef.current?.focus();
  }, [value, attachments, disabled, isStreaming, uploading, notifyTyping, onChange, onSend, textareaRef]);

  const handleSubmit = (event: FormEvent) => {
    event.preventDefault();
    if (isStreaming && onStop) {
      onStop();
      return;
    }
    submit();
  };

  const handleKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (event.key !== "Enter" || event.shiftKey || composingRef.current) return;
    event.preventDefault();
    if (isStreaming && onStop) {
      onStop();
      return;
    }
    submit();
  };

  const showStop = isStreaming && !!onStop;
  const sendDisabled = showStop ? false : disabled || uploading || (!value.trim() && attachments.length === 0);

  return (
    <div className="flex flex-col gap-1.5">
      {attachments.length > 0 && (
        <div className="flex flex-wrap gap-1.5 px-2">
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
              <span className="max-w-[120px] truncate">{att.file.name}</span>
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
        className={`flex items-end gap-1 rounded-full bg-surface-2 p-1.5 shadow-float ${className}`}
      >
        <input
          ref={fileInputRef}
          type="file"
          accept="image/*,video/*"
          multiple
          className="hidden"
          onChange={handleFileChange}
        />
        {voice?.supported !== false && voice ? (
          <MicButton listening={voice.isRecording} onToggle={voice.onToggle} variant="stage" />
        ) : null}
        <button
          type="button"
          onClick={() => fileInputRef.current?.click()}
          disabled={disabled || uploading}
          title="Attach image or video"
          aria-label="Attach image or video"
          className="flex h-9 w-9 shrink-0 items-center justify-center rounded-full text-ink-3 transition hover:bg-ink/10 hover:text-ink disabled:opacity-40"
        >
          <svg className="h-4 w-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
            <path d="M21.44 11.05l-9.19 9.19a6 6 0 0 1-8.49-8.49l9.19-9.19a4 4 0 0 1 5.66 5.66l-9.2 9.19a2 2 0 0 1-2.83-2.83l8.49-8.48" />
          </svg>
        </button>
        <StickerPickerButton
          disabled={disabled || uploading}
          onPick={(token) => onSend(token)}
        />
        <Textarea
          ref={textareaRef}
          rows={1}
          value={value}
          autoFocus={autoFocus}
          placeholder={placeholder}
          disabled={disabled}
          aria-label="Message"
          onCompositionStart={() => {
            composingRef.current = true;
          }}
          onCompositionEnd={() => {
            composingRef.current = false;
          }}
          onFocus={onFocus}
          onBlur={onBlur}
          onPaste={handlePaste}
          onChange={(event) => handleChange(event.target.value)}
          onKeyDown={handleKeyDown}
          className={`companion-chat-input min-h-[2.5rem] min-w-0 flex-1 resize-none border-0 bg-transparent px-2 py-2 text-[15px] shadow-none ring-0 focus:ring-0 disabled:opacity-50 ${
            compact ? "max-h-[120px]" : "max-h-[160px]"
          }`}
        />
        <button
          type={showStop ? "button" : "submit"}
          aria-label={showStop ? "Stop" : "Send"}
          title={showStop ? "Stop" : "Send"}
          disabled={sendDisabled}
          onClick={showStop ? onStop : undefined}
          className={`flex h-9 w-9 shrink-0 items-center justify-center rounded-full transition ${
            showStop
              ? "bg-clay-500 text-white hover:bg-clay-700"
              : "bg-ink text-white hover:bg-ink-2 disabled:opacity-30"
          }`}
        >
          {showStop ? (
            <span className="block h-3 w-3 rounded-[2px] bg-white" />
          ) : disabled || uploading ? (
            <Spinner className="h-4 w-4 border-white/40 border-t-white" />
          ) : (
            <SendIcon className="h-4 w-4" strokeWidth={2} />
          )}
        </button>
      </form>
    </div>
  );
}
