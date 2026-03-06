mod api;
mod dcf;
mod ratios;
mod rules;

use axum::{routing::{get, post, put}, Router};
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
        .route("/ratios/recompute-all", post(api::routes::recompute_all_ratios))
        .route("/ratios/snapshot-daily", post(api::routes::snapshot_daily))
        .route("/ratios/{ticker}", get(api::routes::get_ratios))
        .route("/ratios/{ticker}/latest", get(api::routes::get_latest_ratios))
        .route("/ratios/{ticker}/peers", get(api::routes::get_peers_ratios))
        .route("/ratios/{ticker}/recompute", post(api::routes::recompute_ratios))
        .route("/dcf/{ticker}/run", post(api::routes::run_dcf_endpoint))
        .route("/dcf/{ticker}/latest", get(api::routes::get_latest_dcf))
        // Alert routes
        .route("/alerts/evaluate", post(api::routes::evaluate_alerts))
        .route("/alerts/rules", get(api::routes::list_alert_rules))
        .route("/alerts/rules", post(api::routes::create_alert_rule))
        .route("/alerts/rules/{id}", put(api::routes::update_alert_rule))
        .route("/alerts/log", get(api::routes::get_alerts_log))
        .route("/alerts/{id}/acknowledge", post(api::routes::acknowledge_alert))
        // Strait routes
        .route("/straits/{strait}/throughput", get(api::routes::get_strait_throughput))
        .layer(CorsLayer::permissive())
        .with_state(pool);

    let listener = tokio::net::TcpListener::bind(format!("0.0.0.0:{port}")).await?;
    info!("jarvis-core listening on port {port}");
    axum::serve(listener, app).await?;
    Ok(())
}
