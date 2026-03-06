import { useEffect, useState } from "react";
import { supabase } from "../lib/supabase";
import type { Position, WatchlistItem } from "../types";

export function Watchlist({
  onSelectTicker,
}: {
  onSelectTicker: (ticker: string) => void;
}) {
  const [positions, setPositions] = useState<Position[]>([]);
  const [watchlist, setWatchlist] = useState<WatchlistItem[]>([]);
  const [prices, setPrices] = useState<Record<string, number>>({});

  // Load positions and watchlist
  useEffect(() => {
    supabase
      .from("positions")
      .select("id, ticker, shares, avg_cost_basis, acquired_at, notes")
      .then(({ data }) => setPositions(data ?? []));

    supabase
      .from("watchlist")
      .select("id, ticker, thesis, target_price")
      .then(({ data }) => setWatchlist(data ?? []));
  }, []);

  // Load market snapshots and subscribe to realtime updates
  useEffect(() => {
    const tickers = positions.map((p) => p.ticker);
    if (tickers.length === 0) return;

    // Initial fetch
    supabase
      .from("market_snapshot")
      .select("ticker, stock_price, market_cap")
      .in("ticker", tickers)
      .then(({ data }) => {
        const map: Record<string, number> = {};
        data?.forEach((d) => {
          if (d.stock_price != null) map[d.ticker] = Number(d.stock_price);
        });
        setPrices(map);
      });

    // Realtime subscription
    const channel = supabase
      .channel("market_snapshot_changes")
      .on(
        "postgres_changes",
        { event: "*", schema: "public", table: "market_snapshot" },
        (payload) => {
          const row = payload.new as { ticker?: string; stock_price?: number | string | null };
          if (row?.ticker && row?.stock_price != null) {
            setPrices((prev) => ({
              ...prev,
              [row.ticker!]: Number(row.stock_price),
            }));
          }
        }
      )
      .subscribe();

    return () => {
      void supabase.removeChannel(channel);
    };
  }, [positions]);

  return (
    <div className="flex flex-col gap-6">
      {/* Positions */}
      <div>
        <h2 className="text-sm font-semibold text-zinc-400 uppercase tracking-wide mb-3">
          Positions
        </h2>
        <div className="flex flex-col gap-1">
          {positions.map((p) => {
            const currentPrice = prices[p.ticker] ?? null;
            const shares = Number(p.shares);
            const cost = Number(p.avg_cost_basis);
            const marketValue =
              currentPrice != null ? currentPrice * shares : null;
            const unrealizedPnl =
              marketValue != null ? marketValue - cost * shares : null;
            const pnlPct =
              currentPrice != null
                ? ((currentPrice - cost) / cost) * 100
                : null;
            const isGain = pnlPct != null && pnlPct >= 0;

            return (
              <button
                key={p.id}
                onClick={() => onSelectTicker(p.ticker)}
                className="flex flex-col px-3 py-2 rounded-lg hover:bg-zinc-800 transition-colors text-left gap-1"
              >
                {/* Top row: ticker + current price */}
                <div className="flex items-center justify-between">
                  <span className="font-mono font-bold text-white">
                    {p.ticker}
                  </span>
                  <span className="font-mono text-sm text-zinc-200">
                    {currentPrice != null
                      ? `$${currentPrice.toFixed(2)}`
                      : "\u2014"}
                  </span>
                </div>

                {/* Second row: shares + market value */}
                <div className="flex items-center justify-between text-xs text-zinc-500">
                  <span>{shares} sh @ ${cost.toFixed(2)}</span>
                  <span>
                    {marketValue != null
                      ? `$${marketValue.toFixed(0)}`
                      : "\u2014"}
                  </span>
                </div>

                {/* Third row: P&L */}
                <div className="flex items-center justify-end">
                  {unrealizedPnl != null && pnlPct != null ? (
                    <span
                      className={`text-xs font-mono ${
                        isGain ? "text-green-400" : "text-red-400"
                      }`}
                    >
                      {isGain ? "+" : ""}
                      {unrealizedPnl.toFixed(0)} ({isGain ? "+" : ""}
                      {pnlPct.toFixed(2)}%)
                    </span>
                  ) : (
                    <span className="text-xs text-zinc-600">No price data</span>
                  )}
                </div>
              </button>
            );
          })}
          {positions.length === 0 && (
            <p className="text-xs text-zinc-600 px-3">No positions</p>
          )}
        </div>
      </div>

      {/* Watchlist */}
      <div>
        <h2 className="text-sm font-semibold text-zinc-400 uppercase tracking-wide mb-3">
          Watchlist
        </h2>
        <div className="flex flex-col gap-1">
          {watchlist.map((w) => (
            <button
              key={w.id}
              onClick={() => onSelectTicker(w.ticker)}
              className="flex items-center justify-between px-3 py-2 rounded-lg hover:bg-zinc-800 transition-colors text-left"
            >
              <span className="font-mono font-bold text-zinc-300">
                {w.ticker}
              </span>
              {w.target_price && (
                <span className="text-xs text-zinc-500">
                  target ${Number(w.target_price).toFixed(2)}
                </span>
              )}
            </button>
          ))}
          {watchlist.length === 0 && (
            <p className="text-xs text-zinc-600 px-3">No watchlist items</p>
          )}
        </div>
      </div>
    </div>
  );
}
