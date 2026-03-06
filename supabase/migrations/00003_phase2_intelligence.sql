-- Phase 2: Intelligence Layer
-- agent_runs: full audit trail for every AI invocation
-- research_cache: deduplication and recall for research queries

-- ============================================
-- AGENT RUNS — the Agent Contract table
-- ============================================

CREATE TABLE agent_runs (
    id             UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    agent          TEXT NOT NULL,          -- 'analyst', 'research', 'monitor', 'orchestrator'
    status         TEXT NOT NULL DEFAULT 'pending',  -- 'pending', 'running', 'completed', 'failed'
    inputs_used    JSONB,                  -- tickers, periods, assumptions, query text, snapshot IDs
    computed       JSONB,                  -- deterministic outputs: DCF snapshot ID, ratio snapshot ID
    interpretation TEXT,                   -- LLM-generated natural language response
    confidence     TEXT,                   -- 'high', 'medium', 'low'
    caveats        TEXT[],                 -- limitations, assumptions, risks flagged by LLM
    sources        JSONB,                  -- URLs + retrieval timestamps for web sources
    model          TEXT,                   -- which LLM model was used
    tokens_in      INT,
    tokens_out     INT,
    cost_usd       NUMERIC,
    latency_ms     INT,
    created_at     TIMESTAMPTZ NOT NULL DEFAULT now(),
    completed_at   TIMESTAMPTZ
);

CREATE INDEX idx_agent_runs_agent_status ON agent_runs(agent, status, created_at);
CREATE INDEX idx_agent_runs_created ON agent_runs(created_at DESC);

-- ============================================
-- RESEARCH CACHE — dedup and semantic recall
-- ============================================

CREATE TABLE research_cache (
    id            UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    query_hash    TEXT NOT NULL,
    query_text    TEXT NOT NULL,
    sources       JSONB,                   -- array of source objects with URL, title, snippet
    extracted_texts JSONB,                 -- array of extracted article bodies
    summary       TEXT,                    -- synthesized summary
    agent_run_id  UUID REFERENCES agent_runs(id),
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX idx_research_cache_hash ON research_cache(query_hash);
CREATE INDEX idx_research_cache_created ON research_cache(created_at DESC);
