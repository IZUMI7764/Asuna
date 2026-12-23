import { useEffect, useState } from "react";
import {
  agentUsageStatus,
  assistGetStatus,
  assistSetGuardMode,
  bodyGetWardrobe,
  bodySetOutfit,
  cdpGetStatus,
  cdpLaunchBrowser,
  heartGetStatus,
  heartSetCareMode,
  heartSetSharedSilence,
  mediaPlaySong,
  momentsEndWatch,
  momentsGetStatus,
  momentsSetFocusBuddy,
  momentsStartWatch,
  setWatchAlongEnabled,
  presenceGetConfig,
  presenceGetWakeLauncher,
  presenceSetAutostart,
  presenceSetHotkey,
  presenceSetOverlayEnabled,
  presenceSetTrayFirst,
  presenceSetWakeLauncher,
  presenceSetWakeNames,
  soulGetStatus,
  soulPrivacyLock,
  voiceIdentityGet,
  voiceIdentitySet,
} from "../../api/tauri";
import type { AgentUsageStatus, OutfitPreset, PresenceConfig } from "../../api/tauri";
import { Button, Field, Input, Notice, SectionTitle, Surface } from "../ui";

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
  onToggle: (next: boolean) => void | Promise<void>;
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
        onClick={() => void onToggle(!checked)}
        className={`relative inline-flex h-6 w-11 shrink-0 cursor-pointer items-center rounded-full transition-colors ${
          checked ? "bg-accent-500" : "bg-well-2"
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
  const [voiceIdentity, setVoiceIdentity] = useState<Record<string, unknown>>({});
  const [wakeAckEnabled, setWakeAckEnabled] = useState(true);
  const [privacyLocked, setPrivacyLocked] = useState(false);
  const [sharedSilence, setSharedSilence] = useState(false);
  const [careMode, setCareMode] = useState(false);
  const [guardMode, setGuardMode] = useState(true);
  const [focusBuddy, setFocusBuddy] = useState(false);
  const [watchAlong, setWatchAlong] = useState(false);
  const [wakeLauncher, setWakeLauncher] = useState(false);
  const [outfits, setOutfits] = useState<OutfitPreset[]>([]);
  const [activeOutfitId, setActiveOutfitId] = useState("casual_day");
  const [autoOutfit, setAutoOutfit] = useState(true);
  const [savingMsg, setSavingMsg] = useState<string | null>(null);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [usage, setUsage] = useState<AgentUsageStatus | null>(null);
  const [usageLoading, setUsageLoading] = useState(false);
  const [cdpActive, setCdpActive] = useState(false);
  const [cdpBusy, setCdpBusy] = useState(false);

  const refreshCdp = () => {
    cdpGetStatus()
      .then((ok) => setCdpActive(Boolean(ok)))
      .catch(() => setCdpActive(false));
  };

  const refreshUsage = () => {
    setUsageLoading(true);
    agentUsageStatus()
      .then((u) => setUsage(u))
      .catch(() => {})
      .finally(() => setUsageLoading(false));
  };

  useEffect(() => {
    presenceGetConfig()
      .then((cfg) => {
        setPresence(cfg);
        setWakeInput((cfg.wake_names || []).join(", "));
        setHotkeyInput(cfg.global_hotkey || "Alt+Shift+A");
      })
      .catch(() => {});
    presenceGetWakeLauncher()
      .then((on) => setWakeLauncher(Boolean(on)))
      .catch(() => {});
    refreshUsage();
    refreshCdp();
    voiceIdentityGet()
      .then((v) => {
        const idObj = (v.identity ?? {}) as Record<string, unknown>;
        setVoiceIdentity(idObj);
        if (typeof idObj.wake_ack_enabled === "boolean") {
          setWakeAckEnabled(idObj.wake_ack_enabled);
        }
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
    assistGetStatus()
      .then((a) => setGuardMode(Boolean(a.guard_enabled)))
      .catch(() => {});
    momentsGetStatus()
      .then((m) => {
        setFocusBuddy(Boolean(m.focus_buddy_active));
        const activeWatch = m.active_watch as { active?: boolean } | null | undefined;
        const active = Boolean(activeWatch?.active);
        setWatchAlong(active);
        void setWatchAlongEnabled(active).catch(() => {});
      })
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
    setErrorMsg(null);
    setSavingMsg(msg);
    window.setTimeout(() => setSavingMsg(null), 2200);
  };

  const runToggle = async (fn: () => Promise<void>, okMsg: string) => {
    try {
      setErrorMsg(null);
      await fn();
      window.dispatchEvent(new Event("asuna:modes-changed"));
      flash(okMsg);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    }
  };

  return (
    <div className="space-y-6">
      {errorMsg && <Notice tone="danger">{errorMsg}</Notice>}
      {savingMsg && <Notice tone="neutral">{savingMsg}</Notice>}

      <div>
        <SectionTitle>Presence, startup &amp; wake-word</SectionTitle>
        <Surface tone="raised" elevation="soft" className="divide-y divide-line/60 p-4">
          <ToggleRow
            title="Tray-first living"
            description="Start silently in the system tray with the window hidden until summoned."
            checked={presence.tray_first}
            onToggle={(next) =>
              runToggle(async () => {
                setPresence(await presenceSetTrayFirst(next));
              }, next ? "Tray-first enabled" : "Tray-first disabled")
            }
          />
          <ToggleRow
            title="Summon anywhere overlay"
            description="Float Asuna over any app or game without stealing focus."
            checked={presence.overlay_enabled}
            onToggle={(next) =>
              runToggle(async () => {
                setPresence(await presenceSetOverlayEnabled(next));
              }, next ? "Overlay summon enabled" : "Overlay summon disabled")
            }
          />
          <ToggleRow
            title="Auto-start on Windows login"
            description="Registers Asuna (--tray) in Windows Startup Apps / Task Manager."
            checked={presence.auto_start}
            onToggle={(next) =>
              runToggle(async () => {
                setPresence(await presenceSetAutostart(next));
              }, next ? "Added to Windows Startup Apps" : "Removed from Windows Startup Apps")
            }
          />
          <ToggleRow
            title="Always-on OS wake launcher"
            description="Runs a tiny silent Windows listener so saying &ldquo;Asuna&rdquo; launches her even when closed."
            checked={wakeLauncher}
            onToggle={(next) =>
              runToggle(async () => {
                const res = await presenceSetWakeLauncher(next);
                setWakeLauncher(res);
              }, next ? "OS wake launcher active & added to startup" : "OS wake launcher stopped")
            }
          />
          <ToggleRow
            title="Wake-word spoken ack (&ldquo;Yes?&rdquo;)"
            description="Answer softly in her voice right when called before the window opens."
            checked={wakeAckEnabled}
            onToggle={(next) =>
              runToggle(async () => {
                const updated = { ...voiceIdentity, wake_ack_enabled: next };
                await voiceIdentitySet(updated);
                setVoiceIdentity(updated);
                setWakeAckEnabled(next);
              }, next ? "Wake ack enabled" : "Wake ack disabled")
            }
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
                  onClick={() =>
                    void runToggle(async () => {
                      setPresence(await presenceSetHotkey(hotkeyInput.trim()));
                    }, "Global hotkey updated")
                  }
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
                  onClick={() =>
                    void runToggle(async () => {
                      const names = wakeInput
                        .split(",")
                        .map((s) => s.trim())
                        .filter(Boolean);
                      setPresence(await presenceSetWakeNames(names));
                    }, "Wake-word nicknames updated")
                  }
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
            onToggle={(next) =>
              runToggle(async () => {
                setPrivacyLocked(await soulPrivacyLock(next));
              }, next ? "Privacy lock enabled" : "Privacy lock disabled")
            }
          />
          <ToggleRow
            title="Shared silence"
            description="Stay calmly present without speaking until you speak first."
            checked={sharedSilence}
            onToggle={(next) =>
              runToggle(async () => {
                setSharedSilence(await heartSetSharedSilence(next));
              }, next ? "Shared silence enabled" : "Shared silence disabled")
            }
          />
          <ToggleRow
            title="Care mode"
            description="Softer tone, practical offers, and no teasing until you feel better."
            checked={careMode}
            onToggle={(next) =>
              runToggle(async () => {
                setCareMode(await heartSetCareMode(next, next ? "enabled in settings" : undefined));
              }, next ? "Care mode enabled" : "Care mode disabled")
            }
          />
          <ToggleRow
            title="Silent guard mode"
            description="Quietly notice errors or failed builds on screen without interrupting."
            checked={guardMode}
            onToggle={(next) =>
              runToggle(async () => {
                setGuardMode(await assistSetGuardMode(next));
              }, next ? "Silent guard enabled" : "Silent guard disabled")
            }
          />
          <ToggleRow
            title="Co-working focus buddy"
            description="Quiet working-together presence with minimal interruptions."
            checked={focusBuddy}
            onToggle={(next) =>
              runToggle(async () => {
                setFocusBuddy(await momentsSetFocusBuddy(next));
              }, next ? "Focus buddy enabled" : "Focus buddy disabled")
            }
          />
          <ToggleRow
            title="Watch-along mode"
            description="Keep Asuna quiet during a show or movie and react only when talked to."
            checked={watchAlong}
            onToggle={(next) =>
              runToggle(async () => {
                if (next) {
                  await momentsStartWatch("Current watch session");
                } else {
                  await momentsEndWatch();
                }
                await setWatchAlongEnabled(next);
                setWatchAlong(next);
              }, next ? "Watch-along enabled" : "Watch-along ended")
            }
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
              onToggle={(next) =>
                runToggle(async () => {
                  const active = await bodySetOutfit(activeOutfitId, next);
                  setAutoOutfit(next);
                  setActiveOutfitId(active.id);
                }, next ? "Auto outfit enabled" : "Manual outfit mode")
              }
            />
            <div className="flex flex-wrap gap-2">
              {outfits.map((o) => {
                const selected = o.id === activeOutfitId;
                return (
                  <button
                    key={o.id}
                    type="button"
                    onClick={() =>
                      void runToggle(async () => {
                        const active = await bodySetOutfit(o.id, false);
                        setAutoOutfit(false);
                        setActiveOutfitId(active.id);
                      }, `Switched to ${o.name}`)
                    }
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
      <div>
        <SectionTitle>API &amp; usage status</SectionTitle>
        <Surface tone="raised" elevation="soft" className="space-y-2.5 p-4 text-xs">
          <div className="flex items-center justify-between gap-2">
            <span className="font-medium text-ink">
              Agent: {usage ? `${usage.preset} / ${usage.model || "default"}` : "Loading…"}
            </span>
            <Button variant="secondary" loading={usageLoading} onClick={refreshUsage}>
              Refresh
            </Button>
          </div>
          {usage && (
            <>
              <div className="flex flex-wrap gap-3 text-ink-2">
                <span>
                  Quota:{" "}
                  <strong className={usage.rate_limited ? "text-clay-700" : "text-sage-700"}>
                    {usage.rate_limited ? "Free limit reached" : "OK"}
                  </strong>
                </span>
                <span>
                  Daemon:{" "}
                  <strong className={usage.daemon_online ? "text-sage-700" : "text-honey-700"}>
                    {usage.daemon_online ? "Online" : "Offline"}
                  </strong>
                </span>
                <span>
                  Turns: {usage.turns_today} today / {usage.total_turns} total
                </span>
                {usage.avg_latency_ms > 0 && (
                  <span>Avg: {(usage.avg_latency_ms / 1000).toFixed(1)}s</span>
                )}
                <span>Errors: {usage.recent_errors}</span>
                <span>
                  Saved images: {usage.generated_images_count} ({usage.generated_images_mb} MB)
                </span>
              </div>
              {Object.keys(usage.all_agents || {}).length > 0 && (
                <div className="flex flex-wrap gap-2 pt-1 text-[11px] text-ink-3">
                  {Object.entries(usage.all_agents).map(([name, m]) => (
                    <span key={name} className="rounded bg-surface-2 px-2 py-0.5">
                      {name}: {m.turns_today} today · {m.errors_today} err
                    </span>
                  ))}
                </div>
              )}
              {usage.last_error && (
                <p className="rounded-lg bg-surface-2 px-3 py-2 text-clay-700">
                  Last error: {usage.last_error}
                </p>
              )}
            </>
          )}
        </Surface>
      </div>

      <div>
        <SectionTitle>Browser automation (CDP)</SectionTitle>
        <Surface tone="raised" elevation="soft" className="flex items-center justify-between gap-4 p-4">
          <div className="min-w-0">
            <div className="flex items-center gap-2">
              <p className="text-sm font-medium text-ink">Chromium DOM Mode (port 9222)</p>
              <span
                className={`rounded-full px-2 py-0.5 text-[11px] font-medium ${
                  cdpActive ? "bg-sage-100 text-sage-700" : "bg-surface-2 text-ink-3"
                }`}
              >
                {cdpActive ? "Connected" : "Inactive"}
              </span>
            </div>
            <p className="text-xs text-ink-3">
              Launches Brave/Chrome/Edge with a dedicated Asuna profile for reliable DOM-based DMs &amp; emoji reactions.
            </p>
          </div>
          <div className="flex shrink-0 items-center gap-2">
            <Button variant="secondary" onClick={refreshCdp} disabled={cdpBusy}>
              Check
            </Button>
            <Button
              variant="primary"
              disabled={cdpBusy}
              onClick={() => {
                setCdpBusy(true);
                void runToggle(async () => {
                  await cdpLaunchBrowser();
                  setTimeout(refreshCdp, 1800);
                }, "Launched CDP browser on port 9222").finally(() => setCdpBusy(false));
              }}
            >
              {cdpActive ? "Open tab" : "Launch CDP"}
            </Button>
          </div>
        </Surface>
      </div>

      <div>
        <SectionTitle>Music &amp; YouTube auto-play</SectionTitle>
        <Surface tone="raised" elevation="soft" className="flex items-center justify-between gap-4 p-4">
          <div className="min-w-0">
            <p className="text-sm font-medium text-ink">Play Song of the Day on YouTube</p>
            <p className="text-xs text-ink-3">
              Opens and starts playing Asuna&rsquo;s daily pick (or any song she suggests via [play_song: ...]).
            </p>
          </div>
          <Button
            variant="secondary"
            onClick={() =>
              void runToggle(async () => {
                await mediaPlaySong();
              }, "Opening Song of the Day on YouTube")
            }
          >
            Play now
          </Button>
        </Surface>
      </div>
    </div>
  );
}
