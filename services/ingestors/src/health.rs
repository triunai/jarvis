use axum::{extract::State, response::Json, routing::get, Router};
use serde::Serialize;
use std::sync::Arc;
use tokio::sync::RwLock;
use chrono::{DateTime, Utc};

#[derive(Debug, Clone, Serialize)]
pub struct HealthStatus {
    pub status: String,
    pub uptime_seconds: u64,
    pub sources: std::collections::HashMap<String, SourceHealth>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SourceHealth {
    pub last_success: Option<DateTime<Utc>>,
    pub error_count: u32,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct HealthState {
    pub started_at: std::time::Instant,
    pub sources: std::collections::HashMap<String, SourceHealth>,
}

impl HealthState {
    pub fn new() -> Self {
        let mut sources = std::collections::HashMap::new();
        for source in &["fmp_financials", "fmp_quotes", "fmp_peers"] {
            sources.insert(source.to_string(), SourceHealth {
                last_success: None,
                error_count: 0,
                last_error: None,
            });
        }
        Self {
            started_at: std::time::Instant::now(),
            sources,
        }
    }

    pub fn record_success(&mut self, source: &str) {
        if let Some(s) = self.sources.get_mut(source) {
            s.last_success = Some(Utc::now());
        }
    }

    pub fn record_error(&mut self, source: &str, error: &str) {
        if let Some(s) = self.sources.get_mut(source) {
            s.error_count += 1;
            s.last_error = Some(error.to_string());
        }
    }
}

pub type SharedHealth = Arc<RwLock<HealthState>>;

async fn healthz(State(health): State<SharedHealth>) -> Json<HealthStatus> {
    let state = health.read().await;
    Json(HealthStatus {
        status: "ok".to_string(),
        uptime_seconds: state.started_at.elapsed().as_secs(),
        sources: state.sources.clone(),
    })
}

pub fn health_router(health: SharedHealth) -> Router {
    Router::new()
        .route("/healthz", get(healthz))
        .with_state(health)
}
