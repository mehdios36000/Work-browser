export type TabStatus = "awake" | "sleeping";
export type OverlayPanel = "none" | "settings" | "bitwarden" | "palette";

export interface Workspace {
  id: string;
  name: string;
  color: string;
  active_tab_id: string | null;
  isolated_profile: boolean;
}

export interface BookmarkItem {
  id: string;
  title: string;
  url: string;
  folder: string;
  created_at_ms: number;
}

export interface ChromeProfileInfo {
  dir_name: string;
  name: string;
  user_name: string;
  has_bookmarks: boolean;
  has_history: boolean;
  has_preferences: boolean;
}

export interface MappedExtension {
  id: string;
  name: string;
  mapped_to: string;
}

export interface ChromeImportSummary {
  profile_name: string;
  bookmarks_added: number;
  history_added: number;
  zooms_added: number;
  quick_links_added: number;
  search_engine_set: string | null;
  mapped_extensions: MappedExtension[];
  created_workspace_name: string | null;
}

export interface ClosedTab {
  url: string;
  title: string;
  workspace_id: string;
  closed_at_ms: number;
}

export interface HistoryEntry {
  url: string;
  title: string;
  visit_count: number;
  last_visited_ms: number;
}

export interface FindResultsPayload {
  current: number;
  total: number;
}

export interface DownloadItem {
  id: number;
  filename: string;
  url: string;
  path: string;
  status: "downloading" | "completed" | "failed" | string;
  size_bytes: number | null;
  started_at_ms: number;
}

export interface PendingExternalProtocol {
  id: number;
  url: string;
  scheme: string;
  source_tab_id: string;
}

export interface StatsTickPayload {
  stats: MemoryStats;
  focus: FocusSnapshot;
}

export interface UpdateCheckResult {
  current_version: string;
  latest_version: string;
  update_available: boolean;
  release_url: string;
}

export interface FocusSnapshot {
  active: boolean;
  duration_mins: number;
  remaining_secs: number;
  ends_at_ms: number;
}

export interface UserSnippet {
  filename: string;
  domain: string;
  kind: "css" | "js" | string;
  code: string;
}

export interface TabInfo {
  id: string;
  url: string;
  title: string;
  status: TabStatus;
  pinned: boolean;
  loading: boolean;
  playing_audio: boolean;
  muted: boolean;
  workspace_id: string;
  zoom: number;
  private: boolean;
  reader_mode: boolean;
  yt_lite_mode: boolean;
  playback_rate: number;
  keep_awake: boolean;
  scroll_y: number;
  last_active_ms: number;
}

export interface QuickLink {
  title: string;
  url: string;
  accent: string;
}

export interface BrowserSettings {
  max_awake_tabs: number;
  idle_sleep_minutes: number;
  strict_popup_blocker: boolean;
  adblock_enabled: boolean;
  adblock_paused_domains: string[];
  youtube_adblock_enabled: boolean;
  sponsorblock_enabled: boolean;
  hide_youtube_shorts: boolean;
  yt_hide_home_feed: boolean;
  yt_hide_comments: boolean;
  yt_hide_sidebar: boolean;
  video_memory_saver: boolean;
  video_max_quality: string;
  video_block_60fps: boolean;
  strip_tracking_params: boolean;
  auto_reject_cookies: boolean;
  dark_mode_domains: string[];
  focus_blocked_domains: string[];
  low_ram_sleep_mb: number;
  bitwarden_url: string;
  show_bookmarks_bar: boolean;
  keyboard_hints_enabled: boolean;
  background_tabs_open_sleeping: boolean;
  sleep_on_startup: boolean;
  search_engine: string;
  keep_awake_domains: string[];
  quick_links: QuickLink[];
}

export interface BlockedPopup {
  id: number;
  url: string;
  host: string;
  source_tab_id: string;
}

export interface MemoryStats {
  awake_tabs: number;
  sleeping_tabs: number;
  total_tabs: number;
  max_awake_tabs: number;
  app_rss_mb: number;
  system_free_mb: number | null;
  low_ram_active: boolean;
  total_slept_count: number;
  blocked_popups_count: number;
  stripped_trackers_count: number;
}

export interface BrowserSnapshot {
  tabs: TabInfo[];
  active_tab_id: string | null;
  workspaces: Workspace[];
  active_workspace_id: string;
  split_tab_id: string | null;
  split_ratio: number;
  find_bar_open: boolean;
  bookmarks_bar_open: boolean;
  peek_url: string | null;
  peek_title: string | null;
  downloads: DownloadItem[];
  focus: FocusSnapshot;
  focus_blocked_notice: string | null;
  closed_tabs: ClosedTab[];
  settings: BrowserSettings;
  overlay_open: boolean;
  overlay_panel: OverlayPanel;
  bitwarden_drawer_open: boolean;
  bitwarden_drawer_wide: boolean;
  bitwarden_vault_awake: boolean;
  google_signed_in: boolean;
  last_blocked_popup: BlockedPopup | null;
  pending_external_protocol: PendingExternalProtocol | null;
  stats: MemoryStats;
}

export interface BwStatus {
  cli_installed: boolean;
  cli_path: string | null;
  status: "missing" | "unauthenticated" | "locked" | "unlocked" | string;
  user_email: string | null;
  server_url: string | null;
  touch_id_available: boolean;
  touch_id_saved: boolean;
}

export interface BwLoginItem {
  id: string;
  name: string;
  username: string;
  has_password: boolean;
  has_totp: boolean;
  uris: string[];
}
