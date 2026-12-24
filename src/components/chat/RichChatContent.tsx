import { memo, useEffect, useState } from "react";
import ReactMarkdown from "react-markdown";
import remarkGfm from "remark-gfm";
import { mediaGenerateImage, mediaProxyUrl, openDesktopItem } from "../../api/tauri";
import { openExternalUrl } from "../../lib/openExternal";

const STICKER_MAP: Record<string, { emoji: string; label: string; bg: string }> = {
  happy: { emoji: "😊", label: "Happy", bg: "bg-accent-100 text-accent-700" },
  blush: { emoji: "😳", label: "Blush", bg: "bg-peach-100 text-peach-500" },
  smirk: { emoji: "😏", label: "Hehe", bg: "bg-well-2 text-ink" },
  wave: { emoji: "👋", label: "Hey!", bg: "bg-well-2 text-ink" },
  sleepy: { emoji: "😴", label: "Sleepy", bg: "bg-well-2 text-ink" },
  love: { emoji: "💖", label: "Love", bg: "bg-peach-100 text-peach-500" },
  hype: { emoji: "🔥", label: "Hype!", bg: "bg-clay-100 text-clay-700" },
  bonk: { emoji: "🔨", label: "Bonk!", bg: "bg-clay-100 text-clay-700" },
  pat: { emoji: "🫶", label: "Pat pat", bg: "bg-sage-100 text-sage-700" },
  cry: { emoji: "😭", label: "Waa", bg: "bg-well-2 text-ink" },
  angry: { emoji: "😤", label: "Hmph!", bg: "bg-peach-100 text-peach-500" },
  gg: { emoji: "🏆", label: "GG!", bg: "bg-accent-100 text-accent-700" },
  tea: { emoji: "🍵", label: "Sip", bg: "bg-sage-100 text-sage-700" },
  star: { emoji: "✨", label: "Sparkle", bg: "bg-accent-100 text-accent-700" },
};

const generatedImageCache = new Map<string, string>();
const proxiedImageCache = new Map<string, string>();

const TOKEN_RE = /\[(gen_image|image|video|gif|sticker|play_song):\s*([^\]]+)\]|(file:\/\/\/[^\s)>\]]+\.(?:txt|md))/gi;

type Segment =
  | { type: "md"; content: string }
  | { type: "image" | "video" | "gif" | "sticker" | "gen_image" | "play_song" | "file"; value: string };

function splitRichSegments(raw: string): Segment[] {
  const out: Segment[] = [];
  let lastIndex = 0;
  TOKEN_RE.lastIndex = 0;
  let match: RegExpExecArray | null;
  while ((match = TOKEN_RE.exec(raw)) !== null) {
    if (match.index > lastIndex) {
      out.push({ type: "md", content: raw.slice(lastIndex, match.index) });
    }
    if (match[3]) {
      out.push({ type: "file", value: match[3].trim() });
    } else {
      const kind = match[1].toLowerCase() as Segment["type"];
      const val = match[2].trim();
      if (kind !== "md" && val) {
        out.push({ type: kind, value: val });
      }
    }
    lastIndex = match.index + match[0].length;
  }
  if (lastIndex < raw.length) {
    out.push({ type: "md", content: raw.slice(lastIndex) });
  }
  return out;
}

function ZoomableImage({
  src,
  alt,
  badge,
  onError,
}: {
  src: string;
  alt: string;
  badge?: string;
  onError?: () => void;
}) {
  const [zoomed, setZoomed] = useState(false);
  return (
    <>
      <span className="relative my-2 inline-block">
        <img
          src={src}
          alt={alt}
          onClick={() => setZoomed(true)}
          onError={onError}
          className="max-h-72 max-w-full cursor-zoom-in rounded-xl border border-line/60 object-contain shadow-sm"
        />
        {badge && (
          <span className="absolute bottom-2 left-2 rounded bg-black/65 px-1.5 py-0.5 text-[10px] font-bold text-white">
            {badge}
          </span>
        )}
      </span>
      {zoomed && (
        <div
          onClick={() => setZoomed(false)}
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/75 p-6"
        >
          <img src={src} alt={alt} className="max-h-full max-w-full rounded-xl shadow-2xl" />
        </div>
      )}
    </>
  );
}

function ProxiedImageCard({ url, alt, badge }: { url: string; alt: string; badge?: string }) {
  const isHttp = /^https?:\/\//i.test(url);
  const [src, setSrc] = useState<string | null>(() =>
    isHttp ? (proxiedImageCache.get(url) ?? null) : url,
  );
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    if (!isHttp || src) return;
    let cancelled = false;
    mediaProxyUrl(url)
      .then((dataUri) => {
        if (cancelled) return;
        proxiedImageCache.set(url, dataUri);
        setSrc(dataUri);
      })
      .catch(() => {
        // Fallback: try direct URL (now allowed by CSP)
        if (!cancelled) {
          setSrc(url);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [isHttp, url, src]);

  if (failed) {
    return (
      <div className="my-2 rounded-xl border border-line bg-surface-2 px-3 py-2 text-xs text-ink-3">
        Could not load {badge ?? "image"}: {url.slice(0, 60)}
      </div>
    );
  }
  if (!src) {
    return (
      <div className="my-2 inline-flex items-center gap-2 rounded-xl border border-line bg-surface-2 px-3 py-2 text-xs text-ink-2">
        <span className="inline-block h-2 w-2 animate-pulse rounded-full bg-accent-500" />
        Loading {badge ?? "image"}…
      </div>
    );
  }
  return <ZoomableImage src={src} alt={alt} badge={badge} onError={() => setFailed(true)} />;
}

function GeneratedImageCard({ prompt }: { prompt: string }) {
  const [src, setSrc] = useState<string | null>(() => generatedImageCache.get(prompt) ?? null);
  const [err, setErr] = useState<string | null>(null);

  useEffect(() => {
    if (src) return;
    let cancelled = false;
    mediaGenerateImage(prompt)
      .then((res) => {
        if (cancelled) return;
        generatedImageCache.set(prompt, res.data_uri);
        setSrc(res.data_uri);
      })
      .catch((e) => {
        if (!cancelled) setErr(e instanceof Error ? e.message : String(e));
      });
    return () => {
      cancelled = true;
    };
  }, [prompt, src]);

  if (err) {
    return (
      <div className="my-2 rounded-xl border border-line bg-surface-2 px-3 py-2 text-xs text-ink-3">
        Could not draw &ldquo;{prompt}&rdquo;: {err}
      </div>
    );
  }
  if (!src) {
    return (
      <div className="my-2 inline-flex items-center gap-2 rounded-xl border border-line bg-surface-2 px-3 py-2 text-xs text-ink-2">
        <span className="inline-block h-2 w-2 animate-pulse rounded-full bg-accent-500" />
        Drawing &ldquo;{prompt.slice(0, 60)}&rdquo;…
      </div>
    );
  }
  return <ZoomableImage src={src} alt={prompt} />;
}

function SongCard({ query }: { query: string }) {
  const parts = query.split(/\s+[-–—]\s+/);
  const title = parts[0]?.trim() || query;
  const artist = parts[1]?.trim() || "Play on YouTube";
  const url = `https://www.youtube.com/results?search_query=${encodeURIComponent(query)}`;
  return (
    <div className="my-2 flex items-center gap-3 rounded-2xl border border-line bg-surface-2 px-3 py-2.5 shadow-soft">
      <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-accent-100 text-base text-accent-700">
        ♪
      </div>
      <div className="min-w-0 flex-1">
        <p className="truncate text-xs font-semibold text-ink">{title}</p>
        <p className="truncate text-[11px] text-ink-3">{artist}</p>
      </div>
      <button
        type="button"
        onClick={() => void openExternalUrl(url)}
        className="shrink-0 rounded-full bg-well px-2.5 py-1 text-[11px] font-medium text-ink transition hover:bg-accent-100 hover:text-accent-700"
      >
        Open
      </button>
    </div>
  );
}

function LocalFileCard({ fileUrl }: { fileUrl: string }) {
  let cleanPath = fileUrl.replace(/^file:\/\/\//i, "");
  try {
    cleanPath = decodeURIComponent(cleanPath);
  } catch {
    // keep raw path
  }
  if (!/\.(txt|md)$/i.test(cleanPath)) return null;
  const basename = cleanPath.split(/[\\/]/).pop() || cleanPath;
  return (
    <div className="my-2 flex items-center gap-2.5 rounded-2xl border border-line bg-surface-2 px-3 py-2 shadow-soft">
      <span className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-well text-xs font-semibold text-ink-2">
        {cleanPath.toLowerCase().endsWith(".md") ? "MD" : "TXT"}
      </span>
      <span className="min-w-0 flex-1 truncate text-xs font-medium text-ink" title={cleanPath}>
        {basename}
      </span>
      <button
        type="button"
        onClick={() => void openDesktopItem(cleanPath)}
        className="shrink-0 rounded-full bg-well px-2.5 py-1 text-[11px] font-medium text-ink transition hover:bg-accent-100 hover:text-accent-700"
      >
        Open
      </button>
    </div>
  );
}

function StickerCard({ name }: { name: string }) {
  const key = name.trim().toLowerCase();
  const s = STICKER_MAP[key] ?? {
    emoji: "✨",
    label: name,
    bg: "bg-accent-100 text-accent-700",
  };
  return (
    <span
      className={`my-1 inline-flex flex-col items-center justify-center rounded-2xl px-4 py-2 shadow-sm ${s.bg}`}
    >
      <span className="text-3xl leading-none">{s.emoji}</span>
      <span className="mt-1 text-[10px] font-semibold tracking-wide uppercase opacity-80">
        {s.label}
      </span>
    </span>
  );
}

export const RichChatContent = memo(function RichChatContent({
  content,
  markdownComponents,
}: {
  content: string;
  markdownComponents: Record<string, unknown>;
}) {
  const segments = splitRichSegments(content);
  const mergedMdComponents = {
    ...markdownComponents,
    img: ({ src, alt }: { src?: string; alt?: string }) =>
      src ? <ProxiedImageCard url={src} alt={alt ?? "Image"} /> : null,
  };

  return (
    <>
      {segments.map((seg, i) => {
        if (seg.type === "md") {
          return (
            <ReactMarkdown
              key={i}
              remarkPlugins={[remarkGfm]}
              components={mergedMdComponents as any}
            >
              {seg.content}
            </ReactMarkdown>
          );
        }
        if (seg.type === "gen_image") {
          return <GeneratedImageCard key={i} prompt={seg.value} />;
        }
        if (seg.type === "sticker") {
          return <StickerCard key={i} name={seg.value} />;
        }
        if (seg.type === "play_song") {
          return <SongCard key={i} query={seg.value} />;
        }
        if (seg.type === "file") {
          return <LocalFileCard key={i} fileUrl={seg.value} />;
        }
        if (seg.type === "video") {
          return (
            <video
              key={i}
              src={seg.value}
              controls
              playsInline
              className="my-2 max-h-72 max-w-full rounded-xl border border-line/60 bg-black"
            />
          );
        }
        if (seg.type === "gif") {
          return <ProxiedImageCard key={i} url={seg.value} alt="GIF" badge="GIF" />;
        }
        return <ProxiedImageCard key={i} url={seg.value} alt="Image" />;
      })}
    </>
  );
});
