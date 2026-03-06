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
  ev_ebitda: number | null;
  de: number | null;
  current_ratio: number | null;
  roe: number | null;
  roa: number | null;
  fcf_yield: number | null;
  dividend_yield: number | null;
  interest_coverage: number | null;
  sector_percentile?: Record<string, number> | null;
}

export interface DcfOutput {
  ticker: string;
  current_price: number;
  intrinsic_value_per_share: number;
  margin_of_safety: number;
  enterprise_value: number;
  equity_value: number;
  terminal_value: number;
  discounted_terminal_value: number;
  projected_fcf: number[];
  discounted_fcf: number[];
  assumptions: {
    growth_rate: number;
    discount_rate: number;
    terminal_growth: number;
    projection_years: number;
  };
}

export interface MarketSnapshot {
  id: string;
  ticker: string;
  stock_price: number | null;
  market_cap: number | null;
  enterprise_value: number | null;
  fetched_at: string;
}

export interface HealthStatus {
  status: string;
  uptime_seconds: number;
  sources: Record<string, {
    last_success: string | null;
    error_count: number;
    last_error: string | null;
  }>;
}

export interface IngestionLogEntry {
  id: string;
  source: string;
  fetched_at: string;
  records_written: number;
  duration_ms: number | null;
  error: string | null;
}
