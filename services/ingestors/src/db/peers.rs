use sqlx::PgPool;

pub async fn upsert_ticker_peers(
    pool: &PgPool,
    ticker: &str,
    peers: &serde_json::Value,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        INSERT INTO ticker_peers (ticker, peers)
        VALUES ($1, $2)
        ON CONFLICT (ticker)
        DO UPDATE SET peers = $2, fetched_at = now()
        "#,
    )
    .bind(ticker)
    .bind(peers)
    .execute(pool)
    .await?;
    Ok(())
}
