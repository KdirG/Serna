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

export type SearchEngineId = 'duckduckgo' | 'google' | 'brave' | 'startpage' | 'bing';

export interface SearchEngineOption {
  id: SearchEngineId;
  name: string;
  domain: string;
}

export const SEARCH_ENGINES: readonly SearchEngineOption[] = [
  { id: 'duckduckgo', name: 'DuckDuckGo', domain: 'duckduckgo.com' },
  { id: 'google', name: 'Google', domain: 'google.com' },
  { id: 'brave', name: 'Brave', domain: 'search.brave.com' },
  { id: 'startpage', name: 'Startpage', domain: 'startpage.com' },
  { id: 'bing', name: 'Bing', domain: 'bing.com' }
] as const;

export interface UpdateInfo {
  current_version: string;
  latest_version: string;
  update_available: boolean;
  release_url: string;
  download_url: string | null;
  asset_name: string | null;
  release_notes: string;
}

export type WallpaperMode = 'default' | 'none' | 'custom';

export interface WallpaperConfig {
  mode: WallpaperMode;
  custom_data_url: string | null;
}
