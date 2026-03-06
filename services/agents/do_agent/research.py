"""Research face for the JARVIS Do Agent.

Implements breadth search (multi-source synthesis), depth search (deep-dive
on a single URL), and result polling. All research runs are persisted as
agent_run audit records and cached with embeddings for semantic recall.
"""
from __future__ import annotations

import hashlib
import json
import logging
import time
from datetime import datetime, timezone
from uuid import UUID, uuid4

from fastapi import APIRouter, BackgroundTasks, Request
from fastapi.responses import JSONResponse

from .analyst import persist_agent_run
from .contracts import (
    AgentType,
    Confidence,
    ResearchDepthRequest,
    ResearchRequest,
    ResearchResponse,
    ResearchResult,
    RunStatus,
)
from .embeddings import (
    chunk_text,
    generate_embeddings,
    search_similar,
    store_embeddings,
)
from .scraper import ExtractedContent, scrape_batch, scrape_url
from .searxng import SearXNGClient, SearchResult

logger = logging.getLogger(__name__)

router = APIRouter()

RESEARCH_SYSTEM_PROMPT = """You are JARVIS, a research agent specializing in financial intelligence and geopolitical analysis.

Rules:
- Synthesize information across multiple sources into a coherent, actionable summary.
- Always cite which source each claim comes from (by number or URL).
- Highlight conflicting information between sources explicitly.
- Extract key numbers, dates, and named entities.
- Flag information that seems unreliable or unverified.
- Be direct and concise. Prioritize signal over noise.
- If past research context is provided, build upon it rather than repeating it.
- Structure your response with clear sections: Key Findings, Analysis, Sources Used.

You will receive extracted web content and optionally prior research context. Synthesize it for the user."""

RANKING_SYSTEM_PROMPT = """You are a search result relevance ranker. Given a user query and a list of search results, select the top results most likely to contain substantive, relevant information.

Respond with ONLY a JSON array of indices (0-based) of the top results to scrape, ordered by relevance. Example: [0, 3, 7, 2, 11]

Prefer:
- Primary sources (company filings, official reports) over aggregator sites
- Recent content over older content
- Substantive articles over listicles or thin content
- Financial data providers and reputable news outlets"""

DEPTH_SYSTEM_PROMPT = """You are JARVIS, a research agent performing deep analysis on a single source document.

Extract and structure the following:
1. **Key Claims**: The main assertions or findings, each with supporting evidence.
2. **Entities**: Companies, people, countries, financial instruments mentioned.
3. **Numbers**: All quantitative data (prices, percentages, dates, amounts).
4. **Outbound References**: Other sources or documents referenced that could be worth following.
5. **Assessment**: Your evaluation of the source's reliability and significance.

Be precise. Every claim should be directly traceable to the source text."""


# ---------------------------------------------------------------------------
# Route handlers
# ---------------------------------------------------------------------------


@router.post("/query", response_model=ResearchResponse)
async def research_query(
    req: ResearchRequest,
    request: Request,
    background_tasks: BackgroundTasks,
):
    """Initiate a breadth research query.

    Immediately returns a run_id. The actual research executes as a
    background task. Poll GET /research/{run_id} for results.
    """
    run_id = uuid4()

    background_tasks.add_task(
        _execute_breadth_search,
        run_id=run_id,
        query=req.query,
        app=request.app,
    )

    return ResearchResponse(
        run_id=run_id,
        status=RunStatus.pending,
        summary=None,
        sources=None,
        past_research_count=0,
    )


@router.post("/depth", response_model=ResearchResponse)
async def research_depth(
    req: ResearchDepthRequest,
    request: Request,
    background_tasks: BackgroundTasks,
):
    """Initiate a depth research query on a specific URL.

    Immediately returns a run_id. The actual research executes as a
    background task. Poll GET /research/{run_id} for results.
    """
    run_id = uuid4()

    background_tasks.add_task(
        _execute_depth_search,
        run_id=run_id,
        url=req.url,
        follow_links=req.follow_links,
        max_depth=req.max_depth,
        research_cache_id=req.research_cache_id,
        app=request.app,
    )

    return ResearchResponse(
        run_id=run_id,
        status=RunStatus.pending,
        summary=None,
        sources=None,
        past_research_count=0,
    )


@router.get("/{run_id}", response_model=ResearchResult)
async def get_research_result(run_id: str, request: Request):
    """Poll for the result of an async research query.

    Returns the current status and, if complete, the full research result.
    """
    supabase = request.app.state.supabase

    try:
        # Look up the agent_run record
        result = supabase.table("agent_runs").select("*").eq(
            "id", run_id
        ).eq("agent", "research").execute()

        if not result.data:
            return JSONResponse(
                status_code=404,
                content={"error": "Research run not found", "run_id": run_id},
            )

        run = result.data[0]
        status = run.get("status", "pending")

        # If completed, also fetch the research_cache entry
        summary = None
        sources = None
        query = None
        past_research_used = None
        created_at = run.get("created_at")

        if run.get("interpretation"):
            summary = run["interpretation"]

        if run.get("sources"):
            sources = run["sources"]

        if run.get("inputs_used"):
            inputs = run["inputs_used"]
            query = inputs.get("query") or inputs.get("url")
            past_research_used = inputs.get("past_research_used")

        return ResearchResult(
            run_id=UUID(run_id),
            status=RunStatus(status),
            query=query,
            summary=summary,
            sources=sources,
            past_research_used=past_research_used,
            created_at=created_at,
        )

    except Exception as e:
        logger.error("Failed to fetch research result for %s: %s", run_id, e)
        return JSONResponse(
            status_code=500,
            content={"error": f"Internal error: {e}", "run_id": run_id},
        )


# ---------------------------------------------------------------------------
# Background task: breadth search
# ---------------------------------------------------------------------------


async def _execute_breadth_search(run_id: UUID, query: str, app) -> None:
    """Full breadth search pipeline, executed as a background task.

    Steps:
        1. Generate query hash for dedup
        2. Check research_cache for existing results
        3. Search semantic memory for related past research
        4. Query SearXNG for web results
        5. LLM ranks results by relevance
        6. Scrape top results
        7. LLM synthesizes extracted texts + past context
        8. Persist research_cache + chunks + embeddings + agent_run
    """
    start = time.monotonic()
    supabase = app.state.supabase
    openrouter = app.state.openrouter
    http = app.state.http
    searxng_url = getattr(app.state, "searxng_url", "http://localhost:8888")
    openai_api_key = getattr(app.state, "openai_api_key", "")

    try:
        # 1. Generate query hash
        query_hash = _hash_query(query)

        # 2. Check for cached results
        cached = _check_cache(supabase, query_hash)
        if cached:
            logger.info("Cache hit for query %r (hash=%s)", query, query_hash)
            await persist_agent_run(
                supabase, run_id, AgentType.research, RunStatus.completed,
                inputs_used={"query": query, "query_hash": query_hash, "cache_hit": True},
                interpretation=cached.get("summary"),
                sources=cached.get("sources"),
                latency_ms=int((time.monotonic() - start) * 1000),
            )
            return

        # 3. Search semantic memory for past research
        past_research: list[dict] = []
        if openai_api_key:
            past_research = await _search_past_research(
                query, openai_api_key, http, supabase,
            )

        # 4. Query SearXNG
        searxng = SearXNGClient(base_url=searxng_url, http=http)
        search_results = await searxng.search(query, num_results=15)

        if not search_results:
            logger.warning("No SearXNG results for query %r", query)
            await persist_agent_run(
                supabase, run_id, AgentType.research, RunStatus.failed,
                inputs_used={"query": query, "query_hash": query_hash},
                error="No search results returned from SearXNG",
                latency_ms=int((time.monotonic() - start) * 1000),
            )
            return

        # 5. LLM ranks results by relevance -> select top 5
        top_indices = await _rank_results(openrouter, query, search_results)
        top_results = [search_results[i] for i in top_indices if i < len(search_results)]

        if not top_results:
            # Fallback: take first 5
            top_results = search_results[:5]

        # 6. Scrape selected URLs
        urls_to_scrape = [r.url for r in top_results]
        extracted_contents = await scrape_batch(urls_to_scrape, http=http)

        if not extracted_contents:
            logger.warning("All scraping failed for query %r", query)
            await persist_agent_run(
                supabase, run_id, AgentType.research, RunStatus.failed,
                inputs_used={"query": query, "query_hash": query_hash},
                error="Failed to scrape any of the top search results",
                latency_ms=int((time.monotonic() - start) * 1000),
            )
            return

        # 7. Synthesize with LLM
        llm_resp = await _synthesize_breadth(
            openrouter, query, extracted_contents, past_research,
        )

        latency_ms = int((time.monotonic() - start) * 1000)

        # 8. Persist everything
        sources_data = _build_sources_list(top_results, extracted_contents)
        extracted_texts_data = [
            {"url": ec.url, "title": ec.title, "word_count": ec.word_count}
            for ec in extracted_contents
        ]

        cache_id = str(uuid4())
        try:
            supabase.table("research_cache").insert({
                "id": cache_id,
                "query_hash": query_hash,
                "query_text": query,
                "sources": sources_data,
                "extracted_texts": extracted_texts_data,
                "summary": llm_resp.content,
                "agent_run_id": str(run_id),
                "search_mode": "breadth",
            }).execute()
        except Exception as e:
            logger.error("Failed to insert research_cache: %s", e)

        # Persist embeddings for future semantic recall
        if openai_api_key:
            await _persist_embeddings(
                cache_id, extracted_contents, openai_api_key, http, supabase,
            )

        # Persist agent_run
        await persist_agent_run(
            supabase, run_id, AgentType.research, RunStatus.completed,
            inputs_used={
                "query": query,
                "query_hash": query_hash,
                "urls_scraped": [ec.url for ec in extracted_contents],
                "past_research_used": past_research[:3] if past_research else None,
            },
            computed={
                "search_results_count": len(search_results),
                "urls_scraped_count": len(extracted_contents),
                "past_research_count": len(past_research),
                "research_cache_id": cache_id,
            },
            interpretation=llm_resp.content,
            confidence=Confidence.medium,
            sources=sources_data,
            model=llm_resp.model,
            tokens_in=llm_resp.tokens_in,
            tokens_out=llm_resp.tokens_out,
            cost_usd=llm_resp.cost_usd,
            latency_ms=latency_ms,
        )

        logger.info(
            "Breadth search completed for %r: %d sources, %d past refs, %dms",
            query, len(extracted_contents), len(past_research), latency_ms,
        )

    except Exception as e:
        logger.exception("Breadth search failed for %r: %s", query, e)
        latency_ms = int((time.monotonic() - start) * 1000)
        await persist_agent_run(
            supabase, run_id, AgentType.research, RunStatus.failed,
            inputs_used={"query": query},
            error=str(e),
            latency_ms=latency_ms,
        )


# ---------------------------------------------------------------------------
# Background task: depth search
# ---------------------------------------------------------------------------


async def _execute_depth_search(
    run_id: UUID,
    url: str,
    follow_links: bool,
    max_depth: int,
    research_cache_id: str | None,
    app,
) -> None:
    """Full depth search pipeline, executed as a background task.

    Steps:
        1. Scrape the primary URL
        2. LLM extracts structured data (claims, entities, numbers)
        3. Optionally follow outbound links (depth-limited)
        4. Synthesize across all pages
        5. Persist research_cache + chunks + embeddings + agent_run
    """
    start = time.monotonic()
    supabase = app.state.supabase
    openrouter = app.state.openrouter
    http = app.state.http
    openai_api_key = getattr(app.state, "openai_api_key", "")

    try:
        # 1. Scrape the primary URL
        primary = await scrape_url(url, http=http)
        if primary is None:
            await persist_agent_run(
                supabase, run_id, AgentType.research, RunStatus.failed,
                inputs_used={"url": url, "follow_links": follow_links},
                error=f"Failed to scrape primary URL: {url}",
                latency_ms=int((time.monotonic() - start) * 1000),
            )
            return

        all_content: list[ExtractedContent] = [primary]

        # 2. LLM extracts structured data from primary content
        depth_analysis = await _analyze_depth(openrouter, url, primary)

        # 3. Optionally follow outbound links
        if follow_links and max_depth >= 1:
            outbound_urls = _extract_outbound_urls(depth_analysis.content, url)
            if outbound_urls:
                # Scrape up to 3 outbound links
                outbound_content = await scrape_batch(
                    outbound_urls[:3], http=http,
                )
                all_content.extend(outbound_content)

        # 4. Synthesize across all pages if we have multiple
        if len(all_content) > 1:
            synthesis = await _synthesize_depth(
                openrouter, url, all_content, depth_analysis.content,
            )
            final_summary = synthesis.content
            final_model = synthesis.model
            final_tokens_in = depth_analysis.tokens_in + synthesis.tokens_in
            final_tokens_out = depth_analysis.tokens_out + synthesis.tokens_out
            final_cost = depth_analysis.cost_usd + synthesis.cost_usd
        else:
            final_summary = depth_analysis.content
            final_model = depth_analysis.model
            final_tokens_in = depth_analysis.tokens_in
            final_tokens_out = depth_analysis.tokens_out
            final_cost = depth_analysis.cost_usd

        latency_ms = int((time.monotonic() - start) * 1000)

        # 5. Persist
        sources_data = [
            {"url": ec.url, "title": ec.title, "word_count": ec.word_count}
            for ec in all_content
        ]

        cache_id = str(uuid4())
        try:
            supabase.table("research_cache").insert({
                "id": cache_id,
                "query_hash": _hash_query(url),
                "query_text": f"depth:{url}",
                "sources": sources_data,
                "extracted_texts": [
                    {"url": ec.url, "title": ec.title, "word_count": ec.word_count}
                    for ec in all_content
                ],
                "summary": final_summary,
                "agent_run_id": str(run_id),
                "search_mode": "depth",
            }).execute()
        except Exception as e:
            logger.error("Failed to insert research_cache for depth search: %s", e)

        # Persist embeddings
        if openai_api_key:
            await _persist_embeddings(
                cache_id, all_content, openai_api_key, http, supabase,
            )

        await persist_agent_run(
            supabase, run_id, AgentType.research, RunStatus.completed,
            inputs_used={
                "url": url,
                "follow_links": follow_links,
                "max_depth": max_depth,
                "parent_cache_id": research_cache_id,
            },
            computed={
                "pages_scraped": len(all_content),
                "research_cache_id": cache_id,
            },
            interpretation=final_summary,
            confidence=Confidence.medium,
            sources=sources_data,
            model=final_model,
            tokens_in=final_tokens_in,
            tokens_out=final_tokens_out,
            cost_usd=final_cost,
            latency_ms=latency_ms,
        )

        logger.info(
            "Depth search completed for %s: %d pages, %dms",
            url, len(all_content), latency_ms,
        )

    except Exception as e:
        logger.exception("Depth search failed for %s: %s", url, e)
        latency_ms = int((time.monotonic() - start) * 1000)
        await persist_agent_run(
            supabase, run_id, AgentType.research, RunStatus.failed,
            inputs_used={"url": url},
            error=str(e),
            latency_ms=latency_ms,
        )


# ---------------------------------------------------------------------------
# Helpers: query hashing & cache
# ---------------------------------------------------------------------------


def _hash_query(query: str) -> str:
    """Generate a SHA-256 hash of a normalized query string."""
    normalized = query.strip().lower()
    return hashlib.sha256(normalized.encode("utf-8")).hexdigest()


def _check_cache(supabase, query_hash: str) -> dict | None:
    """Check research_cache for an existing result with the same query hash.

    Returns the cached row dict if found, None otherwise.
    """
    try:
        result = supabase.table("research_cache").select("*").eq(
            "query_hash", query_hash
        ).order("created_at", desc=True).limit(1).execute()

        if result.data:
            return result.data[0]
    except Exception as e:
        logger.warning("Cache lookup failed: %s", e)

    return None


# ---------------------------------------------------------------------------
# Helpers: semantic memory
# ---------------------------------------------------------------------------


async def _search_past_research(
    query: str,
    openai_api_key: str,
    http,
    supabase,
) -> list[dict]:
    """Search past research embeddings for related context.

    Returns a list of dicts with chunk_text, source_url, and similarity.
    """
    try:
        # Generate query embedding
        query_chunks = [query]
        query_embeddings = await generate_embeddings(query_chunks, openai_api_key, http)

        if not query_embeddings:
            return []

        similar = await search_similar(query_embeddings[0], supabase, limit=5)

        return [
            {
                "chunk_text": s.chunk_text,
                "source_url": s.source_url,
                "similarity": s.similarity,
                "chunk_id": s.chunk_id,
            }
            for s in similar
            if s.similarity > 0.7  # Only include reasonably relevant past research
        ]

    except Exception as e:
        logger.warning("Past research search failed: %s", e)
        return []


async def _persist_embeddings(
    cache_id: str,
    contents: list[ExtractedContent],
    openai_api_key: str,
    http,
    supabase,
) -> None:
    """Chunk and embed all extracted content, then persist to Supabase."""
    for content in contents:
        chunks = chunk_text(content.text)
        if not chunks:
            continue

        embeddings = await generate_embeddings(chunks, openai_api_key, http)
        if not embeddings:
            continue

        await store_embeddings(
            research_cache_id=cache_id,
            chunks=chunks,
            embeddings=embeddings,
            source_url=content.url,
            supabase=supabase,
        )


# ---------------------------------------------------------------------------
# Helpers: LLM calls
# ---------------------------------------------------------------------------


async def _rank_results(
    openrouter,
    query: str,
    results: list[SearchResult],
    top_n: int = 5,
) -> list[int]:
    """Ask the LLM to rank search results by relevance.

    Returns a list of indices (0-based) of the top results to scrape.
    """
    results_text = "\n".join(
        f"[{i}] {r.title}\n    URL: {r.url}\n    Snippet: {r.snippet}\n    Engine: {r.engine}"
        for i, r in enumerate(results)
    )

    messages = [
        {"role": "system", "content": RANKING_SYSTEM_PROMPT},
        {
            "role": "user",
            "content": (
                f"Query: {query}\n\n"
                f"Search Results ({len(results)} total):\n{results_text}\n\n"
                f"Select the top {top_n} results to scrape. Respond with ONLY a JSON array of indices."
            ),
        },
    ]

    try:
        resp = await openrouter.chat(
            messages,
            model="deepseek/deepseek-chat-v3-0324",
            temperature=0.1,
            max_tokens=200,
        )

        # Parse the JSON array from the response
        content = resp.content.strip()
        # Handle potential markdown code block wrapping
        if content.startswith("```"):
            content = content.split("\n", 1)[-1].rsplit("```", 1)[0].strip()

        indices = json.loads(content)
        if isinstance(indices, list):
            # Filter to valid indices and take top_n
            valid = [int(i) for i in indices if isinstance(i, (int, float)) and 0 <= int(i) < len(results)]
            return valid[:top_n]

    except Exception as e:
        logger.warning("LLM ranking failed, falling back to first %d: %s", top_n, e)

    # Fallback: return first top_n indices
    return list(range(min(top_n, len(results))))


async def _synthesize_breadth(
    openrouter,
    query: str,
    contents: list[ExtractedContent],
    past_research: list[dict],
):
    """Send extracted content + past research to Claude for synthesis.

    Returns the LLMResponse from OpenRouter.
    """
    # Build content sections
    source_sections = []
    for i, content in enumerate(contents, 1):
        # Truncate very long articles to avoid token limits
        text = content.text
        if len(text) > 4000:
            text = text[:4000] + "\n... [truncated]"

        source_sections.append(
            f"--- Source {i}: {content.title or content.url} ---\n"
            f"URL: {content.url}\n"
            f"Word count: {content.word_count}\n\n"
            f"{text}"
        )

    sources_text = "\n\n".join(source_sections)

    # Build past research context
    past_context = ""
    if past_research:
        past_parts = []
        for pr in past_research[:3]:
            past_parts.append(
                f"- [{pr.get('source_url', 'unknown')}] (similarity: {pr.get('similarity', 0):.2f}): "
                f"{pr.get('chunk_text', '')[:300]}"
            )
        past_context = (
            "\n\n--- Related Past Research ---\n"
            + "\n".join(past_parts)
        )

    user_msg = (
        f"Research Query: {query}\n\n"
        f"--- Extracted Web Content ({len(contents)} sources) ---\n\n"
        f"{sources_text}"
        f"{past_context}\n\n"
        f"Synthesize these sources into a comprehensive research summary. "
        f"Cite specific sources by number."
    )

    messages = [
        {"role": "system", "content": RESEARCH_SYSTEM_PROMPT},
        {"role": "user", "content": user_msg},
    ]

    return await openrouter.chat(messages, max_tokens=3000)


async def _analyze_depth(openrouter, url: str, content: ExtractedContent):
    """LLM extracts structured data from a single scraped page.

    Returns the LLMResponse with structured analysis.
    """
    text = content.text
    if len(text) > 6000:
        text = text[:6000] + "\n... [truncated]"

    messages = [
        {"role": "system", "content": DEPTH_SYSTEM_PROMPT},
        {
            "role": "user",
            "content": (
                f"Source URL: {url}\n"
                f"Title: {content.title or 'N/A'}\n"
                f"Word count: {content.word_count}\n\n"
                f"--- Full Text ---\n{text}\n\n"
                f"Extract structured information as described in your instructions."
            ),
        },
    ]

    return await openrouter.chat(messages, max_tokens=3000)


async def _synthesize_depth(
    openrouter,
    primary_url: str,
    all_content: list[ExtractedContent],
    primary_analysis: str,
):
    """Synthesize across primary page + followed outbound links.

    Returns the LLMResponse with cross-page synthesis.
    """
    outbound_sections = []
    for content in all_content[1:]:  # Skip primary (already analyzed)
        text = content.text
        if len(text) > 2000:
            text = text[:2000] + "\n... [truncated]"
        outbound_sections.append(
            f"--- {content.title or content.url} ---\n"
            f"URL: {content.url}\n"
            f"{text}"
        )

    outbound_text = "\n\n".join(outbound_sections) if outbound_sections else "No outbound pages scraped."

    messages = [
        {"role": "system", "content": RESEARCH_SYSTEM_PROMPT},
        {
            "role": "user",
            "content": (
                f"Primary URL: {primary_url}\n\n"
                f"--- Primary Analysis ---\n{primary_analysis}\n\n"
                f"--- Outbound Pages ({len(all_content) - 1}) ---\n{outbound_text}\n\n"
                f"Synthesize the primary analysis with the outbound sources. "
                f"Highlight how the outbound sources corroborate or contradict the primary."
            ),
        },
    ]

    return await openrouter.chat(messages, max_tokens=3000)


# ---------------------------------------------------------------------------
# Helpers: URL extraction & source building
# ---------------------------------------------------------------------------


def _extract_outbound_urls(analysis_text: str, primary_url: str) -> list[str]:
    """Extract URLs mentioned in the LLM's depth analysis.

    Filters out the primary URL and common non-article URLs.
    """
    import re

    url_pattern = r'https?://[^\s<>"{}|\\^`\[\])]*'
    found = re.findall(url_pattern, analysis_text)

    # Deduplicate and filter
    seen = set()
    urls: list[str] = []
    skip_domains = {"google.com", "facebook.com", "twitter.com", "x.com", "youtube.com"}

    for url in found:
        # Clean trailing punctuation
        url = url.rstrip(".,;:!?)")

        if url == primary_url or url in seen:
            continue

        # Skip social media and non-article domains
        try:
            from urllib.parse import urlparse
            domain = urlparse(url).netloc.lower()
            if any(skip in domain for skip in skip_domains):
                continue
        except Exception:
            continue

        seen.add(url)
        urls.append(url)

    return urls


def _build_sources_list(
    search_results: list[SearchResult],
    extracted_contents: list[ExtractedContent],
) -> list[dict]:
    """Build a unified sources list for persistence.

    Merges search result metadata with extraction success info.
    """
    extracted_urls = {ec.url for ec in extracted_contents}

    sources: list[dict] = []
    for sr in search_results:
        sources.append({
            "url": sr.url,
            "title": sr.title,
            "snippet": sr.snippet,
            "engine": sr.engine,
            "scraped": sr.url in extracted_urls,
        })

    return sources
