use sqlx::PgPool;
use tracing::{error, info};
use std::time::Instant;
use crate::fetchers::fmp::FmpClient;
use crate::db;

pub async fn fetch_and_store_peers(pool: &PgPool, fmp: &FmpClient, tickers: &[&str]) {
    let start = Instant::now();
    info!(tickers = ?tickers, "Starting peer fetch");

    let mut records_written = 0;
    for ticker in tickers {
        match fmp.stock_peers(ticker).await {
            Ok(peer_lists) => {
                if let Some(pl) = peer_lists.first() {
                    let peers_json = serde_json::to_value(&pl.peers_list).unwrap_or_default();
                    if let Err(e) = db::peers::upsert_ticker_peers(pool, ticker, &peers_json).await {
                        error!(ticker, error = %e, "Failed to upsert ticker_peers");
                        continue;
                    }
                    records_written += 1;
                }
            }
            Err(e) => {
                error!(ticker, error = %e, "Peer fetch failed");
            }
        }
    }

    let duration_ms = start.elapsed().as_millis() as i32;
    info!(records_written, duration_ms, "Peer fetch complete");
    let _ = db::ingestion_log::log_ingestion(
        pool, "fmp_peers", records_written, duration_ms, None, Some(200), None,
    ).await;
}
