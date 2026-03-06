import { useEffect, useState } from "react";
import type { HealthStatus } from "../types";

const INGESTOR_URL = import.meta.env.VITE_INGESTOR_URL || "http://localhost:3002";

function formatUptime(seconds: number): string {
  if (seconds < 60) return `${seconds}s`;
  if (seconds < 3600) return `${Math.floor(seconds / 60)}m ${seconds % 60}s`;
  const h = Math.floor(seconds / 3600);
  const m = Math.floor((seconds % 3600) / 60);
  return `${h}h ${m}m`;
}

function isStale(lastSuccess: string | null, thresholdMs = 3_600_000): boolean {
  if (!lastSuccess) return true;
  return Date.now() - new Date(lastSuccess).getTime() > thresholdMs;
}

function sourcePillClass(
  errorCount: number,
  lastSuccess: string | null
): string {
  if (errorCount > 0) return "bg-red-900/40 text-red-400";
  if (isStale(lastSuccess)) return "bg-yellow-900/40 text-yellow-400";
  return "bg-green-900/40 text-green-400";
}

function sourcePillDot(errorCount: number, lastSuccess: string | null): string {
  if (errorCount > 0) return "bg-red-400";
  if (isStale(lastSuccess)) return "bg-yellow-400";
  return "bg-green-400";
}

function formatSourceLabel(key: string): string {
  return key.replace(/_/g, " ").replace(/\b\w/g, (c) => c.toUpperCase());
}

export function HealthBar() {
  const [health, setHealth] = useState<HealthStatus | null>(null);
  const [offline, setOffline] = useState(false);

  useEffect(() => {
    const fetchHealth = () => {
      fetch(`${INGESTOR_URL}/healthz`)
        .then(async (res) => {
          if (!res.ok) throw new Error("non-200");
          return res.json() as Promise<HealthStatus>;
        })
        .then((data) => {
          setHealth(data);
          setOffline(false);
        })
        .catch(() => {
          setOffline(true);
        });
    };

    fetchHealth();
    const interval = setInterval(fetchHealth, 30_000);
    return () => clearInterval(interval);
  }, []);

  return (
    <div className="flex items-center gap-4 text-xs">
      <span className="text-zinc-500 shrink-0">Feed status:</span>

      {offline && (
        <span className="px-2 py-0.5 rounded-full bg-zinc-800 text-zinc-500">
          Ingestor offline
        </span>
      )}

      {!offline && health && (
        <>
          <span className="text-zinc-600 shrink-0">
            up {formatUptime(health.uptime_seconds)}
          </span>
          <div className="flex items-center gap-2 flex-wrap">
            {Object.entries(health.sources).map(([key, source]) => (
              <span
                key={key}
                className={`flex items-center gap-1.5 px-2 py-0.5 rounded-full ${sourcePillClass(source.error_count, source.last_success)}`}
                title={
                  source.last_error
                    ? `Last error: ${source.last_error}`
                    : source.last_success
                    ? `Last success: ${source.last_success}`
                    : "No data yet"
                }
              >
                <span
                  className={`w-1.5 h-1.5 rounded-full shrink-0 ${sourcePillDot(source.error_count, source.last_success)}`}
                />
                {formatSourceLabel(key)}
                {source.error_count > 0 && (
                  <span className="opacity-70">({source.error_count} err)</span>
                )}
              </span>
            ))}
          </div>
        </>
      )}

      {!offline && !health && (
        <span className="text-zinc-600">Checking...</span>
      )}
    </div>
  );
}
