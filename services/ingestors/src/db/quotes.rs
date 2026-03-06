use sqlx::PgPool;

pub async fn insert_price_quote(
    pool: &PgPool,
    ticker: &str,
    price: f64,
    market_cap: Option<f64>,
    enterprise_value: Option<f64>,
    volume: Option<f64>,
    change_pct: Option<f64>,
    quoted_at: chrono::DateTime<chrono::Utc>,
    raw_payload: Option<&serde_json::Value>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        INSERT INTO price_quotes (ticker, price, market_cap, enterprise_value, volume, change_pct, quoted_at, raw_payload)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
        "#,
    )
    .bind(ticker)
    .bind(price)
    .bind(market_cap)
    .bind(enterprise_value)
    .bind(volume)
    .bind(change_pct)
    .bind(quoted_at)
    .bind(raw_payload)
    .execute(pool)
    .await?;
    Ok(())
}
