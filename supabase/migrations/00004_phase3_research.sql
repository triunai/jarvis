-- Phase 3: Research + Memory
-- news_items: normalized news from NewsAPI / GDELT / SearXNG
-- research_embeddings + research_chunks: pgvector semantic memory
-- Enables: research face, news ingestion, compounding intelligence

-- ============================================
-- EXTENSION: pgvector for embeddings
-- ============================================

CREATE EXTENSION IF NOT EXISTS vector;

-- ============================================
-- NEWS_ITEMS — unified news provider contract
-- ============================================

CREATE TABLE news_items (
    id                  UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    provider            TEXT NOT NULL,             -- 'newsapi', 'gdelt', 'searxng', 'manual'
    url                 TEXT NOT NULL,
    title               TEXT NOT NULL,
    published_at        TIMESTAMPTZ,
    snippet             TEXT,                      -- first ~200 chars or API-provided summary
    entities            TEXT[],                    -- extracted entities (countries, companies, people)
    source_name         TEXT,                      -- publisher name
    raw_payload         JSONB,                     -- full original API response
    retrieval_latency_ms INT,
    fetched_at          TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE(provider, url)
);

CREATE INDEX idx_news_items_published ON news_items(published_at DESC);
CREATE INDEX idx_news_items_provider ON news_items(provider, fetched_at DESC);
CREATE INDEX idx_news_items_entities ON news_items USING GIN(entities);

-- ============================================
-- RESEARCH_CHUNKS — raw text chunks with source attribution
-- ============================================

CREATE TABLE research_chunks (
    id                UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    research_cache_id UUID REFERENCES research_cache(id) ON DELETE CASCADE,
    source_url        TEXT,
    chunk_index       INT NOT NULL DEFAULT 0,
    chunk_text        TEXT NOT NULL,
    topic_tags        TEXT[],
    created_at        TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX idx_research_chunks_cache ON research_chunks(research_cache_id);

-- ============================================
-- RESEARCH_EMBEDDINGS — pgvector semantic recall
-- ============================================

CREATE TABLE research_embeddings (
    id                UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    chunk_id          UUID NOT NULL REFERENCES research_chunks(id) ON DELETE CASCADE,
    research_cache_id UUID REFERENCES research_cache(id) ON DELETE CASCADE,
    embedding         vector(1536),               -- OpenAI ada-002 dimension; adjust if using lighter model
    metadata          JSONB,                       -- source URL, topic tags, query context
    created_at        TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- HNSW index for fast approximate nearest neighbor search
CREATE INDEX idx_research_embeddings_hnsw ON research_embeddings
    USING hnsw (embedding vector_cosine_ops)
    WITH (m = 16, ef_construction = 64);

CREATE INDEX idx_research_embeddings_cache ON research_embeddings(research_cache_id);

-- ============================================
-- ALTER research_cache: add embedding_count for tracking
-- ============================================

ALTER TABLE research_cache
    ADD COLUMN IF NOT EXISTS embedding_count INT DEFAULT 0,
    ADD COLUMN IF NOT EXISTS search_mode TEXT;  -- 'breadth' or 'depth'

-- ============================================
-- REALTIME: enable news_items for dashboard
-- ============================================

ALTER PUBLICATION supabase_realtime ADD TABLE news_items;
