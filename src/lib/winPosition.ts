export interface WinPos {
  x: number;
  y: number;
}

export interface MonitorRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

const WIN_POS_KEY = "asuna.win_pos.v1";
const SAFE_MARGIN = 48;

export function monitorSignature(width: number, height: number, scaleFactor: number): string {
  return `${Math.round(width)}x${Math.round(height)}@${scaleFactor}`;
}

export function clampWindowPos(
  pos: WinPos,
  winW: number,
  winH: number,
  monitors: MonitorRect[],
): WinPos {
  if (monitors.length === 0) return pos;
  const minX = Math.min(...monitors.map((m) => m.x));
  const minY = Math.min(...monitors.map((m) => m.y));
  const maxX = Math.max(...monitors.map((m) => m.x + m.width));
  const maxY = Math.max(...monitors.map((m) => m.y + m.height));

  const upperX = Math.max(minX, maxX - Math.max(SAFE_MARGIN, Math.min(winW, maxX - minX)));
  const upperY = Math.max(minY, maxY - Math.max(SAFE_MARGIN, Math.min(winH, maxY - minY)));
  return {
    x: Math.round(Math.max(minX, Math.min(upperX, pos.x))),
    y: Math.round(Math.max(minY, Math.min(upperY, pos.y))),
  };
}

export function loadSavedWindowPos(mode: "mini" | "freeroam", signature: string): WinPos | null {
  try {
    const all = JSON.parse(localStorage.getItem(WIN_POS_KEY) || "{}") as Record<string, WinPos>;
    const p = all[`${mode}:${signature}`];
    if (p && Number.isFinite(p.x) && Number.isFinite(p.y)) return p;
    return null;
  } catch {
    return null;
  }
}

export function saveWindowPos(mode: "mini" | "freeroam", signature: string, pos: WinPos): void {
  try {
    const all = JSON.parse(localStorage.getItem(WIN_POS_KEY) || "{}") as Record<string, WinPos>;
    all[`${mode}:${signature}`] = { x: Math.round(pos.x), y: Math.round(pos.y) };
    localStorage.setItem(WIN_POS_KEY, JSON.stringify(all));
  } catch {
    // ignore storage errors
  }
}
