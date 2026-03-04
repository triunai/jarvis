use sqlx::PgPool;

pub async fn log_ingestion(
    pool: &PgPool,
    source: &str,
    records_written: i32,
    duration_ms: i32,
    error: Option<&str>,
    http_status: Option<i32>,
    metadata: Option<&serde_json::Value>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        INSERT INTO ingestion_log (source, records_written, duration_ms, error, http_status, metadata)
        VALUES ($1, $2, $3, $4, $5, $6)
        "#,
    )
    .bind(source)
    .bind(records_written)
    .bind(duration_ms)
    .bind(error)
    .bind(http_status)
    .bind(metadata)
    .execute(pool)
    .await?;
    Ok(())
}
