import { useState, useCallback } from "react";
import type { ResearchResult, Source } from "../types/research";

const AGENT_URL = import.meta.env.VITE_AGENT_URL || "http://localhost:3003";
const POLL_INTERVAL_MS = 2000;
const POLL_MAX_ATTEMPTS = 30;

function confidenceBadgeClass(confidence?: string): string {
  if (confidence === "high") return "bg-emerald-900/40 text-emerald-400 border border-emerald-800";
  if (confidence === "medium") return "bg-amber-900/40 text-amber-400 border border-amber-800";
  return "bg-red-900/40 text-red-400 border border-red-800";
}

function SourceCard({ source }: { source: Source }) {
  return (
    <a
      href={source.url}
      target="_blank"
      rel="noopener noreferrer"
      className="block p-3 bg-zinc-800 rounded-lg border border-zinc-700 hover:bg-zinc-700 hover:border-zinc-600 transition-colors group"
    >
      <p className="text-sm font-medium text-blue-400 group-hover:text-blue-300 truncate">
        {source.title || source.url}
      </p>
      {source.snippet && (
        <p className="text-xs text-zinc-400 mt-1 line-clamp-2">{source.snippet}</p>
      )}
      <p className="text-xs text-zinc-600 mt-1 truncate">{source.url}</p>
    </a>
  );
}

function LoadingSpinner() {
  return (
    <div className="flex flex-col items-center justify-center gap-3 py-12 text-zinc-400">
      <div className="w-8 h-8 border-2 border-zinc-600 border-t-blue-500 rounded-full animate-spin" />
      <span className="text-sm">Researching...</span>
    </div>
  );
}

export function ResearchPanel({ onSendQuery }: { onSendQuery?: (query: string) => void }) {
  const [query, setQuery] = useState("");
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [result, setResult] = useState<ResearchResult | null>(null);
  const [caveatsOpen, setCaveatsOpen] = useState(false);

  const pollResult = useCallback(async (runId: string): Promise<ResearchResult> => {
    let attempts = 0;
    while (attempts < POLL_MAX_ATTEMPTS) {
      await new Promise((resolve) => setTimeout(resolve, POLL_INTERVAL_MS));
      const res = await fetch(`${AGENT_URL}/research/${runId}`);
      if (!res.ok) throw new Error(`Poll failed: ${res.statusText}`);
      const data = await res.json() as ResearchResult;
      if (data.status === "completed" || data.status === "failed") {
        return data;
      }
      attempts++;
    }
    throw new Error("Research timed out after 60 seconds");
  }, []);

  const handleResearch = useCallback(async () => {
    const trimmed = query.trim();
    if (!trimmed || loading) return;

    setLoading(true);
    setError(null);
    setResult(null);
    setCaveatsOpen(false);

    try {
      const res = await fetch(`${AGENT_URL}/research/query`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ query: trimmed }),
      });
      if (!res.ok) throw new Error(await res.text());

      const initial = await res.json() as { run_id: string; status: string };
      const final = await pollResult(initial.run_id);

      if (final.status === "failed") {
        throw new Error("Research failed — agent returned error status");
      }
      setResult(final);
    } catch (e) {
      setError(e instanceof Error ? e.message : "Research failed");
    } finally {
      setLoading(false);
    }
  }, [query, loading, pollResult]);

  const handleKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (e.key === "Enter") void handleResearch();
  };

  const handleDepthResearch = (text: string) => {
    setQuery(text);
    if (onSendQuery) onSendQuery(text);
  };

  return (
    <div className="flex flex-col gap-4">
      {/* Search input */}
      <div className="flex gap-2">
        <input
          type="text"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={handleKeyDown}
          placeholder="Enter a research query..."
          className="flex-1 bg-zinc-800 text-white rounded-lg px-4 py-2 text-sm placeholder-zinc-500 focus:outline-none focus:ring-1 focus:ring-blue-500 border border-zinc-700"
          disabled={loading}
        />
        <button
          onClick={() => void handleResearch()}
          disabled={!query.trim() || loading}
          className="bg-blue-600 hover:bg-blue-500 disabled:opacity-50 disabled:cursor-not-allowed text-white px-4 py-2 rounded-lg text-sm font-medium transition-colors whitespace-nowrap"
        >
          Research
        </button>
      </div>

      {/* Loading */}
      {loading && <LoadingSpinner />}

      {/* Error */}
      {error && (
        <div className="p-4 bg-red-900/20 border border-red-800 rounded-lg text-red-400 text-sm">
          {error}
        </div>
      )}

      {/* Results */}
      {result && !loading && (
        <div className="flex flex-col gap-4">
          {/* Header: attribution + confidence */}
          <div className="flex items-start justify-between gap-3">
            <p className="text-xs text-zinc-500">
              Based on{" "}
              <span className="text-zinc-300 font-medium">{result.sources.length} sources</span>
              {result.past_research_count > 0 && (
                <>
                  {" + "}
                  <span className="text-zinc-300 font-medium">{result.past_research_count} past research</span>
                  {" items"}
                </>
              )}
            </p>
            {result.confidence && (
              <span className={`text-xs px-2 py-0.5 rounded-full font-medium whitespace-nowrap ${confidenceBadgeClass(result.confidence)}`}>
                {result.confidence} confidence
              </span>
            )}
          </div>

          {/* Summary */}
          <div className="p-4 bg-zinc-900 rounded-lg border border-zinc-800">
            <h3 className="text-xs font-semibold text-zinc-500 uppercase tracking-wider mb-2">Summary</h3>
            <p className="text-sm text-zinc-200 whitespace-pre-wrap leading-relaxed">{result.summary}</p>
          </div>

          {/* Caveats */}
          {result.caveats && result.caveats.length > 0 && (
            <div className="bg-zinc-900 rounded-lg border border-zinc-800 overflow-hidden">
              <button
                onClick={() => setCaveatsOpen((v) => !v)}
                className="w-full flex items-center justify-between px-4 py-2 text-xs font-semibold text-zinc-500 uppercase tracking-wider hover:bg-zinc-800 transition-colors"
              >
                <span>Caveats ({result.caveats.length})</span>
                <svg
                  xmlns="http://www.w3.org/2000/svg"
                  width="14"
                  height="14"
                  viewBox="0 0 24 24"
                  fill="none"
                  stroke="currentColor"
                  strokeWidth="2"
                  strokeLinecap="round"
                  strokeLinejoin="round"
                  className={`transition-transform ${caveatsOpen ? "rotate-180" : ""}`}
                >
                  <path d="m6 9 6 6 6-6" />
                </svg>
              </button>
              {caveatsOpen && (
                <ul className="px-4 pb-3 flex flex-col gap-1">
                  {result.caveats.map((caveat, i) => (
                    <li key={i} className="text-xs text-amber-400 flex items-start gap-2">
                      <span className="mt-0.5 shrink-0">•</span>
                      <span>{caveat}</span>
                    </li>
                  ))}
                </ul>
              )}
            </div>
          )}

          {/* Sources */}
          {result.sources.length > 0 && (
            <div>
              <h3 className="text-xs font-semibold text-zinc-500 uppercase tracking-wider mb-2">Sources</h3>
              <div className="flex flex-col gap-2">
                {result.sources.map((source, i) => (
                  <SourceCard key={i} source={source} />
                ))}
              </div>
            </div>
          )}

          {/* Depth research prompt */}
          <p className="text-xs text-zinc-600">
            Click a news item in the feed to start depth research, or{" "}
            <button
              className="text-blue-500 hover:text-blue-400 underline"
              onClick={() => handleDepthResearch(`Expand on: ${result.query}`)}
            >
              expand this result
            </button>
          </p>
        </div>
      )}

      {/* Empty state */}
      {!loading && !error && !result && (
        <div className="flex flex-col items-center justify-center py-12 text-zinc-600 gap-2">
          <svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round">
            <circle cx="11" cy="11" r="8" />
            <path d="m21 21-4.3-4.3" />
          </svg>
          <p className="text-sm">Enter a query to start deep research</p>
          <p className="text-xs">Powered by Do Agent + web search</p>
        </div>
      )}
    </div>
  );
}
