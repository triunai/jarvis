from __future__ import annotations
from datetime import datetime
from enum import Enum
from typing import Optional
from uuid import UUID, uuid4

from pydantic import BaseModel, Field


class AgentType(str, Enum):
    analyst = "analyst"
    research = "research"
    monitor = "monitor"
    orchestrator = "orchestrator"


class RunStatus(str, Enum):
    pending = "pending"
    running = "running"
    completed = "completed"
    failed = "failed"


class Confidence(str, Enum):
    high = "high"
    medium = "medium"
    low = "low"


class AgentRun(BaseModel):
    id: UUID = Field(default_factory=uuid4)
    agent: AgentType
    status: RunStatus = RunStatus.pending
    inputs_used: dict | None = None
    computed: dict | None = None
    interpretation: str | None = None
    confidence: Confidence | None = None
    caveats: list[str] | None = None
    sources: list[dict] | None = None
    model: str | None = None
    tokens_in: int | None = None
    tokens_out: int | None = None
    cost_usd: float | None = None
    latency_ms: int | None = None
    created_at: datetime = Field(default_factory=datetime.utcnow)
    completed_at: datetime | None = None


class AnalystRequest(BaseModel):
    question: str
    ticker: str | None = None


class AnalystResponse(BaseModel):
    run_id: UUID
    interpretation: str
    confidence: Confidence
    caveats: list[str]
    ratios: dict | None = None
    dcf: dict | None = None
    portfolio_context: dict | None = None


class ResearchRequest(BaseModel):
    query: str


class ResearchDepthRequest(BaseModel):
    url: str
    research_cache_id: str | None = None
    follow_links: bool = True
    max_depth: int = 1


class ResearchResponse(BaseModel):
    run_id: UUID
    status: RunStatus
    summary: str | None = None
    sources: list[dict] | None = None
    past_research_count: int = 0


class ResearchResult(BaseModel):
    run_id: UUID
    status: RunStatus
    query: str | None = None
    summary: str | None = None
    sources: list[dict] | None = None
    past_research_used: list[dict] | None = None
    created_at: datetime | None = None
