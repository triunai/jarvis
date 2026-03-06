-- Phase 4: Alerts + AIS
-- alert_rules: user-defined monitoring rules
-- rule_evaluations: every evaluation (not just triggers), for audit trail
-- alerts_log: triggered alerts with enrichment from Watch Agent
-- raw_vessel_positions, strait_transits, strait_throughput_15m: AIS tanker tracking

-- ============================================
-- ALERT_RULES — user-defined monitoring rules
-- ============================================

CREATE TABLE alert_rules (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name            TEXT NOT NULL,
    rule_type       TEXT NOT NULL,                -- 'price_divergence', 'throughput_breach', 'ratio_watchdog'
    enabled         BOOLEAN NOT NULL DEFAULT true,
    condition       JSONB NOT NULL,               -- rule-specific parameters
    context_prompt  TEXT,                          -- extra prompt for Watch Agent enrichment
    ticker          TEXT,                          -- which ticker this rule targets (null for non-ticker rules)
    cooldown_hours  INT NOT NULL DEFAULT 24,      -- minimum hours between re-triggers
    last_triggered  TIMESTAMPTZ,
    last_evaluated  TIMESTAMPTZ,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX idx_alert_rules_enabled ON alert_rules(enabled, last_evaluated);
CREATE INDEX idx_alert_rules_ticker ON alert_rules(ticker);

-- ============================================
-- RULE_EVALUATIONS — full audit trail of every evaluation
-- ============================================

CREATE TABLE rule_evaluations (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    rule_id         UUID NOT NULL REFERENCES alert_rules(id) ON DELETE CASCADE,
    triggered       BOOLEAN NOT NULL,
    state_hash      TEXT NOT NULL,                 -- hash of input state for idempotency dedup
    trigger_values  JSONB,                         -- the values that were evaluated
    evaluated_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX idx_rule_evaluations_rule ON rule_evaluations(rule_id, evaluated_at DESC);
CREATE INDEX idx_rule_evaluations_state ON rule_evaluations(rule_id, state_hash);

-- ============================================
-- ALERTS_LOG — triggered alerts with enrichment
-- ============================================

CREATE TABLE alerts_log (
    id                UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    rule_id           UUID NOT NULL REFERENCES alert_rules(id),
    evaluation_id     UUID REFERENCES rule_evaluations(id),
    rule_name         TEXT NOT NULL,
    rule_type         TEXT NOT NULL,
    trigger_values    JSONB,
    portfolio_impact  JSONB,                       -- how this alert relates to user's positions
    enrichment        TEXT,                         -- Watch Agent's AI-generated context
    enrichment_model  TEXT,
    enrichment_cost   NUMERIC,
    agent_run_id      UUID REFERENCES agent_runs(id),
    acknowledged      BOOLEAN NOT NULL DEFAULT false,
    triggered_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    enriched_at       TIMESTAMPTZ
);

CREATE INDEX idx_alerts_log_triggered ON alerts_log(triggered_at DESC);
CREATE INDEX idx_alerts_log_ack ON alerts_log(acknowledged, triggered_at DESC);
CREATE INDEX idx_alerts_log_rule ON alerts_log(rule_id, triggered_at DESC);

-- ============================================
-- RAW_VESSEL_POSITIONS — AIS position reports
-- ============================================

CREATE TABLE raw_vessel_positions (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    vessel_id       TEXT NOT NULL,                 -- MMSI or IMO
    vessel_name     TEXT,
    vessel_type     TEXT,                          -- 'tanker', 'cargo', 'lng', etc.
    lat             NUMERIC NOT NULL,
    lng             NUMERIC NOT NULL,
    speed           NUMERIC,                       -- knots
    heading         NUMERIC,                       -- degrees
    destination     TEXT,
    raw_payload     JSONB,
    reported_at     TIMESTAMPTZ NOT NULL,
    fetched_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX idx_vessel_positions_vessel ON raw_vessel_positions(vessel_id, reported_at DESC);
CREATE INDEX idx_vessel_positions_reported ON raw_vessel_positions(reported_at DESC);
CREATE INDEX idx_vessel_positions_geo ON raw_vessel_positions(lat, lng);

-- ============================================
-- STRAIT_TRANSITS — individual vessel transits through geofenced zones
-- ============================================

CREATE TABLE strait_transits (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    strait          TEXT NOT NULL,                 -- 'hormuz', 'malacca', 'suez', 'bab_el_mandeb'
    vessel_id       TEXT NOT NULL,
    vessel_type     TEXT,
    entered_at      TIMESTAMPTZ NOT NULL,
    exited_at       TIMESTAMPTZ,
    direction       TEXT,                          -- 'inbound', 'outbound', 'unknown'
    estimated_dwt   NUMERIC,                       -- deadweight tonnage estimate
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX idx_strait_transits_strait ON strait_transits(strait, entered_at DESC);
CREATE INDEX idx_strait_transits_vessel ON strait_transits(vessel_id, entered_at DESC);

-- ============================================
-- STRAIT_THROUGHPUT_15M — rollup table for dashboard
-- ============================================

CREATE TABLE strait_throughput_15m (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    strait          TEXT NOT NULL,
    window_start    TIMESTAMPTZ NOT NULL,
    window_end      TIMESTAMPTZ NOT NULL,
    vessel_count    INT NOT NULL DEFAULT 0,
    tanker_count    INT NOT NULL DEFAULT 0,
    lng_count       INT NOT NULL DEFAULT 0,
    estimated_barrels NUMERIC,                     -- estimated barrel throughput
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE(strait, window_start)
);

CREATE INDEX idx_throughput_strait_window ON strait_throughput_15m(strait, window_start DESC);

-- ============================================
-- FEATURE FLAGS — simple key-value feature flags
-- ============================================

CREATE TABLE feature_flags (
    key         TEXT PRIMARY KEY,
    enabled     BOOLEAN NOT NULL DEFAULT true,
    metadata    JSONB,
    updated_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);

INSERT INTO feature_flags (key, enabled, metadata) VALUES
    ('ais_tracking', false, '{"reason": "Awaiting AIS Stream API key"}'),
    ('telegram_bot', false, '{"reason": "Awaiting Telegram bot token"}'),
    ('news_ingestion', true, '{"provider": "newsapi"}');

-- ============================================
-- REALTIME: enable alerts_log for dashboard
-- ============================================

ALTER PUBLICATION supabase_realtime ADD TABLE alerts_log;
