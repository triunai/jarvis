import { useEffect, useState, useCallback } from "react";
import type { RatioOutput } from "../types";
import { supabase } from "../lib/supabase";

const CORE_URL = import.meta.env.VITE_JARVIS_CORE_URL;

const RATIO_GROUPS = [
  {
    label: "Valuation",
    ratios: [
      { key: "pe", label: "P/E", format: "number" },
      { key: "pb", label: "P/B", format: "number" },
      { key: "ev_ebitda", label: "EV/EBITDA", format: "number" },
    ],
  },
  {
    label: "Profitability",
    ratios: [
      { key: "roe", label: "ROE", format: "percent" },
      { key: "roa", label: "ROA", format: "percent" },
    ],
  },
  {
    label: "Leverage",
    ratios: [
      { key: "de", label: "D/E", format: "number" },
      { key: "current_ratio", label: "Current Ratio", format: "number" },
      { key: "interest_coverage", label: "Interest Coverage", format: "number" },
    ],
  },
  {
    label: "Cash Flow",
    ratios: [
      { key: "fcf_yield", label: "FCF Yield", format: "percent" },
      { key: "dividend_yield", label: "Dividend Yield", format: "percent" },
    ],
  },
] as const;

function fmt(v: number | null, format: "number" | "percent"): string {
  if (v === null || v === undefined) return "\u2014";
  if (format === "percent") return `${(v * 100).toFixed(2)}%`;
  return v.toFixed(2);
}

function percentileColor(p: number): string {
  if (p >= 75) return "bg-green-900/40 text-green-400";
  if (p >= 25) return "bg-yellow-900/40 text-yellow-400";
  return "bg-red-900/40 text-red-400";
}

function RatioCard({
  label,
  value,
  percentile,
}: {
  label: string;
  value: string;
  percentile?: number | null;
}) {
  return (
    <div className="bg-zinc-800 rounded-lg p-4 flex flex-col gap-2">
      <div className="text-xs text-zinc-500 uppercase tracking-wide">{label}</div>
      <div className="text-2xl font-mono font-bold text-white">{value}</div>
      {percentile != null && (
        <span
          className={`self-start text-xs px-2 py-0.5 rounded-full font-medium ${percentileColor(percentile)}`}
        >
          {Math.round(percentile)}th %ile
        </span>
      )}
    </div>
  );
}

export function RatioDisplay({ ticker }: { ticker: string | null }) {
  const [ratios, setRatios] = useState<RatioOutput | null>(null);
  const [loading, setLoading] = useState(false);
  const [recomputing, setRecomputing] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const fetchRatios = useCallback(() => {
    if (!ticker) return;
    setLoading(true);
    setError(null);

    fetch(`${CORE_URL}/ratios/${ticker}`)
      .then(async (res) => {
        if (!res.ok) throw new Error(await res.text());
        return res.json() as Promise<RatioOutput>;
      })
      .then(setRatios)
      .catch((e: unknown) =>
        setError(e instanceof Error ? e.message : String(e))
      )
      .finally(() => setLoading(false));
  }, [ticker]);

  // Fetch on ticker change
  useEffect(() => {
    if (!ticker) {
      setRatios(null);
      return;
    }
    fetchRatios();
  }, [ticker, fetchRatios]);

  // Supabase Realtime — refresh when latest_ratios updates for this ticker
  useEffect(() => {
    if (!ticker) return;

    const channel = supabase
      .channel(`latest_ratios_${ticker}`)
      .on(
        "postgres_changes",
        {
          event: "*",
          schema: "public",
          table: "latest_ratios",
          filter: `ticker=eq.${ticker}`,
        },
        () => {
          fetchRatios();
        }
      )
      .subscribe();

    return () => {
      void supabase.removeChannel(channel);
    };
  }, [ticker, fetchRatios]);

  const handleRecompute = async () => {
    if (!ticker) return;
    setRecomputing(true);
    try {
      const res = await fetch(`${CORE_URL}/ratios/${ticker}/recompute`, {
        method: "POST",
      });
      if (!res.ok) throw new Error(await res.text());
      const data = (await res.json()) as RatioOutput;
      setRatios(data);
    } catch (e: unknown) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setRecomputing(false);
    }
  };

  if (!ticker) {
    return (
      <div className="flex items-center justify-center h-48 text-zinc-500">
        Select a ticker to view ratios
      </div>
    );
  }

  if (loading) {
    return (
      <div className="flex items-center justify-center h-48 text-zinc-400">
        Computing ratios for {ticker}...
      </div>
    );
  }

  if (error) {
    return (
      <div className="p-4 bg-red-900/20 border border-red-800 rounded-lg text-red-400">
        {error}
      </div>
    );
  }

  if (!ratios) return null;

  return (
    <div>
      <div className="flex items-center justify-between mb-4">
        <h2 className="text-xl font-bold text-white">
          {ticker} — Fundamental Ratios
        </h2>
        <button
          onClick={() => void handleRecompute()}
          disabled={recomputing}
          className="text-xs px-3 py-1.5 rounded-lg bg-zinc-800 hover:bg-zinc-700 disabled:opacity-50 disabled:cursor-not-allowed text-zinc-300 transition-colors"
        >
          {recomputing ? "Recomputing..." : "Recompute"}
        </button>
      </div>

      <div className="grid grid-cols-1 gap-6">
        {RATIO_GROUPS.map((group) => (
          <div key={group.label}>
            <h3 className="text-xs font-semibold text-zinc-500 uppercase tracking-wider mb-3">
              {group.label}
            </h3>
            <div className="grid grid-cols-2 sm:grid-cols-3 gap-3">
              {group.ratios.map((r) => {
                const rawValue = ratios[r.key as keyof RatioOutput];
                const numValue =
                  typeof rawValue === "number" ? rawValue : null;
                const percentile =
                  ratios.sector_percentile?.[r.key] ?? null;
                return (
                  <RatioCard
                    key={r.key}
                    label={r.label}
                    value={fmt(numValue, r.format)}
                    percentile={percentile}
                  />
                );
              })}
            </div>
          </div>
        ))}
      </div>

      <p className="text-xs text-zinc-600 mt-4">
        Based on most recent annual financials from FMP
      </p>
    </div>
  );
}
