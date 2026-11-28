export interface ModelStatus {
  state: "idle" | "starting" | "loading" | "ready" | "error";
  message: string;
  detail?: string | null;
}

export interface IndexProgress {
  running: boolean;
  phase: "idle" | "scanning" | "indexing" | "done" | "cancelled" | "error" | string;
  message: string;
  found: number;
  total: number;
  indexed: number;
  skipped: number;
  errors: number;
  chunks: number;
  current: string;
  lastError: string;
  elapsedMs: number;
}

export interface IndexStats {
  files: number;
  chunks: number;
  vectorBytes: number;
  updatedAt: number | null;
}

export interface AppState {
  folders: string[];
  index: IndexStats;
  model: ModelStatus;
  indexing: IndexProgress;
  version: string;
  dataDir: string;
  folderPicking: boolean;
}

export interface SearchResult {
  path: string;
  name: string;
  ext: string;
  dir: string;
  category: string;
  score: number;
  semantic: number;
  lexical: number;
  snippet: string;
}

export interface SearchResponse {
  results: SearchResult[];
  mode: "hybrid" | "semantic" | "lexical" | "filter" | "empty" | string;
  tookMs: number;
}

export interface StartIndexResult {
  started: boolean;
  reason: "already-running" | "no-folders" | null;
  queued: boolean;
  state: IndexProgress;
}
