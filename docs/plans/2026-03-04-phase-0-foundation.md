# Phase 0: Foundation — "Data flows, numbers appear"

> **For Claude:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task.

**Goal:** End-to-end pipeline: FMP financial data → Supabase → Rust ratio calculator → React dashboard. One ticker (CVX), three ratios (P/E, P/B, FCF yield), seeded sample portfolio.

**Architecture:** Rust ingestion daemon fetches FMP financial statements → writes raw JSON + typed columns to Supabase Postgres. Rust `jarvis_core` Axum service reads typed financials → computes ratios → returns via HTTP. React dashboard reads positions from Supabase directly, calls `jarvis_core` for ratios.

**Tech Stack:** Rust (tokio, axum, reqwest, sqlx, serde), React 19 + TypeScript + Vite + Tailwind v4, Supabase (local dev via CLI + Docker), pnpm

**Spec Refinements Applied:**
1. Minimal Phase 0 schema only — no AIS, news, vector, agent, or sanctions tables
2. Verify target = seeded sample positions + CVX ratios from FMP data (NOT "live-ish prices")
3. Sample seed data in versioned `seed.sql`; real holdings via `.gitignore`d local import

---

## Prerequisites

Before starting, ensure these are installed:

- [ ] **Rust** — install via rustup: visit https://rustup.rs and run the installer. On Windows, this requires Visual Studio Build Tools with "Desktop development with C++" workload. After install, verify: `rustc --version && cargo --version`
- [ ] **FMP API key** — sign up free at https://financialmodelingprep.com/developer/docs/ (250 requests/day free tier). Save the key — you'll need it in Task 3.
- [ ] **Docker running** — `docker --version` (confirmed: 28.4.0)
- [ ] **Node + pnpm** — confirmed: v20.19.6 + pnpm 10.24.0
- [ ] **Supabase CLI** — confirmed: v2.76.16 (via npx)
- [ ] **Git** — confirmed: 2.51.1

---

## Task 1: Repository Scaffolding

**Files:**
- Create: `.gitignore`
- Create: `Cargo.toml` (workspace root)
- Create: directory stubs

**Step 1: Initialize git repository**

Run: `git init`

**Step 2: Create `.gitignore`**

```gitignore
# Rust
target/
**/*.rs.bk

# Node
node_modules/
dist/

# Environment
.env
.env.local
.env.*.local

# Supabase local
supabase/.temp/

# Private seed data (real holdings — NEVER commit)
supabase/seed.local.sql

# OS
.DS_Store
Thumbs.db

# IDE
.idea/
.vscode/
*.swp
```

**Step 3: Create directory structure**

Run:
```bash
mkdir -p services/ingestors/src/fetchers
mkdir -p services/ingestors/src/db
mkdir -p packages/jarvis_core/src/ratios
mkdir -p packages/jarvis_core/src/api
mkdir -p docs/plans
```

> **Do NOT** pre-create `apps/dashboard/` or `supabase/` — those directories
> are scaffolded by `pnpm create vite` and `npx supabase init` respectively.
> Pre-creating them causes those tools to fail or require cleanup.

**Step 4: Create Cargo workspace root**

Create `Cargo.toml`:

```toml
[workspace]
resolver = "2"
members = [
    "services/ingestors",
    "packages/jarvis_core",
]
```

**Step 5: Commit**

```bash
git add .gitignore Cargo.toml docs/
git commit -m "chore: initialize repo with workspace structure and gitignore"
```

---

## Task 2: Supabase Setup + Phase 0 Schema

**Files:**
- Create: `supabase/config.toml` (via `supabase init`)
- Create: `supabase/migrations/00001_phase0_foundation.sql`
- Create: `supabase/seed.sql`
- Document: private seed path in `.gitignore` (already done)

**Step 1: Initialize Supabase project**

Run from project root:
```bash
npx supabase init
```

This creates `supabase/` directory with `config.toml`.

**Step 2: Create Phase 0 migration**

Create `supabase/migrations/00001_phase0_foundation.sql`:

```sql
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
    period_type         TEXT NOT NULL,  -- 'annual', 'quarterly'
    period_date         DATE NOT NULL,
    -- Income statement
    revenue             NUMERIC,
    cogs                NUMERIC,
    gross_profit        NUMERIC,
    operating_income    NUMERIC,
    net_income          NUMERIC,
    ebitda              NUMERIC,
    interest_expense    NUMERIC,
    -- Balance sheet
    total_assets        NUMERIC,
    current_assets      NUMERIC,
    total_liabilities   NUMERIC,
    current_liabilities NUMERIC,
    total_equity        NUMERIC,
    total_debt          NUMERIC,
    net_debt            NUMERIC,
    cash                NUMERIC,
    -- Cash flow
    fcf                 NUMERIC,
    dividends_paid      NUMERIC,
    -- Per-period share count (from income statement, NOT mutable market data)
    shares_outstanding  NUMERIC,
    -- Meta
    created_at          TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at          TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE(ticker, period_type, period_date)
);

CREATE INDEX idx_financials_typed_ticker_date ON financials_typed(ticker, period_date);

-- Market data lives here — always "latest known", never mixed into historical rows.
-- FMP profile returns TODAY's price/market cap. Storing it on a 2022 annual row
-- would break auditability. This table upserts on ticker (one row per ticker).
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
    source          TEXT NOT NULL,       -- 'fmp', 'alpha_vantage', etc.
    fetched_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    records_written INT NOT NULL DEFAULT 0,
    duration_ms     INT,
    error           TEXT,                -- null = success
    http_status     INT,
    metadata        JSONB                -- extra context (ticker list, endpoint, etc.)
);

CREATE INDEX idx_ingestion_log_source ON ingestion_log(source, fetched_at);
```

**Step 3: Create sample seed data**

Create `supabase/seed.sql`:

```sql
-- ============================================
-- SAMPLE DATA — not real holdings
-- For real positions, use supabase/seed.local.sql (gitignored)
-- ============================================

INSERT INTO accounts (id, name, broker, account_type) VALUES
    ('a0000000-0000-0000-0000-000000000001', 'Demo Brokerage', 'Sample Broker', 'brokerage');

INSERT INTO positions (account_id, ticker, shares, avg_cost_basis, acquired_at, notes) VALUES
    ('a0000000-0000-0000-0000-000000000001', 'CVX', 50, 168.00, '2024-06-15', 'Energy exposure — DCA thesis'),
    ('a0000000-0000-0000-0000-000000000001', 'GLD', 10, 5200.00, '2024-03-01', 'Gold hedge against USD debasement');

INSERT INTO watchlist (ticker, thesis, target_price) VALUES
    ('KSA', 'Saudi Arabia ETF — oil revenue diversification play', 42.00),
    ('XOM', 'Peer comparison target vs CVX', 105.00);
```

**Step 4: Create private seed template**

Create `supabase/seed.local.sql.example`:

```sql
-- Copy this file to seed.local.sql and fill in your real holdings.
-- seed.local.sql is gitignored and will NEVER be committed.
--
-- To load: npx supabase db execute --sql "$(cat supabase/seed.local.sql)"
-- Or:      npx supabase db reset  (loads seed.sql, then manually load this)

-- DELETE FROM positions; -- uncomment to replace sample data
-- DELETE FROM accounts;

-- INSERT INTO accounts (id, name, broker, account_type) VALUES
--     ('your-uuid-here', 'Your Brokerage', 'Your Broker', 'brokerage');

-- INSERT INTO positions (account_id, ticker, shares, avg_cost_basis, acquired_at, notes) VALUES
--     ('your-uuid-here', 'CVX', 50, 168.00, '2024-06-15', 'Your actual thesis');
```

**Step 5: Start Supabase locally**

Run:
```bash
npx supabase start
```

This starts local Postgres (port 54322), Studio (port 54323), and API (port 54321). Save the output — it contains the `anon key` and `service_role key`.

**Step 6: Apply migration + seed**

Run:
```bash
npx supabase db reset
```

This applies all migrations and runs `seed.sql`.

**Step 7: Verify tables exist**

Run:
```bash
npx supabase db execute --sql "SELECT tablename FROM pg_tables WHERE schemaname = 'public' ORDER BY tablename"
```

Expected: tables `accounts`, `financials_raw_json`, `financials_typed`, `ingestion_log`, `market_snapshot`, `positions`, `ratios_daily`, `watchlist` all listed.

**Step 8: Commit**

```bash
git add supabase/
git commit -m "feat: add Phase 0 schema migration with minimal tables and sample seed data"
```

---

## Task 3: Rust Ingestion Daemon — FMP Fetcher

**Files:**
- Create: `services/ingestors/Cargo.toml`
- Create: `services/ingestors/src/main.rs`
- Create: `services/ingestors/src/fetchers/mod.rs`
- Create: `services/ingestors/src/fetchers/fmp.rs`
- Create: `services/ingestors/src/db/mod.rs`
- Create: `services/ingestors/src/db/financials.rs`
- Create: `services/ingestors/src/db/ingestion_log.rs`

**Step 1: Create Cargo.toml for ingestors**

Create `services/ingestors/Cargo.toml`:

```toml
[package]
name = "jarvis-ingestors"
version = "0.1.0"
edition = "2021"

[dependencies]
tokio = { version = "1", features = ["full"] }
reqwest = { version = "0.12", features = ["json"] }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
sqlx = { version = "0.8", features = ["runtime-tokio", "postgres", "chrono", "uuid"] }
chrono = { version = "0.4", features = ["serde"] }
uuid = { version = "1", features = ["v4"] }
dotenvy = "0.15"
tracing = "0.1"
tracing-subscriber = { version = "0.3", features = ["env-filter"] }
clap = { version = "4", features = ["derive"] }
```

**Step 2: Write FMP response types**

Create `services/ingestors/src/fetchers/mod.rs`:

```rust
pub mod fmp;
```

Create `services/ingestors/src/fetchers/fmp.rs`:

```rust
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

// ── FMP API response types ──────────────────────────────

/// Income statement fields we care about from FMP
#[derive(Debug, Deserialize, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct FmpIncomeStatement {
    pub date: String,
    pub symbol: String,
    pub period: String,
    pub revenue: Option<f64>,
    pub cost_of_revenue: Option<f64>,
    pub gross_profit: Option<f64>,
    pub operating_income: Option<f64>,
    pub net_income: Option<f64>,
    pub ebitda: Option<f64>,
    pub interest_expense: Option<f64>,
    pub weighted_average_shs_out: Option<f64>,
}

/// Balance sheet fields we care about
#[derive(Debug, Deserialize, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct FmpBalanceSheet {
    pub date: String,
    pub symbol: String,
    pub period: String,
    pub total_assets: Option<f64>,
    pub total_current_assets: Option<f64>,
    pub total_liabilities: Option<f64>,
    pub total_current_liabilities: Option<f64>,
    pub total_stockholders_equity: Option<f64>,
    pub total_debt: Option<f64>,
    pub net_debt: Option<f64>,
    pub cash_and_cash_equivalents: Option<f64>,
}

/// Cash flow statement fields
#[derive(Debug, Deserialize, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct FmpCashFlow {
    pub date: String,
    pub symbol: String,
    pub period: String,
    pub free_cash_flow: Option<f64>,
    pub dividends_paid: Option<f64>,
}

/// Company profile for market data snapshot
#[derive(Debug, Deserialize, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct FmpProfile {
    pub symbol: String,
    pub price: Option<f64>,
    pub mkt_cap: Option<f64>,
    #[serde(rename = "companyName")]
    pub company_name: Option<String>,
}

// ── Merged typed record ─────────────────────────────────

/// One period of financial data, merged from all three statements + profile
#[derive(Debug, Clone)]
pub struct MergedFinancials {
    pub ticker: String,
    pub period_type: String,
    pub period_date: NaiveDate,
    pub revenue: Option<f64>,
    pub cogs: Option<f64>,
    pub gross_profit: Option<f64>,
    pub operating_income: Option<f64>,
    pub net_income: Option<f64>,
    pub ebitda: Option<f64>,
    pub interest_expense: Option<f64>,
    pub total_assets: Option<f64>,
    pub current_assets: Option<f64>,
    pub total_liabilities: Option<f64>,
    pub current_liabilities: Option<f64>,
    pub total_equity: Option<f64>,
    pub total_debt: Option<f64>,
    pub net_debt: Option<f64>,
    pub cash: Option<f64>,
    pub fcf: Option<f64>,
    pub dividends_paid: Option<f64>,
    pub shares_outstanding: Option<f64>,
    pub market_cap: Option<f64>,
    pub enterprise_value: Option<f64>,
    pub stock_price: Option<f64>,
}

/// Parse FMP date string "2024-12-31" → NaiveDate
pub fn parse_fmp_date(date_str: &str) -> Result<NaiveDate, chrono::ParseError> {
    NaiveDate::parse_from_str(date_str, "%Y-%m-%d")
}

/// Map FMP period string to our period_type
pub fn map_period_type(fmp_period: &str) -> &'static str {
    match fmp_period {
        "FY" => "annual",
        _ => "quarterly",
    }
}

/// Merge income, balance sheet, and cash flow for the same period into one record.
/// Profile provides market data snapshot (price, market cap).
pub fn merge_statements(
    income: &FmpIncomeStatement,
    balance: &FmpBalanceSheet,
    cashflow: &FmpCashFlow,
    profile: Option<&FmpProfile>,
) -> Result<MergedFinancials, chrono::ParseError> {
    let period_date = parse_fmp_date(&income.date)?;

    Ok(MergedFinancials {
        ticker: income.symbol.clone(),
        period_type: map_period_type(&income.period).to_string(),
        period_date,
        revenue: income.revenue,
        cogs: income.cost_of_revenue,
        gross_profit: income.gross_profit,
        operating_income: income.operating_income,
        net_income: income.net_income,
        ebitda: income.ebitda,
        interest_expense: income.interest_expense,
        total_assets: balance.total_assets,
        current_assets: balance.total_current_assets,
        total_liabilities: balance.total_liabilities,
        current_liabilities: balance.total_current_liabilities,
        total_equity: balance.total_stockholders_equity,
        total_debt: balance.total_debt,
        net_debt: balance.net_debt,
        cash: balance.cash_and_cash_equivalents,
        fcf: cashflow.free_cash_flow,
        dividends_paid: cashflow.dividends_paid,
        shares_outstanding: income.weighted_average_shs_out,
        market_cap: profile.and_then(|p| p.mkt_cap),
        enterprise_value: None, // computed later or fetched separately
        stock_price: profile.and_then(|p| p.price),
    })
}

// ── FMP HTTP Client ─────────────────────────────────────

const FMP_BASE: &str = "https://financialmodelingprep.com/api/v3";

pub struct FmpClient {
    http: reqwest::Client,
    api_key: String,
}

impl FmpClient {
    pub fn new(api_key: String) -> Self {
        Self {
            http: reqwest::Client::new(),
            api_key,
        }
    }

    pub async fn income_statements(
        &self,
        ticker: &str,
        period: &str,
    ) -> Result<Vec<FmpIncomeStatement>, reqwest::Error> {
        let url = format!(
            "{}/income-statement/{}?period={}&apikey={}",
            FMP_BASE, ticker, period, self.api_key
        );
        self.http.get(&url).send().await?.json().await
    }

    pub async fn balance_sheets(
        &self,
        ticker: &str,
        period: &str,
    ) -> Result<Vec<FmpBalanceSheet>, reqwest::Error> {
        let url = format!(
            "{}/balance-sheet-statement/{}?period={}&apikey={}",
            FMP_BASE, ticker, period, self.api_key
        );
        self.http.get(&url).send().await?.json().await
    }

    pub async fn cash_flows(
        &self,
        ticker: &str,
        period: &str,
    ) -> Result<Vec<FmpCashFlow>, reqwest::Error> {
        let url = format!(
            "{}/cash-flow-statement/{}?period={}&apikey={}",
            FMP_BASE, ticker, period, self.api_key
        );
        self.http.get(&url).send().await?.json().await
    }

    pub async fn profile(
        &self,
        ticker: &str,
    ) -> Result<Vec<FmpProfile>, reqwest::Error> {
        let url = format!(
            "{}/profile/{}?apikey={}",
            FMP_BASE, ticker, self.api_key
        );
        self.http.get(&url).send().await?.json().await
    }
}

// ── Tests ───────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_fmp_income_statement() {
        let json = r#"{
            "date": "2024-12-31",
            "symbol": "CVX",
            "period": "FY",
            "revenue": 196913000000,
            "costOfRevenue": 159740000000,
            "grossProfit": 37173000000,
            "operatingIncome": 24279000000,
            "netIncome": 17661000000,
            "ebitda": 38706000000,
            "interestExpense": 824000000,
            "weightedAverageShsOut": 1843000000
        }"#;

        let stmt: FmpIncomeStatement = serde_json::from_str(json).unwrap();
        assert_eq!(stmt.symbol, "CVX");
        assert_eq!(stmt.revenue, Some(196_913_000_000.0));
        assert_eq!(stmt.net_income, Some(17_661_000_000.0));
    }

    #[test]
    fn test_parse_fmp_balance_sheet() {
        let json = r#"{
            "date": "2024-12-31",
            "symbol": "CVX",
            "period": "FY",
            "totalAssets": 256938000000,
            "totalCurrentAssets": 28504000000,
            "totalLiabilities": 107065000000,
            "totalCurrentLiabilities": 33728000000,
            "totalStockholdersEquity": 149873000000,
            "totalDebt": 29023000000,
            "netDebt": 20234000000,
            "cashAndCashEquivalents": 8789000000
        }"#;

        let bs: FmpBalanceSheet = serde_json::from_str(json).unwrap();
        assert_eq!(bs.symbol, "CVX");
        assert_eq!(bs.total_assets, Some(256_938_000_000.0));
        assert_eq!(bs.total_stockholders_equity, Some(149_873_000_000.0));
    }

    #[test]
    fn test_parse_fmp_date() {
        let date = parse_fmp_date("2024-12-31").unwrap();
        assert_eq!(date, NaiveDate::from_ymd_opt(2024, 12, 31).unwrap());
    }

    #[test]
    fn test_map_period_type() {
        assert_eq!(map_period_type("FY"), "annual");
        assert_eq!(map_period_type("Q1"), "quarterly");
    }

    #[test]
    fn test_merge_statements() {
        let income = FmpIncomeStatement {
            date: "2024-12-31".to_string(),
            symbol: "CVX".to_string(),
            period: "FY".to_string(),
            revenue: Some(196_913_000_000.0),
            cost_of_revenue: Some(159_740_000_000.0),
            gross_profit: Some(37_173_000_000.0),
            operating_income: Some(24_279_000_000.0),
            net_income: Some(17_661_000_000.0),
            ebitda: Some(38_706_000_000.0),
            interest_expense: Some(824_000_000.0),
            weighted_average_shs_out: Some(1_843_000_000.0),
        };
        let balance = FmpBalanceSheet {
            date: "2024-12-31".to_string(),
            symbol: "CVX".to_string(),
            period: "FY".to_string(),
            total_assets: Some(256_938_000_000.0),
            total_current_assets: Some(28_504_000_000.0),
            total_liabilities: Some(107_065_000_000.0),
            total_current_liabilities: Some(33_728_000_000.0),
            total_stockholders_equity: Some(149_873_000_000.0),
            total_debt: Some(29_023_000_000.0),
            net_debt: Some(20_234_000_000.0),
            cash_and_cash_equivalents: Some(8_789_000_000.0),
        };
        let cashflow = FmpCashFlow {
            date: "2024-12-31".to_string(),
            symbol: "CVX".to_string(),
            period: "FY".to_string(),
            free_cash_flow: Some(15_231_000_000.0),
            dividends_paid: Some(-11_200_000_000.0),
        };
        let profile = FmpProfile {
            symbol: "CVX".to_string(),
            price: Some(157.42),
            mkt_cap: Some(290_123_000_000.0),
            company_name: Some("Chevron Corporation".to_string()),
        };

        let merged = merge_statements(&income, &balance, &cashflow, Some(&profile)).unwrap();

        assert_eq!(merged.ticker, "CVX");
        assert_eq!(merged.period_type, "annual");
        assert_eq!(merged.revenue, Some(196_913_000_000.0));
        assert_eq!(merged.fcf, Some(15_231_000_000.0));
        assert_eq!(merged.stock_price, Some(157.42));
        assert_eq!(merged.market_cap, Some(290_123_000_000.0));
    }
}
```

**Step 3: Write the test**

The tests are already inline in `fmp.rs` above.

Run: `cargo test -p jarvis-ingestors`

Expected: Tests fail because the code doesn't exist yet (or compile).

> **Note:** In practice, you'll write the types + tests together since Rust's type system means you need the struct to write the test. The TDD cycle here is: write struct → write test → verify test passes → move to next piece.

**Step 4: Fix compilation and run tests**

Fix any compilation issues. The `total_equity()` call in the test needs to be changed — `FmpBalanceSheet` doesn't have that method. Fix test to use `bs.total_stockholders_equity` directly.

Run: `cargo test -p jarvis-ingestors`

Expected: All tests pass.

**Step 5: Create DB module — financials writer**

Create `services/ingestors/src/db/mod.rs`:

```rust
pub mod financials;
pub mod ingestion_log;
```

Create `services/ingestors/src/db/financials.rs`:

```rust
use sqlx::PgPool;
use crate::fetchers::fmp::MergedFinancials;

/// Upsert raw JSON payload into financials_raw_json
pub async fn upsert_raw_json(
    pool: &PgPool,
    ticker: &str,
    period_type: &str,
    period_date: chrono::NaiveDate,
    source: &str,
    payload: &serde_json::Value,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        INSERT INTO financials_raw_json (ticker, period_type, period_date, source, payload)
        VALUES ($1, $2, $3, $4, $5)
        ON CONFLICT (ticker, period_type, period_date, source)
        DO UPDATE SET payload = $5, fetched_at = now()
        "#,
    )
    .bind(ticker)
    .bind(period_type)
    .bind(period_date)
    .bind(source)
    .bind(payload)
    .execute(pool)
    .await?;
    Ok(())
}

/// Upsert merged financials into financials_typed (fundamental data only — no market prices)
pub async fn upsert_typed(
    pool: &PgPool,
    f: &MergedFinancials,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        INSERT INTO financials_typed (
            ticker, period_type, period_date,
            revenue, cogs, gross_profit, operating_income, net_income, ebitda, interest_expense,
            total_assets, current_assets, total_liabilities, current_liabilities, total_equity,
            total_debt, net_debt, cash,
            fcf, dividends_paid,
            shares_outstanding
        )
        VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,$20,$21)
        ON CONFLICT (ticker, period_type, period_date)
        DO UPDATE SET
            revenue=$4, cogs=$5, gross_profit=$6, operating_income=$7, net_income=$8,
            ebitda=$9, interest_expense=$10,
            total_assets=$11, current_assets=$12, total_liabilities=$13, current_liabilities=$14,
            total_equity=$15, total_debt=$16, net_debt=$17, cash=$18,
            fcf=$19, dividends_paid=$20,
            shares_outstanding=$21,
            updated_at=now()
        "#,
    )
    .bind(&f.ticker)
    .bind(&f.period_type)
    .bind(f.period_date)
    .bind(f.revenue)
    .bind(f.cogs)
    .bind(f.gross_profit)
    .bind(f.operating_income)
    .bind(f.net_income)
    .bind(f.ebitda)
    .bind(f.interest_expense)
    .bind(f.total_assets)
    .bind(f.current_assets)
    .bind(f.total_liabilities)
    .bind(f.current_liabilities)
    .bind(f.total_equity)
    .bind(f.total_debt)
    .bind(f.net_debt)
    .bind(f.cash)
    .bind(f.fcf)
    .bind(f.dividends_paid)
    .bind(f.shares_outstanding)
    .execute(pool)
    .await?;
    Ok(())
}

/// Upsert current market data into market_snapshot (one row per ticker, always latest)
pub async fn upsert_market_snapshot(
    pool: &PgPool,
    ticker: &str,
    stock_price: Option<f64>,
    market_cap: Option<f64>,
    enterprise_value: Option<f64>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        INSERT INTO market_snapshot (ticker, stock_price, market_cap, enterprise_value)
        VALUES ($1, $2, $3, $4)
        ON CONFLICT (ticker)
        DO UPDATE SET
            stock_price = $2,
            market_cap = $3,
            enterprise_value = $4,
            fetched_at = now()
        "#,
    )
    .bind(ticker)
    .bind(stock_price)
    .bind(market_cap)
    .bind(enterprise_value)
    .execute(pool)
    .await?;
    Ok(())
}
```

**Step 6: Create DB module — ingestion log**

Create `services/ingestors/src/db/ingestion_log.rs`:

```rust
use sqlx::PgPool;

pub async fn log_ingestion(
    pool: &PgPool,
    source: &str,
    records_written: i32,
    duration_ms: i32,
    error: Option<&str>,
    http_status: Option<i32>,
    metadata: Option<&serde_json::Value>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        INSERT INTO ingestion_log (source, records_written, duration_ms, error, http_status, metadata)
        VALUES ($1, $2, $3, $4, $5, $6)
        "#,
    )
    .bind(source)
    .bind(records_written)
    .bind(duration_ms)
    .bind(error)
    .bind(http_status)
    .bind(metadata)
    .execute(pool)
    .await?;
    Ok(())
}
```

**Step 7: Create main.rs with scheduler**

Create `services/ingestors/src/main.rs`:

```rust
mod db;
mod fetchers;

use clap::Parser;
use sqlx::postgres::PgPoolOptions;
use std::time::{Duration, Instant};
use tracing::{error, info};

#[derive(Parser)]
#[command(name = "jarvis-ingestors", about = "JARVIS data ingestion daemon")]
struct Cli {
    /// Run once and exit (for testing/manual triggers)
    #[arg(long)]
    once: bool,

    /// Ticker(s) to fetch, comma-separated
    #[arg(long, default_value = "CVX")]
    tickers: String,
}

async fn fetch_fmp_financials(pool: &sqlx::PgPool, fmp: &fetchers::fmp::FmpClient, ticker: &str) {
    let start = Instant::now();
    info!(ticker, "Starting FMP financial fetch");

    // Fetch all three statements + profile concurrently
    let (income_res, balance_res, cashflow_res, profile_res) = tokio::join!(
        fmp.income_statements(ticker, "annual"),
        fmp.balance_sheets(ticker, "annual"),
        fmp.cash_flows(ticker, "annual"),
        fmp.profile(ticker),
    );

    let duration_ms = start.elapsed().as_millis() as i32;

    // Handle errors
    let (incomes, balances, cashflows, profiles) =
        match (income_res, balance_res, cashflow_res, profile_res) {
            (Ok(i), Ok(b), Ok(c), Ok(p)) => (i, b, c, p),
            (Err(e), _, _, _) | (_, Err(e), _, _) | (_, _, Err(e), _) | (_, _, _, Err(e)) => {
                error!(ticker, error = %e, "FMP fetch failed");
                let _ = db::ingestion_log::log_ingestion(
                    pool,
                    "fmp",
                    0,
                    duration_ms,
                    Some(&e.to_string()),
                    None,
                    Some(&serde_json::json!({ "ticker": ticker })),
                )
                .await;
                return;
            }
        };

    let profile = profiles.first();
    let mut records_written = 0;

    // Store market snapshot (current price/market cap) separately from historical financials
    if let Some(p) = profile {
        if let Err(e) = db::financials::upsert_market_snapshot(
            pool,
            ticker,
            p.price,
            p.mkt_cap,
            None, // enterprise_value fetched separately in Phase 1
        )
        .await
        {
            error!(error = %e, "Failed to upsert market snapshot");
        }
    }

    // Process each annual period
    for income in &incomes {
        // Find matching balance sheet and cash flow by date
        let balance = balances.iter().find(|b| b.date == income.date);
        let cashflow = cashflows.iter().find(|c| c.date == income.date);

        let (Some(balance), Some(cashflow)) = (balance, cashflow) else {
            info!(ticker, date = %income.date, "Skipping period — missing balance sheet or cash flow");
            continue;
        };

        // Store raw JSON
        let raw_payload = serde_json::json!({
            "income": income,
            "balance": balance,
            "cashflow": cashflow,
        });
        let period_date = match fetchers::fmp::parse_fmp_date(&income.date) {
            Ok(d) => d,
            Err(e) => {
                error!(date = %income.date, error = %e, "Bad date");
                continue;
            }
        };
        let period_type = fetchers::fmp::map_period_type(&income.period);

        if let Err(e) =
            db::financials::upsert_raw_json(pool, ticker, period_type, period_date, "fmp", &raw_payload)
                .await
        {
            error!(error = %e, "Failed to upsert raw JSON");
            continue;
        }

        // Merge and store typed
        match fetchers::fmp::merge_statements(income, balance, cashflow, profile) {
            Ok(merged) => {
                if let Err(e) = db::financials::upsert_typed(pool, &merged).await {
                    error!(error = %e, "Failed to upsert typed financials");
                    continue;
                }
                records_written += 1;
            }
            Err(e) => {
                error!(error = %e, "Failed to merge statements");
                continue;
            }
        }
    }

    let duration_ms = start.elapsed().as_millis() as i32;
    info!(ticker, records_written, duration_ms, "FMP fetch complete");

    let _ = db::ingestion_log::log_ingestion(
        pool,
        "fmp",
        records_written,
        duration_ms,
        None,
        Some(200),
        Some(&serde_json::json!({ "ticker": ticker })),
    )
    .await;
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info".into()),
        )
        .init();

    let cli = Cli::parse();
    let database_url =
        std::env::var("DATABASE_URL").expect("DATABASE_URL must be set");
    let fmp_key = std::env::var("FMP_API_KEY").expect("FMP_API_KEY must be set");

    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&database_url)
        .await?;

    let fmp = fetchers::fmp::FmpClient::new(fmp_key);
    let tickers: Vec<&str> = cli.tickers.split(',').map(|s| s.trim()).collect();

    if cli.once {
        info!("Running single fetch cycle");
        for ticker in &tickers {
            fetch_fmp_financials(&pool, &fmp, ticker).await;
        }
        info!("Single fetch complete, exiting");
        return Ok(());
    }

    // Daemon mode: fetch daily (every 24 hours)
    info!("Starting ingestion daemon");
    loop {
        for ticker in &tickers {
            fetch_fmp_financials(&pool, &fmp, ticker).await;
        }
        info!("Cycle complete. Sleeping 24 hours.");
        tokio::time::sleep(Duration::from_secs(86_400)).await;
    }
}
```

Also add `anyhow` to `services/ingestors/Cargo.toml`:

```toml
anyhow = "1"
```

**Step 8: Create `.env` for local dev**

Create `services/ingestors/.env` (gitignored):

```env
DATABASE_URL=postgresql://postgres:postgres@localhost:54322/postgres
FMP_API_KEY=your_fmp_key_here
```

**Step 9: Run tests**

Run: `cargo test -p jarvis-ingestors`

Expected: All parsing and merge tests pass. DB tests skipped (no test DB fixture needed for unit tests).

**Step 10: Test live ingestion (manual)**

Run:
```bash
cd services/ingestors
cargo run -- --once --tickers CVX
```

Expected: Fetches CVX financials from FMP, writes to local Supabase. Check with:
```bash
npx supabase db execute --sql "SELECT ticker, period_date, revenue, net_income FROM financials_typed ORDER BY period_date DESC LIMIT 5"
```

**Step 11: Commit**

```bash
git add services/ingestors/ Cargo.toml
git commit -m "feat: add FMP ingestion daemon with typed financials pipeline"
```

---

## Task 4: Rust jarvis_core — Ratio Calculator

**Files:**
- Create: `packages/jarvis_core/Cargo.toml`
- Create: `packages/jarvis_core/src/main.rs`
- Create: `packages/jarvis_core/src/ratios/mod.rs`
- Create: `packages/jarvis_core/src/ratios/calculator.rs`
- Create: `packages/jarvis_core/src/api/mod.rs`
- Create: `packages/jarvis_core/src/api/routes.rs`

**Step 1: Create Cargo.toml**

Create `packages/jarvis_core/Cargo.toml`:

```toml
[package]
name = "jarvis-core"
version = "0.1.0"
edition = "2021"

[dependencies]
tokio = { version = "1", features = ["full"] }
axum = "0.8"
serde = { version = "1", features = ["derive"] }
serde_json = "1"
sqlx = { version = "0.8", features = ["runtime-tokio", "postgres", "chrono", "uuid"] }
chrono = { version = "0.4", features = ["serde"] }
dotenvy = "0.15"
tracing = "0.1"
tracing-subscriber = { version = "0.3", features = ["env-filter"] }
tower-http = { version = "0.6", features = ["cors"] }
anyhow = "1"
```

**Step 2: Write ratio calculator with tests**

Create `packages/jarvis_core/src/ratios/mod.rs`:

```rust
pub mod calculator;
```

Create `packages/jarvis_core/src/ratios/calculator.rs`:

```rust
use serde::Serialize;

/// Input: one period of typed financials (read from DB)
#[derive(Debug, Clone)]
pub struct FinancialsInput {
    pub ticker: String,
    pub net_income: Option<f64>,
    pub shares_outstanding: Option<f64>,
    pub stock_price: Option<f64>,
    pub market_cap: Option<f64>,
    pub total_equity: Option<f64>,
    pub fcf: Option<f64>,
}

/// Output: computed ratios for Phase 0 (P/E, P/B, FCF yield)
#[derive(Debug, Clone, Serialize)]
pub struct RatioOutput {
    pub ticker: String,
    pub pe: Option<f64>,
    pub pb: Option<f64>,
    pub fcf_yield: Option<f64>,
}

/// Compute Phase 0 ratios from the most recent annual financials.
///
/// Rules:
/// - P/E = stock_price / EPS, where EPS = net_income / shares_outstanding.
///   Only valid when EPS > 0 (no P/E for loss-making companies).
/// - P/B = market_cap / total_equity. Only valid when equity > 0.
/// - FCF Yield = FCF / market_cap. Only valid when market_cap > 0.
pub fn compute_basic_ratios(input: &FinancialsInput) -> RatioOutput {
    let eps = match (input.net_income, input.shares_outstanding) {
        (Some(ni), Some(so)) if so > 0.0 => Some(ni / so),
        _ => None,
    };

    let pe = match (eps, input.stock_price) {
        (Some(eps), Some(price)) if eps > 0.0 => Some(price / eps),
        _ => None,
    };

    let pb = match (input.market_cap, input.total_equity) {
        (Some(mc), Some(eq)) if eq > 0.0 => Some(mc / eq),
        _ => None,
    };

    let fcf_yield = match (input.fcf, input.market_cap) {
        (Some(fcf), Some(mc)) if mc > 0.0 => Some(fcf / mc),
        _ => None,
    };

    RatioOutput {
        ticker: input.ticker.clone(),
        pe,
        pb,
        fcf_yield,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_input() -> FinancialsInput {
        FinancialsInput {
            ticker: "CVX".to_string(),
            net_income: Some(17_661_000_000.0),
            shares_outstanding: Some(1_843_000_000.0),
            stock_price: Some(157.42),
            market_cap: Some(290_123_000_000.0),
            total_equity: Some(149_873_000_000.0),
            fcf: Some(15_231_000_000.0),
        }
    }

    #[test]
    fn test_pe_ratio() {
        let ratios = compute_basic_ratios(&sample_input());
        let pe = ratios.pe.unwrap();
        // EPS = 17.661B / 1.843B ≈ 9.58
        // P/E = 157.42 / 9.58 ≈ 16.43
        assert!((pe - 16.43).abs() < 0.1, "P/E was {pe}");
    }

    #[test]
    fn test_pb_ratio() {
        let ratios = compute_basic_ratios(&sample_input());
        let pb = ratios.pb.unwrap();
        // P/B = 290.123B / 149.873B ≈ 1.94
        assert!((pb - 1.94).abs() < 0.1, "P/B was {pb}");
    }

    #[test]
    fn test_fcf_yield() {
        let ratios = compute_basic_ratios(&sample_input());
        let fcf_yield = ratios.fcf_yield.unwrap();
        // FCF Yield = 15.231B / 290.123B ≈ 0.0525
        assert!((fcf_yield - 0.0525).abs() < 0.005, "FCF Yield was {fcf_yield}");
    }

    #[test]
    fn test_negative_earnings_no_pe() {
        let mut input = sample_input();
        input.net_income = Some(-5_000_000_000.0); // loss-making
        let ratios = compute_basic_ratios(&input);
        assert!(ratios.pe.is_none(), "P/E should be None for negative earnings");
    }

    #[test]
    fn test_missing_data_returns_none() {
        let input = FinancialsInput {
            ticker: "EMPTY".to_string(),
            net_income: None,
            shares_outstanding: None,
            stock_price: None,
            market_cap: None,
            total_equity: None,
            fcf: None,
        };
        let ratios = compute_basic_ratios(&input);
        assert!(ratios.pe.is_none());
        assert!(ratios.pb.is_none());
        assert!(ratios.fcf_yield.is_none());
    }

    #[test]
    fn test_zero_equity_no_pb() {
        let mut input = sample_input();
        input.total_equity = Some(0.0);
        let ratios = compute_basic_ratios(&input);
        assert!(ratios.pb.is_none(), "P/B should be None when equity is zero");
    }
}
```

**Step 3: Run tests**

Run: `cargo test -p jarvis-core`

Expected: All 6 tests pass.

**Step 4: Create Axum API routes**

Create `packages/jarvis_core/src/api/mod.rs`:

```rust
pub mod routes;
```

Create `packages/jarvis_core/src/api/routes.rs`:

```rust
use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::Json,
};
use serde::Serialize;
use sqlx::PgPool;

use crate::ratios::calculator::{compute_basic_ratios, FinancialsInput, RatioOutput};

#[derive(Serialize)]
pub struct HealthResponse {
    pub status: String,
    pub service: String,
}

pub async fn health() -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok".to_string(),
        service: "jarvis-core".to_string(),
    })
}

pub async fn get_ratios(
    State(pool): State<PgPool>,
    Path(ticker): Path<String>,
) -> Result<Json<RatioOutput>, (StatusCode, String)> {
    let ticker = ticker.to_uppercase();

    // Join latest annual financials with current market snapshot
    let row = sqlx::query_as::<_, FinancialsRow>(
        r#"
        SELECT f.ticker,
               f.net_income::float8          as net_income,
               f.shares_outstanding::float8  as shares_outstanding,
               m.stock_price::float8         as stock_price,
               m.market_cap::float8          as market_cap,
               f.total_equity::float8        as total_equity,
               f.fcf::float8                 as fcf
        FROM financials_typed f
        LEFT JOIN market_snapshot m ON m.ticker = f.ticker
        WHERE f.ticker = $1 AND f.period_type = 'annual'
        ORDER BY f.period_date DESC
        LIMIT 1
        "#,
    )
    .bind(&ticker)
    .fetch_optional(&pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let Some(row) = row else {
        return Err((
            StatusCode::NOT_FOUND,
            format!("No financials found for {ticker}"),
        ));
    };

    let input = FinancialsInput {
        ticker: row.ticker,
        net_income: row.net_income,
        shares_outstanding: row.shares_outstanding,
        stock_price: row.stock_price,
        market_cap: row.market_cap,
        total_equity: row.total_equity,
        fcf: row.fcf,
    };

    Ok(Json(compute_basic_ratios(&input)))
}

#[derive(Debug, sqlx::FromRow)]
struct FinancialsRow {
    ticker: String,
    net_income: Option<f64>,
    shares_outstanding: Option<f64>,
    stock_price: Option<f64>,
    market_cap: Option<f64>,
    total_equity: Option<f64>,
    fcf: Option<f64>,
}
```

**Step 5: Create main.rs**

Create `packages/jarvis_core/src/main.rs`:

```rust
mod api;
mod ratios;

use axum::{routing::get, Router};
use sqlx::postgres::PgPoolOptions;
use tower_http::cors::CorsLayer;
use tracing::info;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info".into()),
        )
        .init();

    let database_url =
        std::env::var("DATABASE_URL").expect("DATABASE_URL must be set");
    let port = std::env::var("PORT").unwrap_or_else(|_| "3001".to_string());

    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&database_url)
        .await?;

    let app = Router::new()
        .route("/health", get(api::routes::health))
        .route("/ratios/{ticker}", get(api::routes::get_ratios))
        .layer(CorsLayer::permissive())
        .with_state(pool);

    let listener = tokio::net::TcpListener::bind(format!("0.0.0.0:{port}")).await?;
    info!("jarvis-core listening on port {port}");
    axum::serve(listener, app).await?;
    Ok(())
}
```

**Step 6: Create `.env` for jarvis_core local dev**

Create `packages/jarvis_core/.env` (gitignored):

```env
DATABASE_URL=postgresql://postgres:postgres@localhost:54322/postgres
PORT=3001
```

**Step 7: Run all tests**

Run: `cargo test -p jarvis-core`

Expected: All ratio tests pass.

**Step 8: Manual API test**

Run jarvis_core:
```bash
cd packages/jarvis_core
cargo run
```

In another terminal (after Task 3 ingestion has populated data):
```bash
curl http://localhost:3001/health
# → {"status":"ok","service":"jarvis-core"}

curl http://localhost:3001/ratios/CVX
# → {"ticker":"CVX","pe":16.43,"pb":1.94,"fcf_yield":0.0525}
```

**Step 9: Commit**

```bash
git add packages/jarvis_core/ Cargo.toml
git commit -m "feat: add jarvis_core with ratio calculator API (P/E, P/B, FCF yield)"
```

---

## Task 5: React Dashboard Scaffold

**Files:**
- Create: `apps/dashboard/` (via Vite scaffold)
- Create: `apps/dashboard/src/lib/supabase.ts`
- Create: `apps/dashboard/src/types/index.ts`
- Create: `apps/dashboard/src/components/Watchlist.tsx`
- Create: `apps/dashboard/src/components/RatioDisplay.tsx`
- Create: `apps/dashboard/src/components/IngestionStatus.tsx`
- Modify: `apps/dashboard/src/App.tsx`

**Step 1: Scaffold Vite project**

Run from project root:
```bash
cd apps
pnpm create vite dashboard --template react-ts
cd dashboard
pnpm install
```

**Step 2: Add dependencies**

```bash
pnpm add @supabase/supabase-js
pnpm add -D @tailwindcss/vite tailwindcss
```

**Step 3: Configure Tailwind v4**

Add Tailwind plugin to `apps/dashboard/vite.config.ts`:

```typescript
import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'
import tailwindcss from '@tailwindcss/vite'

export default defineConfig({
  plugins: [react(), tailwindcss()],
})
```

Replace `apps/dashboard/src/index.css` with:

```css
@import "tailwindcss";
```

**Step 4: Create environment config**

Create `apps/dashboard/.env.local`:

```env
VITE_SUPABASE_URL=http://localhost:54321
VITE_SUPABASE_ANON_KEY=your-anon-key-from-supabase-start
VITE_JARVIS_CORE_URL=http://localhost:3001
```

**Step 5: Create Supabase client**

Create `apps/dashboard/src/lib/supabase.ts`:

```typescript
import { createClient } from "@supabase/supabase-js";

const supabaseUrl = import.meta.env.VITE_SUPABASE_URL;
const supabaseAnonKey = import.meta.env.VITE_SUPABASE_ANON_KEY;

export const supabase = createClient(supabaseUrl, supabaseAnonKey);
```

**Step 6: Create shared types**

Create `apps/dashboard/src/types/index.ts`:

```typescript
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
```

**Step 7: Create Watchlist component**

Create `apps/dashboard/src/components/Watchlist.tsx`:

```tsx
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
```

**Step 8: Create RatioDisplay component**

Create `apps/dashboard/src/components/RatioDisplay.tsx`:

```tsx
import { useEffect, useState } from "react";
import type { RatioOutput } from "../types";

const CORE_URL = import.meta.env.VITE_JARVIS_CORE_URL;

export function RatioDisplay({ ticker }: { ticker: string | null }) {
  const [ratios, setRatios] = useState<RatioOutput | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!ticker) return;
    setLoading(true);
    setError(null);

    fetch(`${CORE_URL}/ratios/${ticker}`)
      .then(async (res) => {
        if (!res.ok) throw new Error(await res.text());
        return res.json();
      })
      .then(setRatios)
      .catch((e) => setError(e.message))
      .finally(() => setLoading(false));
  }, [ticker]);

  if (!ticker) {
    return (
      <div className="flex items-center justify-center h-full text-zinc-500">
        Select a ticker to view ratios
      </div>
    );
  }

  if (loading) {
    return (
      <div className="flex items-center justify-center h-full text-zinc-400">
        Computing ratios for {ticker}...
      </div>
    );
  }

  if (error) {
    return (
      <div className="p-4 bg-red-900/20 border border-red-800 rounded-lg text-red-400">
        {error}
      </div>
    );
  }

  if (!ratios) return null;

  const fmt = (v: number | null, pct = false) => {
    if (v === null) return "—";
    return pct ? `${(v * 100).toFixed(2)}%` : v.toFixed(2);
  };

  return (
    <div>
      <h2 className="text-xl font-bold text-white mb-4">
        {ticker} — Fundamental Ratios
      </h2>
      <div className="grid grid-cols-3 gap-4">
        <RatioCard label="P/E" value={fmt(ratios.pe)} />
        <RatioCard label="P/B" value={fmt(ratios.pb)} />
        <RatioCard label="FCF Yield" value={fmt(ratios.fcf_yield, true)} />
      </div>
      <p className="text-xs text-zinc-600 mt-4">
        Based on most recent annual financials from FMP
      </p>
    </div>
  );
}

function RatioCard({ label, value }: { label: string; value: string }) {
  return (
    <div className="bg-zinc-800 rounded-lg p-4">
      <div className="text-xs text-zinc-500 uppercase tracking-wide">
        {label}
      </div>
      <div className="text-2xl font-mono font-bold text-white mt-1">
        {value}
      </div>
    </div>
  );
}
```

**Step 9: Create IngestionStatus component**

Create `apps/dashboard/src/components/IngestionStatus.tsx`:

```tsx
import { useEffect, useState } from "react";
import { supabase } from "../lib/supabase";
import type { IngestionLogEntry } from "../types";

export function IngestionStatus() {
  const [logs, setLogs] = useState<IngestionLogEntry[]>([]);

  useEffect(() => {
    supabase
      .from("ingestion_log")
      .select("id, source, fetched_at, records_written, duration_ms, error")
      .order("fetched_at", { ascending: false })
      .limit(5)
      .then(({ data }) => setLogs(data ?? []));
  }, []);

  return (
    <div className="flex items-center gap-3 text-xs">
      <span className="text-zinc-500">Feed status:</span>
      {logs.length === 0 ? (
        <span className="text-zinc-600">No ingestion data yet</span>
      ) : (
        logs.slice(0, 3).map((log) => (
          <span
            key={log.id}
            className={`px-2 py-0.5 rounded ${
              log.error
                ? "bg-red-900/30 text-red-400"
                : "bg-green-900/30 text-green-400"
            }`}
          >
            {log.source} {log.error ? "✗" : "✓"}
          </span>
        ))
      )}
    </div>
  );
}
```

**Step 10: Wire up App.tsx**

Replace `apps/dashboard/src/App.tsx`:

```tsx
import { useState } from "react";
import { Watchlist } from "./components/Watchlist";
import { RatioDisplay } from "./components/RatioDisplay";
import { IngestionStatus } from "./components/IngestionStatus";

function App() {
  const [selectedTicker, setSelectedTicker] = useState<string | null>(null);

  return (
    <div className="min-h-screen bg-zinc-950 text-white flex flex-col">
      {/* Header */}
      <header className="border-b border-zinc-800 px-6 py-3 flex items-center justify-between">
        <h1 className="text-lg font-bold tracking-tight">JARVIS</h1>
        <span className="text-xs text-zinc-600">Phase 0 — Foundation</span>
      </header>

      {/* Main layout */}
      <div className="flex flex-1 overflow-hidden">
        {/* Left: Watchlist */}
        <aside className="w-64 border-r border-zinc-800 p-4 overflow-y-auto">
          <Watchlist onSelectTicker={setSelectedTicker} />
        </aside>

        {/* Center: Analysis panel */}
        <main className="flex-1 p-6 overflow-y-auto">
          <RatioDisplay ticker={selectedTicker} />
        </main>
      </div>

      {/* Footer: Feed status */}
      <footer className="border-t border-zinc-800 px-6 py-2">
        <IngestionStatus />
      </footer>
    </div>
  );
}

export default App;
```

**Step 11: Clean up defaults**

Delete `apps/dashboard/src/App.css` (using Tailwind instead).

**Step 12: Run dashboard locally**

```bash
cd apps/dashboard
pnpm dev
```

Open `http://localhost:5173`. Expected: JARVIS header, left panel with sample positions (CVX, GLD) and watchlist (KSA, XOM), center panel says "Select a ticker to view ratios".

Click CVX → center panel fetches from `http://localhost:3001/ratios/CVX` and shows P/E, P/B, FCF Yield cards.

**Step 13: Commit**

```bash
git add apps/dashboard/
git commit -m "feat: add React dashboard with watchlist and ratio display"
```

---

## Task 6: End-to-End Verification

**Goal:** Prove data flows from FMP API → Supabase → Rust compute → React screen.

**Step 1: Ensure Supabase is running**

```bash
npx supabase status
```

If not running: `npx supabase start`

**Step 2: Run ingestion for CVX**

```bash
cd services/ingestors
cargo run -- --once --tickers CVX
```

Check logs for success: `FMP fetch complete` with `records_written > 0`.

**Step 3: Verify data in DB**

```bash
npx supabase db execute --sql "SELECT ticker, period_date, revenue, net_income, fcf FROM financials_typed WHERE ticker='CVX' ORDER BY period_date DESC LIMIT 3"
```

Expected: 3+ rows of CVX annual financials with real numbers.

Also verify market snapshot:
```bash
npx supabase db execute --sql "SELECT ticker, stock_price, market_cap, fetched_at FROM market_snapshot WHERE ticker='CVX'"
```

Expected: One row with current CVX price and market cap.

**Step 4: Start jarvis_core**

```bash
cd packages/jarvis_core
cargo run
```

Verify:
```bash
curl http://localhost:3001/ratios/CVX
```

Expected: JSON with `pe`, `pb`, `fcf_yield` — all real numbers, not null.

**Step 5: Start dashboard**

```bash
cd apps/dashboard
pnpm dev
```

Open `http://localhost:5173`:
1. Left panel shows CVX (50 shares, avg $168.00) and GLD (10 shares, avg $5200.00) from seed data
2. Click CVX → center panel shows P/E, P/B, FCF Yield with real values
3. Footer shows `fmp ✓` in green

**Step 6: Verification checklist**

- [ ] Sample positions visible in watchlist (NOT real holdings)
- [ ] CVX ratios computed from real FMP financial data
- [ ] Ingestion log shows successful FMP fetch
- [ ] No "live prices" — positions show cost basis only (Phase 1 adds prices)
- [ ] `seed.local.sql` path is gitignored

**Step 7: Final commit**

```bash
git add -A
git commit -m "chore: Phase 0 foundation complete — FMP → Supabase → ratios → dashboard"
```

---

## Phase 0 Complete — What's Next

At this point you have:
- **Data pipeline:** FMP → raw JSON + typed financials in Supabase
- **Compute engine:** Rust Axum service computing P/E, P/B, FCF yield
- **Dashboard:** React app showing portfolio + computed ratios
- **Observability:** Ingestion log tracking pipeline health

**Phase 1** adds: full ratio suite, DCF engine, Alpha Vantage price feeds, FRED macro data, materialized view rollups, Supabase Realtime subscriptions, and portfolio P&L.
