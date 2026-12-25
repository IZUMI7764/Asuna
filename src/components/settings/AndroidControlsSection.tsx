import { useCallback, useEffect, useState } from "react";
import {
  androidCheckRoot,
  androidDeviceInfo,
  androidMedia,
  androidOpenApp,
  androidOpenUrl,
  androidRequestRoot,
  androidScreenshot,
  androidSetControlsEnabled,
  androidSetRootEnabled,
  type AndroidDeviceInfo,
  type RootStatus,
} from "../../lib/androidControl";
import { Button, Field, Input, Notice, Pill, SectionTitle, Surface } from "../ui";

const QUICK_APPS = [
  { id: "youtube", label: "YouTube" },
  { id: "chrome", label: "Chrome" },
  { id: "spotify", label: "Spotify" },
  { id: "settings", label: "Settings" },
];

export function AndroidControlsSection() {
  const [status, setStatus] = useState<RootStatus | null>(null);
  const [deviceInfo, setDeviceInfo] = useState<AndroidDeviceInfo | null>(null);
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState(false);
  const [feedback, setFeedback] = useState<{ tone: "sage" | "danger" | "neutral"; text: string } | null>(null);
  const [customTarget, setCustomTarget] = useState("");

  const refresh = useCallback(async () => {
    setLoading(true);
    try {
      const [root, info] = await Promise.all([androidCheckRoot(), androidDeviceInfo()]);
      setStatus(root);
      setDeviceInfo(info);
    } catch (err) {
      setFeedback({
        tone: "danger",
        text: err instanceof Error ? err.message : "Failed to inspect Android controls.",
      });
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const handleRequestRoot = async () => {
    setBusy(true);
    setFeedback(null);
    try {
      const next = await androidRequestRoot();
      setStatus(next);
      setFeedback({
        tone: next.granted ? "sage" : "danger",
        text: next.message,
      });
      if (next.granted) {
        const info = await androidDeviceInfo();
        setDeviceInfo(info);
      }
    } catch (err) {
      setFeedback({
        tone: "danger",
        text: err instanceof Error ? err.message : "Root request failed.",
      });
    } finally {
      setBusy(false);
    }
  };

  const handleToggleRoot = async () => {
    if (!status) return;
    setBusy(true);
    setFeedback(null);
    try {
      const next = await androidSetRootEnabled(!status.root_enabled);
      setStatus(next);
      setFeedback({ tone: "sage", text: next.message });
    } catch (err) {
      setFeedback({
        tone: "danger",
        text: err instanceof Error ? err.message : "Could not change root setting.",
      });
    } finally {
      setBusy(false);
    }
  };

  const handleToggleControls = async () => {
    if (!status) return;
    setBusy(true);
    setFeedback(null);
    try {
      const next = await androidSetControlsEnabled(!status.controls_enabled);
      setStatus(next);
      setFeedback({
        tone: "neutral",
        text: next.controls_enabled
          ? "Phone controls enabled. Asuna can run actions when you ask."
          : "Phone controls paused.",
      });
    } catch (err) {
      setFeedback({
        tone: "danger",
        text: err instanceof Error ? err.message : "Could not update phone controls.",
      });
    } finally {
      setBusy(false);
    }
  };

  const runQuickAction = async (label: string, fn: () => Promise<{ ok: boolean; stdout: string; stderr: string }>) => {
    setBusy(true);
    setFeedback(null);
    try {
      const res = await fn();
      setFeedback({
        tone: res.ok ? "sage" : "danger",
        text: res.ok ? `${label}: ${res.stdout || "Done"}` : `${label} failed: ${res.stderr || "Denied"}`,
      });
    } catch (err) {
      setFeedback({
        tone: "danger",
        text: err instanceof Error ? err.message : `${label} failed.`,
      });
    } finally {
      setBusy(false);
    }
  };

  if (loading && !status) {
    return (
      <Surface tone="raised" className="p-5 text-sm text-ink-3">
        Checking Android capabilities &amp; root status…
      </Surface>
    );
  }

  return (
    <div className="space-y-5">
      {feedback && (
        <Notice tone={feedback.tone === "sage" ? "neutral" : feedback.tone}>{feedback.text}</Notice>
      )}

      <Surface tone="raised" elevation="soft" className="space-y-4 p-4">
        <div className="flex items-start justify-between gap-3">
          <div>
            <div className="flex items-center gap-2">
              <h3 className="text-sm font-semibold text-ink">Phone Controls</h3>
              <Pill tone={status?.controls_enabled ? "sage" : "neutral"} dot>
                {status?.controls_enabled ? "On" : "Off"}
              </Pill>
            </div>
            <p className="mt-1 text-xs text-ink-2">
              Let Asuna open apps, launch links, control media/volume, read battery info, and (if you opt into root) control your entire screen.
            </p>
          </div>
          <Button
            variant={status?.controls_enabled ? "secondary" : "primary"}
            size="sm"
            disabled={busy}
            onClick={() => void handleToggleControls()}
          >
            {status?.controls_enabled ? "Pause" : "Enable"}
          </Button>
        </div>
      </Surface>

      <Surface tone="raised" elevation="soft" className="space-y-4 p-4">
        <div className="flex items-start justify-between gap-3">
          <div>
            <div className="flex flex-wrap items-center gap-2">
              <h3 className="text-sm font-semibold text-ink">Root Access (Optional)</h3>
              {status?.root_enabled ? (
                <Pill tone="sage" dot>Full Control Active</Pill>
              ) : status?.available ? (
                <Pill tone="honey" dot>Root Detected</Pill>
              ) : (
                <Pill tone="neutral">Standard Mode</Pill>
              )}
            </div>
            <p className="mt-1 text-xs text-ink-2">
              {status?.message || "Checking for su binary…"}
            </p>
            {status?.su_path && (
              <p className="mt-1 text-[11px] text-ink-3 font-mono">
                Binary: {status.su_path}
              </p>
            )}
          </div>
        </div>

        <div className="flex flex-wrap gap-2">
          {status?.available && !status.granted && (
            <Button variant="primary" size="sm" loading={busy} onClick={() => void handleRequestRoot()}>
              Request Root Access
            </Button>
          )}
          {status?.available && status.granted && (
            <>
              <Button
                variant={status.root_enabled ? "primary" : "secondary"}
                size="sm"
                loading={busy}
                onClick={() => void handleToggleRoot()}
              >
                {status.root_enabled ? "Root Control: ON" : "Root Control: OFF"}
              </Button>
              <Button variant="secondary" size="sm" loading={busy} onClick={() => void handleRequestRoot()}>
                Re-test su
              </Button>
            </>
          )}
          <Button variant="secondary" size="sm" disabled={busy} onClick={() => void refresh()}>
            Refresh
          </Button>
        </div>
      </Surface>

      {deviceInfo && (
        <div>
          <SectionTitle>This Phone</SectionTitle>
          <Surface tone="raised" elevation="soft" className="grid grid-cols-2 gap-3 p-4 text-xs">
            <div>
              <p className="text-ink-3">Model</p>
              <p className="mt-0.5 font-semibold text-ink">{deviceInfo.model}</p>
            </div>
            <div>
              <p className="text-ink-3">Android</p>
              <p className="mt-0.5 font-semibold text-ink">{deviceInfo.android_version}</p>
            </div>
            <div>
              <p className="text-ink-3">Battery</p>
              <p className="mt-0.5 font-semibold text-ink">
                {deviceInfo.battery_percent != null ? `${deviceInfo.battery_percent}%` : "Unknown"}
                {deviceInfo.battery_charging ? " (charging)" : ""}
              </p>
            </div>
            <div>
              <p className="text-ink-3">Display</p>
              <p className="mt-0.5 font-semibold text-ink">{deviceInfo.screen_size || "Default"}</p>
            </div>
          </Surface>
        </div>
      )}

      <div>
        <SectionTitle>Quick Test Controls</SectionTitle>
        <Surface tone="raised" elevation="soft" className="space-y-4 p-4">
          <div className="flex flex-wrap gap-2">
            {QUICK_APPS.map((app) => (
              <Button
                key={app.id}
                variant="secondary"
                size="sm"
                disabled={busy || !status?.controls_enabled}
                onClick={() => void runQuickAction(`Open ${app.label}`, () => androidOpenApp(app.id))}
              >
                {app.label}
              </Button>
            ))}
          </div>

          <div className="flex flex-wrap gap-2">
            <Button
              variant="secondary"
              size="sm"
              disabled={busy || !status?.controls_enabled}
              onClick={() => void runQuickAction("Play/Pause", () => androidMedia("play_pause"))}
            >
              Play / Pause
            </Button>
            <Button
              variant="secondary"
              size="sm"
              disabled={busy || !status?.controls_enabled}
              onClick={() => void runQuickAction("Vol +", () => androidMedia("vol_up"))}
            >
              Vol +
            </Button>
            <Button
              variant="secondary"
              size="sm"
              disabled={busy || !status?.controls_enabled}
              onClick={() => void runQuickAction("Vol -", () => androidMedia("vol_down"))}
            >
              Vol -
            </Button>
            <Button
              variant="secondary"
              size="sm"
              disabled={busy || !status?.controls_enabled}
              onClick={() => void runQuickAction("Screenshot", () => androidScreenshot())}
            >
              Screenshot
            </Button>
          </div>

          <div className="flex flex-col gap-2 sm:flex-row sm:items-end">
            <div className="flex-1">
              <Field label="Open URL or app package">
                <Input
                  value={customTarget}
                  onChange={(e) => setCustomTarget(e.target.value)}
                  placeholder="https://example.com or com.spotify.music"
                />
              </Field>
            </div>
            <Button
              variant="primary"
              size="sm"
              disabled={busy || !customTarget.trim() || !status?.controls_enabled}
              onClick={() => {
                const t = customTarget.trim();
                const isUrl = t.includes("://") || (t.includes("/") && !t.startsWith("com."));
                void runQuickAction(isUrl ? "Open URL" : "Open App", () =>
                  isUrl ? androidOpenUrl(t) : androidOpenApp(t),
                );
              }}
            >
              Launch
            </Button>
          </div>
        </Surface>
      </div>
    </div>
  );
}
