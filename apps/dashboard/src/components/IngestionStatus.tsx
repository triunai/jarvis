import { useEffect, useState } from "react";
import { supabase } from "../lib/supabase";
import type { IngestionLogEntry } from "../types";

export function IngestionStatus() {
  const [logs, setLogs] = useState<IngestionLogEntry[]>([]);

  useEffect(() => {
    supabase
      .from("ingestion_log")
      .select("id, source, fetched_at, records_written, duration_ms, error")
      .order("fetched_at", { ascending: false })
      .limit(5)
      .then(({ data }) => setLogs(data ?? []));
  }, []);

  return (
    <div className="flex items-center gap-3 text-xs">
      <span className="text-zinc-500">Feed status:</span>
      {logs.length === 0 ? (
        <span className="text-zinc-600">No ingestion data yet</span>
      ) : (
        logs.slice(0, 3).map((log) => (
          <span
            key={log.id}
            className={`px-2 py-0.5 rounded ${
              log.error
                ? "bg-red-900/30 text-red-400"
                : "bg-green-900/30 text-green-400"
            }`}
          >
            {log.source} {log.error ? "\u2717" : "\u2713"}
          </span>
        ))
      )}
    </div>
  );
}
