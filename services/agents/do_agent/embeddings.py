"""Embedding pipeline for JARVIS research memory.

Handles text chunking, embedding generation via OpenAI API,
persistence to Supabase (research_chunks + research_embeddings),
and vector similarity search using pgvector.
"""
from __future__ import annotations

import logging
from dataclasses import dataclass
from uuid import uuid4

import httpx

logger = logging.getLogger(__name__)

EMBEDDING_MODEL = "text-embedding-3-small"
EMBEDDING_DIMENSIONS = 1536
# OpenAI embedding API endpoint (used directly, not via OpenRouter)
OPENAI_EMBEDDINGS_URL = "https://api.openai.com/v1/embeddings"
# Maximum tokens per embedding API call (batch limit)
MAX_BATCH_TOKENS = 8000
# Maximum chunks per API call
MAX_BATCH_SIZE = 50


@dataclass
class SimilarResult:
    """A chunk returned from vector similarity search."""
    chunk_id: str
    research_cache_id: str | None
    source_url: str | None
    chunk_text: str
    similarity: float
    metadata: dict | None


def chunk_text(text: str, chunk_size: int = 500, overlap: int = 50) -> list[str]:
    """Split text into overlapping word-based chunks.

    Args:
        text: The input text to split.
        chunk_size: Target number of words per chunk.
        overlap: Number of overlapping words between consecutive chunks.

    Returns:
        List of text chunks. Empty list if input is empty.
    """
    if not text or not text.strip():
        return []

    words = text.split()
    if len(words) <= chunk_size:
        return [text.strip()]

    chunks: list[str] = []
    start = 0
    while start < len(words):
        end = start + chunk_size
        chunk = " ".join(words[start:end])
        chunks.append(chunk)
        if end >= len(words):
            break
        start = end - overlap

    return chunks


async def generate_embeddings(
    chunks: list[str],
    api_key: str,
    http: httpx.AsyncClient,
) -> list[list[float]]:
    """Generate embeddings for text chunks using OpenAI text-embedding-3-small.

    Args:
        chunks: List of text strings to embed.
        api_key: OpenAI API key.
        http: Shared httpx.AsyncClient.

    Returns:
        List of embedding vectors (each a list of floats with 1536 dimensions).
        Returns empty list if the API call fails.
    """
    if not chunks:
        return []

    all_embeddings: list[list[float]] = []

    # Process in batches to respect API limits
    for i in range(0, len(chunks), MAX_BATCH_SIZE):
        batch = chunks[i:i + MAX_BATCH_SIZE]

        try:
            resp = await http.post(
                OPENAI_EMBEDDINGS_URL,
                headers={
                    "Authorization": f"Bearer {api_key}",
                    "Content-Type": "application/json",
                },
                json={
                    "model": EMBEDDING_MODEL,
                    "input": batch,
                    "dimensions": EMBEDDING_DIMENSIONS,
                },
                timeout=60.0,
            )
            resp.raise_for_status()
            data = resp.json()

            # Sort by index to ensure correct ordering
            embedding_data = sorted(data["data"], key=lambda x: x["index"])
            batch_embeddings = [item["embedding"] for item in embedding_data]
            all_embeddings.extend(batch_embeddings)

        except httpx.HTTPStatusError as e:
            logger.error(
                "OpenAI embedding API returned HTTP %s: %s",
                e.response.status_code,
                e.response.text[:500],
            )
            return []
        except httpx.RequestError as e:
            logger.error("OpenAI embedding API request failed: %s", e)
            return []
        except (KeyError, IndexError) as e:
            logger.error("Unexpected embedding API response format: %s", e)
            return []

    logger.info("Generated %d embeddings across %d chunks", len(all_embeddings), len(chunks))
    return all_embeddings


async def store_embeddings(
    research_cache_id: str,
    chunks: list[str],
    embeddings: list[list[float]],
    source_url: str | None,
    supabase,
) -> int:
    """Persist text chunks and their embeddings to Supabase.

    Creates entries in both research_chunks and research_embeddings tables,
    and updates the embedding_count on the research_cache row.

    Args:
        research_cache_id: UUID of the parent research_cache entry.
        chunks: List of text chunks.
        embeddings: Corresponding embedding vectors.
        source_url: URL the chunks were extracted from.
        supabase: Supabase client.

    Returns:
        Number of embeddings stored.
    """
    if len(chunks) != len(embeddings):
        logger.error(
            "Mismatch: %d chunks but %d embeddings",
            len(chunks), len(embeddings),
        )
        return 0

    stored = 0

    for i, (chunk_text_val, embedding) in enumerate(zip(chunks, embeddings)):
        chunk_id = str(uuid4())
        embedding_id = str(uuid4())

        try:
            # Insert the chunk
            supabase.table("research_chunks").insert({
                "id": chunk_id,
                "research_cache_id": research_cache_id,
                "source_url": source_url,
                "chunk_index": i,
                "chunk_text": chunk_text_val,
            }).execute()

            # Insert the embedding
            # pgvector expects the embedding as a string representation of a list
            supabase.table("research_embeddings").insert({
                "id": embedding_id,
                "chunk_id": chunk_id,
                "research_cache_id": research_cache_id,
                "embedding": _format_vector(embedding),
                "metadata": {
                    "source_url": source_url,
                    "chunk_index": i,
                    "model": EMBEDDING_MODEL,
                },
            }).execute()

            stored += 1

        except Exception as e:
            logger.error(
                "Failed to store chunk %d for cache %s: %s",
                i, research_cache_id, e,
            )
            continue

    # Update embedding_count on research_cache
    try:
        supabase.table("research_cache").update({
            "embedding_count": stored,
        }).eq("id", research_cache_id).execute()
    except Exception as e:
        logger.warning("Failed to update embedding_count on research_cache: %s", e)

    logger.info("Stored %d/%d embeddings for cache %s", stored, len(chunks), research_cache_id)
    return stored


async def search_similar(
    query_embedding: list[float],
    supabase,
    limit: int = 5,
) -> list[SimilarResult]:
    """Find similar research chunks using pgvector cosine similarity.

    Uses a Supabase RPC call to the pgvector <=> operator for HNSW-indexed
    approximate nearest neighbor search.

    Args:
        query_embedding: The query vector (1536 dimensions).
        supabase: Supabase client.
        limit: Maximum number of results to return.

    Returns:
        List of SimilarResult objects ordered by similarity (most similar first).
    """
    try:
        # Call a Supabase RPC function for vector similarity search.
        # This relies on a database function; if not available, fall back to
        # a raw query via the PostgREST RPC endpoint.
        result = supabase.rpc("match_research_embeddings", {
            "query_embedding": _format_vector(query_embedding),
            "match_count": limit,
        }).execute()

        if not result.data:
            return []

        similar: list[SimilarResult] = []
        for row in result.data:
            similar.append(SimilarResult(
                chunk_id=row.get("chunk_id", ""),
                research_cache_id=row.get("research_cache_id"),
                source_url=row.get("source_url"),
                chunk_text=row.get("chunk_text", ""),
                similarity=float(row.get("similarity", 0.0)),
                metadata=row.get("metadata"),
            ))

        logger.info("Found %d similar chunks (top similarity: %.3f)",
                     len(similar),
                     similar[0].similarity if similar else 0.0)
        return similar

    except Exception as e:
        logger.warning("Vector similarity search failed: %s", e)
        return []


def _format_vector(embedding: list[float]) -> str:
    """Format an embedding vector as a pgvector-compatible string.

    pgvector expects vectors in the format '[0.1,0.2,0.3,...]'.
    """
    return "[" + ",".join(f"{v:.8f}" for v in embedding) + "]"
