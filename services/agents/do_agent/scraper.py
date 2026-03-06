"""Web scraper for JARVIS research pipeline.

Uses trafilatura for clean article text extraction from URLs.
Handles timeouts, errors, and blocked sites gracefully.
"""
from __future__ import annotations

import asyncio
import logging
from dataclasses import dataclass
from datetime import datetime, timezone

import httpx
import trafilatura

logger = logging.getLogger(__name__)

# Concurrency limit for parallel scraping
DEFAULT_CONCURRENCY = 5
# Per-page fetch timeout in seconds
FETCH_TIMEOUT = 20.0
# Max content length to download (10 MB)
MAX_CONTENT_LENGTH = 10 * 1024 * 1024


@dataclass
class ExtractedContent:
    """Content extracted from a single web page."""
    url: str
    title: str | None
    text: str
    word_count: int
    extracted_at: datetime


async def scrape_url(url: str, http: httpx.AsyncClient | None = None) -> ExtractedContent | None:
    """Fetch a web page and extract its main article text.

    Args:
        url: The URL to scrape.
        http: Optional shared httpx.AsyncClient.

    Returns:
        ExtractedContent with clean text, or None if extraction failed.
    """
    owns_http = False
    if http is None:
        http = httpx.AsyncClient(timeout=FETCH_TIMEOUT, follow_redirects=True)
        owns_http = True

    try:
        html = await _fetch_html(url, http)
        if html is None:
            return None

        # trafilatura is synchronous — run in thread pool to avoid blocking
        result = await asyncio.to_thread(_extract_text, html, url)
        return result

    except Exception as e:
        logger.error("Unexpected error scraping %s: %s", url, e)
        return None
    finally:
        if owns_http:
            await http.aclose()


async def scrape_batch(
    urls: list[str],
    http: httpx.AsyncClient | None = None,
    concurrency: int = DEFAULT_CONCURRENCY,
) -> list[ExtractedContent]:
    """Scrape multiple URLs in parallel with a concurrency limit.

    Args:
        urls: List of URLs to scrape.
        http: Optional shared httpx.AsyncClient.
        concurrency: Maximum number of concurrent scrape operations.

    Returns:
        List of successfully extracted content (failed URLs are omitted).
    """
    owns_http = False
    if http is None:
        http = httpx.AsyncClient(
            timeout=FETCH_TIMEOUT,
            follow_redirects=True,
            limits=httpx.Limits(max_connections=concurrency),
        )
        owns_http = True

    semaphore = asyncio.Semaphore(concurrency)

    async def _limited_scrape(url: str) -> ExtractedContent | None:
        async with semaphore:
            return await scrape_url(url, http)

    try:
        tasks = [_limited_scrape(url) for url in urls]
        results = await asyncio.gather(*tasks, return_exceptions=True)

        extracted: list[ExtractedContent] = []
        for i, result in enumerate(results):
            if isinstance(result, Exception):
                logger.error("Scrape failed for %s: %s", urls[i], result)
            elif result is not None:
                extracted.append(result)

        logger.info("Batch scrape: %d/%d URLs succeeded", len(extracted), len(urls))
        return extracted
    finally:
        if owns_http:
            await http.aclose()


async def _fetch_html(url: str, http: httpx.AsyncClient) -> str | None:
    """Download raw HTML from a URL with error handling."""
    headers = {
        "User-Agent": (
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) "
            "AppleWebKit/537.36 (KHTML, like Gecko) "
            "Chrome/120.0.0.0 Safari/537.36"
        ),
        "Accept": "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
        "Accept-Language": "en-US,en;q=0.9",
    }

    try:
        resp = await http.get(url, headers=headers)
        resp.raise_for_status()
    except httpx.HTTPStatusError as e:
        logger.warning("HTTP %s for %s", e.response.status_code, url)
        return None
    except httpx.TimeoutException:
        logger.warning("Timeout fetching %s", url)
        return None
    except httpx.RequestError as e:
        logger.warning("Request error for %s: %s", url, e)
        return None

    content_type = resp.headers.get("content-type", "")
    if "text/html" not in content_type and "application/xhtml" not in content_type:
        logger.warning("Non-HTML content-type %r for %s", content_type, url)
        return None

    content_length = len(resp.content)
    if content_length > MAX_CONTENT_LENGTH:
        logger.warning("Content too large (%d bytes) for %s", content_length, url)
        return None

    return resp.text


def _extract_text(html: str, url: str) -> ExtractedContent | None:
    """Extract clean article text from HTML using trafilatura (synchronous)."""
    try:
        text = trafilatura.extract(
            html,
            include_comments=False,
            include_tables=True,
            favor_precision=True,
            deduplicate=True,
        )
    except Exception as e:
        logger.error("trafilatura extraction failed for %s: %s", url, e)
        return None

    if not text or len(text.strip()) < 50:
        logger.info("No meaningful content extracted from %s", url)
        return None

    # Try to extract title via trafilatura metadata
    title = None
    try:
        metadata = trafilatura.extract_metadata(html)
        if metadata and metadata.title:
            title = metadata.title
    except Exception:
        pass

    word_count = len(text.split())

    return ExtractedContent(
        url=url,
        title=title,
        text=text.strip(),
        word_count=word_count,
        extracted_at=datetime.now(timezone.utc),
    )
