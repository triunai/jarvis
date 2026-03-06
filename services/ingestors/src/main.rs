mod db;
mod fetchers;
mod health;

use clap::Parser;
use sqlx::postgres::PgPoolOptions;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::RwLock;
use tracing::{error, info};

#[derive(Parser)]
#[command(name = "jarvis-ingestors", about = "JARVIS data ingestion daemon")]
struct Cli {
    #[arg(long)]
    once: bool,

    #[arg(long, default_value = "CVX")]
    tickers: String,

    #[arg(long, default_value = "3002")]
    health_port: u16,
}

async fn fetch_fmp_financials(
    pool: &sqlx::PgPool,
    fmp: &fetchers::fmp::FmpClient,
    ticker: &str,
    health: &health::SharedHealth,
) {
    let start = Instant::now();
    info!(ticker, "Starting FMP financial fetch");

    let (income_res, balance_res, cashflow_res, profile_res) = tokio::join!(
        fmp.income_statements(ticker, "annual"),
        fmp.balance_sheets(ticker, "annual"),
        fmp.cash_flows(ticker, "annual"),
        fmp.profile(ticker),
    );

    let duration_ms = start.elapsed().as_millis() as i32;

    let (incomes, balances, cashflows, profiles) =
        match (income_res, balance_res, cashflow_res, profile_res) {
            (Ok(i), Ok(b), Ok(c), Ok(p)) => (i, b, c, p),
            (Err(e), _, _, _) | (_, Err(e), _, _) | (_, _, Err(e), _) | (_, _, _, Err(e)) => {
                error!(ticker, error = %e, "FMP fetch failed");
                health.write().await.record_error("fmp_financials", &e.to_string());
                let _ = db::ingestion_log::log_ingestion(
                    pool, "fmp_financials", 0, duration_ms, Some(&e.to_string()), None,
                    Some(&serde_json::json!({ "ticker": ticker })),
                ).await;
                return;
            }
        };

    let profile = profiles.first();
    let mut records_written = 0;

    if let Some(p) = profile {
        if let Err(e) = db::financials::upsert_market_snapshot(
            pool, ticker, p.price, p.market_cap, None,
        ).await {
            error!(error = %e, "Failed to upsert market snapshot");
        }
    }

    for income in &incomes {
        let balance = balances.iter().find(|b| b.date == income.date);
        let cashflow = cashflows.iter().find(|c| c.date == income.date);

        let (Some(balance), Some(cashflow)) = (balance, cashflow) else {
            info!(ticker, date = %income.date, "Skipping period — missing balance sheet or cash flow");
            continue;
        };

        let raw_payload = serde_json::json!({
            "income": income,
            "balance": balance,
            "cashflow": cashflow,
        });
        let period_date = match fetchers::fmp::parse_fmp_date(&income.date) {
            Ok(d) => d,
            Err(e) => { error!(date = %income.date, error = %e, "Bad date"); continue; }
        };
        let period_type = fetchers::fmp::map_period_type(&income.period);

        if let Err(e) = db::financials::upsert_raw_json(pool, ticker, period_type, period_date, "fmp", &raw_payload).await {
            error!(error = %e, "Failed to upsert raw JSON");
            continue;
        }

        match fetchers::fmp::merge_statements(income, balance, cashflow, profile) {
            Ok(merged) => {
                if let Err(e) = db::financials::upsert_typed(pool, &merged).await {
                    error!(error = %e, "Failed to upsert typed financials");
                    continue;
                }
                records_written += 1;
            }
            Err(e) => { error!(error = %e, "Failed to merge statements"); continue; }
        }
    }

    let duration_ms = start.elapsed().as_millis() as i32;
    info!(ticker, records_written, duration_ms, "FMP fetch complete");
    health.write().await.record_success("fmp_financials");

    let _ = db::ingestion_log::log_ingestion(
        pool, "fmp_financials", records_written, duration_ms, None, Some(200),
        Some(&serde_json::json!({ "ticker": ticker })),
    ).await;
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
    let database_url = std::env::var("DATABASE_URL").expect("DATABASE_URL must be set");
    let fmp_key = std::env::var("FMP_API_KEY").expect("FMP_API_KEY must be set");

    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&database_url)
        .await?;

    let fmp = fetchers::fmp::FmpClient::new(fmp_key);
    let news_client = std::env::var("NEWSAPI_KEY")
        .ok()
        .map(fetchers::news::NewsApiClient::new);
    let tickers_owned: Vec<String> = cli.tickers.split(',').map(|s| s.trim().to_string()).collect();
    let news_queries: Vec<String> = std::env::var("NEWS_QUERIES")
        .unwrap_or_else(|_| "oil energy,commodities gold,geopolitics sanctions".to_string())
        .split(',')
        .map(|s| s.trim().to_string())
        .collect();

    let health_state: health::SharedHealth = Arc::new(RwLock::new(health::HealthState::new()));

    // Spawn health HTTP server
    let health_router = health::health_router(health_state.clone());
    let health_addr = format!("0.0.0.0:{}", cli.health_port);
    let health_listener = tokio::net::TcpListener::bind(&health_addr).await?;
    let health_port = cli.health_port;
    tokio::spawn(async move {
        info!(port = health_port, "Health endpoint listening");
        axum::serve(health_listener, health_router).await.ok();
    });

    if cli.once {
        info!("Running single fetch cycle");
        let ticker_refs: Vec<&str> = tickers_owned.iter().map(|s| s.as_str()).collect();
        for ticker in &ticker_refs {
            fetch_fmp_financials(&pool, &fmp, ticker, &health_state).await;
        }
        fetchers::quote::fetch_and_store_quotes(&pool, &fmp, &ticker_refs).await;
        health_state.write().await.record_success("fmp_quotes");
        fetchers::peers::fetch_and_store_peers(&pool, &fmp, &ticker_refs).await;
        health_state.write().await.record_success("fmp_peers");
        if let Some(ref nc) = news_client {
            let query_refs: Vec<&str> = news_queries.iter().map(|s| s.as_str()).collect();
            fetchers::news::fetch_and_store_news(&pool, nc, &query_refs).await;
            health_state.write().await.record_success("newsapi");
        }
        info!("Single fetch complete, exiting");
        return Ok(());
    }

    info!("Starting ingestion daemon");

    // Financials task: every 24 hours
    let pool_fin = pool.clone();
    let fmp_fin = fmp.clone();
    let tickers_fin = tickers_owned.clone();
    let health_fin = health_state.clone();
    let financials_task = tokio::spawn(async move {
        loop {
            let ticker_refs: Vec<&str> = tickers_fin.iter().map(|s| s.as_str()).collect();
            for ticker in &ticker_refs {
                fetch_fmp_financials(&pool_fin, &fmp_fin, ticker, &health_fin).await;
            }
            info!("Financials cycle complete. Sleeping 24 hours.");
            tokio::time::sleep(Duration::from_secs(86_400)).await;
        }
    });

    // Quotes task: every 3 hours
    let pool_q = pool.clone();
    let fmp_q = fmp.clone();
    let tickers_q = tickers_owned.clone();
    let health_q = health_state.clone();
    let quotes_task = tokio::spawn(async move {
        loop {
            let ticker_refs: Vec<&str> = tickers_q.iter().map(|s| s.as_str()).collect();
            fetchers::quote::fetch_and_store_quotes(&pool_q, &fmp_q, &ticker_refs).await;
            health_q.write().await.record_success("fmp_quotes");
            info!("Quotes cycle complete. Sleeping 3 hours.");
            tokio::time::sleep(Duration::from_secs(10_800)).await;
        }
    });

    // Peers task: every 24 hours
    let pool_p = pool.clone();
    let fmp_p = fmp.clone();
    let tickers_p = tickers_owned.clone();
    let health_p = health_state.clone();
    let peers_task = tokio::spawn(async move {
        loop {
            let ticker_refs: Vec<&str> = tickers_p.iter().map(|s| s.as_str()).collect();
            fetchers::peers::fetch_and_store_peers(&pool_p, &fmp_p, &ticker_refs).await;
            health_p.write().await.record_success("fmp_peers");
            info!("Peers cycle complete. Sleeping 24 hours.");
            tokio::time::sleep(Duration::from_secs(86_400)).await;
        }
    });

    // News task: every 15 minutes (if NEWSAPI_KEY is set)
    let news_task = if let Some(nc) = news_client {
        let pool_n = pool.clone();
        let health_n = health_state.clone();
        let queries_n = news_queries.clone();
        Some(tokio::spawn(async move {
            loop {
                let query_refs: Vec<&str> = queries_n.iter().map(|s| s.as_str()).collect();
                fetchers::news::fetch_and_store_news(&pool_n, &nc, &query_refs).await;
                health_n.write().await.record_success("newsapi");
                info!("News cycle complete. Sleeping 15 minutes.");
                tokio::time::sleep(Duration::from_secs(900)).await;
            }
        }))
    } else {
        info!("NEWSAPI_KEY not set, skipping news ingestion");
        None
    };

    tokio::select! {
        _ = financials_task => {},
        _ = quotes_task => {},
        _ = peers_task => {},
        _ = async { if let Some(t) = news_task { t.await.ok(); } else { std::future::pending::<()>().await; } } => {},
    }

    Ok(())
}
