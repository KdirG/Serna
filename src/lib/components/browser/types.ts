export interface TabInfo {
  id: string;
  title: string;
  url: string;
  favicon: string | null;
  active: boolean;
  sleeping: boolean;
}

export interface DetectedStream {
  tab_id: string;
  url: string;
  kind: string;
  referer: string;
  cookie: string;
  page_title: string;
}

export interface DownloadProgress {
  id: string;
  url: string;
  title: string;
  format: string;
  quality: string;
  progress: number;
  status:
    | 'queued'
    | 'starting'
    | 'downloading'
    | 'processing'
    | 'paused'
    | 'completed'
    | 'cancelled'
    | 'error';
  message: string;
  output_dir: string;
  file_path: string | null;
}

export interface DaemonStatus {
  dpi_enabled: boolean;
  adblock_enabled: boolean;
  blocked_domains_count?: number;
  allowed_domains?: string[];
  doh_provider?: string;
  dpi_learned_hosts?: number;
}

export interface HistoryStatus {
  enabled: boolean;
  mcp_access_enabled: boolean;
  locked: boolean;
  retention_days: number;
  excluded_domains: string[];
  indexed_count: number;
}

export interface HistorySearchHit {
  url: string;
  domain: string;
  title: string;
  snippet: string;
  visited_at: number;
}

export interface Bookmark {
  url: string;
  title: string;
  created_at: number;
}

export const QUALITY_OPTIONS = ['best', '1080p', '720p', '480p', '360p'] as const;
export type QualityOption = (typeof QUALITY_OPTIONS)[number];
