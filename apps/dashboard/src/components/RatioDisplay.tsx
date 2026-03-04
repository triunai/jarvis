import { useEffect, useState } from "react";
import type { RatioOutput } from "../types";

const CORE_URL = import.meta.env.VITE_JARVIS_CORE_URL;

export function RatioDisplay({ ticker }: { ticker: string | null }) {
  const [ratios, setRatios] = useState<RatioOutput | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!ticker) return;
    setLoading(true);
    setError(null);

    fetch(`${CORE_URL}/ratios/${ticker}`)
      .then(async (res) => {
        if (!res.ok) throw new Error(await res.text());
        return res.json();
      })
      .then(setRatios)
      .catch((e) => setError(e.message))
      .finally(() => setLoading(false));
  }, [ticker]);

  if (!ticker) {
    return (
      <div className="flex items-center justify-center h-full text-zinc-500">
        Select a ticker to view ratios
      </div>
    );
  }

  if (loading) {
    return (
      <div className="flex items-center justify-center h-full text-zinc-400">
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

  const fmt = (v: number | null, pct = false) => {
    if (v === null) return "\u2014";
    return pct ? `${(v * 100).toFixed(2)}%` : v.toFixed(2);
  };

  return (
    <div>
      <h2 className="text-xl font-bold text-white mb-4">
        {ticker} — Fundamental Ratios
      </h2>
      <div className="grid grid-cols-3 gap-4">
        <RatioCard label="P/E" value={fmt(ratios.pe)} />
        <RatioCard label="P/B" value={fmt(ratios.pb)} />
        <RatioCard label="FCF Yield" value={fmt(ratios.fcf_yield, true)} />
      </div>
      <p className="text-xs text-zinc-600 mt-4">
        Based on most recent annual financials from FMP
      </p>
    </div>
  );
}

function RatioCard({ label, value }: { label: string; value: string }) {
  return (
    <div className="bg-zinc-800 rounded-lg p-4">
      <div className="text-xs text-zinc-500 uppercase tracking-wide">
        {label}
      </div>
      <div className="text-2xl font-mono font-bold text-white mt-1">
        {value}
      </div>
    </div>
  );
}
