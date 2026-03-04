-- Phase 0: Minimal schema for proof-of-flow
-- Only tables needed: portfolio basics, financials, ratios, ingestion log

-- ============================================
-- GROUP 1: Portfolio (sample data, not real holdings)
-- ============================================

CREATE TABLE accounts (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name        TEXT NOT NULL,
    broker      TEXT,
    account_type TEXT,  -- 'brokerage', 'ira', '401k'
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE positions (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    account_id      UUID NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    ticker          TEXT NOT NULL,
    shares          NUMERIC NOT NULL,
    avg_cost_basis  NUMERIC NOT NULL,
    acquired_at     DATE,
    notes           TEXT,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX idx_positions_ticker ON positions(ticker);

CREATE TABLE watchlist (
    id           UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    ticker       TEXT NOT NULL UNIQUE,
    thesis       TEXT,
    target_price NUMERIC,
    added_at     TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- ============================================
-- GROUP 2: Financial Data (from FMP)
-- ============================================

CREATE TABLE financials_raw_json (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    ticker      TEXT NOT NULL,
    period_type TEXT NOT NULL,  -- 'annual', 'quarterly'
    period_date DATE NOT NULL,
    source      TEXT NOT NULL DEFAULT 'fmp',
    payload     JSONB NOT NULL,
    fetched_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE(ticker, period_type, period_date, source)
);

CREATE INDEX idx_financials_raw_ticker_date ON financials_raw_json(ticker, period_date);

CREATE TABLE financials_typed (
    id                  UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    ticker              TEXT NOT NULL,
    period_type         TEXT NOT NULL,
    period_date         DATE NOT NULL,
    revenue             NUMERIC,
    cogs                NUMERIC,
    gross_profit        NUMERIC,
    operating_income    NUMERIC,
    net_income          NUMERIC,
    ebitda              NUMERIC,
    interest_expense    NUMERIC,
    total_assets        NUMERIC,
    current_assets      NUMERIC,
    total_liabilities   NUMERIC,
    current_liabilities NUMERIC,
    total_equity        NUMERIC,
    total_debt          NUMERIC,
    net_debt            NUMERIC,
    cash                NUMERIC,
    fcf                 NUMERIC,
    dividends_paid      NUMERIC,
    shares_outstanding  NUMERIC,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at          TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE(ticker, period_type, period_date)
);

CREATE INDEX idx_financials_typed_ticker_date ON financials_typed(ticker, period_date);

-- Market data lives here — always "latest known", never mixed into historical rows.
CREATE TABLE market_snapshot (
    id               UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    ticker           TEXT NOT NULL UNIQUE,
    stock_price      NUMERIC,
    market_cap       NUMERIC,
    enterprise_value NUMERIC,
    fetched_at       TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- ============================================
-- GROUP 3: Computed Outputs (Phase 0 = ratios only)
-- ============================================

CREATE TABLE ratios_daily (
    id                UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    ticker            TEXT NOT NULL,
    computed_at       DATE NOT NULL DEFAULT CURRENT_DATE,
    pe                NUMERIC,
    pb                NUMERIC,
    ev_ebitda         NUMERIC,
    de                NUMERIC,
    current_ratio     NUMERIC,
    roe               NUMERIC,
    roa               NUMERIC,
    fcf_yield         NUMERIC,
    dividend_yield    NUMERIC,
    interest_coverage NUMERIC,
    created_at        TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE(ticker, computed_at)
);

CREATE INDEX idx_ratios_daily_ticker ON ratios_daily(ticker, computed_at);

-- ============================================
-- GROUP 7: Observability
-- ============================================

CREATE TABLE ingestion_log (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    source          TEXT NOT NULL,
    fetched_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    records_written INT NOT NULL DEFAULT 0,
    duration_ms     INT,
    error           TEXT,
    http_status     INT,
    metadata        JSONB
);

CREATE INDEX idx_ingestion_log_source ON ingestion_log(source, fetched_at);
