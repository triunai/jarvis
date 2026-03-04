mod db;
mod fetchers;

use clap::Parser;
use sqlx::postgres::PgPoolOptions;
use std::time::{Duration, Instant};
use tracing::{error, info};

#[derive(Parser)]
#[command(name = "jarvis-ingestors", about = "JARVIS data ingestion daemon")]
struct Cli {
    #[arg(long)]
    once: bool,

    #[arg(long, default_value = "CVX")]
    tickers: String,
}

async fn fetch_fmp_financials(pool: &sqlx::PgPool, fmp: &fetchers::fmp::FmpClient, ticker: &str) {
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
                let _ = db::ingestion_log::log_ingestion(
                    pool, "fmp", 0, duration_ms, Some(&e.to_string()), None,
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

    let _ = db::ingestion_log::log_ingestion(
        pool, "fmp", records_written, duration_ms, None, Some(200),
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
    let tickers: Vec<&str> = cli.tickers.split(',').map(|s| s.trim()).collect();

    if cli.once {
        info!("Running single fetch cycle");
        for ticker in &tickers {
            fetch_fmp_financials(&pool, &fmp, ticker).await;
        }
        info!("Single fetch complete, exiting");
        return Ok(());
    }

    info!("Starting ingestion daemon");
    loop {
        for ticker in &tickers {
            fetch_fmp_financials(&pool, &fmp, ticker).await;
        }
        info!("Cycle complete. Sleeping 24 hours.");
        tokio::time::sleep(Duration::from_secs(86_400)).await;
    }
}
