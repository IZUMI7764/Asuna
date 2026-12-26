import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  getNativePermissions,
  hasNativeAndroidBridge,
  requestNativeMicPermission,
  type NativePermStatus,
} from "../../lib/androidVoice";
import { Button, Notice, Pill, Surface } from "../ui";

const SPECIAL_ROWS: Array<{ key: keyof NativePermStatus; target: string; label: string; desc: string }> = [
  { key: "defaultAssistant", target: "assistant", label: "Default Digital Assistant", desc: "Summon Asuna over any app" },
  { key: "accessibility", target: "accessibility", label: "Accessibility Service", desc: "Hands-free reading, tapping & typing" },
  { key: "notifListener", target: "notifications", label: "Notification Access", desc: "Read alerts aloud & inline replies" },
  { key: "overlay", target: "overlay", label: "Display Over Other Apps", desc: "Floating bubble / voice pill" },
  { key: "batteryUnrestricted", target: "battery", label: "Battery Unrestricted", desc: "Prevents Android killing standby" },
  { key: "writeSettings", target: "write_settings", label: "Modify System Settings", desc: "Direct screen brightness control" },
  { key: "dnd", target: "dnd", label: "Do Not Disturb Access", desc: "Toggle DND hands-free" },
];

export function AndroidPermissionsStep() {
  const [perms, setPerms] = useState<NativePermStatus | null>(null);
  const [rootAvailable, setRootAvailable] = useState(false);
  const [statusMsg, setStatusMsg] = useState<string | null>(null);

  const refresh = useCallback(() => {
    setPerms(getNativePermissions());
    invoke<{ available: boolean }>("android_check_root")
      .then((r) => setRootAvailable(r.available))
      .catch(() => {});
  }, []);

  useEffect(() => {
    refresh();
    const onVis = () => {
      if (document.visibilityState === "visible") refresh();
    };
    document.addEventListener("visibilitychange", onVis);
    return () => document.removeEventListener("visibilitychange", onVis);
  }, [refresh]);

  const openPerm = (target: string) => {
    const w = window as Window & { AsunaNative?: { openPermSettings?: (k: string) => void } };
    if (w.AsunaNative?.openPermSettings) {
      w.AsunaNative.openPermSettings(target);
      return;
    }
    void invoke("android_open_permission", { target }).catch(() => {});
  };

  const grantAllRoot = async () => {
    setStatusMsg("Granting permissions via root…");
    try {
      await invoke("android_grant_all_root_permissions");
      setStatusMsg("All runtime permissions granted!");
      refresh();
    } catch (err) {
      setStatusMsg(err instanceof Error ? err.message : "Root grant failed.");
    }
  };

  return (
    <div className="space-y-3">
      <Notice tone="info">
        Grant the permissions you want for hands-free control. Rows update automatically when you return from Settings — or tap <strong>Finish</strong> to skip for now.
      </Notice>

      {rootAvailable && (
        <Button variant="primary" size="sm" onClick={() => void grantAllRoot()} className="w-full">
          Grant Everything Automatically (Root)
        </Button>
      )}

      {statusMsg && <p className="text-xs text-ink-2">{statusMsg}</p>}

      {hasNativeAndroidBridge() && (
        <Surface tone="raised" elevation="soft" className="divide-y divide-line p-3">
          <div className="flex items-center justify-between gap-2 pb-2">
            <div>
              <p className="text-xs font-semibold text-ink">Microphone</p>
              <p className="text-[11px] text-ink-3">Voice chat, commands & barge-in</p>
            </div>
            {perms?.mic ? (
              <Pill tone="sage" size="xs">Granted</Pill>
            ) : (
              <Button variant="secondary" size="sm" onClick={() => { requestNativeMicPermission(); setTimeout(refresh, 800); }}>
                Allow
              </Button>
            )}
          </div>
          {SPECIAL_ROWS.map((row) => {
            const granted = Boolean(perms?.[row.key]);
            return (
              <div key={row.key} className="flex items-center justify-between gap-2 py-2">
                <div className="min-w-0">
                  <p className="text-xs font-semibold text-ink">{row.label}</p>
                  <p className="text-[11px] text-ink-3">{row.desc}</p>
                </div>
                {granted ? (
                  <Pill tone="sage" size="xs">On</Pill>
                ) : (
                  <Button variant="secondary" size="sm" onClick={() => openPerm(row.target)}>
                    Open
                  </Button>
                )}
              </div>
            );
          })}
        </Surface>
      )}
    </div>
  );
}
