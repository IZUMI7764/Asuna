import { memo, useEffect, useState } from "react";
import ReactMarkdown from "react-markdown";
import remarkGfm from "remark-gfm";
import { mediaGenerateImage, mediaProxyUrl } from "../../api/tauri";

const STICKER_MAP: Record<string, { emoji: string; label: string; bg: string }> = {
  happy: { emoji: "😊", label: "Happy", bg: "from-amber-200/80 to-orange-200/70 text-amber-900" },
  blush: { emoji: "😳", label: "Blush", bg: "from-pink-200/85 to-rose-200/75 text-rose-900" },
  smirk: { emoji: "😏", label: "Hehe", bg: "from-violet-200/80 to-fuchsia-200/70 text-violet-900" },
  wave: { emoji: "👋", label: "Hey!", bg: "from-sky-200/80 to-cyan-200/70 text-sky-900" },
  sleepy: { emoji: "😴", label: "Sleepy", bg: "from-indigo-200/80 to-slate-200/70 text-indigo-900" },
  love: { emoji: "💖", label: "Love", bg: "from-rose-200/90 to-pink-200/80 text-rose-900" },
  hype: { emoji: "🔥", label: "Hype!", bg: "from-orange-200/85 to-amber-200/75 text-orange-900" },
  bonk: { emoji: "🔨", label: "Bonk!", bg: "from-red-200/85 to-orange-200/75 text-red-900" },
  pat: { emoji: "🫶", label: "Pat pat", bg: "from-emerald-200/80 to-teal-200/70 text-emerald-900" },
  cry: { emoji: "😭", label: "Waa", bg: "from-blue-200/80 to-sky-200/70 text-blue-900" },
  angry: { emoji: "😤", label: "Hmph!", bg: "from-red-200/85 to-rose-200/75 text-red-900" },
  gg: { emoji: "🏆", label: "GG!", bg: "from-yellow-200/85 to-amber-200/75 text-yellow-900" },
  tea: { emoji: "🍵", label: "Sip", bg: "from-lime-200/80 to-emerald-200/70 text-emerald-900" },
  star: { emoji: "✨", label: "Sparkle", bg: "from-yellow-200/85 to-pink-200/70 text-amber-900" },
};

const generatedImageCache = new Map<string, string>();
const proxiedImageCache = new Map<string, string>();

const TOKEN_RE = /\[(gen_image|image|video|gif|sticker):\s*([^\]]+)\]/gi;

type Segment =
  | { type: "md"; content: string }
  | { type: "image" | "video" | "gif" | "sticker" | "gen_image"; value: string };

function splitRichSegments(raw: string): Segment[] {
  const out: Segment[] = [];
  let lastIndex = 0;
  TOKEN_RE.lastIndex = 0;
  let match: RegExpExecArray | null;
  while ((match = TOKEN_RE.exec(raw)) !== null) {
    if (match.index > lastIndex) {
      out.push({ type: "md", content: raw.slice(lastIndex, match.index) });
    }
    const kind = match[1].toLowerCase() as Segment["type"];
    const val = match[2].trim();
    if (kind !== "md" && val) {
      out.push({ type: kind, value: val });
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

function StickerCard({ name }: { name: string }) {
  const key = name.trim().toLowerCase();
  const s = STICKER_MAP[key] ?? {
    emoji: "✨",
    label: name,
    bg: "from-pink-200/80 to-violet-200/70 text-ink",
  };
  return (
    <span
      className={`my-1 inline-flex flex-col items-center justify-center rounded-2xl bg-gradient-to-br px-4 py-2 shadow-sm ${s.bg}`}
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
