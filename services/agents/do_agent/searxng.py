"""SearXNG search client for JARVIS research pipeline.

Queries a self-hosted SearXNG instance for web search results,
returning structured SearchResult objects for downstream processing.
"""
from __future__ import annotations

import logging
from dataclasses import dataclass, field

import httpx

logger = logging.getLogger(__name__)

DEFAULT_SEARXNG_URL = "http://localhost:8888"


@dataclass
class SearchResult:
    """A single search result from SearXNG."""
    url: str
    title: str
    snippet: str
    engine: str


class SearXNGClient:
    """HTTP client for querying a self-hosted SearXNG instance."""

    def __init__(self, base_url: str = DEFAULT_SEARXNG_URL, http: httpx.AsyncClient | None = None):
        self.base_url = base_url.rstrip("/")
        self._http = http
        self._owns_http = False

    async def _get_http(self) -> httpx.AsyncClient:
        if self._http is not None:
            return self._http
        self._http = httpx.AsyncClient(timeout=15.0)
        self._owns_http = True
        return self._http

    async def close(self) -> None:
        """Close the HTTP client if we own it."""
        if self._owns_http and self._http is not None:
            await self._http.aclose()
            self._http = None
            self._owns_http = False

    async def search(
        self,
        query: str,
        categories: list[str] | None = None,
        num_results: int = 15,
    ) -> list[SearchResult]:
        """Search SearXNG and return structured results.

        Args:
            query: The search query string.
            categories: SearXNG categories to search (default: ["general"]).
            num_results: Maximum number of results to return.

        Returns:
            List of SearchResult objects parsed from the SearXNG JSON API.
        """
        if categories is None:
            categories = ["general"]

        http = await self._get_http()

        params = {
            "q": query,
            "format": "json",
            "categories": ",".join(categories),
        }

        try:
            resp = await http.get(f"{self.base_url}/search", params=params)
            resp.raise_for_status()
        except httpx.HTTPStatusError as e:
            logger.error("SearXNG returned HTTP %s for query %r", e.response.status_code, query)
            return []
        except httpx.RequestError as e:
            logger.error("SearXNG request failed for query %r: %s", query, e)
            return []

        try:
            data = resp.json()
        except Exception:
            logger.error("SearXNG returned non-JSON response for query %r", query)
            return []

        raw_results = data.get("results", [])
        results: list[SearchResult] = []

        for item in raw_results[:num_results]:
            url = item.get("url", "")
            title = item.get("title", "")
            snippet = item.get("content", "")
            # SearXNG may list multiple engines per result
            engines = item.get("engines", [])
            engine = engines[0] if engines else item.get("engine", "unknown")

            if not url:
                continue

            results.append(SearchResult(
                url=url,
                title=title,
                snippet=snippet,
                engine=engine,
            ))

        logger.info("SearXNG returned %d results for query %r", len(results), query)
        return results
