import { useEffect, useState, useCallback } from "react";
import type { StraitThroughput as StraitThroughputData } from "../types/alerts";

const CORE_URL = import.meta.env.VITE_JARVIS_CORE_URL || "http://localhost:3001";

const STRAITS = [
  { value: "hormuz", label: "Strait of Hormuz" },
  { value: "malacca", label: "Strait of Malacca" },
  { value: "suez", label: "Suez Canal" },
  { value: "bab_el_mandeb", label: "Bab el-Mandeb" },
] as const;

type StraitKey = (typeof STRAITS)[number]["value"];

function formatDate(iso: string): string {
  const d = new Date(iso);
  return d.toLocaleDateString("en-US", { month: "short", day: "numeric" });
}

function formatBarrels(barrels?: number): string {
  if (barrels === undefined || barrels === null) return "—";
  if (barrels >= 1_000_000) return `${(barrels / 1_000_000).toFixed(1)}M bbl/day`;
  if (barrels >= 1_000) return `${(barrels / 1_000).toFixed(0)}k bbl/day`;
  return `${barrels} bbl/day`;
}

interface ChartBarProps {
  label: string;
  tanker: number;
  lng: number;
  maxCount: number;
  windowStart: string;
}

function ChartBar({ label, tanker, lng, maxCount, windowStart }: ChartBarProps) {
  const total = tanker + lng;
  const tankerPct = maxCount > 0 ? (tanker / maxCount) * 100 : 0;
  const lngPct = maxCount > 0 ? (lng / maxCount) * 100 : 0;

  return (
    <div className="flex flex-col items-center gap-1 flex-1 min-w-0">
      {/* Bar */}
      <div className="w-full flex flex-col justify-end" style={{ height: "80px" }}>
        {/* LNG segment (top) */}
        <div
          className="w-full bg-emerald-600/70 rounded-t-sm"
          style={{ height: `${lngPct}%`, minHeight: lng > 0 ? "2px" : "0" }}
          title={`LNG: ${lng}`}
        />
        {/* Tanker segment (bottom) */}
        <div
          className="w-full bg-blue-600/70"
          style={{ height: `${tankerPct}%`, minHeight: tanker > 0 ? "2px" : "0" }}
          title={`Tankers: ${tanker}`}
        />
      </div>
      {/* Count label */}
      <span className="text-xs text-zinc-500 font-mono">{total}</span>
      {/* Date label */}
      <span className="text-xs text-zinc-600 truncate w-full text-center" title={windowStart}>
        {label}
      </span>
    </div>
  );
}

interface FeatureFlagError {
  feature_flag_disabled?: boolean;
  error?: string;
}

export function StraitThroughput() {
  const [strait, setStrait] = useState<StraitKey>("hormuz");
  const [data, setData] = useState<StraitThroughputData[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [aisOffline, setAisOffline] = useState(false);

  const fetchData = useCallback(() => {
    setLoading(true);
    setError(null);
    setAisOffline(false);

    fetch(`${CORE_URL}/straits/${strait}/throughput`)
      .then(async (res) => {
        if (res.status === 503 || res.status === 501) {
          setAisOffline(true);
          setLoading(false);
          return null;
        }
        if (!res.ok) {
          const text = await res.text();
          // Try to parse as JSON feature flag error
          try {
            const parsed = JSON.parse(text) as FeatureFlagError;
            if (parsed.feature_flag_disabled) {
              setAisOffline(true);
              setLoading(false);
              return null;
            }
          } catch {
            // not JSON, fall through
          }
          throw new Error(text);
        }
        return res.json() as Promise<StraitThroughputData[]>;
      })
      .then((rows) => {
        if (rows !== null) {
          setData(rows);
          setLoading(false);
        }
      })
      .catch((e: unknown) => {
        setError(e instanceof Error ? e.message : "Failed to load throughput data");
        setLoading(false);
      });
  }, [strait]);

  useEffect(() => {
    fetchData();
  }, [fetchData]);

  const maxCount = data.reduce((max, row) => Math.max(max, row.tanker_count + row.lng_count), 0);
  const latestEstimate = data.length > 0 ? data[data.length - 1]?.estimated_barrels : undefined;

  // Build chart labels (use every-other if many data points)
  const chartData = data.slice(-14); // Show last 14 windows

  return (
    <div className="flex flex-col gap-3">
      {/* Header + controls */}
      <div className="flex items-center justify-between gap-2">
        <h2 className="text-xs font-semibold text-zinc-400 uppercase tracking-wider">
          Strait Throughput
        </h2>
        <select
          value={strait}
          onChange={(e) => setStrait(e.target.value as StraitKey)}
          className="bg-zinc-800 text-zinc-300 text-xs rounded-md px-2 py-1 border border-zinc-700 focus:outline-none focus:ring-1 focus:ring-blue-500"
        >
          {STRAITS.map((s) => (
            <option key={s.value} value={s.value}>{s.label}</option>
          ))}
        </select>
      </div>

      {/* AIS offline banner */}
      {aisOffline && (
        <div className="flex items-center gap-2 p-3 bg-zinc-900 border border-zinc-700 rounded-lg">
          <div className="w-2 h-2 rounded-full bg-zinc-600 shrink-0" />
          <p className="text-xs text-zinc-500">AIS feed offline — feature flag disabled</p>
        </div>
      )}

      {/* Loading */}
      {loading && (
        <div className="flex items-center justify-center py-6 text-zinc-500 text-sm">
          Loading throughput data...
        </div>
      )}

      {/* Error */}
      {error && !aisOffline && (
        <div className="p-3 bg-red-900/20 border border-red-800 rounded-lg text-red-400 text-xs">
          {error}
        </div>
      )}

      {/* Chart */}
      {!loading && !aisOffline && data.length > 0 && (
        <div className="bg-zinc-900 rounded-lg border border-zinc-800 p-3 flex flex-col gap-3">
          {/* Legend + latest estimate */}
          <div className="flex items-center justify-between">
            <div className="flex items-center gap-3 text-xs">
              <div className="flex items-center gap-1">
                <div className="w-3 h-3 rounded-sm bg-blue-600/70" />
                <span className="text-zinc-500">Tanker</span>
              </div>
              <div className="flex items-center gap-1">
                <div className="w-3 h-3 rounded-sm bg-emerald-600/70" />
                <span className="text-zinc-500">LNG</span>
              </div>
            </div>
            {latestEstimate !== undefined && (
              <span className="text-xs text-zinc-500">
                Latest: <span className="text-zinc-300 font-mono">{formatBarrels(latestEstimate)}</span>
              </span>
            )}
          </div>

          {/* Bars */}
          <div className="flex items-end gap-1">
            {chartData.map((row, i) => (
              <ChartBar
                key={i}
                label={formatDate(row.window_start)}
                tanker={row.tanker_count}
                lng={row.lng_count}
                maxCount={maxCount}
                windowStart={row.window_start}
              />
            ))}
          </div>

          {/* Summary row */}
          {data.length > 0 && (
            <div className="grid grid-cols-3 gap-2 pt-2 border-t border-zinc-800">
              {[
                { label: "Vessels (latest)", value: String((chartData[chartData.length - 1]?.tanker_count ?? 0) + (chartData[chartData.length - 1]?.lng_count ?? 0)) },
                { label: "Tankers", value: String(chartData[chartData.length - 1]?.tanker_count ?? 0) },
                { label: "LNG", value: String(chartData[chartData.length - 1]?.lng_count ?? 0) },
              ].map(({ label, value }) => (
                <div key={label} className="text-center">
                  <div className="text-xs text-zinc-500">{label}</div>
                  <div className="text-sm font-mono font-bold text-zinc-200">{value}</div>
                </div>
              ))}
            </div>
          )}
        </div>
      )}

      {/* Empty state */}
      {!loading && !aisOffline && !error && data.length === 0 && (
        <div className="flex flex-col items-center justify-center py-8 text-zinc-600 gap-2">
          <svg xmlns="http://www.w3.org/2000/svg" width="28" height="28" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round">
            <path d="M2 12a5 5 0 0 0 5 5 8 8 0 0 1 5 2 8 8 0 0 1 5-2 5 5 0 0 0 5-5V7H2Z" />
            <path d="M6 11V7" />
            <path d="M10 11V7" />
            <path d="M14 11V7" />
            <path d="M18 11V7" />
          </svg>
          <p className="text-sm">No throughput data available</p>
        </div>
      )}
    </div>
  );
}
