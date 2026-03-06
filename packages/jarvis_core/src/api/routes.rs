use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::Json,
};
use serde::Serialize;
use sqlx::PgPool;

use serde::Deserialize;

use crate::dcf::engine::{run_dcf, DcfInput};
use crate::ratios::calculator::{compute_ratios, FinancialsInput, RatioOutput};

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

// ---------------------------------------------------------------------------
// Shared types
// ---------------------------------------------------------------------------

#[derive(Debug, sqlx::FromRow)]
struct FinancialsRow {
    ticker: String,
    net_income: Option<f64>,
    shares_outstanding: Option<f64>,
    stock_price: Option<f64>,
    market_cap: Option<f64>,
    total_equity: Option<f64>,
    fcf: Option<f64>,
    // Phase 1:
    total_debt: Option<f64>,
    cash: Option<f64>,
    current_assets: Option<f64>,
    current_liabilities: Option<f64>,
    total_assets: Option<f64>,
    operating_income: Option<f64>,
    ebitda: Option<f64>,
    interest_expense: Option<f64>,
    dividends_paid: Option<f64>,
}

#[derive(Debug, sqlx::FromRow, Serialize)]
struct LatestRatiosRow {
    ticker: String,
    source_financial_period_date: Option<chrono::NaiveDate>,
    source_financial_period_type: Option<String>,
    market_snapshot_id: Option<uuid::Uuid>,
    pe: Option<f64>,
    pb: Option<f64>,
    ev_ebitda: Option<f64>,
    de: Option<f64>,
    current_ratio: Option<f64>,
    roe: Option<f64>,
    roa: Option<f64>,
    fcf_yield: Option<f64>,
    dividend_yield: Option<f64>,
    interest_coverage: Option<f64>,
    sector_percentile: Option<serde_json::Value>,
    computed_at: Option<chrono::DateTime<chrono::Utc>>,
    updated_at: Option<chrono::DateTime<chrono::Utc>>,
}

#[derive(Debug, sqlx::FromRow)]
struct PeriodMeta {
    period_date: chrono::NaiveDate,
    period_type: String,
}

// ---------------------------------------------------------------------------
// Shared SQL + helpers
// ---------------------------------------------------------------------------

const FINANCIALS_QUERY: &str = r#"
    SELECT f.ticker,
           f.net_income::float8          as net_income,
           f.shares_outstanding::float8  as shares_outstanding,
           m.stock_price::float8         as stock_price,
           m.market_cap::float8          as market_cap,
           f.total_equity::float8        as total_equity,
           f.fcf::float8                 as fcf,
           f.total_debt::float8          as total_debt,
           f.cash::float8               as cash,
           f.current_assets::float8      as current_assets,
           f.current_liabilities::float8 as current_liabilities,
           f.total_assets::float8        as total_assets,
           f.operating_income::float8    as operating_income,
           f.ebitda::float8              as ebitda,
           f.interest_expense::float8    as interest_expense,
           f.dividends_paid::float8      as dividends_paid
    FROM financials_typed f
    LEFT JOIN market_snapshot m ON m.ticker = f.ticker
    WHERE f.ticker = $1 AND f.period_type = 'annual'
    ORDER BY f.period_date DESC
    LIMIT 1
"#;

fn row_to_input(row: &FinancialsRow) -> FinancialsInput {
    FinancialsInput {
        ticker: row.ticker.clone(),
        net_income: row.net_income,
        shares_outstanding: row.shares_outstanding,
        stock_price: row.stock_price,
        market_cap: row.market_cap,
        total_equity: row.total_equity,
        fcf: row.fcf,
        total_debt: row.total_debt,
        cash: row.cash,
        current_assets: row.current_assets,
        current_liabilities: row.current_liabilities,
        total_assets: row.total_assets,
        operating_income: row.operating_income,
        ebitda: row.ebitda,
        interest_expense: row.interest_expense,
        dividends_paid: row.dividends_paid,
    }
}

// ---------------------------------------------------------------------------
// GET /ratios/{ticker} — compute ratios on the fly (Phase 0 compat)
// ---------------------------------------------------------------------------

pub async fn get_ratios(
    State(pool): State<PgPool>,
    Path(ticker): Path<String>,
) -> Result<Json<RatioOutput>, (StatusCode, String)> {
    let ticker = ticker.to_uppercase();

    let row = sqlx::query_as::<_, FinancialsRow>(FINANCIALS_QUERY)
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

    let input = row_to_input(&row);
    Ok(Json(compute_ratios(&input)))
}

// ---------------------------------------------------------------------------
// GET /ratios/{ticker}/latest — read pre-computed ratios from latest_ratios
// ---------------------------------------------------------------------------

pub async fn get_latest_ratios(
    State(pool): State<PgPool>,
    Path(ticker): Path<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let ticker = ticker.to_uppercase();

    let row = sqlx::query_as::<_, LatestRatiosRow>(
        r#"SELECT ticker, source_financial_period_date, source_financial_period_type,
                  market_snapshot_id, pe, pb, ev_ebitda, de, current_ratio,
                  roe, roa, fcf_yield, dividend_yield, interest_coverage,
                  sector_percentile, computed_at, updated_at
           FROM latest_ratios WHERE ticker = $1"#,
    )
    .bind(&ticker)
    .fetch_optional(&pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    match row {
        Some(r) => Ok(Json(serde_json::to_value(r).unwrap())),
        None => Err((
            StatusCode::NOT_FOUND,
            format!("No latest ratios for {ticker}"),
        )),
    }
}

// ---------------------------------------------------------------------------
// GET /ratios/{ticker}/peers — read peer list and return
// ---------------------------------------------------------------------------

pub async fn get_peers_ratios(
    State(pool): State<PgPool>,
    Path(ticker): Path<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let ticker = ticker.to_uppercase();

    let peers_row = sqlx::query_scalar::<_, serde_json::Value>(
        "SELECT peers FROM ticker_peers WHERE ticker = $1",
    )
    .bind(&ticker)
    .fetch_optional(&pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let Some(peers_json) = peers_row else {
        return Err((
            StatusCode::NOT_FOUND,
            format!("No peers found for {ticker}"),
        ));
    };

    let peer_tickers: Vec<String> = serde_json::from_value(peers_json).unwrap_or_default();

    Ok(Json(serde_json::json!({
        "ticker": ticker,
        "peers": peer_tickers,
    })))
}

// ---------------------------------------------------------------------------
// POST /ratios/{ticker}/recompute — compute ratios + peers, upsert latest_ratios
// ---------------------------------------------------------------------------

pub async fn recompute_ratios(
    State(pool): State<PgPool>,
    Path(ticker): Path<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let ticker = ticker.to_uppercase();
    let ratios = recompute_single(&pool, &ticker).await?;
    Ok(Json(serde_json::to_value(&ratios).unwrap()))
}

// ---------------------------------------------------------------------------
// POST /ratios/recompute-all — batch recompute for all tracked tickers
// ---------------------------------------------------------------------------

pub async fn recompute_all_ratios(
    State(pool): State<PgPool>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    // Get all tracked tickers from positions + watchlist
    let tickers: Vec<String> = sqlx::query_scalar(
        r#"SELECT DISTINCT ticker FROM (
            SELECT ticker FROM positions
            UNION
            SELECT ticker FROM watchlist
        ) t"#,
    )
    .fetch_all(&pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let mut successes = 0;
    let mut failures = Vec::new();

    for ticker in &tickers {
        match recompute_single(&pool, ticker).await {
            Ok(_) => successes += 1,
            Err((_, e)) => failures.push(serde_json::json!({"ticker": ticker, "error": e})),
        }
    }

    Ok(Json(serde_json::json!({
        "total": tickers.len(),
        "successes": successes,
        "failures": failures,
    })))
}

// ---------------------------------------------------------------------------
// Helper: recompute ratios for a single ticker and upsert latest_ratios
// ---------------------------------------------------------------------------

async fn recompute_single(
    pool: &PgPool,
    ticker: &str,
) -> Result<RatioOutput, (StatusCode, String)> {
    // 1. Read latest annual financials + market snapshot
    let row = sqlx::query_as::<_, FinancialsRow>(FINANCIALS_QUERY)
        .bind(ticker)
        .fetch_optional(pool)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let Some(row) = row else {
        return Err((
            StatusCode::NOT_FOUND,
            format!("No financials for {ticker}"),
        ));
    };

    let input = row_to_input(&row);
    let mut ratios = compute_ratios(&input);

    // 2. Get financial period metadata
    let period_meta = sqlx::query_as::<_, PeriodMeta>(
        r#"SELECT period_date, period_type FROM financials_typed
           WHERE ticker = $1 AND period_type = 'annual'
           ORDER BY period_date DESC LIMIT 1"#,
    )
    .bind(ticker)
    .fetch_optional(pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    // 3. Compute peer percentiles if peers exist
    let peers_json = sqlx::query_scalar::<_, serde_json::Value>(
        "SELECT peers FROM ticker_peers WHERE ticker = $1",
    )
    .bind(ticker)
    .fetch_optional(pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    if let Some(peers_val) = peers_json {
        let peer_tickers: Vec<String> =
            serde_json::from_value(peers_val).unwrap_or_default();
        let mut peer_ratios = Vec::new();
        for pt in &peer_tickers {
            if let Ok(Some(pr)) = sqlx::query_as::<_, FinancialsRow>(FINANCIALS_QUERY)
                .bind(pt)
                .fetch_optional(pool)
                .await
            {
                let pi = row_to_input(&pr);
                peer_ratios.push(compute_ratios(&pi));
            }
        }
        if !peer_ratios.is_empty() {
            ratios.sector_percentile = Some(
                crate::ratios::peers::compute_sector_percentiles(&ratios, &peer_ratios),
            );
        }
    }

    // 4. Get market_snapshot_id
    let snapshot_id = sqlx::query_scalar::<_, uuid::Uuid>(
        "SELECT id FROM market_snapshot WHERE ticker = $1",
    )
    .bind(ticker)
    .fetch_optional(pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    // 5. Upsert latest_ratios
    let (period_date, period_type) = period_meta
        .map(|m| (m.period_date, m.period_type))
        .unwrap_or_else(|| (chrono::Utc::now().date_naive(), "annual".to_string()));

    sqlx::query(
        r#"INSERT INTO latest_ratios (
            ticker, source_financial_period_date, source_financial_period_type,
            market_snapshot_id, pe, pb, ev_ebitda, de, current_ratio,
            roe, roa, fcf_yield, dividend_yield, interest_coverage,
            sector_percentile
        ) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15)
        ON CONFLICT (ticker) DO UPDATE SET
            source_financial_period_date=$2, source_financial_period_type=$3,
            market_snapshot_id=$4, pe=$5, pb=$6, ev_ebitda=$7, de=$8, current_ratio=$9,
            roe=$10, roa=$11, fcf_yield=$12, dividend_yield=$13, interest_coverage=$14,
            sector_percentile=$15, updated_at=now(), computed_at=now()
        "#,
    )
    .bind(ticker)
    .bind(period_date)
    .bind(&period_type)
    .bind(snapshot_id)
    .bind(ratios.pe)
    .bind(ratios.pb)
    .bind(ratios.ev_ebitda)
    .bind(ratios.de)
    .bind(ratios.current_ratio)
    .bind(ratios.roe)
    .bind(ratios.roa)
    .bind(ratios.fcf_yield)
    .bind(ratios.dividend_yield)
    .bind(ratios.interest_coverage)
    .bind(&ratios.sector_percentile)
    .execute(pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok(ratios)
}

// ---------------------------------------------------------------------------
// DCF endpoints
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct DcfRunRequest {
    pub growth_rate: Option<f64>,
    pub discount_rate: Option<f64>,
    pub terminal_growth: Option<f64>,
    pub projection_years: Option<u32>,
}

/// POST /dcf/{ticker}/run — compute DCF and persist to dcf_snapshots
pub async fn run_dcf_endpoint(
    State(pool): State<PgPool>,
    Path(ticker): Path<String>,
    Json(body): Json<DcfRunRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let ticker = ticker.to_uppercase();

    // Read latest annual financials
    let row = sqlx::query_as::<_, FinancialsRow>(FINANCIALS_QUERY)
        .bind(&ticker)
        .fetch_optional(&pool)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let Some(row) = row else {
        return Err((StatusCode::NOT_FOUND, format!("No financials for {ticker}")));
    };

    // Get period metadata
    let period_meta = sqlx::query_as::<_, PeriodMeta>(
        r#"SELECT period_date, period_type FROM financials_typed
           WHERE ticker = $1 AND period_type = 'annual'
           ORDER BY period_date DESC LIMIT 1"#,
    )
    .bind(&ticker)
    .fetch_optional(&pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let (period_date, period_type) = period_meta
        .map(|m| (m.period_date, m.period_type))
        .unwrap_or_else(|| (chrono::Utc::now().date_naive(), "annual".to_string()));

    // Get market snapshot
    let snapshot = sqlx::query_as::<_, MarketSnapshotRow>(
        "SELECT id, stock_price::float8 as stock_price FROM market_snapshot WHERE ticker = $1",
    )
    .bind(&ticker)
    .fetch_optional(&pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let current_price = snapshot.as_ref().and_then(|s| s.stock_price)
        .or(row.stock_price)
        .unwrap_or(0.0);
    let snapshot_id = snapshot.as_ref().map(|s| s.id);

    // Build DCF input with defaults and optional overrides
    let base_fcf = row.fcf.unwrap_or(0.0);
    let shares = row.shares_outstanding.unwrap_or(0.0);
    let net_debt = row.total_debt.unwrap_or(0.0) - row.cash.unwrap_or(0.0);

    let dcf_input = DcfInput {
        ticker: ticker.clone(),
        base_fcf,
        growth_rate: body.growth_rate.unwrap_or(0.05),
        discount_rate: body.discount_rate.unwrap_or(0.10),
        terminal_growth: body.terminal_growth.unwrap_or(0.025),
        projection_years: body.projection_years.unwrap_or(10),
        shares_outstanding: shares,
        net_debt,
        current_price,
        financial_period_date: period_date.to_string(),
        financial_period_type: period_type.clone(),
    };

    // Run DCF
    let output = run_dcf(&dcf_input).map_err(|e| (StatusCode::BAD_REQUEST, e.reason.clone()))?;

    // Build assumptions JSON
    let assumptions = serde_json::json!({
        "growth_rate": dcf_input.growth_rate,
        "discount_rate": dcf_input.discount_rate,
        "terminal_growth": dcf_input.terminal_growth,
        "projection_years": dcf_input.projection_years,
    });

    // Persist to dcf_snapshots
    sqlx::query(
        r#"INSERT INTO dcf_snapshots (
            ticker, financial_period_date, financial_period_type,
            price_source, market_snapshot_id,
            current_price, shares_outstanding, net_debt, base_fcf,
            growth_rate, discount_rate, terminal_growth, projection_years,
            projected_fcf, discounted_fcf,
            terminal_value, discounted_terminal_value,
            enterprise_value, equity_value,
            intrinsic_value_per_share, margin_of_safety, assumptions
        ) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,$20,$21,$22)"#,
    )
    .bind(&ticker)
    .bind(period_date)
    .bind(&period_type)
    .bind("market_snapshot")
    .bind(snapshot_id)
    .bind(current_price)
    .bind(shares)
    .bind(net_debt)
    .bind(base_fcf)
    .bind(dcf_input.growth_rate)
    .bind(dcf_input.discount_rate)
    .bind(dcf_input.terminal_growth)
    .bind(dcf_input.projection_years as i32)
    .bind(serde_json::to_value(&output.projected_fcf).unwrap())
    .bind(serde_json::to_value(&output.discounted_fcf).unwrap())
    .bind(output.terminal_value)
    .bind(output.discounted_terminal_value)
    .bind(output.enterprise_value)
    .bind(output.equity_value)
    .bind(output.intrinsic_value_per_share)
    .bind(output.margin_of_safety)
    .bind(&assumptions)
    .execute(&pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok(Json(serde_json::json!({
        "ticker": ticker,
        "current_price": current_price,
        "intrinsic_value_per_share": output.intrinsic_value_per_share,
        "margin_of_safety": output.margin_of_safety,
        "enterprise_value": output.enterprise_value,
        "equity_value": output.equity_value,
        "terminal_value": output.terminal_value,
        "discounted_terminal_value": output.discounted_terminal_value,
        "projected_fcf": output.projected_fcf,
        "discounted_fcf": output.discounted_fcf,
        "assumptions": assumptions,
    })))
}

#[derive(Debug, sqlx::FromRow)]
struct MarketSnapshotRow {
    id: uuid::Uuid,
    stock_price: Option<f64>,
}

/// GET /dcf/{ticker}/latest — read the most recent DCF snapshot
pub async fn get_latest_dcf(
    State(pool): State<PgPool>,
    Path(ticker): Path<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let ticker = ticker.to_uppercase();

    let row = sqlx::query_as::<_, DcfSnapshotRow>(
        r#"SELECT ticker, financial_period_date, financial_period_type,
                  current_price::float8 as current_price,
                  shares_outstanding::float8 as shares_outstanding,
                  net_debt::float8 as net_debt,
                  base_fcf::float8 as base_fcf,
                  growth_rate::float8 as growth_rate,
                  discount_rate::float8 as discount_rate,
                  terminal_growth::float8 as terminal_growth,
                  projection_years,
                  projected_fcf, discounted_fcf,
                  terminal_value::float8 as terminal_value,
                  discounted_terminal_value::float8 as discounted_terminal_value,
                  enterprise_value::float8 as enterprise_value,
                  equity_value::float8 as equity_value,
                  intrinsic_value_per_share::float8 as intrinsic_value_per_share,
                  margin_of_safety::float8 as margin_of_safety,
                  assumptions, created_at
           FROM dcf_snapshots
           WHERE ticker = $1
           ORDER BY created_at DESC LIMIT 1"#,
    )
    .bind(&ticker)
    .fetch_optional(&pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    match row {
        Some(r) => Ok(Json(serde_json::to_value(r).unwrap())),
        None => Err((StatusCode::NOT_FOUND, format!("No DCF snapshots for {ticker}"))),
    }
}

#[derive(Debug, sqlx::FromRow, Serialize)]
struct DcfSnapshotRow {
    ticker: String,
    financial_period_date: chrono::NaiveDate,
    financial_period_type: String,
    current_price: Option<f64>,
    shares_outstanding: Option<f64>,
    net_debt: Option<f64>,
    base_fcf: Option<f64>,
    growth_rate: f64,
    discount_rate: f64,
    terminal_growth: f64,
    projection_years: i32,
    projected_fcf: serde_json::Value,
    discounted_fcf: serde_json::Value,
    terminal_value: Option<f64>,
    discounted_terminal_value: Option<f64>,
    enterprise_value: Option<f64>,
    equity_value: Option<f64>,
    intrinsic_value_per_share: Option<f64>,
    margin_of_safety: Option<f64>,
    assumptions: serde_json::Value,
    created_at: chrono::DateTime<chrono::Utc>,
}

// ---------------------------------------------------------------------------
// POST /ratios/snapshot-daily — copy latest_ratios into ratios_daily
// ---------------------------------------------------------------------------

pub async fn snapshot_daily(
    State(pool): State<PgPool>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let result = sqlx::query(
        r#"INSERT INTO ratios_daily (
            ticker, computed_at,
            pe, pb, ev_ebitda, de, current_ratio,
            roe, roa, fcf_yield, dividend_yield, interest_coverage,
            sector_percentile, source_financial_period_date, source_financial_period_type
        )
        SELECT
            ticker, CURRENT_DATE,
            pe, pb, ev_ebitda, de, current_ratio,
            roe, roa, fcf_yield, dividend_yield, interest_coverage,
            sector_percentile, source_financial_period_date, source_financial_period_type
        FROM latest_ratios
        ON CONFLICT (ticker, computed_at) DO UPDATE SET
            pe = EXCLUDED.pe, pb = EXCLUDED.pb, ev_ebitda = EXCLUDED.ev_ebitda,
            de = EXCLUDED.de, current_ratio = EXCLUDED.current_ratio,
            roe = EXCLUDED.roe, roa = EXCLUDED.roa,
            fcf_yield = EXCLUDED.fcf_yield, dividend_yield = EXCLUDED.dividend_yield,
            interest_coverage = EXCLUDED.interest_coverage,
            sector_percentile = EXCLUDED.sector_percentile,
            source_financial_period_date = EXCLUDED.source_financial_period_date,
            source_financial_period_type = EXCLUDED.source_financial_period_type
        "#,
    )
    .execute(&pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok(Json(serde_json::json!({
        "rows_affected": result.rows_affected(),
        "date": chrono::Utc::now().date_naive().to_string(),
    })))
}
