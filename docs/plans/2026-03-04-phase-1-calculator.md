# Phase 1: Calculator, DCF, and Live Dashboard

**Status:** Approved design
**Date:** 2026-03-04
**Depends on:** Phase 0 foundation already implemented

## Goal

Phase 1 turns the Phase 0 proof-of-flow into a usable analyst tool:

- 10-ratio fundamentals for tracked tickers
- peer percentile comparison
- deterministic DCF runs with full audit trail
- live-ish quote ingestion for prices and portfolio P&L
- dashboard updates driven by Supabase and explicit recompute jobs

The same system rule still applies: math is sacred. External APIs are ingested into the DB, `jarvis_core` reads from the DB, computes deterministic outputs, and persists snapshots through explicit write paths. AI is not involved in this phase.

## Decisions Locked

- `market_snapshot` remains the latest-only market data cache.
- `price_quotes` is the append-only quote history table.
- `ratios_daily` remains end-of-day history.
- `latest_ratios` is the live UI-facing ratio table.
- `price_bars_15m` is deferred. FMP free-tier limits do not support useful 15-minute OHLC for multiple tickers.
- `jarvis_core` does not call FMP directly. All external API calls stay in the ingestor.
- `GET` endpoints are read-only. Persistence happens through explicit `POST` recompute/run endpoints or scheduled jobs.
- `de` continues to mean debt-to-equity and is computed as `total_debt / total_equity`.
- `interest_coverage` is computed as `operating_income / interest_expense` in Phase 1.

## Section 1: Schema Changes

### New tables

#### `dcf_snapshots`

Stores one full DCF run per ticker per invocation.

Required fields:

- `id UUID PRIMARY KEY`
- `ticker TEXT NOT NULL`
- `financial_period_date DATE NOT NULL`
- `financial_period_type TEXT NOT NULL`
- `price_source TEXT NOT NULL DEFAULT 'market_snapshot'`
- `market_snapshot_id UUID NULL`
- `current_price NUMERIC`
- `shares_outstanding NUMERIC`
- `net_debt NUMERIC`
- `base_fcf NUMERIC`
- `growth_rate NUMERIC NOT NULL`
- `discount_rate NUMERIC NOT NULL`
- `terminal_growth NUMERIC NOT NULL`
- `projection_years INT NOT NULL DEFAULT 10`
- `projected_fcf JSONB NOT NULL`
- `discounted_fcf JSONB NOT NULL`
- `terminal_value NUMERIC`
- `discounted_terminal_value NUMERIC`
- `enterprise_value NUMERIC`
- `equity_value NUMERIC`
- `intrinsic_value_per_share NUMERIC`
- `margin_of_safety NUMERIC`
- `assumptions JSONB NOT NULL`
- `created_at TIMESTAMPTZ NOT NULL DEFAULT now()`

Indexes:

- `(ticker, created_at DESC)`
- `(ticker, financial_period_date DESC)`

#### `price_quotes`

Append-only quote history for live-ish market data.

Required fields:

- `id UUID PRIMARY KEY`
- `ticker TEXT NOT NULL`
- `price NUMERIC NOT NULL`
- `market_cap NUMERIC NULL`
- `enterprise_value NUMERIC NULL`
- `volume NUMERIC NULL`
- `change_pct NUMERIC NULL`
- `source TEXT NOT NULL DEFAULT 'fmp'`
- `quoted_at TIMESTAMPTZ NOT NULL`
- `fetched_at TIMESTAMPTZ NOT NULL DEFAULT now()`
- `raw_payload JSONB NULL`

Indexes:

- `(ticker, quoted_at DESC)`
- `(quoted_at DESC)`

#### `latest_ratios`

Live ratio state for dashboard reads and Realtime subscriptions.

Required fields:

- `id UUID PRIMARY KEY`
- `ticker TEXT NOT NULL UNIQUE`
- `source_financial_period_date DATE NOT NULL`
- `source_financial_period_type TEXT NOT NULL`
- `market_snapshot_id UUID NULL`
- `pe NUMERIC`
- `pb NUMERIC`
- `ev_ebitda NUMERIC`
- `de NUMERIC`
- `current_ratio NUMERIC`
- `roe NUMERIC`
- `roa NUMERIC`
- `fcf_yield NUMERIC`
- `dividend_yield NUMERIC`
- `interest_coverage NUMERIC`
- `sector_percentile JSONB`
- `computed_at TIMESTAMPTZ NOT NULL DEFAULT now()`
- `updated_at TIMESTAMPTZ NOT NULL DEFAULT now()`

Index:

- `(computed_at DESC)`

#### `ticker_peers`

Cached peer universe for each tracked ticker. This is populated by the ingestor, not by `jarvis_core`.

Required fields:

- `id UUID PRIMARY KEY`
- `ticker TEXT NOT NULL UNIQUE`
- `peers JSONB NOT NULL`
- `source TEXT NOT NULL DEFAULT 'fmp'`
- `fetched_at TIMESTAMPTZ NOT NULL DEFAULT now()`

### Modified tables

#### `ratios_daily`

No column expansion is needed for the core ratio set because the table already contains:

- `pe`
- `pb`
- `ev_ebitda`
- `de`
- `current_ratio`
- `roe`
- `roa`
- `fcf_yield`
- `dividend_yield`
- `interest_coverage`

Add:

- `sector_percentile JSONB NULL`
- `source_financial_period_date DATE NULL`
- `source_financial_period_type TEXT NULL`

`ratios_daily` remains keyed by day for historical snapshots.

#### `market_snapshot`

No semantic change. Keep it latest-only with one row per ticker.

Use cases:

- current price for `jarvis_core`
- portfolio P&L display
- DCF current price input

Do not repurpose this table into a historical feed.

### Realtime

Enable Supabase Realtime publication for:

- `market_snapshot`
- `latest_ratios`

Do not rely on Realtime from materialized views in this phase.

## Section 2: Expanded Ratio Calculator and Peer Comparison

### `jarvis_core` ratio scope

Expand ratio computation from 3 ratios to 10:

- `pe = stock_price / (net_income / shares_outstanding)`
- `pb = market_cap / total_equity`
- `ev_ebitda = (market_cap + total_debt - cash) / ebitda`
- `de = total_debt / total_equity`
- `current_ratio = current_assets / current_liabilities`
- `roe = net_income / total_equity`
- `roa = net_income / total_assets`
- `fcf_yield = fcf / market_cap`
- `dividend_yield = abs(dividends_paid) / market_cap`
- `interest_coverage = operating_income / interest_expense`

Guard rules:

- denominator must be greater than zero
- return `None` when required inputs are missing
- return `None` for `pe` when EPS is zero or negative
- return `None` for `interest_coverage` when interest expense is zero or negative

### `FinancialsInput` expansion

Add these DB-backed fields:

- `total_debt`
- `cash`
- `current_assets`
- `current_liabilities`
- `total_assets`
- `total_equity`
- `operating_income`
- `ebitda`
- `interest_expense`
- `dividends_paid`

`jarvis_core` should read:

- fundamentals from `financials_typed`
- latest market values from `market_snapshot`

It should not call FMP.

### Peer comparison

Peer flow:

1. ingestor fetches peers from FMP and upserts `ticker_peers`
2. `jarvis_core` reads the cached peer list from `ticker_peers`
3. `jarvis_core` computes ratios for each peer from DB state
4. `jarvis_core` computes percentile rank for the requested ticker within the peer set
5. explicit recompute path upserts those values into `latest_ratios`
6. daily snapshot job copies the latest values into `ratios_daily`

Percentile payload shape:

```json
{
  "pe": 65,
  "pb": 40,
  "ev_ebitda": 58,
  "de": 32,
  "current_ratio": 77,
  "roe": 81,
  "roa": 69,
  "fcf_yield": 54,
  "dividend_yield": 72,
  "interest_coverage": 61
}
```

### Ratio endpoints

Read endpoints:

- `GET /ratios/{ticker}`
- `GET /ratios/{ticker}/peers`
- `GET /ratios/{ticker}/latest`

Write endpoints:

- `POST /ratios/{ticker}/recompute`
- `POST /ratios/recompute-all`

Rules:

- `GET` endpoints never persist
- `POST` endpoints may upsert `latest_ratios`
- daily snapshot flow persists to `ratios_daily`

## Section 3: DCF Engine

### Module layout

Create:

- `packages/jarvis_core/src/dcf/mod.rs`
- `packages/jarvis_core/src/dcf/engine.rs`

### Engine contract

`engine.rs` exposes a pure function:

- input: `DcfInput`
- output: `DcfOutput`

`DcfInput` includes:

- `ticker`
- `base_fcf`
- `growth_rate`
- `discount_rate`
- `terminal_growth`
- `projection_years`
- `shares_outstanding`
- `net_debt`
- `current_price`
- `financial_period_date`
- `financial_period_type`

`DcfOutput` includes:

- projected FCF array
- discounted FCF array
- terminal value
- discounted terminal value
- enterprise value
- equity value
- intrinsic value per share
- margin of safety

### DCF method

- base year starts from the most recent annual FCF
- projection length is 10 years
- growth rate default is 5-year FCF CAGR when available, otherwise a conservative fallback
- discount rate default is flat 10%
- terminal value uses Gordon Growth:
  `terminal_fcf * (1 + terminal_growth) / (discount_rate - terminal_growth)`

Validation:

- `shares_outstanding > 0`
- `discount_rate > terminal_growth`
- `projection_years >= 1`

Phase 1 behavior for bad inputs:

- if most recent annual FCF is missing, return validation error
- if shares outstanding is missing or zero, return validation error
- if discount rate is not greater than terminal growth, return validation error

Negative FCF:

- Phase 1 does not attempt to produce a default DCF from negative base FCF
- return a validation error with explicit reason
- support for turnaround/negative-FCF DCF variants is out of scope

### DCF endpoints

Write endpoint:

- `POST /dcf/{ticker}/run`

Behavior:

- reads financials from `financials_typed`
- reads live price from `market_snapshot`
- applies optional request overrides for `growth_rate`, `discount_rate`, `terminal_growth`
- computes deterministic DCF output
- persists a row into `dcf_snapshots`
- returns the full breakdown

Read endpoint:

- `GET /dcf/{ticker}/latest`

Behavior:

- returns the most recent `dcf_snapshots` row for the ticker

### DCF tests

Add unit tests for:

- nominal CVX-like input produces sane enterprise and intrinsic values
- zero shares fails validation
- negative FCF fails validation
- missing input fields fail validation
- discount rate less than or equal to terminal growth fails validation

## Section 4: Price Feed and Peer Ingestion

### Quote fetcher

Create:

- `services/ingestors/src/fetchers/quote.rs`

Behavior:

- fetches FMP quote data in batches
- appends every quote to `price_quotes`
- upserts the latest values into `market_snapshot`
- writes `ingestion_log` rows for each fetch cycle

Stored fields:

- `ticker`
- `price`
- `market_cap`
- `enterprise_value`
- `volume`
- `change_pct`
- `quoted_at`
- raw payload

### Peer fetcher

Create:

- `services/ingestors/src/fetchers/peers.rs`

Behavior:

- fetches peer lists from FMP
- upserts `ticker_peers`
- runs daily or weekly
- can also run on-demand for a single ticker

### Daemon schedule

Replace the single 24-hour sleep loop with source-specific scheduling.

Phase 1 target cadence:

- financials: daily
- quotes: every 3 to 4 hours on free-tier FMP
- peers: weekly or daily

Tracked tickers for quote polling should be limited to positions and watchlist names to stay within FMP free-tier limits.

### Ingestor health endpoint

Add a lightweight HTTP listener to the ingestor service:

- `GET /healthz`

Response includes:

- service uptime
- last successful fetch time per source
- current error counts per source

Default port:

- `3002`

## Section 5: Dashboard Upgrades

### Expanded ratio panel

Show 10 ratio cards grouped by category:

- Valuation: `P/E`, `P/B`, `EV/EBITDA`
- Profitability: `ROE`, `ROA`
- Leverage: `D/E`, `Current Ratio`, `Interest Coverage`
- Cash: `FCF Yield`, `Dividend Yield`

Each ratio card can show:

- current value
- peer percentile badge or bar
- null-state when data is unavailable

### DCF panel

Add a dedicated DCF component that shows:

- current market price
- intrinsic value per share
- margin of safety
- top-level assumptions

Controls:

- growth rate input
- discount rate input
- terminal growth input

Interaction:

- input changes trigger `POST /dcf/{ticker}/run`
- result panel updates from the returned payload
- latest saved DCF is available through `GET /dcf/{ticker}/latest`

### Portfolio P&L

Extend the watchlist and positions UI to display:

- current price from `market_snapshot`
- market value
- unrealized P&L
- unrealized P&L percent

Use gain/loss color coding.

### Realtime subscriptions

Subscribe to:

- `market_snapshot` for live price refresh
- `latest_ratios` for live ratio refresh

Do not subscribe to `price_quotes` directly in the Phase 1 UI. The watchlist and portfolio display only need latest price state.

### Health bar

Footer reads from the ingestor health endpoint and shows:

- overall status
- last fetch age for financials
- last fetch age for quotes
- error state when a source is degraded

## Section 6: Recompute and Snapshot Jobs

### Ratio recompute endpoints

`POST /ratios/{ticker}/recompute`

- reads latest annual financials
- reads `market_snapshot`
- reads peers from `ticker_peers`
- computes the 10 ratios
- computes peer percentiles when peer data exists
- upserts `latest_ratios`
- returns the persisted row

`POST /ratios/recompute-all`

- enumerates tickers from positions and watchlist
- recomputes all tracked tickers in batch
- returns summary counts and failures

### Daily snapshot job

Add a CLI command or scheduled task that copies live ratio state into daily history:

- source: `latest_ratios`
- destination: `ratios_daily`
- cadence: once per trading day after quote refresh

Behavior:

- insert or upsert one row per ticker per date
- carry forward `sector_percentile`
- record source financial period metadata

### DCF persistence model

DCF is not part of the daily snapshot job.

Persistence rule:

- every explicit DCF run writes a new row into `dcf_snapshots`

This preserves full user intent and assumption history.

## Implementation Order

1. add Phase 1 migration for `price_quotes`, `latest_ratios`, `ticker_peers`, `dcf_snapshots`, and `ratios_daily` alterations
2. extend ingestor with quote polling, peer polling, and `/healthz`
3. expand `jarvis_core` ratio engine and add read/write ratio endpoints
4. add DCF module and DCF endpoints
5. wire dashboard to `market_snapshot`, `latest_ratios`, and DCF endpoints
6. add recompute-all and daily ratio snapshot jobs

## Out of Scope for Phase 1

- AI interpretation
- news ingestion
- FRED ingestion
- AIS throughput
- true intraday OHLC charting
- CAPM-based WACC calculation
- negative-FCF turnaround DCF models
- materialized price bar rollups

## Verification Targets

Phase 1 is complete when all of the following are true:

- tracked tickers receive quote updates into `price_quotes` and `market_snapshot`
- `POST /ratios/{ticker}/recompute` persists a valid `latest_ratios` row
- daily job writes `ratios_daily` history with `sector_percentile`
- `POST /dcf/{ticker}/run` writes an auditable `dcf_snapshots` row
- dashboard shows current price, P&L, 10 ratios, and DCF output for a tracked ticker
- dashboard updates from Realtime using `market_snapshot` and `latest_ratios`
- ingestor exposes `/healthz` with per-source status
