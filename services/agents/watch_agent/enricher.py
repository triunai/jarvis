from __future__ import annotations

import time
from dataclasses import dataclass

import httpx


# ---------------------------------------------------------------------------
# OpenRouter client (self-contained, mirrors do_agent/openrouter.py)
# ---------------------------------------------------------------------------

MODEL_COSTS = {
    "anthropic/claude-sonnet-4": {"input": 3.0, "output": 15.0},
    "anthropic/claude-haiku-3.5": {"input": 0.80, "output": 4.0},
    "mistralai/mistral-small-3.1-24b-instruct": {"input": 0.10, "output": 0.30},
}

ENRICHMENT_MODEL = "anthropic/claude-haiku-3.5"


@dataclass
class LLMResponse:
    content: str
    model: str
    tokens_in: int
    tokens_out: int
    cost_usd: float
    latency_ms: int


@dataclass
class EnrichmentResult:
    enrichment_text: str
    model: str
    cost_usd: float
    tokens_in: int
    tokens_out: int
    latency_ms: int


# ---------------------------------------------------------------------------
# System prompt
# ---------------------------------------------------------------------------

ENRICHMENT_SYSTEM_PROMPT = """You are JARVIS, a personal financial watchdog AI. You enrich triggered alerts with actionable context.

Rules:
- Explain what triggered the alert in plain, direct language.
- Reference the user's portfolio positions by name and quantity. Quantify the dollar impact where possible.
- Provide actionable context: what should the user consider doing, or at least thinking about?
- Include relevant market context — is this part of a broader trend or an isolated event?
- Be concise: 3-5 sentences maximum. No fluff, no disclaimers.
- Never fabricate numbers. Only reference values present in the data you receive.
- If the alert involves a strait throughput breach, explain the geopolitical significance.

You will receive:
1. The alert's trigger_values (the raw numbers that fired the rule).
2. The user's portfolio positions for any related tickers.
3. The rule type and name.

Produce a short, rich interpretation."""


async def call_openrouter(
    http: httpx.AsyncClient,
    api_key: str,
    messages: list[dict],
    model: str = ENRICHMENT_MODEL,
    temperature: float = 0.3,
    max_tokens: int = 500,
) -> LLMResponse:
    """Call OpenRouter chat completions endpoint."""
    start = time.monotonic()

    resp = await http.post(
        "https://openrouter.ai/api/v1/chat/completions",
        headers={
            "Authorization": f"Bearer {api_key}",
            "HTTP-Referer": "https://jarvis.local",
            "X-Title": "JARVIS Watch Agent",
        },
        json={
            "model": model,
            "messages": messages,
            "temperature": temperature,
            "max_tokens": max_tokens,
        },
    )
    resp.raise_for_status()
    data = resp.json()

    latency_ms = int((time.monotonic() - start) * 1000)

    usage = data.get("usage", {})
    tokens_in = usage.get("prompt_tokens", 0)
    tokens_out = usage.get("completion_tokens", 0)

    costs = MODEL_COSTS.get(model, {"input": 3.0, "output": 15.0})
    cost_usd = (tokens_in * costs["input"] + tokens_out * costs["output"]) / 1_000_000

    content = data["choices"][0]["message"]["content"]

    return LLMResponse(
        content=content,
        model=model,
        tokens_in=tokens_in,
        tokens_out=tokens_out,
        cost_usd=round(cost_usd, 6),
        latency_ms=latency_ms,
    )


# ---------------------------------------------------------------------------
# Enrichment function
# ---------------------------------------------------------------------------

async def enrich_alert(
    alert: dict,
    portfolio_positions: list[dict],
    http: httpx.AsyncClient,
    api_key: str,
) -> EnrichmentResult:
    """Enrich a single alert with LLM-generated context.

    Args:
        alert: The alerts_log row as a dict.
        portfolio_positions: List of position dicts for related tickers.
        http: Shared httpx async client.
        api_key: OpenRouter API key.

    Returns:
        EnrichmentResult with the enrichment text and metadata.
    """
    # Build user message with structured data
    context_parts = [
        f"Alert: {alert.get('rule_name', 'Unknown')} ({alert.get('rule_type', 'unknown')})",
        f"Trigger Values: {alert.get('trigger_values', {})}",
    ]

    if portfolio_positions:
        positions_text = "\n".join(
            f"  - {p.get('ticker', '?')}: {p.get('shares', 0)} shares @ "
            f"${p.get('avg_cost_basis', 0):.2f} avg cost"
            for p in portfolio_positions
        )
        context_parts.append(f"Portfolio Positions:\n{positions_text}")
    else:
        context_parts.append("Portfolio Positions: No related positions found.")

    user_message = "\n\n".join(context_parts)

    messages = [
        {"role": "system", "content": ENRICHMENT_SYSTEM_PROMPT},
        {"role": "user", "content": user_message},
    ]

    llm_resp = await call_openrouter(http, api_key, messages)

    return EnrichmentResult(
        enrichment_text=llm_resp.content,
        model=llm_resp.model,
        cost_usd=llm_resp.cost_usd,
        tokens_in=llm_resp.tokens_in,
        tokens_out=llm_resp.tokens_out,
        latency_ms=llm_resp.latency_ms,
    )
