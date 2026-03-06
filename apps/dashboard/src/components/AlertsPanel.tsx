import { useEffect, useState, useCallback } from "react";
import { supabase } from "../lib/supabase";
import type { AlertLog } from "../types/alerts";

function relativeTime(iso: string): string {
  const diff = Date.now() - new Date(iso).getTime();
  const mins = Math.floor(diff / 60_000);
  if (mins < 1) return "just now";
  if (mins < 60) return `${mins}m ago`;
  const hrs = Math.floor(mins / 60);
  if (hrs < 24) return `${hrs}h ago`;
  const days = Math.floor(hrs / 24);
  return `${days}d ago`;
}

function ruleTypeBadgeClass(ruleType: string): string {
  switch (ruleType) {
    case "price_divergence": return "bg-blue-900/40 text-blue-400 border border-blue-800";
    case "ratio_watchdog": return "bg-amber-900/40 text-amber-400 border border-amber-800";
    case "throughput_breach": return "bg-red-900/40 text-red-400 border border-red-800";
    default: return "bg-zinc-800 text-zinc-400 border border-zinc-700";
  }
}

function formatRuleType(ruleType: string): string {
  switch (ruleType) {
    case "price_divergence": return "Price Divergence";
    case "ratio_watchdog": return "Ratio Watchdog";
    case "throughput_breach": return "Throughput Breach";
    default: return ruleType.replace(/_/g, " ").replace(/\b\w/g, (c) => c.toUpperCase());
  }
}

function formatTriggerValues(values: Record<string, unknown>): string {
  return Object.entries(values)
    .map(([k, v]) => {
      const label = k.replace(/_/g, " ");
      if (typeof v === "number") return `${label}: ${v.toFixed(2)}`;
      return `${label}: ${String(v)}`;
    })
    .join(" · ");
}

function AlertCard({
  alert,
  onAcknowledge,
}: {
  alert: AlertLog;
  onAcknowledge: (id: string) => void;
}) {
  const [enrichmentOpen, setEnrichmentOpen] = useState(false);
  const [impactOpen, setImpactOpen] = useState(false);
  const [acking, setAcking] = useState(false);

  const handleAck = async () => {
    if (acking) return;
    setAcking(true);
    try {
      await onAcknowledge(alert.id);
    } finally {
      setAcking(false);
    }
  };

  return (
    <div
      className={`rounded-lg border transition-colors ${
        alert.acknowledged
          ? "bg-zinc-900/50 border-zinc-800 opacity-60"
          : "bg-zinc-900 border-zinc-800 border-l-2 border-l-amber-500"
      }`}
    >
      <div className="p-3">
        {/* Top row: name + badge + time */}
        <div className="flex items-start justify-between gap-2">
          <div className="flex flex-col gap-1 min-w-0">
            <span className="text-sm font-medium text-zinc-200 truncate">
              {alert.rule_name}
            </span>
            <span
              className={`self-start text-xs px-1.5 py-0.5 rounded-full font-medium ${ruleTypeBadgeClass(alert.rule_type)}`}
            >
              {formatRuleType(alert.rule_type)}
            </span>
          </div>
          <span className="text-xs text-zinc-600 whitespace-nowrap shrink-0">
            {relativeTime(alert.triggered_at)}
          </span>
        </div>

        {/* Trigger values */}
        {Object.keys(alert.trigger_values).length > 0 && (
          <p className="text-xs text-zinc-400 mt-2 font-mono">
            {formatTriggerValues(alert.trigger_values)}
          </p>
        )}

        {/* Enrichment (expandable) */}
        {alert.enrichment && (
          <div className="mt-2">
            <button
              onClick={() => setEnrichmentOpen((v) => !v)}
              className="flex items-center gap-1 text-xs text-zinc-500 hover:text-zinc-300 transition-colors"
            >
              <svg
                xmlns="http://www.w3.org/2000/svg"
                width="12"
                height="12"
                viewBox="0 0 24 24"
                fill="none"
                stroke="currentColor"
                strokeWidth="2"
                strokeLinecap="round"
                strokeLinejoin="round"
                className={`transition-transform ${enrichmentOpen ? "rotate-180" : ""}`}
              >
                <path d="m6 9 6 6 6-6" />
              </svg>
              AI Context
              {alert.enrichment_model && (
                <span className="text-zinc-700">({alert.enrichment_model})</span>
              )}
            </button>
            {enrichmentOpen && (
              <p className="text-xs text-zinc-400 mt-1.5 leading-relaxed bg-zinc-800/50 rounded p-2">
                {alert.enrichment}
              </p>
            )}
          </div>
        )}

        {/* Portfolio impact (expandable) */}
        {alert.portfolio_impact && Object.keys(alert.portfolio_impact).length > 0 && (
          <div className="mt-2">
            <button
              onClick={() => setImpactOpen((v) => !v)}
              className="flex items-center gap-1 text-xs text-zinc-500 hover:text-zinc-300 transition-colors"
            >
              <svg
                xmlns="http://www.w3.org/2000/svg"
                width="12"
                height="12"
                viewBox="0 0 24 24"
                fill="none"
                stroke="currentColor"
                strokeWidth="2"
                strokeLinecap="round"
                strokeLinejoin="round"
                className={`transition-transform ${impactOpen ? "rotate-180" : ""}`}
              >
                <path d="m6 9 6 6 6-6" />
              </svg>
              Portfolio Impact
            </button>
            {impactOpen && (
              <div className="mt-1.5 bg-zinc-800/50 rounded p-2">
                {Object.entries(alert.portfolio_impact).map(([k, v]) => (
                  <div key={k} className="flex justify-between text-xs">
                    <span className="text-zinc-500">{k.replace(/_/g, " ")}</span>
                    <span className="text-zinc-300 font-mono">{String(v)}</span>
                  </div>
                ))}
              </div>
            )}
          </div>
        )}

        {/* Acknowledge button */}
        {!alert.acknowledged && (
          <div className="mt-3 flex justify-end">
            <button
              onClick={() => void handleAck()}
              disabled={acking}
              className="text-xs px-3 py-1 rounded-md bg-zinc-800 hover:bg-zinc-700 disabled:opacity-50 disabled:cursor-not-allowed text-zinc-300 transition-colors border border-zinc-700"
            >
              {acking ? "Acknowledging..." : "Acknowledge"}
            </button>
          </div>
        )}
      </div>
    </div>
  );
}

export function AlertsPanel() {
  const [alerts, setAlerts] = useState<AlertLog[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const fetchAlerts = useCallback(() => {
    setError(null);
    supabase
      .from("alerts_log")
      .select(
        "id, rule_name, rule_type, trigger_values, enrichment, enrichment_model, portfolio_impact, acknowledged, triggered_at, enriched_at"
      )
      .order("triggered_at", { ascending: false })
      .limit(50)
      .then(({ data, error: err }) => {
        if (err) {
          setError(err.message);
        } else {
          setAlerts((data ?? []) as AlertLog[]);
        }
        setLoading(false);
      });
  }, []);

  useEffect(() => {
    fetchAlerts();
  }, [fetchAlerts]);

  // Realtime subscription for new alerts
  useEffect(() => {
    const channel = supabase
      .channel("alerts_log_feed")
      .on(
        "postgres_changes",
        { event: "INSERT", schema: "public", table: "alerts_log" },
        (payload) => {
          setAlerts((prev) => [payload.new as AlertLog, ...prev]);
        }
      )
      .on(
        "postgres_changes",
        { event: "UPDATE", schema: "public", table: "alerts_log" },
        (payload) => {
          setAlerts((prev) =>
            prev.map((a) => (a.id === (payload.new as AlertLog).id ? (payload.new as AlertLog) : a))
          );
        }
      )
      .subscribe();

    return () => {
      void supabase.removeChannel(channel);
    };
  }, []);

  const handleAcknowledge = useCallback(async (id: string) => {
    const { error: err } = await supabase
      .from("alerts_log")
      .update({ acknowledged: true })
      .eq("id", id);
    if (err) {
      console.error("Failed to acknowledge alert:", err.message);
      return;
    }
    setAlerts((prev) =>
      prev.map((a) => (a.id === id ? { ...a, acknowledged: true } : a))
    );
  }, []);

  const unacknowledged = alerts.filter((a) => !a.acknowledged);
  const acknowledged = alerts.filter((a) => a.acknowledged);

  return (
    <div className="flex flex-col gap-3 h-full">
      {/* Header */}
      <div className="flex items-center justify-between">
        <h2 className="text-xs font-semibold text-zinc-400 uppercase tracking-wider">
          Alerts
        </h2>
        {unacknowledged.length > 0 && (
          <span className="text-xs px-2 py-0.5 rounded-full bg-amber-900/40 text-amber-400 border border-amber-800">
            {unacknowledged.length} active
          </span>
        )}
      </div>

      {/* Content */}
      <div className="flex-1 overflow-y-auto flex flex-col gap-2 min-h-0">
        {loading && (
          <div className="flex items-center justify-center py-8 text-zinc-500 text-sm">
            Loading alerts...
          </div>
        )}
        {error && (
          <div className="p-3 bg-red-900/20 border border-red-800 rounded-lg text-red-400 text-xs">
            {error}
          </div>
        )}
        {!loading && !error && alerts.length === 0 && (
          <div className="flex flex-col items-center justify-center py-8 text-zinc-600 gap-2">
            <svg xmlns="http://www.w3.org/2000/svg" width="28" height="28" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round">
              <path d="M6 8a6 6 0 0 1 12 0c0 7 3 9 3 9H3s3-2 3-9" />
              <path d="M10.3 21a1.94 1.94 0 0 0 3.4 0" />
            </svg>
            <p className="text-sm">No alerts yet</p>
          </div>
        )}

        {/* Unacknowledged first */}
        {unacknowledged.map((alert) => (
          <AlertCard key={alert.id} alert={alert} onAcknowledge={handleAcknowledge} />
        ))}

        {/* Divider if both */}
        {unacknowledged.length > 0 && acknowledged.length > 0 && (
          <div className="flex items-center gap-2 my-1">
            <div className="flex-1 h-px bg-zinc-800" />
            <span className="text-xs text-zinc-600">Acknowledged</span>
            <div className="flex-1 h-px bg-zinc-800" />
          </div>
        )}

        {/* Acknowledged (dimmed) */}
        {acknowledged.map((alert) => (
          <AlertCard key={alert.id} alert={alert} onAcknowledge={handleAcknowledge} />
        ))}
      </div>
    </div>
  );
}
