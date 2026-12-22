import { useEffect, useState } from "react";
import { agentUsageStatus } from "../../api/tauri";
import type { AgentUsageStatus } from "../../api/tauri";
import { Button, Notice, SectionTitle, Surface } from "../ui";

function KpiTile({
  label,
  value,
  sub,
  tone = "default",
}: {
  label: string;
  value: string;
  sub?: string;
  tone?: "default" | "good" | "warn";
}) {
  const valueClass =
    tone === "good"
      ? "text-sage-700"
      : tone === "warn"
        ? "text-clay-500"
        : "text-ink";
  return (
    <Surface
      tone="raised"
      elevation="soft"
      className="asuna-card-lift p-4 transition-all duration-300"
    >
      <p className="text-[11px] font-medium uppercase tracking-wider text-ink-3">{label}</p>
      <p className={`mt-1 text-2xl font-bold tabular-nums ${valueClass}`}>{value}</p>
      {sub && <p className="mt-0.5 text-[11px] text-ink-3">{sub}</p>}
    </Surface>
  );
}

function HealthDonut({
  ok,
  errors,
  rateLimits,
}: {
  ok: number;
  errors: number;
  rateLimits: number;
}) {
  const total = Math.max(1, ok + errors + rateLimits);
  const r = 42;
  const c = 2 * Math.PI * r;
  const okLen = (ok / total) * c;
  const errLen = (errors / total) * c;
  const rlLen = (rateLimits / total) * c;
  const successPct = Math.round((ok / total) * 100);

  return (
    <div className="flex items-center gap-6">
      <svg viewBox="0 0 110 110" className="h-28 w-28 shrink-0 -rotate-90">
        <circle cx="55" cy="55" r={r} fill="none" stroke="var(--color-well-2)" strokeWidth="12" />
        <circle
          cx="55"
          cy="55"
          r={r}
          fill="none"
          stroke="var(--color-sage-500)"
          strokeWidth="12"
          strokeLinecap="round"
          strokeDasharray={`${okLen} ${c}`}
          className="transition-all duration-700 ease-out"
        />
        {errLen > 0 && (
          <circle
            cx="55"
            cy="55"
            r={r}
            fill="none"
            stroke="var(--color-clay-500)"
            strokeWidth="12"
            strokeDasharray={`${errLen} ${c}`}
            strokeDashoffset={-okLen}
            className="transition-all duration-700 ease-out"
          />
        )}
        {rlLen > 0 && (
          <circle
            cx="55"
            cy="55"
            r={r}
            fill="none"
            stroke="var(--color-accent-500)"
            strokeWidth="12"
            strokeDasharray={`${rlLen} ${c}`}
            strokeDashoffset={-(okLen + errLen)}
            className="transition-all duration-700 ease-out"
          />
        )}
        <text
          x="55"
          y="59"
          textAnchor="middle"
          transform="rotate(90 55 55)"
          fill="var(--color-ink)"
          fontSize="18"
          fontWeight="700"
        >
          {successPct}%
        </text>
      </svg>
      <div className="space-y-1.5 text-xs text-ink-2">
        <div className="flex items-center gap-2">
          <span className="h-2.5 w-2.5 rounded-full bg-sage-500" />
          Healthy turns: <strong className="text-ink">{ok}</strong>
        </div>
        <div className="flex items-center gap-2">
          <span className="h-2.5 w-2.5 rounded-full bg-clay-500" />
          Errors: <strong className="text-ink">{errors}</strong>
        </div>
        <div className="flex items-center gap-2">
          <span className="h-2.5 w-2.5 rounded-full bg-accent-500" />
          Rate limits: <strong className="text-ink">{rateLimits}</strong>
        </div>
      </div>
    </div>
  );
}

export function AnalyticsDashboard() {
  const [usage, setUsage] = useState<AgentUsageStatus | null>(null);
  const [loading, setLoading] = useState(false);

  const load = () => {
    setLoading(true);
    agentUsageStatus()
      .then((u) => setUsage(u))
      .catch(() => {})
      .finally(() => setLoading(false));
  };

  useEffect(() => {
    load();
    const id = window.setInterval(load, 15000);
    return () => window.clearInterval(id);
  }, []);

  const agents = Object.entries(usage?.all_agents ?? {});
  const maxTurns = Math.max(1, ...agents.map(([, m]) => m.total_turns), usage?.total_turns ?? 1);
  const totalErr = agents.reduce((acc, [, m]) => acc + m.errors_today, 0);
  const totalRl = agents.reduce((acc, [, m]) => acc + m.rate_limits_today, 0);
  const totalToday = Math.max(
    usage?.turns_today ?? 0,
    agents.reduce((acc, [, m]) => acc + m.turns_today, 0),
  );
  const okCount = Math.max(0, totalToday - totalErr);

  return (
    <div className="asuna-fade-up space-y-6">
      <div className="flex items-center justify-between gap-3">
        <div>
          <p className="text-sm font-semibold text-ink">
            Active: {usage ? `${usage.preset} / ${usage.model || "default"}` : "Loading…"}
          </p>
          <p className="text-xs text-ink-3">Auto-refreshes every 15s across every connected agent.</p>
        </div>
        <Button variant="secondary" loading={loading} onClick={load}>
          Refresh
        </Button>
      </div>

      <div className="grid grid-cols-2 gap-3 sm:grid-cols-3">
        <KpiTile
          label="Turns Today"
          value={String(totalToday)}
          sub={`${usage?.total_turns ?? 0} total`}
        />
        <KpiTile
          label="Avg Latency"
          value={usage && usage.avg_latency_ms > 0 ? `${(usage.avg_latency_ms / 1000).toFixed(1)}s` : "—"}
          sub="Response speed"
        />
        <KpiTile
          label="Quota Health"
          value={usage?.rate_limited ? "Limited" : "OK"}
          tone={usage?.rate_limited ? "warn" : "good"}
          sub={usage?.rate_limited ? "Hit free/API limit" : "Ready"}
        />
        <KpiTile
          label="Daemon"
          value={usage?.daemon_online ? "Online" : "Offline"}
          tone={usage?.daemon_online ? "good" : "warn"}
          sub={`Queue: ${usage?.daemon_queue_len ?? 0}`}
        />
        <KpiTile
          label="Errors"
          value={String(usage?.recent_errors ?? 0)}
          tone={(usage?.recent_errors ?? 0) > 0 ? "warn" : "default"}
          sub="Recent & today"
        />
        <KpiTile
          label="Saved Art"
          value={String(usage?.generated_images_count ?? 0)}
          sub={`${usage?.generated_images_mb ?? 0} MB on disk`}
        />
      </div>

      <div>
        <SectionTitle>Reliability overview</SectionTitle>
        <Surface tone="raised" elevation="soft" className="p-5">
          <HealthDonut ok={okCount} errors={totalErr} rateLimits={totalRl} />
        </Surface>
      </div>

      <div>
        <SectionTitle>Per-agent activity</SectionTitle>
        <Surface tone="raised" elevation="soft" className="space-y-3 p-5">
          {agents.length === 0 ? (
            <p className="text-xs text-ink-3">
              No turns recorded yet — chat with Asuna and every connected agent will show up here automatically.
            </p>
          ) : (
            agents.map(([name, m]) => {
              const pct = Math.max(4, Math.round((m.total_turns / maxTurns) * 100));
              const avgSec = m.avg_latency_ms > 0 ? `${(m.avg_latency_ms / 1000).toFixed(1)}s` : "—";
              return (
                <div key={name} className="space-y-1">
                  <div className="flex items-center justify-between text-xs">
                    <span className="font-semibold capitalize text-ink">{name}</span>
                    <span className="tabular-nums text-ink-3">
                      {m.turns_today} today · {m.total_turns} total · {m.errors_today} err · {avgSec}
                    </span>
                  </div>
                  <div className="h-3 w-full overflow-hidden rounded-full bg-well">
                    <div
                      className="h-full rounded-full bg-gradient-to-r from-accent-500 to-peach-300 transition-all duration-700 ease-out"
                      style={{ width: `${pct}%` }}
                    />
                  </div>
                </div>
              );
            })
          )}
        </Surface>
      </div>

      {usage?.last_error && (
        <Notice tone="danger">Last error: {usage.last_error}</Notice>
      )}
    </div>
  );
}
