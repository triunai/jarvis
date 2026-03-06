use sqlx::PgPool;
use tracing::{error, info};
use std::time::Instant;
use crate::fetchers::fmp::FmpClient;
use crate::db;

pub async fn fetch_and_store_quotes(pool: &PgPool, fmp: &FmpClient, tickers: &[&str]) {
    let start = Instant::now();
    info!(tickers = ?tickers, "Starting quote fetch");

    let quotes = match fmp.quote(tickers).await {
        Ok(q) => q,
        Err(e) => {
            error!(error = %e, "Quote fetch failed");
            let duration_ms = start.elapsed().as_millis() as i32;
            let _ = db::ingestion_log::log_ingestion(
                pool, "fmp_quotes", 0, duration_ms, Some(&e.to_string()), None, None,
            ).await;
            return;
        }
    };

    let mut records_written = 0;
    for q in &quotes {
        let ticker = &q.symbol;
        let price = match q.price {
            Some(p) => p,
            None => { continue; }
        };

        // Determine quoted_at from timestamp or use now
        let quoted_at = q.timestamp
            .and_then(|ts| chrono::DateTime::from_timestamp(ts, 0))
            .unwrap_or_else(chrono::Utc::now);

        let raw_payload = serde_json::to_value(q).ok();

        // Append to price_quotes
        if let Err(e) = db::quotes::insert_price_quote(
            pool, ticker, price, q.market_cap, q.enterprise_value,
            q.volume, q.change_percentage, quoted_at, raw_payload.as_ref(),
        ).await {
            error!(ticker, error = %e, "Failed to insert price_quote");
            continue;
        }

        // Upsert market_snapshot
        if let Err(e) = db::financials::upsert_market_snapshot(
            pool, ticker, Some(price), q.market_cap, q.enterprise_value,
        ).await {
            error!(ticker, error = %e, "Failed to upsert market_snapshot");
        }

        records_written += 1;
    }

    let duration_ms = start.elapsed().as_millis() as i32;
    info!(records_written, duration_ms, "Quote fetch complete");
    let _ = db::ingestion_log::log_ingestion(
        pool, "fmp_quotes", records_written, duration_ms, None, Some(200), None,
    ).await;
}
