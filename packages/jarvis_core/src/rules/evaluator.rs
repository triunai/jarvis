use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use uuid::Uuid;

// ---------------------------------------------------------------------------
// Shared types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuleEvaluation {
    pub triggered: bool,
    pub state_hash: String,
    pub trigger_values: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct AlertRule {
    pub id: Uuid,
    pub name: String,
    pub rule_type: String,
    pub condition: serde_json::Value,
    pub ticker: Option<String>,
    pub cooldown_hours: i32,
    pub last_triggered: Option<DateTime<Utc>>,
}

// ---------------------------------------------------------------------------
// Condition JSON types
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct PriceDivergenceCondition {
    pub ticker: String,
    pub threshold_pct: f64,
}

#[derive(Debug, Deserialize)]
pub struct RatioWatchdogCondition {
    pub ticker: String,
    pub ratio: String,
    pub operator: String,
    pub threshold: f64,
}

#[derive(Debug, Deserialize)]
pub struct ThroughputBreachCondition {
    pub strait: String,
    pub baseline_window_days: i32,
    pub drop_pct: f64,
}

// ---------------------------------------------------------------------------
// Database row types for queries
// ---------------------------------------------------------------------------

#[derive(Debug, sqlx::FromRow)]
struct DcfSnapshotValues {
    intrinsic_value_per_share: Option<f64>,
}

#[derive(Debug, sqlx::FromRow)]
struct MarketSnapshotValues {
    stock_price: Option<f64>,
}

#[derive(Debug, sqlx::FromRow)]
struct LatestRatioValues {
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
}

#[derive(Debug, sqlx::FromRow)]
struct ThroughputRow {
    estimated_barrels: Option<f64>,
}

// ---------------------------------------------------------------------------
// Hash helpers
// ---------------------------------------------------------------------------

fn compute_state_hash(values: &[(&str, f64)]) -> String {
    let mut hasher = Sha256::new();
    for (key, val) in values {
        hasher.update(format!("{}={:.6}", key, val).as_bytes());
    }
    format!("{:x}", hasher.finalize())
}

// ---------------------------------------------------------------------------
// Evaluator: Price Divergence
// ---------------------------------------------------------------------------

pub async fn evaluate_price_divergence(
    pool: &PgPool,
    condition: &PriceDivergenceCondition,
) -> Result<RuleEvaluation, String> {
    // Read latest DCF snapshot for intrinsic value
    let dcf = sqlx::query_as::<_, DcfSnapshotValues>(
        r#"SELECT intrinsic_value_per_share::float8 AS intrinsic_value_per_share
           FROM dcf_snapshots
           WHERE ticker = $1
           ORDER BY created_at DESC
           LIMIT 1"#,
    )
    .bind(&condition.ticker)
    .fetch_optional(pool)
    .await
    .map_err(|e| format!("DB error fetching DCF: {e}"))?
    .ok_or_else(|| format!("No DCF snapshot found for {}", condition.ticker))?;

    let intrinsic = dcf
        .intrinsic_value_per_share
        .ok_or("intrinsic_value_per_share is NULL")?;

    // Read latest market snapshot for stock price
    let market = sqlx::query_as::<_, MarketSnapshotValues>(
        r#"SELECT stock_price::float8 AS stock_price
           FROM market_snapshot
           WHERE ticker = $1"#,
    )
    .bind(&condition.ticker)
    .fetch_optional(pool)
    .await
    .map_err(|e| format!("DB error fetching market snapshot: {e}"))?
    .ok_or_else(|| format!("No market snapshot found for {}", condition.ticker))?;

    let market_price = market.stock_price.ok_or("stock_price is NULL")?;

    // Compute divergence
    if intrinsic.abs() < f64::EPSILON {
        return Err("Intrinsic value is zero, cannot compute divergence".to_string());
    }

    let divergence_pct = ((intrinsic - market_price) / intrinsic).abs() * 100.0;
    let triggered = divergence_pct > condition.threshold_pct;

    let state_hash = compute_state_hash(&[
        ("intrinsic", intrinsic),
        ("market_price", market_price),
    ]);

    Ok(RuleEvaluation {
        triggered,
        state_hash,
        trigger_values: serde_json::json!({
            "intrinsic_value": intrinsic,
            "market_price": market_price,
            "divergence_pct": (divergence_pct * 100.0).round() / 100.0,
        }),
    })
}

// ---------------------------------------------------------------------------
// Evaluator: Ratio Watchdog
// ---------------------------------------------------------------------------

fn get_ratio_value(row: &LatestRatioValues, ratio_name: &str) -> Result<f64, String> {
    let val = match ratio_name {
        "pe" => row.pe,
        "pb" => row.pb,
        "ev_ebitda" => row.ev_ebitda,
        "de" => row.de,
        "current_ratio" => row.current_ratio,
        "roe" => row.roe,
        "roa" => row.roa,
        "fcf_yield" => row.fcf_yield,
        "dividend_yield" => row.dividend_yield,
        "interest_coverage" => row.interest_coverage,
        _ => return Err(format!("Unknown ratio: {ratio_name}")),
    };
    val.ok_or_else(|| format!("Ratio '{ratio_name}' is NULL"))
}

fn compare(value: f64, operator: &str, threshold: f64) -> Result<bool, String> {
    match operator {
        "gt" => Ok(value > threshold),
        "lt" => Ok(value < threshold),
        "gte" => Ok(value >= threshold),
        "lte" => Ok(value <= threshold),
        _ => Err(format!("Unknown operator: {operator}")),
    }
}

pub async fn evaluate_ratio_watchdog(
    pool: &PgPool,
    condition: &RatioWatchdogCondition,
) -> Result<RuleEvaluation, String> {
    let row = sqlx::query_as::<_, LatestRatioValues>(
        r#"SELECT pe, pb, ev_ebitda, de, current_ratio,
                  roe, roa, fcf_yield, dividend_yield, interest_coverage
           FROM latest_ratios
           WHERE ticker = $1"#,
    )
    .bind(&condition.ticker)
    .fetch_optional(pool)
    .await
    .map_err(|e| format!("DB error fetching ratios: {e}"))?
    .ok_or_else(|| format!("No ratios found for {}", condition.ticker))?;

    let value = get_ratio_value(&row, &condition.ratio)?;
    let triggered = compare(value, &condition.operator, condition.threshold)?;

    let state_hash = compute_state_hash(&[
        ("value", value),
        ("threshold", condition.threshold),
    ]);

    Ok(RuleEvaluation {
        triggered,
        state_hash,
        trigger_values: serde_json::json!({
            "ratio": condition.ratio,
            "value": (value * 10000.0).round() / 10000.0,
            "threshold": condition.threshold,
        }),
    })
}

// ---------------------------------------------------------------------------
// Evaluator: Throughput Breach
// ---------------------------------------------------------------------------

pub async fn evaluate_throughput_breach(
    pool: &PgPool,
    condition: &ThroughputBreachCondition,
) -> Result<RuleEvaluation, String> {
    // Compute baseline average over the window
    let baseline_row = sqlx::query_as::<_, ThroughputRow>(
        r#"SELECT AVG(estimated_barrels)::float8 AS estimated_barrels
           FROM strait_throughput_15m
           WHERE strait = $1
             AND window_start >= NOW() - ($2 || ' days')::INTERVAL"#,
    )
    .bind(&condition.strait)
    .bind(condition.baseline_window_days.to_string())
    .fetch_one(pool)
    .await
    .map_err(|e| format!("DB error fetching baseline throughput: {e}"))?;

    let baseline_avg = baseline_row
        .estimated_barrels
        .ok_or("No baseline throughput data available")?;

    // Get the most recent throughput reading
    let current_row = sqlx::query_as::<_, ThroughputRow>(
        r#"SELECT estimated_barrels::float8 AS estimated_barrels
           FROM strait_throughput_15m
           WHERE strait = $1
           ORDER BY window_start DESC
           LIMIT 1"#,
    )
    .bind(&condition.strait)
    .fetch_optional(pool)
    .await
    .map_err(|e| format!("DB error fetching current throughput: {e}"))?
    .ok_or_else(|| format!("No throughput data found for {}", condition.strait))?;

    let current = current_row
        .estimated_barrels
        .ok_or("Current throughput is NULL")?;

    // Compute drop percentage
    if baseline_avg.abs() < f64::EPSILON {
        return Err("Baseline average is zero, cannot compute drop".to_string());
    }

    let actual_drop_pct = ((baseline_avg - current) / baseline_avg) * 100.0;
    let triggered = actual_drop_pct >= condition.drop_pct;

    let state_hash = compute_state_hash(&[
        ("baseline_avg", baseline_avg),
        ("current", current),
    ]);

    Ok(RuleEvaluation {
        triggered,
        state_hash,
        trigger_values: serde_json::json!({
            "strait": condition.strait,
            "baseline_avg": (baseline_avg * 100.0).round() / 100.0,
            "current": (current * 100.0).round() / 100.0,
            "drop_pct": (actual_drop_pct * 100.0).round() / 100.0,
        }),
    })
}

// ---------------------------------------------------------------------------
// Dispatch: evaluate a rule by type
// ---------------------------------------------------------------------------

pub async fn evaluate_rule(
    pool: &PgPool,
    rule: &AlertRule,
) -> Result<RuleEvaluation, String> {
    match rule.rule_type.as_str() {
        "price_divergence" => {
            let condition: PriceDivergenceCondition =
                serde_json::from_value(rule.condition.clone())
                    .map_err(|e| format!("Invalid price_divergence condition: {e}"))?;
            evaluate_price_divergence(pool, &condition).await
        }
        "ratio_watchdog" => {
            let condition: RatioWatchdogCondition =
                serde_json::from_value(rule.condition.clone())
                    .map_err(|e| format!("Invalid ratio_watchdog condition: {e}"))?;
            evaluate_ratio_watchdog(pool, &condition).await
        }
        "throughput_breach" => {
            let condition: ThroughputBreachCondition =
                serde_json::from_value(rule.condition.clone())
                    .map_err(|e| format!("Invalid throughput_breach condition: {e}"))?;
            evaluate_throughput_breach(pool, &condition).await
        }
        other => Err(format!("Unknown rule type: {other}")),
    }
}

// ---------------------------------------------------------------------------
// Idempotency check: has this rule+state_hash fired recently?
// ---------------------------------------------------------------------------

pub async fn is_recently_triggered(
    pool: &PgPool,
    rule_id: Uuid,
    state_hash: &str,
    cooldown_hours: i32,
) -> Result<bool, String> {
    let exists: Option<(bool,)> = sqlx::query_as(
        r#"SELECT EXISTS(
            SELECT 1 FROM rule_evaluations
            WHERE rule_id = $1
              AND state_hash = $2
              AND triggered = true
              AND evaluated_at > NOW() - ($3 || ' hours')::INTERVAL
        )"#,
    )
    .bind(rule_id)
    .bind(state_hash)
    .bind(cooldown_hours.to_string())
    .fetch_optional(pool)
    .await
    .map_err(|e| format!("DB error checking idempotency: {e}"))?;

    Ok(exists.map(|r| r.0).unwrap_or(false))
}

// ---------------------------------------------------------------------------
// Validation helpers (pure, no DB)
// ---------------------------------------------------------------------------

/// Validate that a condition JSON has the required shape for its rule_type.
pub fn validate_condition(rule_type: &str, condition: &serde_json::Value) -> Result<(), String> {
    match rule_type {
        "price_divergence" => {
            serde_json::from_value::<PriceDivergenceCondition>(condition.clone())
                .map_err(|e| format!("Invalid price_divergence condition: {e}"))?;
            Ok(())
        }
        "ratio_watchdog" => {
            let cond: RatioWatchdogCondition =
                serde_json::from_value(condition.clone())
                    .map_err(|e| format!("Invalid ratio_watchdog condition: {e}"))?;
            // Validate operator
            if !["gt", "lt", "gte", "lte"].contains(&cond.operator.as_str()) {
                return Err(format!("Invalid operator: {}", cond.operator));
            }
            // Validate ratio name
            let valid_ratios = [
                "pe", "pb", "ev_ebitda", "de", "current_ratio",
                "roe", "roa", "fcf_yield", "dividend_yield", "interest_coverage",
            ];
            if !valid_ratios.contains(&cond.ratio.as_str()) {
                return Err(format!("Invalid ratio name: {}", cond.ratio));
            }
            Ok(())
        }
        "throughput_breach" => {
            let cond: ThroughputBreachCondition =
                serde_json::from_value(condition.clone())
                    .map_err(|e| format!("Invalid throughput_breach condition: {e}"))?;
            if cond.baseline_window_days < 1 {
                return Err("baseline_window_days must be >= 1".to_string());
            }
            if cond.drop_pct <= 0.0 || cond.drop_pct > 100.0 {
                return Err("drop_pct must be between 0 and 100".to_string());
            }
            Ok(())
        }
        other => Err(format!("Unknown rule type: {other}")),
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_compute_state_hash_deterministic() {
        let h1 = compute_state_hash(&[("a", 1.0), ("b", 2.5)]);
        let h2 = compute_state_hash(&[("a", 1.0), ("b", 2.5)]);
        assert_eq!(h1, h2);
    }

    #[test]
    fn test_compute_state_hash_changes_with_values() {
        let h1 = compute_state_hash(&[("a", 1.0)]);
        let h2 = compute_state_hash(&[("a", 2.0)]);
        assert_ne!(h1, h2);
    }

    #[test]
    fn test_compare_operators() {
        assert!(compare(1.5, "gt", 1.0).unwrap());
        assert!(!compare(1.0, "gt", 1.0).unwrap());
        assert!(compare(0.5, "lt", 1.0).unwrap());
        assert!(!compare(1.0, "lt", 1.0).unwrap());
        assert!(compare(1.0, "gte", 1.0).unwrap());
        assert!(compare(1.5, "gte", 1.0).unwrap());
        assert!(compare(1.0, "lte", 1.0).unwrap());
        assert!(compare(0.5, "lte", 1.0).unwrap());
    }

    #[test]
    fn test_compare_invalid_operator() {
        let err = compare(1.0, "eq", 1.0).unwrap_err();
        assert!(err.contains("Unknown operator"));
    }

    #[test]
    fn test_validate_price_divergence_valid() {
        let cond = serde_json::json!({ "ticker": "CVX", "threshold_pct": 15.0 });
        assert!(validate_condition("price_divergence", &cond).is_ok());
    }

    #[test]
    fn test_validate_price_divergence_missing_field() {
        let cond = serde_json::json!({ "ticker": "CVX" });
        assert!(validate_condition("price_divergence", &cond).is_err());
    }

    #[test]
    fn test_validate_ratio_watchdog_valid() {
        let cond = serde_json::json!({
            "ticker": "CVX",
            "ratio": "de",
            "operator": "gt",
            "threshold": 1.0
        });
        assert!(validate_condition("ratio_watchdog", &cond).is_ok());
    }

    #[test]
    fn test_validate_ratio_watchdog_bad_operator() {
        let cond = serde_json::json!({
            "ticker": "CVX",
            "ratio": "de",
            "operator": "eq",
            "threshold": 1.0
        });
        let err = validate_condition("ratio_watchdog", &cond).unwrap_err();
        assert!(err.contains("Invalid operator"));
    }

    #[test]
    fn test_validate_ratio_watchdog_bad_ratio() {
        let cond = serde_json::json!({
            "ticker": "CVX",
            "ratio": "fake_ratio",
            "operator": "gt",
            "threshold": 1.0
        });
        let err = validate_condition("ratio_watchdog", &cond).unwrap_err();
        assert!(err.contains("Invalid ratio name"));
    }

    #[test]
    fn test_validate_throughput_breach_valid() {
        let cond = serde_json::json!({
            "strait": "hormuz",
            "baseline_window_days": 30,
            "drop_pct": 30.0
        });
        assert!(validate_condition("throughput_breach", &cond).is_ok());
    }

    #[test]
    fn test_validate_throughput_breach_bad_window() {
        let cond = serde_json::json!({
            "strait": "hormuz",
            "baseline_window_days": 0,
            "drop_pct": 30.0
        });
        let err = validate_condition("throughput_breach", &cond).unwrap_err();
        assert!(err.contains("baseline_window_days"));
    }

    #[test]
    fn test_validate_throughput_breach_bad_drop_pct() {
        let cond = serde_json::json!({
            "strait": "hormuz",
            "baseline_window_days": 30,
            "drop_pct": 0.0
        });
        let err = validate_condition("throughput_breach", &cond).unwrap_err();
        assert!(err.contains("drop_pct"));

        let cond = serde_json::json!({
            "strait": "hormuz",
            "baseline_window_days": 30,
            "drop_pct": 101.0
        });
        let err = validate_condition("throughput_breach", &cond).unwrap_err();
        assert!(err.contains("drop_pct"));
    }

    #[test]
    fn test_validate_unknown_rule_type() {
        let cond = serde_json::json!({});
        let err = validate_condition("unknown_type", &cond).unwrap_err();
        assert!(err.contains("Unknown rule type"));
    }

    #[test]
    fn test_get_ratio_value_valid_names() {
        let row = LatestRatioValues {
            pe: Some(10.0),
            pb: Some(1.5),
            ev_ebitda: Some(8.0),
            de: Some(0.5),
            current_ratio: Some(2.0),
            roe: Some(0.15),
            roa: Some(0.08),
            fcf_yield: Some(0.06),
            dividend_yield: Some(0.03),
            interest_coverage: Some(12.0),
        };

        assert_eq!(get_ratio_value(&row, "pe").unwrap(), 10.0);
        assert_eq!(get_ratio_value(&row, "pb").unwrap(), 1.5);
        assert_eq!(get_ratio_value(&row, "de").unwrap(), 0.5);
    }

    #[test]
    fn test_get_ratio_value_unknown_name() {
        let row = LatestRatioValues {
            pe: None, pb: None, ev_ebitda: None, de: None,
            current_ratio: None, roe: None, roa: None,
            fcf_yield: None, dividend_yield: None, interest_coverage: None,
        };
        let err = get_ratio_value(&row, "fake").unwrap_err();
        assert!(err.contains("Unknown ratio"));
    }

    #[test]
    fn test_get_ratio_value_null() {
        let row = LatestRatioValues {
            pe: None, pb: None, ev_ebitda: None, de: None,
            current_ratio: None, roe: None, roa: None,
            fcf_yield: None, dividend_yield: None, interest_coverage: None,
        };
        let err = get_ratio_value(&row, "pe").unwrap_err();
        assert!(err.contains("NULL"));
    }
}
