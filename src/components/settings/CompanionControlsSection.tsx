import { useEffect, useState } from "react";
import {
  assistSetGuardMode,
  bodyGetWardrobe,
  bodySetOutfit,
  heartGetStatus,
  heartSetCareMode,
  heartSetSharedSilence,
  momentsGetStatus,
  momentsSetFocusBuddy,
  presenceGetConfig,
  presenceSetAutostart,
  presenceSetHotkey,
  presenceSetOverlayEnabled,
  presenceSetTrayFirst,
  presenceSetWakeNames,
  soulGetStatus,
  soulPrivacyLock,
} from "../../api/tauri";
import type { OutfitPreset, PresenceConfig } from "../../api/tauri";
import { Button, Field, Input, SectionTitle, Surface } from "../ui";

function ToggleRow({
  title,
  description,
  checked,
  disabled,
  onToggle,
}: {
  title: string;
  description: string;
  checked: boolean;
  disabled?: boolean;
  onToggle: (next: boolean) => void;
}) {
  return (
    <div className="flex items-center justify-between gap-4 py-2.5">
      <div className="min-w-0">
        <p className="text-sm font-medium text-ink">{title}</p>
        <p className="text-xs text-ink-3">{description}</p>
      </div>
      <button
        type="button"
        role="switch"
        aria-checked={checked}
        disabled={disabled}
        onClick={() => onToggle(!checked)}
        className={`relative inline-flex h-6 w-11 shrink-0 cursor-pointer items-center rounded-full transition-colors ${
          checked ? "bg-accent-500" : "bg-surface-3"
        } ${disabled ? "opacity-50" : ""}`}
      >
        <span
          className={`inline-block h-4 w-4 transform rounded-full bg-white shadow transition-transform ${
            checked ? "translate-x-6" : "translate-x-1"
          }`}
        />
      </button>
    </div>
  );
}

export function CompanionControlsSection() {
  const [presence, setPresence] = useState<PresenceConfig>({
    wake_names: ["asuna", "hey asuna"],
    tray_first: false,
    overlay_enabled: true,
    global_hotkey: "Alt+Shift+A",
    auto_start: false,
  });
  const [wakeInput, setWakeInput] = useState("asuna, hey asuna");
  const [hotkeyInput, setHotkeyInput] = useState("Alt+Shift+A");
  const [privacyLocked, setPrivacyLocked] = useState(false);
  const [sharedSilence, setSharedSilence] = useState(false);
  const [careMode, setCareMode] = useState(false);
  const [guardMode, setGuardMode] = useState(true);
  const [focusBuddy, setFocusBuddy] = useState(false);
  const [outfits, setOutfits] = useState<OutfitPreset[]>([]);
  const [activeOutfitId, setActiveOutfitId] = useState("casual_day");
  const [autoOutfit, setAutoOutfit] = useState(true);
  const [savingMsg, setSavingMsg] = useState<string | null>(null);

  useEffect(() => {
    presenceGetConfig()
      .then((cfg) => {
        setPresence(cfg);
        setWakeInput((cfg.wake_names || []).join(", "));
        setHotkeyInput(cfg.global_hotkey || "Alt+Shift+A");
      })
      .catch(() => {});
    soulGetStatus()
      .then((s) => setPrivacyLocked(Boolean(s.privacy_locked)))
      .catch(() => {});
    heartGetStatus()
      .then((h) => {
        setSharedSilence(Boolean(h.shared_silence));
        setCareMode(Boolean(h.care_mode));
      })
      .catch(() => {});
    momentsGetStatus()
      .then((m) => setFocusBuddy(Boolean(m.focus_buddy_active)))
      .catch(() => {});
    bodyGetWardrobe()
      .then((w) => {
        setOutfits(w.outfits || []);
        setActiveOutfitId(w.active?.id || "casual_day");
        setAutoOutfit(Boolean(w.auto_outfit));
      })
      .catch(() => {});
  }, []);

  const flash = (msg: string) => {
    setSavingMsg(msg);
    window.setTimeout(() => setSavingMsg(null), 2000);
  };

  return (
    <div className="space-y-6 pt-4">
      <div>
        <SectionTitle>Presence &amp; wake-word</SectionTitle>
        <Surface tone="raised" elevation="soft" className="divide-y divide-line/60 p-4">
          <ToggleRow
            title="Tray-first living"
            description="Start silently in the system tray with the overlay hidden."
            checked={presence.tray_first}
            onToggle={async (next) => {
              const cfg = await presenceSetTrayFirst(next);
              setPresence(cfg);
              flash("Saved tray-first setting");
            }}
          />
          <ToggleRow
            title="Summon anywhere overlay"
            description="Allow floating avatar over any app or game without stealing focus."
            checked={presence.overlay_enabled}
            onToggle={async (next) => {
              const cfg = await presenceSetOverlayEnabled(next);
              setPresence(cfg);
              flash("Saved overlay setting");
            }}
          />
          <ToggleRow
            title="Auto-start on Windows login"
            description="Quietly launch Asuna in the tray when Windows starts."
            checked={presence.auto_start}
            onToggle={async (next) => {
              const cfg = await presenceSetAutostart(next);
              setPresence(cfg);
              flash("Saved auto-start setting");
            }}
          />
          <div className="space-y-3 pt-3">
            <Field label="Global summon hotkey" hint="Default: Alt+Shift+A">
              <div className="flex gap-2">
                <Input
                  value={hotkeyInput}
                  onChange={(e) => setHotkeyInput(e.target.value)}
                  placeholder="Alt+Shift+A"
                />
                <Button
                  variant="secondary"
                  onClick={async () => {
                    const cfg = await presenceSetHotkey(hotkeyInput.trim());
                    setPresence(cfg);
                    flash("Hotkey updated");
                  }}
                >
                  Save
                </Button>
              </div>
            </Field>
            <Field label="Wake-word nicknames" hint="Comma-separated names that wake Asuna.">
              <div className="flex gap-2">
                <Input
                  value={wakeInput}
                  onChange={(e) => setWakeInput(e.target.value)}
                  placeholder="asuna, hey asuna"
                />
                <Button
                  variant="secondary"
                  onClick={async () => {
                    const names = wakeInput
                      .split(",")
                      .map((s) => s.trim())
                      .filter(Boolean);
                    const cfg = await presenceSetWakeNames(names);
                    setPresence(cfg);
                    flash("Wake names updated");
                  }}
                >
                  Save
                </Button>
              </div>
            </Field>
          </div>
        </Surface>
      </div>

      <div>
        <SectionTitle>Mood, privacy &amp; quiet modes</SectionTitle>
        <Surface tone="raised" elevation="soft" className="divide-y divide-line/60 p-4">
          <ToggleRow
            title="Privacy lock"
            description="Hide memories, journal &amp; vault notes and pause proactive check-ins."
            checked={privacyLocked}
            onToggle={async (next) => {
              const res = await soulPrivacyLock(next);
              setPrivacyLocked(res);
              flash(res ? "Privacy lock enabled" : "Privacy lock disabled");
            }}
          />
          <ToggleRow
            title="Shared silence"
            description="Stay calmly present without speaking until you speak first."
            checked={sharedSilence}
            onToggle={async (next) => {
              const res = await heartSetSharedSilence(next);
              setSharedSilence(res);
              flash(res ? "Shared silence on" : "Shared silence off");
            }}
          />
          <ToggleRow
            title="Care mode"
            description="Softer tone, practical offers, and no teasing until you feel better."
            checked={careMode}
            onToggle={async (next) => {
              const res = await heartSetCareMode(next, next ? "enabled in settings" : undefined);
              setCareMode(res);
              flash(res ? "Care mode on" : "Care mode off");
            }}
          />
          <ToggleRow
            title="Silent guard mode"
            description="Quietly notice errors or failed builds on screen without interrupting."
            checked={guardMode}
            onToggle={async (next) => {
              const res = await assistSetGuardMode(next);
              setGuardMode(res);
              flash(res ? "Silent guard on" : "Silent guard off");
            }}
          />
          <ToggleRow
            title="Co-working focus buddy"
            description="Quiet working-together presence with minimal interruptions."
            checked={focusBuddy}
            onToggle={async (next) => {
              const res = await momentsSetFocusBuddy(next);
              setFocusBuddy(res);
              flash(res ? "Focus buddy on" : "Focus buddy off");
            }}
          />
        </Surface>
      </div>

      {outfits.length > 0 && (
        <div>
          <SectionTitle>Wardrobe &amp; outfit styling</SectionTitle>
          <Surface tone="raised" elevation="soft" className="space-y-3 p-4">
            <ToggleRow
              title="Auto time-of-day outfit"
              description="Switch Asuna's look automatically between day, gaming evening, and night."
              checked={autoOutfit}
              onToggle={async (next) => {
                setAutoOutfit(next);
                const active = await bodySetOutfit(activeOutfitId, next);
                setActiveOutfitId(active.id);
                flash(next ? "Auto outfit enabled" : "Manual outfit mode");
              }}
            />
            <div className="flex flex-wrap gap-2">
              {outfits.map((o) => {
                const selected = o.id === activeOutfitId;
                return (
                  <button
                    key={o.id}
                    type="button"
                    onClick={async () => {
                      const active = await bodySetOutfit(o.id, false);
                      setAutoOutfit(false);
                      setActiveOutfitId(active.id);
                      flash(`Switched to ${active.name}`);
                    }}
                    className={`rounded-lg border px-3 py-1.5 text-xs font-medium transition-colors ${
                      selected
                        ? "border-accent-500 bg-accent-500/15 text-accent-600"
                        : "border-line bg-surface-2 text-ink-2 hover:text-ink"
                    }`}
                  >
                    {o.name}
                  </button>
                );
              })}
            </div>
          </Surface>
        </div>
      )}

      {savingMsg && <p className="text-xs font-medium text-accent-600">{savingMsg}</p>}
    </div>
  );
}
