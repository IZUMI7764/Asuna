import { saveChatAttachment } from "../api/tauri";

export type PendingMediaAttachment = {
  id: string;
  file: File;
  kind: "image" | "video";
  previewUrl?: string;
};

export type UploadedMediaAttachment = {
  name: string;
  kind: "image" | "video";
  path: string;
  framePaths?: string[];
};

function blobToBase64(blob: Blob): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => {
      const res = typeof reader.result === "string" ? reader.result : "";
      const comma = res.indexOf(",");
      resolve(comma >= 0 ? res.slice(comma + 1) : res);
    };
    reader.onerror = () => reject(reader.error ?? new Error("Failed to read file"));
    reader.readAsDataURL(blob);
  });
}

async function extractVideoFrames(file: File): Promise<string[]> {
  const objectUrl = URL.createObjectURL(file);
  const video = document.createElement("video");
  video.muted = true;
  video.playsInline = true;
  video.preload = "auto";
  video.src = objectUrl;

  try {
    await new Promise<void>((resolve, reject) => {
      const timer = window.setTimeout(() => reject(new Error("Video metadata timeout")), 5000);
      video.onloadeddata = () => {
        window.clearTimeout(timer);
        resolve();
      };
      video.onerror = () => {
        window.clearTimeout(timer);
        reject(new Error("Failed to load video"));
      };
    });

    const duration = Number.isFinite(video.duration) && video.duration > 0 ? video.duration : 1;
    const fractions = duration > 1.5 ? [0.1, 0.5, 0.85] : [0.2];
    const width = Math.min(video.videoWidth || 640, 960);
    const height = Math.max(1, Math.round(((video.videoHeight || 360) * width) / (video.videoWidth || 640)));

    const canvas = document.createElement("canvas");
    canvas.width = width;
    canvas.height = height;
    const ctx = canvas.getContext("2d");
    if (!ctx) return [];

    const framePaths: string[] = [];
    const baseName = file.name.replace(/\.[^.]+$/, "");

    for (let i = 0; i < fractions.length; i++) {
      const targetTime = Math.min(duration - 0.05, Math.max(0, duration * fractions[i]));
      await new Promise<void>((resolve) => {
        const timer = window.setTimeout(resolve, 1500);
        video.onseeked = () => {
          window.clearTimeout(timer);
          resolve();
        };
        video.currentTime = targetTime;
      });
      ctx.drawImage(video, 0, 0, width, height);
      const pngBlob = await new Promise<Blob | null>((resolve) =>
        canvas.toBlob((b) => resolve(b), "image/png"),
      );
      if (pngBlob) {
        const b64 = await blobToBase64(pngBlob);
        const saved = await saveChatAttachment(`${baseName}_frame${i + 1}.png`, b64);
        framePaths.push(saved);
      }
    }
    return framePaths;
  } catch {
    return [];
  } finally {
    URL.revokeObjectURL(objectUrl);
  }
}

export async function uploadPendingAttachments(
  items: PendingMediaAttachment[],
): Promise<UploadedMediaAttachment[]> {
  const uploaded: UploadedMediaAttachment[] = [];
  for (const item of items) {
    const b64 = await blobToBase64(item.file);
    const savedPath = await saveChatAttachment(item.file.name, b64);
    let framePaths: string[] | undefined;
    if (item.kind === "video") {
      const frames = await extractVideoFrames(item.file);
      if (frames.length > 0) framePaths = frames;
    }
    uploaded.push({
      name: item.file.name,
      kind: item.kind,
      path: savedPath,
      framePaths,
    });
  }
  return uploaded;
}

export function formatMessageWithAttachments(
  text: string,
  uploaded: UploadedMediaAttachment[],
): string {
  if (uploaded.length === 0) return text.trim();
  const lines = uploaded.map((u) => {
    if (u.kind === "video" && u.framePaths && u.framePaths.length > 0) {
      return `[Attached media: video "${u.name}" at ${u.path}; extracted frames to inspect: ${u.framePaths.join(", ")}]`;
    }
    return `[Attached media: ${u.kind} "${u.name}" at ${u.path}]`;
  });
  const body = text.trim() || "Please look at the attached media and tell me about it.";
  return `${lines.join("\n")}\n\n${body}`;
}

export function filesToPendingAttachments(files: FileList | File[]): PendingMediaAttachment[] {
  const list: PendingMediaAttachment[] = [];
  for (const file of Array.from(files)) {
    if (file.type.startsWith("image/")) {
      list.push({
        id: `${Date.now()}-${Math.random().toString(36).slice(2)}`,
        file,
        kind: "image",
        previewUrl: URL.createObjectURL(file),
      });
    } else if (file.type.startsWith("video/") || /\.(mp4|webm|mov|mkv|avi)$/i.test(file.name)) {
      list.push({
        id: `${Date.now()}-${Math.random().toString(36).slice(2)}`,
        file,
        kind: "video",
      });
    }
  }
  return list;
}
