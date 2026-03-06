from __future__ import annotations
import time
from dataclasses import dataclass

import httpx


# OpenRouter pricing (approximate, per 1M tokens)
MODEL_COSTS = {
    "anthropic/claude-sonnet-4": {"input": 3.0, "output": 15.0},
    "anthropic/claude-haiku-3.5": {"input": 0.80, "output": 4.0},
    "mistralai/mistral-small-3.1-24b-instruct": {"input": 0.10, "output": 0.30},
}

DEFAULT_MODEL = "anthropic/claude-sonnet-4"


@dataclass
class LLMResponse:
    content: str
    model: str
    tokens_in: int
    tokens_out: int
    cost_usd: float
    latency_ms: int


class OpenRouterClient:
    def __init__(self, api_key: str, http: httpx.AsyncClient):
        self.api_key = api_key
        self.http = http
        self.base_url = "https://openrouter.ai/api/v1"

    async def chat(
        self,
        messages: list[dict],
        model: str = DEFAULT_MODEL,
        temperature: float = 0.3,
        max_tokens: int = 2000,
    ) -> LLMResponse:
        start = time.monotonic()

        resp = await self.http.post(
            f"{self.base_url}/chat/completions",
            headers={
                "Authorization": f"Bearer {self.api_key}",
                "HTTP-Referer": "https://jarvis.local",
                "X-Title": "JARVIS Financial Agent",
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
