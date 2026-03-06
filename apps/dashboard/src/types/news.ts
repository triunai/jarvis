export interface NewsItem {
  id: string;
  title: string;
  source_name: string;
  published_at: string;
  snippet: string | null;
  url: string | null;
  entities: NewsEntity[] | null;
}

export interface NewsEntity {
  name: string;
  type: "country" | "company" | "person" | "commodity" | "other";
}
