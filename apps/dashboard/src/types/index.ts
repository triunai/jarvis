export interface Position {
  id: string;
  ticker: string;
  shares: number;
  avg_cost_basis: number;
  acquired_at: string | null;
  notes: string | null;
}

export interface WatchlistItem {
  id: string;
  ticker: string;
  thesis: string | null;
  target_price: number | null;
}

export interface RatioOutput {
  ticker: string;
  pe: number | null;
  pb: number | null;
  fcf_yield: number | null;
}

export interface IngestionLogEntry {
  id: string;
  source: string;
  fetched_at: string;
  records_written: number;
  duration_ms: number | null;
  error: string | null;
}
