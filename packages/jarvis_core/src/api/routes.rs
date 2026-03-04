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
