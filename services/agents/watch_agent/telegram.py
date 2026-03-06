from __future__ import annotations

import logging
import os

import httpx

logger = logging.getLogger("watch_agent.telegram")


def _severity_icon(rule_type: str, trigger_values: dict) -> str:
    """Return a markdown-friendly severity indicator based on alert type."""
    if rule_type == "throughput_breach":
        drop = trigger_values.get("drop_pct", 0)
        if drop >= 50:
            return "\u26a0\ufe0f\u26a0\ufe0f CRITICAL"
        return "\u26a0\ufe0f WARNING"
    elif rule_type == "price_divergence":
        div = trigger_values.get("divergence_pct", 0)
        if div >= 30:
            return "\u2757 MAJOR DIVERGENCE"
        return "\u2139\ufe0f DIVERGENCE"
    elif rule_type == "ratio_watchdog":
        return "\ud83d\udcca RATIO ALERT"
    return "\ud83d\udd14 ALERT"


def format_alert_message(alert: dict) -> str:
    """Format an alert dict into a Telegram-friendly markdown message."""
    rule_name = alert.get("rule_name", "Unknown Alert")
    rule_type = alert.get("rule_type", "unknown")
    trigger_values = alert.get("trigger_values", {})
    enrichment = alert.get("enrichment", "")

    severity = _severity_icon(rule_type, trigger_values)

    lines = [
        f"*{severity}*",
        f"*{rule_name}*",
        "",
    ]

    # Format trigger values
    if rule_type == "price_divergence":
        lines.append(
            f"Intrinsic: ${trigger_values.get('intrinsic_value', 0):.2f} | "
            f"Market: ${trigger_values.get('market_price', 0):.2f}"
        )
        lines.append(f"Divergence: {trigger_values.get('divergence_pct', 0):.1f}%")
    elif rule_type == "ratio_watchdog":
        lines.append(
            f"Ratio `{trigger_values.get('ratio', '?')}`: "
            f"{trigger_values.get('value', 0):.4f} "
            f"(threshold: {trigger_values.get('threshold', 0):.4f})"
        )
    elif rule_type == "throughput_breach":
        lines.append(
            f"Strait: {trigger_values.get('strait', '?').replace('_', ' ').title()}"
        )
        lines.append(
            f"Baseline: {trigger_values.get('baseline_avg', 0):,.0f} bbl | "
            f"Current: {trigger_values.get('current', 0):,.0f} bbl"
        )
        lines.append(f"Drop: {trigger_values.get('drop_pct', 0):.1f}%")
    else:
        for k, v in trigger_values.items():
            lines.append(f"  {k}: {v}")

    if enrichment:
        lines.append("")
        lines.append(f"_{enrichment}_")

    return "\n".join(lines)


async def is_telegram_enabled(supabase) -> bool:
    """Check the feature_flags table for telegram_alerts flag."""
    try:
        result = supabase.table("feature_flags").select(
            "enabled"
        ).eq("key", "telegram_alerts").execute()
        if result.data and len(result.data) > 0:
            return result.data[0].get("enabled", False)
    except Exception as e:
        logger.warning("Failed to check feature flag: %s", e)
    return False


async def send_alert(
    http: httpx.AsyncClient,
    alert: dict,
    bot_token: str | None = None,
    chat_id: str | None = None,
) -> bool:
    """Send a formatted alert message to Telegram.

    Returns True if the message was sent successfully, False otherwise.
    """
    token = bot_token or os.getenv("TELEGRAM_BOT_TOKEN", "")
    target = chat_id or os.getenv("TELEGRAM_CHAT_ID", "")

    if not token or not target:
        logger.debug("Telegram not configured (missing token or chat_id)")
        return False

    text = format_alert_message(alert)

    try:
        resp = await http.post(
            f"https://api.telegram.org/bot{token}/sendMessage",
            json={
                "chat_id": target,
                "text": text,
                "parse_mode": "Markdown",
                "disable_web_page_preview": True,
            },
        )
        if resp.status_code == 200:
            logger.info("Telegram alert sent for rule: %s", alert.get("rule_name"))
            return True
        else:
            logger.warning(
                "Telegram API returned %d: %s",
                resp.status_code,
                resp.text[:200],
            )
            return False
    except Exception as e:
        logger.error("Failed to send Telegram alert: %s", e)
        return False
