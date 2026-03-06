export interface ResearchRequest {
  query: string;
}

export interface Source {
  url: string;
  title: string;
  snippet?: string;
}

export interface ResearchResponse {
  run_id: string;
  status: string;
  summary?: string;
  sources?: Source[];
  past_research_count?: number;
}

export interface ResearchResult {
  run_id: string;
  status: string;
  query: string;
  summary: string;
  sources: Source[];
  past_research_count: number;
  confidence?: "high" | "medium" | "low";
  caveats?: string[];
  created_at: string;
}
