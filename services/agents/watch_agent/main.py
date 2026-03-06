from __future__ import annotations

import asyncio
import logging
import os
from contextlib import asynccontextmanager
from datetime import datetime, timezone
from uuid import uuid4

import httpx
from dotenv import load_dotenv
from fastapi import FastAPI

from .enricher import enrich_alert
from .telegram import is_telegram_enabled, send_alert

load_dotenv()

logger = logging.getLogger("watch_agent")
logging.basicConfig(
    level=logging.INFO,
    format="%(asctime)s %(name)s %(levelname)s %(message)s",
)


# ---------------------------------------------------------------------------
# Supabase client helper (same pattern as do_agent)
# ---------------------------------------------------------------------------

def get_supabase():
    from supabase import create_client
    url = os.getenv("SUPABASE_URL", "")
    key = os.getenv("SUPABASE_SERVICE_KEY", "")
    if not url or not key:
        raise ValueError("SUPABASE_URL and SUPABASE_SERVICE_KEY must be set")
    return create_client(url, key)


# ---------------------------------------------------------------------------
# Watch loop
# ---------------------------------------------------------------------------

async def watch_loop(app: FastAPI):
    """Continuous background loop that evaluates alert rules and enriches triggered alerts."""
    logger.info("Watch loop started")
    core_url = app.state.jarvis_core_url
    http: httpx.AsyncClient = app.state.http
    supabase = app.state.supabase
    api_key = app.state.openrouter_api_key

    while True:
        try:
            await _tick(core_url, http, supabase, api_key)
        except asyncio.CancelledError:
            logger.info("Watch loop cancelled, shutting down")
            break
        except Exception:
            logger.exception("Watch loop tick failed, will retry in 60s")

        await asyncio.sleep(60)


async def _tick(
    core_url: str,
    http: httpx.AsyncClient,
    supabase,
    api_key: str,
):
    """Single iteration of the watch loop."""
    # 1. Trigger rule evaluation via jarvis_core
    try:
        resp = await http.post(f"{core_url}/alerts/evaluate", timeout=30.0)
        if resp.status_code == 200:
            eval_result = resp.json()
            logger.info(
                "Evaluation complete: %d rules, %d triggered, %d skipped (cooldown), %d errors",
                eval_result.get("total_rules", 0),
                eval_result.get("triggered", 0),
                eval_result.get("skipped_cooldown", 0),
                len(eval_result.get("errors", [])),
            )
        else:
            logger.warning(
                "Alert evaluation returned %d: %s",
                resp.status_code,
                resp.text[:200],
            )
    except Exception as e:
        logger.error("Failed to call /alerts/evaluate: %s", e)

    # 2. Query for un-enriched alerts
    try:
        result = supabase.table("alerts_log").select(
            "id, rule_id, rule_name, rule_type, trigger_values, portfolio_impact"
        ).is_("enrichment", "null").order(
            "triggered_at", desc=True
        ).limit(20).execute()

        unenriched = result.data or []
    except Exception as e:
        logger.error("Failed to query un-enriched alerts: %s", e)
        return

    if not unenriched:
        logger.debug("No un-enriched alerts found")
        return

    logger.info("Found %d un-enriched alerts to process", len(unenriched))

    # Check telegram feature flag once per tick
    telegram_enabled = await is_telegram_enabled(supabase)

    # 3. Enrich each alert
    for alert in unenriched:
        try:
            await _enrich_single_alert(alert, http, supabase, api_key, telegram_enabled)
        except Exception:
            logger.exception("Failed to enrich alert %s", alert.get("id"))


async def _enrich_single_alert(
    alert: dict,
    http: httpx.AsyncClient,
    supabase,
    api_key: str,
    telegram_enabled: bool,
):
    """Enrich a single alert: call LLM, persist enrichment, persist agent_run, optionally notify."""
    alert_id = alert["id"]
    run_id = str(uuid4())

    # Gather portfolio positions for related tickers
    portfolio_positions = []
    trigger_values = alert.get("trigger_values", {})

    # Extract ticker from trigger_values or alert context
    ticker = trigger_values.get("ticker")
    if not ticker:
        # Price divergence and ratio watchdog have the ticker in the rule condition,
        # but we can also try to read it from the alert's trigger_values
        # For throughput_breach, there is no ticker
        pass

    if ticker:
        try:
            result = supabase.table("positions").select(
                "ticker, shares, avg_cost_basis"
            ).eq("ticker", ticker).execute()
            if result.data:
                for pos in result.data:
                    portfolio_positions.append({
                        "ticker": pos["ticker"],
                        "shares": float(pos.get("shares", 0)),
                        "avg_cost_basis": float(pos.get("avg_cost_basis", 0)),
                    })
        except Exception as e:
            logger.warning("Failed to fetch positions for %s: %s", ticker, e)

    # If no ticker from trigger_values, try to find positions for the rule's ticker
    if not portfolio_positions:
        try:
            rule_result = supabase.table("alert_rules").select(
                "ticker"
            ).eq("id", alert["rule_id"]).execute()
            if rule_result.data and rule_result.data[0].get("ticker"):
                rule_ticker = rule_result.data[0]["ticker"]
                pos_result = supabase.table("positions").select(
                    "ticker, shares, avg_cost_basis"
                ).eq("ticker", rule_ticker).execute()
                if pos_result.data:
                    for pos in pos_result.data:
                        portfolio_positions.append({
                            "ticker": pos["ticker"],
                            "shares": float(pos.get("shares", 0)),
                            "avg_cost_basis": float(pos.get("avg_cost_basis", 0)),
                        })
        except Exception as e:
            logger.warning("Failed to fetch rule ticker positions: %s", e)

    # Call enricher
    enrichment = await enrich_alert(alert, portfolio_positions, http, api_key)

    # Persist enrichment to alerts_log
    now_iso = datetime.now(timezone.utc).isoformat()
    try:
        supabase.table("alerts_log").update({
            "enrichment": enrichment.enrichment_text,
            "enrichment_model": enrichment.model,
            "enrichment_cost": enrichment.cost_usd,
            "agent_run_id": run_id,
            "enriched_at": now_iso,
        }).eq("id", alert_id).execute()
    except Exception as e:
        logger.error("Failed to persist enrichment for alert %s: %s", alert_id, e)

    # Persist agent_run record
    try:
        supabase.table("agent_runs").insert({
            "id": run_id,
            "agent": "watch",
            "status": "completed",
            "inputs_used": {
                "alert_id": alert_id,
                "rule_name": alert.get("rule_name"),
                "rule_type": alert.get("rule_type"),
                "trigger_values": trigger_values,
            },
            "interpretation": enrichment.enrichment_text,
            "model": enrichment.model,
            "tokens_in": enrichment.tokens_in,
            "tokens_out": enrichment.tokens_out,
            "cost_usd": enrichment.cost_usd,
            "latency_ms": enrichment.latency_ms,
            "completed_at": now_iso,
        }).execute()
    except Exception as e:
        logger.error("Failed to persist agent_run for alert %s: %s", alert_id, e)

    logger.info(
        "Enriched alert %s (%s) — cost: $%.6f",
        alert_id, alert.get("rule_name"), enrichment.cost_usd,
    )

    # Send Telegram notification if enabled
    if telegram_enabled:
        enriched_alert = {**alert, "enrichment": enrichment.enrichment_text}
        await send_alert(http, enriched_alert)


# ---------------------------------------------------------------------------
# FastAPI app
# ---------------------------------------------------------------------------

@asynccontextmanager
async def lifespan(app: FastAPI):
    app.state.http = httpx.AsyncClient(timeout=30.0)
    app.state.jarvis_core_url = os.getenv("JARVIS_CORE_URL", "http://localhost:3001")
    app.state.openrouter_api_key = os.getenv("OPENROUTER_API_KEY", "")
    app.state.supabase = get_supabase()

    # Spawn the background watch loop
    task = asyncio.create_task(watch_loop(app))
    app.state.watch_task = task

    yield

    # Shutdown: cancel the watch loop
    task.cancel()
    try:
        await task
    except asyncio.CancelledError:
        pass
    await app.state.http.aclose()


app = FastAPI(title="JARVIS Watch Agent", version="0.1.0", lifespan=lifespan)


@app.get("/health")
async def health():
    return {"status": "ok", "service": "jarvis-watch-agent"}


def start():
    import uvicorn
    port = int(os.getenv("WATCH_PORT", "3004"))
    uvicorn.run("watch_agent.main:app", host="0.0.0.0", port=port, reload=False)
