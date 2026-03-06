export interface AnalystRequest {
  question: string;
  ticker?: string;
}

export interface AnalystResponse {
  run_id: string;
  interpretation: string;
  confidence: "high" | "medium" | "low";
  caveats: string[];
  ratios?: Record<string, number | null>;
  dcf?: Record<string, unknown>;
  portfolio_context?: {
    ticker: string;
    shares: number;
    avg_cost_basis: number;
    current_price?: number;
    market_value?: number;
    unrealized_pnl?: number;
  };
}

export interface ConversationMessage {
  id: string;
  role: "user" | "assistant";
  content: string;
  timestamp: Date;
  metadata?: {
    run_id?: string;
    confidence?: string;
    caveats?: string[];
    ratios?: Record<string, number | null>;
    dcf?: Record<string, unknown>;
    portfolio_context?: Record<string, unknown>;
  };
}
