import { useEffect, useState } from "react";
import type { DcfOutput } from "../types";

const CORE_URL = import.meta.env.VITE_JARVIS_CORE_URL;

function fmtCurrency(v: number): string {
  if (v >= 1_000_000_000) return `$${(v / 1_000_000_000).toFixed(2)}B`;
  if (v >= 1_000_000) return `$${(v / 1_000_000).toFixed(2)}M`;
  return `$${v.toFixed(2)}`;
}

function fmtPrice(v: number): string {
  return `$${v.toFixed(2)}`;
}

function fmtPercent(v: number): string {
  return `${(v * 100).toFixed(2)}%`;
}

function SliderInput({
  label,
  value,
  min,
  max,
  step,
  onChange,
}: {
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  onChange: (v: number) => void;
}) {
  return (
    <div className="flex flex-col gap-1">
      <div className="flex items-center justify-between">
        <label className="text-xs text-zinc-400">{label}</label>
        <span className="text-xs font-mono text-white">{value.toFixed(1)}%</span>
      </div>
      <input
        type="range"
        min={min}
        max={max}
        step={step}
        value={value}
        onChange={(e) => onChange(Number(e.target.value))}
        className="w-full accent-blue-500"
      />
    </div>
  );
}

export function DcfPanel({ ticker }: { ticker: string | null }) {
  const [growthRate, setGrowthRate] = useState(5.0);
  const [discountRate, setDiscountRate] = useState(10.0);
  const [terminalGrowth, setTerminalGrowth] = useState(2.5);
  const [result, setResult] = useState<DcfOutput | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  // Load latest DCF on mount / ticker change
  useEffect(() => {
    if (!ticker) {
      setResult(null);
      return;
    }
    setError(null);

    fetch(`${CORE_URL}/dcf/${ticker}/latest`)
      .then(async (res) => {
        if (res.status === 404) return null;
        if (!res.ok) throw new Error(await res.text());
        return res.json() as Promise<DcfOutput>;
      })
      .then((data) => {
        if (data) {
          setResult(data);
          setGrowthRate(data.assumptions.growth_rate * 100);
          setDiscountRate(data.assumptions.discount_rate * 100);
          setTerminalGrowth(data.assumptions.terminal_growth * 100);
        }
      })
      .catch((e: unknown) =>
        setError(e instanceof Error ? e.message : String(e))
      );
  }, [ticker]);

  const runDcf = async () => {
    if (!ticker) return;
    setLoading(true);
    setError(null);
    try {
      const res = await fetch(`${CORE_URL}/dcf/${ticker}/run`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          growth_rate: growthRate / 100,
          discount_rate: discountRate / 100,
          terminal_growth: terminalGrowth / 100,
        }),
      });
      if (!res.ok) throw new Error(await res.text());
      const data = (await res.json()) as DcfOutput;
      setResult(data);
    } catch (e: unknown) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setLoading(false);
    }
  };

  if (!ticker) {
    return (
      <div className="flex items-center justify-center h-32 text-zinc-500">
        Select a ticker to run DCF analysis
      </div>
    );
  }

  const mos = result?.margin_of_safety ?? null;
  const mosPositive = mos !== null && mos > 0;

  return (
    <div className="bg-zinc-900 rounded-xl border border-zinc-800 p-6">
      <h2 className="text-xl font-bold text-white mb-6">
        {ticker} — DCF Analysis
      </h2>

      {/* Assumptions */}
      <div className="grid grid-cols-1 sm:grid-cols-3 gap-6 mb-6">
        <SliderInput
          label="Growth Rate"
          value={growthRate}
          min={0}
          max={30}
          step={0.5}
          onChange={setGrowthRate}
        />
        <SliderInput
          label="Discount Rate (WACC)"
          value={discountRate}
          min={5}
          max={25}
          step={0.5}
          onChange={setDiscountRate}
        />
        <SliderInput
          label="Terminal Growth"
          value={terminalGrowth}
          min={0}
          max={5}
          step={0.1}
          onChange={setTerminalGrowth}
        />
      </div>

      <button
        onClick={() => void runDcf()}
        disabled={loading}
        className="mb-6 px-4 py-2 rounded-lg bg-blue-600 hover:bg-blue-500 disabled:opacity-50 disabled:cursor-not-allowed text-white text-sm font-medium transition-colors"
      >
        {loading ? "Running..." : "Run DCF"}
      </button>

      {error && (
        <div className="mb-4 p-3 bg-red-900/20 border border-red-800 rounded-lg text-red-400 text-sm">
          {error}
        </div>
      )}

      {result && (
        <>
          {/* Key metrics row */}
          <div className="grid grid-cols-1 sm:grid-cols-3 gap-4 mb-6">
            <div className="bg-zinc-800 rounded-lg p-4">
              <div className="text-xs text-zinc-500 uppercase tracking-wide mb-1">
                Market Price
              </div>
              <div className="text-2xl font-mono font-bold text-white">
                {fmtPrice(result.current_price)}
              </div>
            </div>

            <div className="bg-zinc-800 rounded-lg p-4">
              <div className="text-xs text-zinc-500 uppercase tracking-wide mb-1">
                Intrinsic Value
              </div>
              <div className="text-2xl font-mono font-bold text-white">
                {fmtPrice(result.intrinsic_value_per_share)}
              </div>
            </div>

            <div className="bg-zinc-800 rounded-lg p-4">
              <div className="text-xs text-zinc-500 uppercase tracking-wide mb-1">
                Margin of Safety
              </div>
              <div
                className={`text-2xl font-mono font-bold ${
                  mosPositive ? "text-green-400" : "text-red-400"
                }`}
              >
                {fmtPercent(result.margin_of_safety)}
              </div>
              <div
                className={`text-xs mt-1 ${
                  mosPositive ? "text-green-600" : "text-red-600"
                }`}
              >
                {mosPositive ? "Undervalued" : "Overvalued"}
              </div>
            </div>
          </div>

          {/* Valuation breakdown */}
          <div className="bg-zinc-800/50 rounded-lg p-4 mb-4">
            <h3 className="text-xs font-semibold text-zinc-500 uppercase tracking-wider mb-3">
              Valuation Breakdown
            </h3>
            <div className="grid grid-cols-2 sm:grid-cols-4 gap-3 text-sm">
              <div>
                <div className="text-zinc-500 text-xs mb-0.5">
                  Enterprise Value
                </div>
                <div className="font-mono text-white">
                  {fmtCurrency(result.enterprise_value)}
                </div>
              </div>
              <div>
                <div className="text-zinc-500 text-xs mb-0.5">
                  Equity Value
                </div>
                <div className="font-mono text-white">
                  {fmtCurrency(result.equity_value)}
                </div>
              </div>
              <div>
                <div className="text-zinc-500 text-xs mb-0.5">
                  Terminal Value
                </div>
                <div className="font-mono text-white">
                  {fmtCurrency(result.terminal_value)}
                </div>
              </div>
              <div>
                <div className="text-zinc-500 text-xs mb-0.5">
                  PV of Terminal
                </div>
                <div className="font-mono text-white">
                  {fmtCurrency(result.discounted_terminal_value)}
                </div>
              </div>
            </div>
          </div>

          {/* Assumptions used */}
          <div className="text-xs text-zinc-600">
            Assumptions: growth {fmtPercent(result.assumptions.growth_rate)}{" "}
            &middot; WACC {fmtPercent(result.assumptions.discount_rate)}{" "}
            &middot; terminal {fmtPercent(result.assumptions.terminal_growth)}{" "}
            &middot; {result.assumptions.projection_years}yr projection
          </div>
        </>
      )}
    </div>
  );
}
