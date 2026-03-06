use serde::Deserialize;
use sqlx::PgPool;
use std::time::Instant;
use tracing::{error, info, warn};

use crate::db;

// -- NewsAPI response types ---------------------------------------------------

#[derive(Debug, Deserialize)]
struct NewsApiResponse {
    status: String,
    #[serde(default)]
    articles: Vec<NewsApiArticle>,
    #[serde(default)]
    message: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct NewsApiArticle {
    source: Option<NewsApiSource>,
    title: Option<String>,
    url: Option<String>,
    published_at: Option<String>,
    description: Option<String>,
}

#[derive(Debug, Deserialize)]
struct NewsApiSource {
    name: Option<String>,
}

// -- NewsAPI Client -----------------------------------------------------------

#[derive(Clone)]
pub struct NewsApiClient {
    http: reqwest::Client,
    api_key: String,
}

impl NewsApiClient {
    pub fn new(api_key: String) -> Self {
        Self {
            http: reqwest::Client::new(),
            api_key,
        }
    }

    /// Fetch top headlines for financial/business news.
    pub async fn top_headlines(&self, query: Option<&str>) -> Result<Vec<NewsItem>, reqwest::Error> {
        let mut url = format!(
            "https://newsapi.org/v2/top-headlines?category=business&language=en&pageSize=20&apiKey={}",
            self.api_key
        );
        if let Some(q) = query {
            url.push_str(&format!("&q={}", urlencoding::encode(q)));
        }

        let resp: NewsApiResponse = self.http.get(&url).send().await?.json().await?;

        if resp.status != "ok" {
            tracing::warn!(
                status = %resp.status,
                message = ?resp.message,
                "NewsAPI returned non-ok status"
            );
        }

        Ok(resp
            .articles
            .into_iter()
            .filter_map(|a| {
                let url = a.url?;
                let title = a.title.unwrap_or_default();
                if title.is_empty() || title == "[Removed]" {
                    return None;
                }
                Some(NewsItem {
                    provider: "newsapi".to_string(),
                    url,
                    title,
                    published_at: a.published_at,
                    snippet: a.description,
                    source_name: a.source.and_then(|s| s.name),
                })
            })
            .collect())
    }

    /// Fetch everything matching a query (broader search).
    pub async fn everything(&self, query: &str) -> Result<Vec<NewsItem>, reqwest::Error> {
        let url = format!(
            "https://newsapi.org/v2/everything?q={}&language=en&sortBy=publishedAt&pageSize=20&apiKey={}",
            urlencoding::encode(query),
            self.api_key
        );

        let resp: NewsApiResponse = self.http.get(&url).send().await?.json().await?;

        Ok(resp
            .articles
            .into_iter()
            .filter_map(|a| {
                let url = a.url?;
                let title = a.title.unwrap_or_default();
                if title.is_empty() || title == "[Removed]" {
                    return None;
                }
                Some(NewsItem {
                    provider: "newsapi".to_string(),
                    url,
                    title,
                    published_at: a.published_at,
                    snippet: a.description,
                    source_name: a.source.and_then(|s| s.name),
                })
            })
            .collect())
    }
}

// -- Shared news item type ----------------------------------------------------

pub struct NewsItem {
    pub provider: String,
    pub url: String,
    pub title: String,
    pub published_at: Option<String>,
    pub snippet: Option<String>,
    pub source_name: Option<String>,
}

// -- Fetch and store pipeline -------------------------------------------------

pub async fn fetch_and_store_news(pool: &PgPool, client: &NewsApiClient, queries: &[&str]) {
    let start = Instant::now();
    info!("Starting news fetch");

    let mut all_items = Vec::new();

    // Fetch top headlines
    match client.top_headlines(None).await {
        Ok(items) => {
            info!(count = items.len(), "Fetched top headlines");
            all_items.extend(items);
        }
        Err(e) => {
            error!(error = %e, "Failed to fetch top headlines");
        }
    }

    // Fetch topic-specific news
    for query in queries {
        match client.everything(query).await {
            Ok(items) => {
                info!(query, count = items.len(), "Fetched news for query");
                all_items.extend(items);
            }
            Err(e) => {
                warn!(query, error = %e, "Failed to fetch news for query");
            }
        }
    }

    let mut records_written = 0;

    for item in &all_items {
        let published_at = item
            .published_at
            .as_deref()
            .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
            .map(|dt| dt.with_timezone(&chrono::Utc));

        let retrieval_latency_ms = start.elapsed().as_millis() as i32;

        match db::news::insert_news_item(
            pool,
            &item.provider,
            &item.url,
            &item.title,
            published_at,
            item.snippet.as_deref(),
            item.source_name.as_deref(),
            retrieval_latency_ms,
        )
        .await
        {
            Ok(inserted) => {
                if inserted {
                    records_written += 1;
                }
            }
            Err(e) => {
                warn!(url = %item.url, error = %e, "Failed to insert news item");
            }
        }
    }

    let duration_ms = start.elapsed().as_millis() as i32;
    info!(records_written, duration_ms, total_fetched = all_items.len(), "News fetch complete");

    let _ = db::ingestion_log::log_ingestion(
        pool,
        "newsapi",
        records_written,
        duration_ms,
        None,
        Some(200),
        None,
    )
    .await;
}

// -- URL encoding helper (minimal, avoids adding a dependency) -----------------

mod urlencoding {
    pub fn encode(input: &str) -> String {
        let mut result = String::with_capacity(input.len() * 3);
        for byte in input.bytes() {
            match byte {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                    result.push(byte as char);
                }
                _ => {
                    result.push_str(&format!("%{:02X}", byte));
                }
            }
        }
        result
    }
}
