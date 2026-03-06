from __future__ import annotations
import time
from datetime import datetime, timezone
from uuid import uuid4

from fastapi import APIRouter, Request
from fastapi.responses import JSONResponse

from .contracts import (
    AgentRun, AgentType, AnalystRequest, AnalystResponse,
    Confidence, RunStatus,
)
from .openrouter import MODEL_ANALYST

router = APIRouter()

ANALYST_SYSTEM_PROMPT = """You are JARVIS, a personal financial analyst AI. You interpret financial data with precision and clarity.

Rules:
- Ground every claim in the provided data. Never fabricate numbers.
- Reference specific ratios, DCF values, and portfolio positions when relevant.
- Provide a confidence level (high/medium/low) based on data completeness.
- List caveats: data limitations, assumptions, risks.
- Be direct and concise. No fluff.
- If the user has a position in the ticker, reference their cost basis and P&L.
- Format currency values clearly (e.g., $157.42, $290.1B).

You will receive structured financial data as context. Interpret it for the user."""


@router.post("/interpret", response_model=AnalystResponse)
async def interpret(req: AnalystRequest, request: Request):
    run_id = uuid4()
    start = time.monotonic()

    core_url = request.app.state.jarvis_core_url
    http = request.app.state.http
    openrouter = request.app.state.openrouter
    supabase = request.app.state.supabase

    # 1. Detect ticker from question if not provided
    ticker = req.ticker
    if not ticker:
        ticker = extract_ticker(req.question)

    # 2. Fetch financial data from jarvis_core
    ratios = None
    dcf = None
    if ticker:
        try:
            r = await http.get(f"{core_url}/ratios/{ticker}")
            if r.status_code == 200:
                ratios = r.json()
        except Exception:
            pass

        try:
            r = await http.get(f"{core_url}/dcf/{ticker}/latest")
            if r.status_code == 200:
                dcf = r.json()
        except Exception:
            pass

    # 3. Fetch portfolio context from Supabase
    portfolio_context = None
    if ticker:
        try:
            result = supabase.table("positions").select(
                "ticker, shares, avg_cost_basis"
            ).eq("ticker", ticker).execute()
            if result.data:
                pos = result.data[0]
                portfolio_context = {
                    "ticker": pos["ticker"],
                    "shares": float(pos["shares"]),
                    "avg_cost_basis": float(pos["avg_cost_basis"]),
                }
                # Add current price from market_snapshot
                snap = supabase.table("market_snapshot").select(
                    "stock_price"
                ).eq("ticker", ticker).execute()
                if snap.data and snap.data[0].get("stock_price"):
                    price = float(snap.data[0]["stock_price"])
                    portfolio_context["current_price"] = price
                    portfolio_context["market_value"] = price * portfolio_context["shares"]
                    portfolio_context["unrealized_pnl"] = (
                        portfolio_context["market_value"]
                        - portfolio_context["shares"] * portfolio_context["avg_cost_basis"]
                    )
        except Exception:
            pass

    # 4. Build context for Claude
    context_parts = []
    if ticker:
        context_parts.append(f"Ticker: {ticker}")
    if ratios:
        context_parts.append(f"Financial Ratios: {ratios}")
    if dcf:
        context_parts.append(f"DCF Analysis: {dcf}")
    if portfolio_context:
        context_parts.append(f"User Portfolio Position: {portfolio_context}")

    context = "\n\n".join(context_parts) if context_parts else "No financial data available."

    # 5. Call Claude via OpenRouter
    messages = [
        {"role": "system", "content": ANALYST_SYSTEM_PROMPT},
        {"role": "user", "content": f"Financial Context:\n{context}\n\nUser Question: {req.question}"},
    ]

    try:
        llm_resp = await openrouter.chat(messages, model=MODEL_ANALYST)
    except Exception as e:
        # Persist failed run
        latency_ms = int((time.monotonic() - start) * 1000)
        await persist_agent_run(
            supabase, run_id, AgentType.analyst, RunStatus.failed,
            inputs_used={"question": req.question, "ticker": ticker},
            error=str(e), latency_ms=latency_ms,
        )
        return JSONResponse(
            status_code=502,
            content={"error": f"LLM call failed: {e}", "run_id": str(run_id)},
        )

    # 6. Parse response
    interpretation = llm_resp.content
    confidence = Confidence.medium  # Default; could parse from LLM response
    caveats = []

    # Simple heuristic: extract caveats if LLM mentions them
    if "caveat" in interpretation.lower() or "limitation" in interpretation.lower():
        # Let the LLM handle caveats in its response text
        pass

    latency_ms = int((time.monotonic() - start) * 1000)

    # 7. Persist agent_run
    await persist_agent_run(
        supabase, run_id, AgentType.analyst, RunStatus.completed,
        inputs_used={"question": req.question, "ticker": ticker},
        computed={"ratios": ratios is not None, "dcf": dcf is not None},
        interpretation=interpretation,
        confidence=confidence,
        caveats=caveats,
        model=llm_resp.model,
        tokens_in=llm_resp.tokens_in,
        tokens_out=llm_resp.tokens_out,
        cost_usd=llm_resp.cost_usd,
        latency_ms=latency_ms,
    )

    return AnalystResponse(
        run_id=run_id,
        interpretation=interpretation,
        confidence=confidence,
        caveats=caveats,
        ratios=ratios,
        dcf=dcf,
        portfolio_context=portfolio_context,
    )


def extract_ticker(question: str) -> str | None:
    """Simple ticker extraction from question text."""
    import re
    # Look for uppercase 1-5 letter words that could be tickers
    words = question.upper().split()
    # Common tickers to recognize
    known_tickers = {"CVX", "XOM", "AAPL", "MSFT", "GOOGL", "AMZN", "GLD", "SLV", "KSA", "SPY", "QQQ"}
    for word in words:
        clean = re.sub(r'[^A-Z]', '', word)
        if clean in known_tickers:
            return clean
    # Fallback: look for $TICKER pattern
    match = re.search(r'\$([A-Z]{1,5})', question.upper())
    if match:
        return match.group(1)
    return None


async def persist_agent_run(
    supabase, run_id, agent, status, *,
    inputs_used=None, computed=None, interpretation=None,
    confidence=None, caveats=None, model=None,
    tokens_in=None, tokens_out=None, cost_usd=None,
    latency_ms=None, error=None,
):
    """Persist a full agent_run record to Supabase."""
    try:
        data = {
            "id": str(run_id),
            "agent": agent.value,
            "status": status.value,
            "inputs_used": inputs_used,
            "computed": computed,
            "interpretation": interpretation or error,
            "confidence": confidence.value if confidence else None,
            "caveats": caveats,
            "model": model,
            "tokens_in": tokens_in,
            "tokens_out": tokens_out,
            "cost_usd": cost_usd,
            "latency_ms": latency_ms,
            "completed_at": datetime.now(timezone.utc).isoformat() if status in (RunStatus.completed, RunStatus.failed) else None,
        }
        supabase.table("agent_runs").insert(data).execute()
    except Exception:
        pass  # Don't fail the request if audit logging fails
