from __future__ import annotations
from uuid import uuid4

from fastapi import APIRouter

from .contracts import ResearchRequest, ResearchResponse, RunStatus

router = APIRouter()


@router.post("/query", response_model=ResearchResponse)
async def research_query(req: ResearchRequest):
    """Stub for Phase 3 research agent. Returns run_id for async polling."""
    return ResearchResponse(
        run_id=uuid4(),
        status=RunStatus.pending,
        summary="Research agent not yet implemented. Coming in Phase 3.",
        sources=None,
    )
