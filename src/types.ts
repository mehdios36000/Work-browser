export type TabStatus = "awake" | "sleeping";
export type OverlayPanel = "none" | "settings" | "bitwarden" | "palette" | "stats";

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

export interface ProcessMetrics {
  pid: number;
  phys_footprint_mb: number;
  rss_mb: number;
  wired_mb: number;
  threads: number;
  cpu_time_secs: number;
  pageins: number;
  disk_read_mb: number;
  disk_write_mb: number;
}

export interface SystemMemoryBreakdown {
  total_ram_mb: number;
  available_mb: number;
  active_mb: number;
  wired_mb: number;
  compressed_mb: number;
  pageouts: number;
  swapins: number;
  swapouts: number;
  pressure_level: number | null;
}

export interface TabNerdStat {
  id: string;
  title: string;
  url: string;
  host: string;
  workspace_id: string;
  workspace_name: string;
  status: TabStatus | string;
  is_active: boolean;
  is_split: boolean;
  pinned: boolean;
  keep_awake: boolean;
  playing_audio: boolean;
  muted: boolean;
  private: boolean;
  reader_mode: boolean;
  yt_lite_mode: boolean;
  zoom: number;
  idle_secs: number;
  interaction_state_kb: number;
  web_pid: number | null;
  shared_pid: boolean;
  process: ProcessMetrics | null;
}

export interface SpecialWebviewStat {
  label: string;
  kind: string;
  status: string;
  detail: string;
  pid: number | null;
  process: ProcessMetrics | null;
}

export interface WorkspaceNerdStat {
  id: string;
  name: string;
  isolated_profile: boolean;
  total_tabs: number;
  awake_tabs: number;
  sleeping_tabs: number;
}

export interface CacheStats {
  interaction_state_count: number;
  interaction_state_kb: number;
  history_entries: number;
  history_max: number;
  history_disk_kb: number;
  bookmarks_count: number;
  bookmarks_max: number;
  bookmarks_disk_kb: number;
  sponsorblock_videos: number;
  sponsorblock_segments: number;
  userscripts_count: number;
  userscripts_kb: number;
  closed_tabs_count: number;
  domain_zooms_count: number;
}

export interface SessionCounters {
  total_slept_count: number;
  blocked_popups_count: number;
  stripped_trackers_count: number;
  low_ram_active: boolean;
  low_ram_threshold_mb: number;
  max_awake_tabs: number;
  idle_sleep_minutes: number;
  window_focused: boolean;
  adblock_enabled: boolean;
  youtube_adblock_enabled: boolean;
  sponsorblock_enabled: boolean;
  video_memory_saver: boolean;
  video_max_quality: string;
  video_block_60fps: boolean;
  background_tabs_open_sleeping: boolean;
  sleep_on_startup: boolean;
}

export interface OptimizationTip {
  severity: "high" | "medium" | "info" | string;
  title: string;
  detail: string;
  action_id: string | null;
  action_label: string | null;
}

export interface NerdStatsReport {
  timestamp_ms: number;
  uptime_secs: number;
  app_version: string;
  host_process: ProcessMetrics;
  total_browser_footprint_mb: number;
  total_browser_rss_mb: number;
  unique_web_process_count: number;
  system_memory: SystemMemoryBreakdown | null;
  tabs: TabNerdStat[];
  special_webviews: SpecialWebviewStat[];
  workspaces: WorkspaceNerdStat[];
  caches: CacheStats;
  session: SessionCounters;
  recommendations: OptimizationTip[];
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
