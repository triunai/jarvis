import { useEffect, useState, useCallback } from "react";
import { supabase } from "../lib/supabase";
import type { NewsItem, NewsEntity } from "../types/news";

function relativeTime(iso: string): string {
  const diff = Date.now() - new Date(iso).getTime();
  const mins = Math.floor(diff / 60_000);
  if (mins < 1) return "just now";
  if (mins < 60) return `${mins}m ago`;
  const hrs = Math.floor(mins / 60);
  if (hrs < 24) return `${hrs}h ago`;
  const days = Math.floor(hrs / 24);
  return `${days}d ago`;
}

function entityPillClass(type: NewsEntity["type"]): string {
  switch (type) {
    case "country": return "bg-blue-900/40 text-blue-400 border border-blue-800";
    case "company": return "bg-emerald-900/40 text-emerald-400 border border-emerald-800";
    case "person": return "bg-purple-900/40 text-purple-400 border border-purple-800";
    case "commodity": return "bg-amber-900/40 text-amber-400 border border-amber-800";
    default: return "bg-zinc-800 text-zinc-400 border border-zinc-700";
  }
}

function NewsCard({
  item,
  onResearch,
}: {
  item: NewsItem;
  onResearch: (query: string) => void;
}) {
  return (
    <div className="p-3 bg-zinc-900 rounded-lg border border-zinc-800 hover:border-zinc-700 transition-colors group">
      {/* Title row */}
      <div className="flex items-start justify-between gap-2">
        <div className="flex-1 min-w-0">
          <button
            onClick={() => onResearch(item.title)}
            className="text-sm font-medium text-zinc-200 group-hover:text-white text-left leading-snug hover:text-blue-300 transition-colors"
            title="Click to research this story"
          >
            {item.title}
          </button>
        </div>
      </div>

      {/* Meta row */}
      <div className="flex items-center gap-2 mt-1.5 text-xs text-zinc-600">
        <span className="font-medium text-zinc-500">{item.source_name}</span>
        <span>·</span>
        <span>{relativeTime(item.published_at)}</span>
        {item.url && (
          <>
            <span>·</span>
            <a
              href={item.url}
              target="_blank"
              rel="noopener noreferrer"
              className="text-blue-500 hover:text-blue-400"
              onClick={(e) => e.stopPropagation()}
            >
              Read
            </a>
          </>
        )}
      </div>

      {/* Snippet */}
      {item.snippet && (
        <p className="text-xs text-zinc-500 mt-1.5 line-clamp-2 leading-relaxed">
          {item.snippet}
        </p>
      )}

      {/* Entity pills */}
      {item.entities && item.entities.length > 0 && (
        <div className="flex flex-wrap gap-1 mt-2">
          {item.entities.slice(0, 5).map((entity, i) => (
            <span
              key={i}
              className={`text-xs px-1.5 py-0.5 rounded-full ${entityPillClass(entity.type)}`}
            >
              {entity.name}
            </span>
          ))}
        </div>
      )}
    </div>
  );
}

const ALL_FILTER = "__all__";

export function NewsFeed({ onResearch }: { onResearch: (query: string) => void }) {
  const [items, setItems] = useState<NewsItem[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [filterEntity, setFilterEntity] = useState<string>(ALL_FILTER);
  const [filterSource, setFilterSource] = useState<string>(ALL_FILTER);

  const fetchItems = useCallback(() => {
    setError(null);
    supabase
      .from("news_items")
      .select("id, title, source_name, published_at, snippet, url, entities")
      .order("published_at", { ascending: false })
      .limit(50)
      .then(({ data, error: err }) => {
        if (err) {
          setError(err.message);
        } else {
          setItems((data ?? []) as NewsItem[]);
        }
        setLoading(false);
      });
  }, []);

  // Initial load
  useEffect(() => {
    fetchItems();
  }, [fetchItems]);

  // Realtime subscription
  useEffect(() => {
    const channel = supabase
      .channel("news_items_feed")
      .on(
        "postgres_changes",
        { event: "INSERT", schema: "public", table: "news_items" },
        (payload) => {
          setItems((prev) => [payload.new as NewsItem, ...prev.slice(0, 49)]);
        }
      )
      .subscribe();

    return () => {
      void supabase.removeChannel(channel);
    };
  }, []);

  // Derive unique sources and entity names for filters
  const sources = Array.from(new Set(items.map((i) => i.source_name))).sort();
  const entityNames = Array.from(
    new Set(
      items.flatMap((i) => (i.entities ?? []).map((e) => e.name))
    )
  ).sort();

  const filtered = items.filter((item) => {
    const sourceOk = filterSource === ALL_FILTER || item.source_name === filterSource;
    const entityOk =
      filterEntity === ALL_FILTER ||
      (item.entities ?? []).some((e) => e.name === filterEntity);
    return sourceOk && entityOk;
  });

  return (
    <div className="flex flex-col gap-3 h-full">
      {/* Header + filters */}
      <div className="flex flex-col gap-2">
        <div className="flex items-center justify-between">
          <h2 className="text-xs font-semibold text-zinc-400 uppercase tracking-wider">
            News Feed
          </h2>
          {items.length > 0 && (
            <span className="text-xs text-zinc-600">{filtered.length} items</span>
          )}
        </div>

        {/* Filters */}
        {items.length > 0 && (
          <div className="flex gap-2">
            <select
              value={filterSource}
              onChange={(e) => setFilterSource(e.target.value)}
              className="flex-1 bg-zinc-800 text-zinc-300 text-xs rounded-md px-2 py-1 border border-zinc-700 focus:outline-none focus:ring-1 focus:ring-blue-500"
            >
              <option value={ALL_FILTER}>All sources</option>
              {sources.map((s) => (
                <option key={s} value={s}>{s}</option>
              ))}
            </select>
            <select
              value={filterEntity}
              onChange={(e) => setFilterEntity(e.target.value)}
              className="flex-1 bg-zinc-800 text-zinc-300 text-xs rounded-md px-2 py-1 border border-zinc-700 focus:outline-none focus:ring-1 focus:ring-blue-500"
            >
              <option value={ALL_FILTER}>All entities</option>
              {entityNames.map((n) => (
                <option key={n} value={n}>{n}</option>
              ))}
            </select>
          </div>
        )}
      </div>

      {/* Content */}
      <div className="flex-1 overflow-y-auto flex flex-col gap-2 min-h-0">
        {loading && (
          <div className="flex items-center justify-center py-8 text-zinc-500 text-sm">
            Loading news...
          </div>
        )}
        {error && (
          <div className="p-3 bg-red-900/20 border border-red-800 rounded-lg text-red-400 text-xs">
            {error}
          </div>
        )}
        {!loading && !error && filtered.length === 0 && (
          <div className="flex flex-col items-center justify-center py-8 text-zinc-600 gap-2">
            <svg xmlns="http://www.w3.org/2000/svg" width="28" height="28" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round">
              <path d="M4 22h16a2 2 0 0 0 2-2V4a2 2 0 0 0-2-2H8a2 2 0 0 0-2 2v16a2 2 0 0 1-2 2Zm0 0a2 2 0 0 1-2-2v-9c0-1.1.9-2 2-2h2" />
              <path d="M18 14h-8" />
              <path d="M15 18h-5" />
              <path d="M10 6h8v4h-8V6Z" />
            </svg>
            <p className="text-sm">
              {filterSource !== ALL_FILTER || filterEntity !== ALL_FILTER
                ? "No items match filters"
                : "No news items yet"}
            </p>
          </div>
        )}
        {!loading &&
          filtered.map((item) => (
            <NewsCard key={item.id} item={item} onResearch={onResearch} />
          ))}
      </div>
    </div>
  );
}
