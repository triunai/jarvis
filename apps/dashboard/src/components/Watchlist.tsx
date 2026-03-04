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

  return (
    <div className="flex flex-col gap-4">
      <div>
        <h2 className="text-sm font-semibold text-zinc-400 uppercase tracking-wide mb-2">
          Positions
        </h2>
        <div className="flex flex-col gap-1">
          {positions.map((p) => (
            <button
              key={p.id}
              onClick={() => onSelectTicker(p.ticker)}
              className="flex items-center justify-between px-3 py-2 rounded-lg hover:bg-zinc-800 transition-colors text-left"
            >
              <div>
                <span className="font-mono font-bold text-white">
                  {p.ticker}
                </span>
                <span className="text-xs text-zinc-500 ml-2">
                  {p.shares} shares
                </span>
              </div>
              <span className="text-xs text-zinc-500">
                avg ${Number(p.avg_cost_basis).toFixed(2)}
              </span>
            </button>
          ))}
        </div>
      </div>

      <div>
        <h2 className="text-sm font-semibold text-zinc-400 uppercase tracking-wide mb-2">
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
        </div>
      </div>
    </div>
  );
}
