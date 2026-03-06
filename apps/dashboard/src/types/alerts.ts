export interface AlertRule {
  id: string;
  name: string;
  rule_type: string;
  enabled: boolean;
  condition: Record<string, unknown>;
  ticker?: string;
  cooldown_hours: number;
  created_at: string;
}

export interface AlertLog {
  id: string;
  rule_name: string;
  rule_type: string;
  trigger_values: Record<string, unknown>;
  enrichment?: string;
  enrichment_model?: string;
  portfolio_impact?: Record<string, unknown>;
  acknowledged: boolean;
  triggered_at: string;
  enriched_at?: string;
}

export interface StraitThroughput {
  strait: string;
  window_start: string;
  window_end: string;
  vessel_count: number;
  tanker_count: number;
  lng_count: number;
  estimated_barrels?: number;
}

export type RuleType = "price_divergence" | "ratio_watchdog" | "throughput_breach";

export interface NewAlertRule {
  name: string;
  rule_type: RuleType;
  condition: Record<string, unknown>;
  cooldown_hours: number;
}
