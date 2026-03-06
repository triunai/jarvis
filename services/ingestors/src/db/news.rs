use sqlx::PgPool;

/// Insert a news item, returning true if a new row was inserted (false if duplicate).
pub async fn insert_news_item(
    pool: &PgPool,
    provider: &str,
    url: &str,
    title: &str,
    published_at: Option<chrono::DateTime<chrono::Utc>>,
    snippet: Option<&str>,
    source_name: Option<&str>,
    retrieval_latency_ms: i32,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query(
        r#"
        INSERT INTO news_items (provider, url, title, published_at, snippet, source_name, retrieval_latency_ms)
        VALUES ($1, $2, $3, $4, $5, $6, $7)
        ON CONFLICT (provider, url) DO NOTHING
        "#,
    )
    .bind(provider)
    .bind(url)
    .bind(title)
    .bind(published_at)
    .bind(snippet)
    .bind(source_name)
    .bind(retrieval_latency_ms)
    .execute(pool)
    .await?;

    Ok(result.rows_affected() > 0)
}
