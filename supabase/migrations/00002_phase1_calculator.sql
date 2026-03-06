-- Phase 1: Calculator, DCF, and Live Dashboard
-- New tables: price_quotes, latest_ratios, ticker_peers, dcf_snapshots
-- Alter: ratios_daily (add sector_percentile, source period metadata)
-- Realtime: market_snapshot, latest_ratios

-- ============================================
-- NEW TABLE: price_quotes (append-only quote history)
-- ============================================

CREATE TABLE price_quotes (
    id               UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    ticker           TEXT NOT NULL,
    price            NUMERIC NOT NULL,
    market_cap       NUMERIC,
    enterprise_value NUMERIC,
    volume           NUMERIC,
    change_pct       NUMERIC,
    source           TEXT NOT NULL DEFAULT 'fmp',
    quoted_at        TIMESTAMPTZ NOT NULL,
    fetched_at       TIMESTAMPTZ NOT NULL DEFAULT now(),
    raw_payload      JSONB
);

CREATE INDEX idx_price_quotes_ticker_quoted ON price_quotes(ticker, quoted_at DESC);
CREATE INDEX idx_price_quotes_quoted ON price_quotes(quoted_at DESC);

-- ============================================
-- NEW TABLE: latest_ratios (live UI-facing ratio state)
-- ============================================

CREATE TABLE latest_ratios (
    id                           UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    ticker                       TEXT NOT NULL UNIQUE,
    source_financial_period_date DATE NOT NULL,
    source_financial_period_type TEXT NOT NULL,
    market_snapshot_id           UUID,
    pe                           NUMERIC,
    pb                           NUMERIC,
    ev_ebitda                    NUMERIC,
    de                           NUMERIC,
    current_ratio                NUMERIC,
    roe                          NUMERIC,
    roa                          NUMERIC,
    fcf_yield                    NUMERIC,
    dividend_yield               NUMERIC,
    interest_coverage            NUMERIC,
    sector_percentile            JSONB,
    computed_at                  TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at                   TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX idx_latest_ratios_computed ON latest_ratios(computed_at DESC);

-- ============================================
-- NEW TABLE: ticker_peers (cached peer universe)
-- ============================================

CREATE TABLE ticker_peers (
    id         UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    ticker     TEXT NOT NULL UNIQUE,
    peers      JSONB NOT NULL,
    source     TEXT NOT NULL DEFAULT 'fmp',
    fetched_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- ============================================
-- NEW TABLE: dcf_snapshots (full DCF audit trail)
-- ============================================

CREATE TABLE dcf_snapshots (
    id                        UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    ticker                    TEXT NOT NULL,
    financial_period_date     DATE NOT NULL,
    financial_period_type     TEXT NOT NULL,
    price_source              TEXT NOT NULL DEFAULT 'market_snapshot',
    market_snapshot_id        UUID,
    current_price             NUMERIC,
    shares_outstanding        NUMERIC,
    net_debt                  NUMERIC,
    base_fcf                  NUMERIC,
    growth_rate               NUMERIC NOT NULL,
    discount_rate             NUMERIC NOT NULL,
    terminal_growth           NUMERIC NOT NULL,
    projection_years          INT NOT NULL DEFAULT 10,
    projected_fcf             JSONB NOT NULL,
    discounted_fcf            JSONB NOT NULL,
    terminal_value            NUMERIC,
    discounted_terminal_value NUMERIC,
    enterprise_value          NUMERIC,
    equity_value              NUMERIC,
    intrinsic_value_per_share NUMERIC,
    margin_of_safety          NUMERIC,
    assumptions               JSONB NOT NULL,
    created_at                TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX idx_dcf_snapshots_ticker_created ON dcf_snapshots(ticker, created_at DESC);
CREATE INDEX idx_dcf_snapshots_ticker_period ON dcf_snapshots(ticker, financial_period_date DESC);

-- ============================================
-- ALTER: ratios_daily (add Phase 1 columns)
-- ============================================

ALTER TABLE ratios_daily
    ADD COLUMN IF NOT EXISTS sector_percentile            JSONB,
    ADD COLUMN IF NOT EXISTS source_financial_period_date DATE,
    ADD COLUMN IF NOT EXISTS source_financial_period_type TEXT;

-- ============================================
-- REALTIME: enable publication for live dashboard
-- ============================================

ALTER PUBLICATION supabase_realtime ADD TABLE market_snapshot;
ALTER PUBLICATION supabase_realtime ADD TABLE latest_ratios;
