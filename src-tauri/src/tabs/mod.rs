pub mod extras;
pub mod layout;
pub mod split_peek;
pub mod workspaces;

pub use extras::*;
pub use layout::*;
pub use split_peek::*;
pub use workspaces::*;

use crate::adblock::{
    apply_content_blockers, build_find_in_page_js, build_media_control_js, build_playback_rate_js,
    build_restore_scroll_js, capture_webview_interaction_state, dark_mode_toggle_js,
    eval_webview_js_string, harden_external_auth_window, harden_external_tab_webview,
    navigate_webview_with_referer, open_webview_devtools, query_webview_playing_audio,
    refresh_google_session_status,
    restore_webview_interaction_state, set_focus_content_blocker, set_webview_media_suspended,
    set_webview_muted, set_webview_page_zoom, sync_content_blockers_to_all_tabs,
    video_memory_saver_js, youtube_clean_toggle_js, youtube_lite_mode_js, CLEAN_WEBVIEW_ENV_JS, PEEK_LINK_CLICK_JS,
    PIP_TOGGLE_JS, READER_MODE_TOGGLE_JS, TAB_PAGE_STATE_JS, YOUTUBE_ADBLOCK_JS,
    YOUTUBE_SPONSORBLOCK_JS,
};
use crate::bookmarks::BookmarkState;
use crate::focus::{is_domain_focus_blocked, FocusSnapshot};
use crate::hints::{link_hints_config_js, LINK_HINTS_JS, TOGGLE_LINK_HINTS_JS};
use crate::history::HistoryState;
use crate::memory::{
    is_under_memory_pressure, read_app_rss_mb, read_system_memory_breakdown, MemoryStats,
};
use crate::persistence::{
    default_workspaces, load_state, save_state, workspace_data_store_id, BrowserSettings,
    ClosedTab, PersistedState, QuickLink, TabInfo, TabStatus, Workspace, DEFAULT_WORKSPACE_ID,
};
use crate::popup_guard::{evaluate_popup, BlockedPopup, PopupDecision};
use crate::privacy::{strip_tracking_params, COOKIE_AUTO_REJECT_JS};
use crate::sponsorblock::{is_youtube_embed_url, sync_tab_sponsorblock};
use crate::userscripts::UserscriptState;
use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::webview::{DownloadEvent, NewWindowResponse};
use tauri::{
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, WebviewBuilder, WebviewUrl,
    WebviewWindowBuilder, WindowEvent,
};
use url::Url;

pub const MAIN_WINDOW_LABEL: &str = "main";
pub const CHROME_WEBVIEW_LABEL: &str = "chrome";
pub const BITWARDEN_WEBVIEW_LABEL: &str = "bitwarden-vault";
pub const PEEK_WEBVIEW_LABEL: &str = "peek-preview";
pub const STATS_WINDOW_LABEL: &str = "nerd-stats";
pub const CHROME_HEIGHT: f64 = 78.0;
pub const SECONDARY_CHROME_HEIGHT: f64 = 44.0;
pub const BOOKMARKS_BAR_HEIGHT: f64 = 28.0;
pub const SUBBAR_HEIGHT: f64 = 36.0;
pub const SPLIT_DIVIDER_W: f64 = 6.0;
pub const NEWTAB_URL: &str = "about:newtab";

pub(crate) const MAX_CLOSED_TABS: usize = 30;
pub(crate) const ZOOM_LEVELS: &[f64] = &[
    0.5, 0.67, 0.75, 0.8, 0.9, 1.0, 1.1, 1.25, 1.33, 1.5, 1.75, 2.0, 2.5, 3.0,
];
pub(crate) const SPEED_LEVELS: &[f64] = &[0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0];

pub(crate) const SAFARI_USER_AGENT: &str =
    "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.3 Safari/605.1.15";

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[derive(Debug, Clone, Serialize)]
pub struct DownloadItem {
    pub id: u64,
    pub filename: String,
    pub url: String,
    pub path: String,
    pub status: String, // "downloading" | "completed" | "failed"
    pub size_bytes: Option<u64>,
    pub started_at_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct PendingExternalProtocol {
    pub id: u64,
    pub url: String,
    pub scheme: String,
    pub source_tab_id: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct StatsTickPayload {
    pub stats: MemoryStats,
    pub focus: FocusSnapshot,
}

#[derive(Debug, Clone, Serialize)]
pub struct SecondaryWindowState {
    pub url: String,
    pub title: String,
    pub loading: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct FindResultsPayload {
    pub current: usize,
    pub total: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct BrowserSnapshot {
    pub tabs: Vec<TabInfo>,
    pub active_tab_id: Option<String>,
    pub workspaces: Vec<Workspace>,
    pub active_workspace_id: String,
    pub split_tab_id: Option<String>,
    pub split_ratio: f64,
    pub find_bar_open: bool,
    pub bookmarks_bar_open: bool,
    pub peek_url: Option<String>,
    pub peek_title: Option<String>,
    pub downloads: Vec<DownloadItem>,
    pub focus: FocusSnapshot,
    pub focus_blocked_notice: Option<String>,
    pub closed_tabs: Vec<ClosedTab>,
    pub settings: BrowserSettings,
    pub overlay_open: bool,
    pub overlay_panel: String,
    pub bitwarden_drawer_open: bool,
    pub bitwarden_drawer_wide: bool,
    pub bitwarden_vault_awake: bool,
    pub google_signed_in: bool,
    pub last_blocked_popup: Option<BlockedPopup>,
    pub pending_external_protocol: Option<PendingExternalProtocol>,
    pub stats: MemoryStats,
}

pub struct BrowserInner {
    pub tabs: Vec<TabInfo>,
    pub active_tab_id: Option<String>,
    pub workspaces: Vec<Workspace>,
    pub active_workspace_id: String,
    pub next_workspace_num: u64,
    pub split_tab_id: Option<String>,
    pub split_ratio: f64,
    pub find_bar_open: bool,
    pub omnibox_suggestions_open: bool,
    pub chrome_menu_open: bool,
    pub mru_tab_ids: Vec<String>,
    pub peek_url: Option<String>,
    pub peek_title: Option<String>,
    pub downloads: Vec<DownloadItem>,
    pub next_download_id: u64,
    pub focus_active: bool,
    pub focus_ends_at_ms: u64,
    pub focus_duration_mins: u64,
    pub focus_blocked_notice: Option<String>,
    pub stripped_trackers_count: u64,
    pub closed_tabs: Vec<ClosedTab>,
    pub domain_zooms: HashMap<String, f64>,
    pub next_tab_num: u64,
    pub next_popup_id: u64,
    pub next_protocol_id: u64,
    pub next_auth_win_num: u64,
    pub settings: BrowserSettings,
    pub overlay_open: bool,
    pub overlay_panel: String, // "none" | "settings" | "bitwarden" | "palette"
    pub bitwarden_drawer_open: bool,
    pub bitwarden_drawer_wide: bool,
    pub bitwarden_vault_awake: bool,
    pub google_signed_in: bool,
    pub low_ram_active: bool,
    pub total_slept_count: u64,
    pub blocked_popups_count: u64,
    pub last_blocked_popup: Option<BlockedPopup>,
    pub pending_external_protocol: Option<PendingExternalProtocol>,
    pub tab_interaction_states: HashMap<String, Vec<u8>>,
    pub secondary_windows: HashMap<String, SecondaryWindowState>,
    pub cached_app_rss_mb: f64,
    pub cached_system_free_mb: Option<f64>,
    pub started_at_ms: u64,
}

#[derive(Clone)]
pub struct BrowserState {
    pub inner: Arc<Mutex<BrowserInner>>,
    pub window_focused: Arc<AtomicBool>,
}

impl BrowserState {
    pub fn initialize(app: &AppHandle) -> Self {
        let now = now_ms();
        let persisted = load_state(app);

        let inner = if let Some(mut saved) = persisted {
            let mut workspaces = if saved.workspaces.is_empty() {
                default_workspaces()
            } else {
                saved.workspaces
            };
            let active_ws = if workspaces.iter().any(|w| w.id == saved.active_workspace_id) {
                saved.active_workspace_id
            } else {
                workspaces[0].id.clone()
            };

            // Normalize every tab's workspace_id and zoom
            for tab in &mut saved.tabs {
                if !workspaces.iter().any(|w| w.id == tab.workspace_id) {
                    tab.workspace_id = active_ws.clone();
                }
                if !(0.25..=4.0).contains(&tab.zoom) {
                    tab.zoom = 1.0;
                }
            }

            if !saved.tabs.iter().any(|t| t.workspace_id == active_ws) {
                let id = format!("tab-{}", saved.next_tab_num.max(1));
                saved.next_tab_num = saved.next_tab_num.max(1) + 1;
                saved.tabs.push(TabInfo {
                    id: id.clone(),
                    url: NEWTAB_URL.to_string(),
                    title: "New Tab".to_string(),
                    status: TabStatus::Awake,
                    pinned: false,
                    loading: false,
                    playing_audio: false,
                    muted: false,
                    workspace_id: active_ws.clone(),
                    zoom: 1.0,
                    private: false,
                    reader_mode: false,
            yt_lite_mode: false,
                    playback_rate: 1.0,
                    keep_awake: false,
                    scroll_y: 0.0,
                    has_dirty_form: false,
                    last_active_ms: now,
                });
                saved.active_tab_id = Some(id);
            }

            let active_id = saved
                .active_tab_id
                .clone()
                .filter(|aid| {
                    saved
                        .tabs
                        .iter()
                        .any(|t| &t.id == aid && t.workspace_id == active_ws)
                })
                .or_else(|| {
                    saved
                        .tabs
                        .iter()
                        .find(|t| t.workspace_id == active_ws)
                        .map(|t| t.id.clone())
                });
            saved.active_tab_id = active_id.clone();

            if let Some(ws) = workspaces.iter_mut().find(|w| w.id == active_ws) {
                ws.active_tab_id = active_id.clone();
            }

            for tab in &mut saved.tabs {
                tab.loading = false;
                tab.playing_audio = false;
                tab.muted = false;
                tab.private = false;
                tab.reader_mode = false;
                tab.yt_lite_mode = false;
                tab.playback_rate = 1.0;
                if tab.url == NEWTAB_URL {
                    tab.status = TabStatus::Awake;
                } else if tab.workspace_id != active_ws {
                    // Tabs in background workspaces always start asleep
                    tab.status = TabStatus::Sleeping;
                } else if saved.settings.sleep_on_startup {
                    // Sleep every restored tab except the active one for instant low-RAM launch
                    if active_id.as_deref() == Some(tab.id.as_str()) {
                        tab.status = TabStatus::Awake;
                        tab.last_active_ms = now;
                    } else {
                        tab.status = TabStatus::Sleeping;
                    }
                } else {
                    tab.status = TabStatus::Awake;
                }
            }

            BrowserInner {
                tabs: saved.tabs,
                active_tab_id: saved.active_tab_id.clone(),
                workspaces,
                active_workspace_id: active_ws,
                next_workspace_num: saved.next_workspace_num.max(4),
                split_tab_id: None,
                split_ratio: 0.5,
                find_bar_open: false,
                omnibox_suggestions_open: false,
                chrome_menu_open: false,
                mru_tab_ids: saved.active_tab_id.iter().cloned().collect(),
                peek_url: None,
                peek_title: None,
                downloads: Vec::new(),
                next_download_id: 1,
                focus_active: false,
                focus_ends_at_ms: 0,
                focus_duration_mins: 25,
                focus_blocked_notice: None,
                stripped_trackers_count: 0,
                closed_tabs: saved.closed_tabs,
                domain_zooms: saved.domain_zooms,
                next_tab_num: saved.next_tab_num.max(2),
                next_popup_id: 1,
                next_protocol_id: 1,
                next_auth_win_num: 1,
                settings: saved.settings,
                overlay_open: false,
                overlay_panel: "none".to_string(),
                bitwarden_drawer_open: false,
                bitwarden_drawer_wide: false,
                bitwarden_vault_awake: false,
                google_signed_in: false,
                low_ram_active: false,
                total_slept_count: 0,
                blocked_popups_count: 0,
                last_blocked_popup: None,
                pending_external_protocol: None,
                tab_interaction_states: HashMap::new(),
                secondary_windows: HashMap::new(),
                cached_app_rss_mb: 0.0,
                cached_system_free_mb: None,
                started_at_ms: now,
            }
        } else {
            let first_id = "tab-1".to_string();
            let mut workspaces = default_workspaces();
            workspaces[0].active_tab_id = Some(first_id.clone());
            BrowserInner {
                tabs: vec![TabInfo {
                    id: first_id.clone(),
                    url: NEWTAB_URL.to_string(),
                    title: "New Tab".to_string(),
                    status: TabStatus::Awake,
                    pinned: false,
                    loading: false,
                    playing_audio: false,
                    muted: false,
                    workspace_id: DEFAULT_WORKSPACE_ID.to_string(),
                    zoom: 1.0,
                    private: false,
                    reader_mode: false,
            yt_lite_mode: false,
                    playback_rate: 1.0,
                    keep_awake: false,
                    scroll_y: 0.0,
                    has_dirty_form: false,
                    last_active_ms: now,
                }],
                active_tab_id: Some(first_id.clone()),
                workspaces,
                active_workspace_id: DEFAULT_WORKSPACE_ID.to_string(),
                next_workspace_num: 4,
                split_tab_id: None,
                split_ratio: 0.5,
                find_bar_open: false,
                omnibox_suggestions_open: false,
                chrome_menu_open: false,
                mru_tab_ids: vec![first_id],
                peek_url: None,
                peek_title: None,
                downloads: Vec::new(),
                next_download_id: 1,
                focus_active: false,
                focus_ends_at_ms: 0,
                focus_duration_mins: 25,
                focus_blocked_notice: None,
                stripped_trackers_count: 0,
                closed_tabs: Vec::new(),
                domain_zooms: HashMap::new(),
                next_tab_num: 2,
                next_popup_id: 1,
                next_protocol_id: 1,
                next_auth_win_num: 1,
                settings: BrowserSettings::default(),
                overlay_open: false,
                overlay_panel: "none".to_string(),
                bitwarden_drawer_open: false,
                bitwarden_drawer_wide: false,
                bitwarden_vault_awake: false,
                google_signed_in: false,
                low_ram_active: false,
                total_slept_count: 0,
                blocked_popups_count: 0,
                last_blocked_popup: None,
                pending_external_protocol: None,
                tab_interaction_states: HashMap::new(),
                secondary_windows: HashMap::new(),
                cached_app_rss_mb: 0.0,
                cached_system_free_mb: None,
                started_at_ms: now,
            }
        };

        Self {
            inner: Arc::new(Mutex::new(inner)),
            window_focused: Arc::new(AtomicBool::new(true)),
        }
    }

    pub fn snapshot(&self) -> BrowserSnapshot {
        let g = crate::sync_util::lock_or_recover(&self.inner);
        let awake_tabs = g
            .tabs
            .iter()
            .filter(|t| t.status == TabStatus::Awake && t.url != NEWTAB_URL)
            .count();
        let sleeping_tabs = g
            .tabs
            .iter()
            .filter(|t| t.status == TabStatus::Sleeping)
            .count();

        let remaining_secs = if g.focus_active {
            g.focus_ends_at_ms.saturating_sub(now_ms()) / 1000
        } else {
            0
        };

        BrowserSnapshot {
            tabs: g.tabs.clone(),
            active_tab_id: g.active_tab_id.clone(),
            workspaces: g.workspaces.clone(),
            active_workspace_id: g.active_workspace_id.clone(),
            split_tab_id: g.split_tab_id.clone(),
            split_ratio: g.split_ratio,
            find_bar_open: g.find_bar_open,
            bookmarks_bar_open: g.settings.show_bookmarks_bar,
            peek_url: g.peek_url.clone(),
            peek_title: g.peek_title.clone(),
            downloads: g.downloads.iter().take(6).cloned().collect(),
            focus: FocusSnapshot {
                active: g.focus_active,
                duration_mins: g.focus_duration_mins,
                remaining_secs,
                ends_at_ms: g.focus_ends_at_ms,
            },
            focus_blocked_notice: g.focus_blocked_notice.clone(),
            closed_tabs: g.closed_tabs.iter().rev().take(12).cloned().collect(),
            settings: g.settings.clone(),
            overlay_open: g.overlay_open,
            overlay_panel: g.overlay_panel.clone(),
            bitwarden_drawer_open: g.bitwarden_drawer_open,
            bitwarden_drawer_wide: g.bitwarden_drawer_wide,
            bitwarden_vault_awake: g.bitwarden_vault_awake,
            google_signed_in: g.google_signed_in,
            last_blocked_popup: g.last_blocked_popup.clone(),
            pending_external_protocol: g.pending_external_protocol.clone(),
            stats: MemoryStats {
                awake_tabs,
                sleeping_tabs,
                total_tabs: g.tabs.len(),
                max_awake_tabs: g.settings.max_awake_tabs,
                app_rss_mb: g.cached_app_rss_mb,
                system_free_mb: g.cached_system_free_mb,
                low_ram_active: g.low_ram_active,
                total_slept_count: g.total_slept_count,
                blocked_popups_count: g.blocked_popups_count,
                stripped_trackers_count: g.stripped_trackers_count,
            },
        }
    }

    pub fn persist(&self, app: &AppHandle) {
        let persisted = {
            let g = crate::sync_util::lock_or_recover(&self.inner);
            // Never persist ephemeral private container tabs to disk
            let non_private_tabs: Vec<TabInfo> = g
                .tabs
                .iter()
                .filter(|t| !t.private)
                .cloned()
                .collect();
            let active_id = g.active_tab_id.clone().filter(|aid| {
                non_private_tabs.iter().any(|t| &t.id == aid)
            });
            PersistedState {
                tabs: non_private_tabs,
                active_tab_id: active_id,
                next_tab_num: g.next_tab_num,
                settings: g.settings.clone(),
                workspaces: g.workspaces.clone(),
                active_workspace_id: g.active_workspace_id.clone(),
                next_workspace_num: g.next_workspace_num,
                closed_tabs: g.closed_tabs.clone(),
                domain_zooms: g.domain_zooms.clone(),
            }
        };
        save_state(app, &persisted);
    }

    pub fn emit_state(&self, app: &AppHandle) {
        let snap = self.snapshot();
        if let Some(chrome) = app.get_webview(CHROME_WEBVIEW_LABEL) {
            let _ = chrome.emit("browser-state", &snap);
        } else {
            let _ = app.emit("browser-state", &snap);
        }
    }

    pub fn emit_stats(&self, app: &AppHandle) {
        let payload = {
            let g = crate::sync_util::lock_or_recover(&self.inner);
            let awake_tabs = g
                .tabs
                .iter()
                .filter(|t| t.status == TabStatus::Awake && t.url != NEWTAB_URL)
                .count();
            let sleeping_tabs = g
                .tabs
                .iter()
                .filter(|t| t.status == TabStatus::Sleeping)
                .count();
            let remaining_secs = if g.focus_active {
                g.focus_ends_at_ms.saturating_sub(now_ms()) / 1000
            } else {
                0
            };
            StatsTickPayload {
                stats: MemoryStats {
                    awake_tabs,
                    sleeping_tabs,
                    total_tabs: g.tabs.len(),
                    max_awake_tabs: g.settings.max_awake_tabs,
                    app_rss_mb: g.cached_app_rss_mb,
                    system_free_mb: g.cached_system_free_mb,
                    low_ram_active: g.low_ram_active,
                    total_slept_count: g.total_slept_count,
                    blocked_popups_count: g.blocked_popups_count,
                    stripped_trackers_count: g.stripped_trackers_count,
                },
                focus: FocusSnapshot {
                    active: g.focus_active,
                    duration_mins: g.focus_duration_mins,
                    remaining_secs,
                    ends_at_ms: g.focus_ends_at_ms,
                },
            }
        };
        if let Some(chrome) = app.get_webview(CHROME_WEBVIEW_LABEL) {
            let _ = chrome.emit("browser-stats", &payload);
        } else {
            let _ = app.emit("browser-stats", &payload);
        }
    }
}

pub fn normalize_input_to_url(raw: &str, search_engine: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case(NEWTAB_URL) {
        return NEWTAB_URL.to_string();
    }

    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        if Url::parse(trimmed).is_ok() {
            return trimmed.to_string();
        }
    }

    // Detect hostnames like chess.com, youtube.com/watch?v=..., localhost:3000
    let has_whitespace = trimmed.chars().any(char::is_whitespace);
    if !has_whitespace {
        if trimmed.starts_with("localhost") || trimmed.starts_with("127.0.0.1") {
            let candidate = format!("http://{trimmed}");
            if Url::parse(&candidate).is_ok() {
                return candidate;
            }
        }
        if trimmed.contains('.') {
            let candidate = format!("https://{trimmed}");
            if let Ok(parsed) = Url::parse(&candidate) {
                if parsed.host_str().is_some() {
                    return candidate;
                }
            }
        }
    }

    let encoded = percent_encode_query(trimmed);
    match search_engine {
        "duckduckgo" => format!("https://duckduckgo.com/?q={encoded}"),
        "brave" => format!("https://search.brave.com/search?q={encoded}"),
        _ => format!("https://www.google.com/search?q={encoded}"),
    }
}

fn percent_encode_query(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char);
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

pub fn title_from_url(url_str: &str) -> String {
    if url_str == NEWTAB_URL {
        return "New Tab".to_string();
    }
    if let Ok(u) = Url::parse(url_str) {
        if let Some(host) = u.host_str() {
            return host.strip_prefix("www.").unwrap_or(host).to_string();
        }
    }
    url_str.to_string()
}

pub(crate) fn host_matches_keep_awake(url_str: &str, domains: &[String]) -> bool {
    let Ok(parsed) = Url::parse(url_str) else {
        return false;
    };
    let Some(host) = parsed.host_str() else {
        return false;
    };
    let host_lc = host.to_lowercase();
    domains.iter().any(|d| {
        let d_lc = d.trim().to_lowercase();
        !d_lc.is_empty() && (host_lc == d_lc || host_lc.ends_with(&format!(".{d_lc}")))
    })
}


pub(crate) fn host_key(url_str: &str) -> Option<String> {
    Url::parse(url_str)
        .ok()
        .and_then(|u| u.host_str().map(|h| h.to_lowercase()))
}


pub fn ensure_tab_webview(app: &AppHandle, tab_id: &str, url_str: &str) -> Result<(), String> {
    if url_str == NEWTAB_URL {
        return Ok(());
    }
    if app.get_webview(tab_id).is_some() {
        return Ok(());
    }

    let parsed = Url::parse(url_str).map_err(|e| format!("Invalid URL: {e}"))?;
    let window = app
        .get_window(MAIN_WINDOW_LABEL)
        .ok_or_else(|| "Main window missing".to_string())?;
    let (w, h) = window_logical_size(app).unwrap_or((1280.0, 820.0));

    let (
        adblock_enabled,
        youtube_adblock_enabled,
        hide_yt_shorts,
        yt_hide_home_feed,
        yt_hide_comments,
        yt_hide_sidebar,
        video_mem_saver,
        video_max_quality,
        video_block_60fps,
        auto_reject_cookies,
        keyboard_hints_enabled,
        initial_dark_mode,
        initial_muted,
        initial_zoom,
        is_private,
        ws_isolated_id,
    ) = {
        let state = app.state::<BrowserState>();
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
        let saved_domain_zoom = host_key(url_str).and_then(|h| g.domain_zooms.get(&h).copied());
        let dark_on = host_matches_keep_awake(url_str, &g.settings.dark_mode_domains);
        let (muted, zoom, priv_flag, tab_ws_id) = g
            .tabs
            .iter_mut()
            .find(|t| t.id == tab_id)
            .map(|t| {
                if let Some(dz) = saved_domain_zoom {
                    t.zoom = dz;
                }
                (t.muted, t.zoom, t.private, t.workspace_id.clone())
            })
            .unwrap_or((false, saved_domain_zoom.unwrap_or(1.0), false, DEFAULT_WORKSPACE_ID.to_string()));
        let isolated_ws_id = if !priv_flag
            && tab_ws_id != DEFAULT_WORKSPACE_ID
            && g.workspaces
                .iter()
                .any(|w| w.id == tab_ws_id && w.isolated_profile)
        {
            Some(tab_ws_id)
        } else {
            None
        };
        (
            g.settings.adblock_enabled,
            g.settings.youtube_adblock_enabled,
            g.settings.hide_youtube_shorts,
            g.settings.yt_hide_home_feed,
            g.settings.yt_hide_comments,
            g.settings.yt_hide_sidebar,
            g.settings.video_memory_saver,
            g.settings.video_max_quality.clone(),
            g.settings.video_block_60fps,
            g.settings.auto_reject_cookies,
            g.settings.keyboard_hints_enabled,
            dark_on,
            muted,
            zoom,
            priv_flag,
            isolated_ws_id,
        )
    };

    let app_nav = app.clone();
    let tab_id_nav = tab_id.to_string();

    let app_load = app.clone();
    let tab_id_load = tab_id.to_string();

    let app_title = app.clone();
    let tab_id_title = tab_id.to_string();

    let app_popup = app.clone();
    let tab_id_popup = tab_id.to_string();

    let app_dl = app.clone();

    let mut builder = WebviewBuilder::new(tab_id, WebviewUrl::External(parsed))
        .user_agent(SAFARI_USER_AGENT)
        .initialization_script(CLEAN_WEBVIEW_ENV_JS)
        .initialization_script(PEEK_LINK_CLICK_JS)
        .initialization_script(LINK_HINTS_JS)
        .initialization_script(YOUTUBE_SPONSORBLOCK_JS)
        .initialization_script(video_memory_saver_js(
            video_mem_saver,
            &video_max_quality,
            video_block_60fps,
        ));

    if !keyboard_hints_enabled {
        builder = builder.initialization_script(link_hints_config_js(false));
    }

    if is_private {
        // Ephemeral WKWebsiteDataStore.nonPersistent() container (zero cookies/cache persisted)
        builder = builder.incognito(true);
    } else if let Some(ref iso_ws) = ws_isolated_id {
        #[cfg(target_os = "macos")]
        {
            builder = builder.profile_identifier(workspace_data_store_id(iso_ws));
        }
        #[cfg(not(target_os = "macos"))]
        let _ = iso_ws;
    }
    if youtube_adblock_enabled {
        builder = builder.initialization_script(YOUTUBE_ADBLOCK_JS);
    }
    if hide_yt_shorts || yt_hide_home_feed || yt_hide_comments || yt_hide_sidebar {
        builder = builder.initialization_script(youtube_clean_toggle_js(
            hide_yt_shorts,
            yt_hide_home_feed,
            yt_hide_comments,
            yt_hide_sidebar,
        ));
    }
    if auto_reject_cookies {
        builder = builder.initialization_script(COOKIE_AUTO_REJECT_JS);
    }
    if initial_dark_mode {
        builder = builder.initialization_script(dark_mode_toggle_js(true));
    }

    builder = builder
        .on_navigation(move |nav_url| {
            let scheme = nav_url.scheme();
            // Intercept Hover Peek link click (⌥+Click or ⇧+Click) cleanly without navigating the tab
            if scheme == "wb-peek" {
                if let Some((_, target)) = nav_url.query_pairs().find(|(k, _)| k == "url") {
                    let target_str = target.into_owned();
                    if target_str.starts_with("http://") || target_str.starts_with("https://") {
                        let app_peek = app_nav.clone();
                        let _ = app_nav.run_on_main_thread(move || {
                            let _ = open_peek_internal(&app_peek, target_str);
                        });
                    }
                }
                return false;
            }
            // Intercept ⌘+Click to open link in background tab (optionally sleeping to save RAM)
            if scheme == "wb-bg-tab" {
                if let Some((_, target)) = nav_url.query_pairs().find(|(k, _)| k == "url") {
                    let target_str = target.into_owned();
                    if target_str.starts_with("http://") || target_str.starts_with("https://") {
                        let app_bg = app_nav.clone();
                        let _ = app_nav.run_on_main_thread(move || {
                            let _ = create_background_tab_internal(&app_bg, target_str);
                        });
                    }
                }
                return false;
            }
            if scheme != "http"
                && scheme != "https"
                && scheme != "about"
                && scheme != "blob"
                && scheme != "data"
            {
                let scheme_lc = scheme.to_ascii_lowercase();
                let is_safe_external = !scheme_lc.is_empty()
                    && scheme_lc != "javascript"
                    && scheme_lc != "file"
                    && scheme_lc != "vbscript"
                    && scheme_lc
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'-' || b == b'.');
                if is_safe_external {
                    let state = app_nav.state::<BrowserState>();
                    {
                        let mut g = crate::sync_util::lock_or_recover(&state.inner);
                        let pid = g.next_protocol_id;
                        g.next_protocol_id += 1;
                        g.pending_external_protocol = Some(PendingExternalProtocol {
                            id: pid,
                            url: nav_url.to_string(),
                            scheme: scheme_lc,
                            source_tab_id: tab_id_nav.clone(),
                        });
                    }
                    state.emit_state(&app_nav);
                }
                return false;
            }
            if scheme == "http" || scheme == "https" {
                let state = app_nav.state::<BrowserState>();
                let (blocked_host, changed) = {
                    let mut g = crate::sync_util::lock_or_recover(&state.inner);
                    if g.focus_active
                        && is_domain_focus_blocked(
                            nav_url.as_str(),
                            &g.settings.focus_blocked_domains,
                        )
                    {
                        let host = nav_url.host_str().unwrap_or("site").to_string();
                        g.focus_blocked_notice = Some(host.clone());
                        (Some(host), false)
                    } else {
                        let mut did_change = false;
                        if let Some(tab) = g.tabs.iter_mut().find(|t| t.id == tab_id_nav) {
                            let next_url = nav_url.to_string();
                            if tab.url != next_url {
                                tab.url = next_url;
                                did_change = true;
                            }
                        }
                        (None, did_change)
                    }
                };
                if blocked_host.is_some() {
                    state.emit_state(&app_nav);
                    return false;
                }
                if changed {
                    state.emit_state(&app_nav);
                }
            }
            true
        })
        .on_download(move |_wv, event| {
            let state = app_dl.state::<BrowserState>();
            match event {
                DownloadEvent::Requested { url, destination } => {
                    let dl_dir = app_dl
                        .path()
                        .download_dir()
                        .ok()
                        .or_else(|| {
                            std::env::var("HOME")
                                .ok()
                                .map(|h| PathBuf::from(h).join("Downloads"))
                        })
                        .unwrap_or_else(|| PathBuf::from("/tmp"));
                    let _ = std::fs::create_dir_all(&dl_dir);
                    let suggested = destination
                        .file_name()
                        .and_then(|s| s.to_str())
                        .filter(|s| !s.is_empty())
                        .map(|s| s.to_string())
                        .or_else(|| {
                            url.path_segments()
                                .and_then(|mut segs| segs.next_back())
                                .filter(|s| !s.is_empty())
                                .map(|s| s.to_string())
                        })
                        .unwrap_or_else(|| "download".to_string());
                    let final_path = unique_download_path(&dl_dir, &suggested);
                    let filename = final_path
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or(&suggested)
                        .to_string();
                    *destination = final_path.clone();

                    {
                        let mut g = crate::sync_util::lock_or_recover(&state.inner);
                        let id = g.next_download_id;
                        g.next_download_id += 1;
                        g.downloads.insert(
                            0,
                            DownloadItem {
                                id,
                                filename,
                                url: url.to_string(),
                                path: final_path.to_string_lossy().to_string(),
                                status: "downloading".to_string(),
                                size_bytes: None,
                                started_at_ms: now_ms(),
                            },
                        );
                        g.downloads.truncate(20);
                    }
                    state.emit_state(&app_dl);
                    true
                }
                DownloadEvent::Finished { url, path, success } => {
                    let url_s = url.to_string();
                    {
                        let mut g = crate::sync_util::lock_or_recover(&state.inner);
                        let target_idx = g
                            .downloads
                            .iter()
                            .position(|d| d.url == url_s && d.status == "downloading")
                            .or_else(|| g.downloads.iter().position(|d| d.url == url_s));
                        if let Some(idx) = target_idx {
                            let item = &mut g.downloads[idx];
                            item.status = if success {
                                "completed".to_string()
                            } else {
                                "failed".to_string()
                            };
                            if let Some(p) = path {
                                item.size_bytes = std::fs::metadata(&p).ok().map(|m| m.len());
                                item.path = p.to_string_lossy().to_string();
                                if let Some(fname) = p.file_name().and_then(|s| s.to_str()) {
                                    item.filename = fname.to_string();
                                }
                            }
                        }
                    }
                    state.emit_state(&app_dl);
                    true
                }
                _ => true,
            }
        })
        .on_page_load(move |wv, payload| {
            let state = app_load.state::<BrowserState>();
            let url_now = payload.url().to_string();
            let is_loading = matches!(payload.event(), tauri::webview::PageLoadEvent::Started);
            {
                let mut g = crate::sync_util::lock_or_recover(&state.inner);
                if let Some(tab) = g.tabs.iter_mut().find(|t| t.id == tab_id_load) {
                    tab.loading = is_loading;
                    if is_loading {
                        tab.reader_mode = false;
                tab.yt_lite_mode = false;
                    }
                    if url_now.starts_with("http://") || url_now.starts_with("https://") {
                        tab.url = url_now.clone();
                        if tab.title.is_empty() || tab.title == "New Tab" {
                            tab.title = title_from_url(&url_now);
                        }
                    }
                }
            }
            // Also sync live URL from WebView on finished load, record history, apply zoom, dark mode & userscripts
            if !is_loading {
                let mut loaded_url = url_now.clone();
                let mut loaded_title = String::new();
                let mut zoom_to_apply: Option<f64> = None;
                let mut restore_scroll_y: Option<f64> = None;
                let mut is_priv = false;
                let dark_on: bool;
                let mut rate_to_apply: f64 = 1.0;
                if let Ok(live) = wv.url() {
                    let s = live.to_string();
                    if s.starts_with("http://") || s.starts_with("https://") {
                        loaded_url = s;
                    }
                }
                {
                    let mut g = crate::sync_util::lock_or_recover(&state.inner);
                    let domain_zoom = host_key(&loaded_url)
                        .and_then(|h| g.domain_zooms.get(&h).copied())
                        .unwrap_or(1.0);
                    dark_on = host_matches_keep_awake(&loaded_url, &g.settings.dark_mode_domains);
                    if let Some(tab) = g.tabs.iter_mut().find(|t| t.id == tab_id_load) {
                        if loaded_url.starts_with("http://") || loaded_url.starts_with("https://") {
                            tab.url = loaded_url.clone();
                        }
                        loaded_title = tab.title.clone();
                        is_priv = tab.private;
                        rate_to_apply = tab.playback_rate;
                        if tab.scroll_y > 10.0 {
                            restore_scroll_y = Some(tab.scroll_y);
                            tab.scroll_y = 0.0;
                        }
                        if (tab.zoom - domain_zoom).abs() > 0.005 {
                            tab.zoom = domain_zoom;
                            zoom_to_apply = Some(domain_zoom);
                        }
                    }
                }
                if let Some(z) = zoom_to_apply {
                    set_webview_page_zoom(&wv, z);
                }
                if let Some(sy) = restore_scroll_y {
                    let _ = wv.eval(&build_restore_scroll_js(sy));
                }
                if dark_on {
                    let _ = wv.eval(&dark_mode_toggle_js(true));
                }
                if (rate_to_apply - 1.0).abs() > 0.01 {
                    let _ = wv.eval(&build_playback_rate_js(rate_to_apply));
                }
                if let Some(us) = app_load.try_state::<UserscriptState>() {
                    if let Some(js) = us.build_injection_js_for_url(&loaded_url) {
                        let _ = wv.eval(&js);
                    }
                }
                if !is_priv && (loaded_url.starts_with("http://") || loaded_url.starts_with("https://")) {
                    if let Some(hist) = app_load.try_state::<HistoryState>() {
                        hist.record_visit(&loaded_url, &loaded_title, now_ms());
                    }
                }
                if !is_priv && (loaded_url.contains("google.com") || loaded_url.contains("youtube.com")) {
                    refresh_google_session_status(&app_load);
                }
                if loaded_url.contains("youtube.com") || loaded_url.contains("youtu.be") {
                    sync_tab_sponsorblock(&app_load, &tab_id_load, &loaded_url);
                }
                state.persist(&app_load);
            }
            state.emit_state(&app_load);
        })
        .on_document_title_changed(move |wv, title| {
            let state = app_title.state::<BrowserState>();
            let live_url = wv.url().ok().map(|u| u.to_string());
            let mut url_for_history: Option<String> = None;
            {
                let mut g = crate::sync_util::lock_or_recover(&state.inner);
                if let Some(tab) = g.tabs.iter_mut().find(|t| t.id == tab_id_title) {
                    let clean = title.trim();
                    if !clean.is_empty() {
                        tab.title = clean.to_string();
                    }
                    if let Some(u) = live_url {
                        if u.starts_with("http://") || u.starts_with("https://") {
                            tab.url = u;
                        }
                    }
                    if !tab.private {
                        url_for_history = Some(tab.url.clone());
                    }
                }
            }
            if let Some(u) = url_for_history {
                if let Some(hist) = app_title.try_state::<HistoryState>() {
                    hist.update_title(&u, title.trim());
                }
            }
            state.emit_state(&app_title);
        })
        .on_new_window(move |target_url, features| {
            let state = app_popup.state::<BrowserState>();
            let (source_url, strict_mode) = {
                let g = crate::sync_util::lock_or_recover(&state.inner);
                let src = g
                    .tabs
                    .iter()
                    .find(|t| t.id == tab_id_popup)
                    .map(|t| t.url.clone())
                    .unwrap_or_default();
                (src, g.settings.strict_popup_blocker)
            };

            match evaluate_popup(&target_url, &source_url, strict_mode) {
                PopupDecision::OpenAuthPopup => {
                    let auth_label = {
                        let mut g = crate::sync_util::lock_or_recover(&state.inner);
                        let num = g.next_auth_win_num;
                        g.next_auth_win_num += 1;
                        format!("auth-popup-{num}")
                    };
                    let app_auth_load = app_popup.clone();
                    let app_auth_close = app_popup.clone();
                    let blank_url: Url = "about:blank".parse().unwrap();
                    let auth_builder = WebviewWindowBuilder::new(
                        &app_popup,
                        &auth_label,
                        WebviewUrl::External(blank_url),
                    )
                    .window_features(features)
                    .user_agent(SAFARI_USER_AGENT)
                    .initialization_script(CLEAN_WEBVIEW_ENV_JS)
                    .title("Sign In")
                    .inner_size(520.0, 680.0)
                    .center()
                    .on_document_title_changed(|win, title| {
                        let clean = title.trim();
                        if !clean.is_empty() {
                            let _ = win.set_title(clean);
                        }
                    })
                    .on_page_load(move |_wv, payload| {
                        if matches!(payload.event(), tauri::webview::PageLoadEvent::Finished) {
                            refresh_google_session_status(&app_auth_load);
                        }
                    });

                    if let Ok(auth_win) = auth_builder.build() {
                        harden_external_auth_window(&auth_win);
                        auth_win.on_window_event(move |event| {
                            if matches!(event, WindowEvent::Destroyed) {
                                refresh_google_session_status(&app_auth_close);
                            }
                        });
                        return NewWindowResponse::Create { window: auth_win };
                    }
                    // Fallback: open in a regular tab if popup window creation failed
                    let app_spawn = app_popup.clone();
                    let url_str = target_url.to_string();
                    let _ = app_popup.run_on_main_thread(move || {
                        let _ = create_tab_internal(&app_spawn, Some(url_str), true);
                    });
                }
                PopupDecision::OpenInNewTab => {
                    let app_spawn = app_popup.clone();
                    let url_str = target_url.to_string();
                    let _ = app_popup.run_on_main_thread(move || {
                        let _ = create_tab_internal(&app_spawn, Some(url_str), true);
                    });
                }
                PopupDecision::Block => {
                    let host = target_url
                        .host_str()
                        .unwrap_or("unknown")
                        .to_string();
                    {
                        let mut g = crate::sync_util::lock_or_recover(&state.inner);
                        g.blocked_popups_count += 1;
                        let popup_id = g.next_popup_id;
                        g.next_popup_id += 1;
                        g.last_blocked_popup = Some(BlockedPopup {
                            id: popup_id,
                            url: target_url.to_string(),
                            host,
                            source_tab_id: tab_id_popup.clone(),
                        });
                    }
                    state.emit_state(&app_popup);
                }
            }

            // Always deny unmanaged standalone OS popup windows for non-auth popups
            NewWindowResponse::Deny
        });

    let webview = window
        .add_child(
            builder,
            LogicalPosition::new(0.0, CHROME_HEIGHT),
            LogicalSize::new(w, (h - CHROME_HEIGHT).max(1.0)),
        )
        .map_err(|e| format!("Failed to create tab webview: {e}"))?;

    // Enable HTML5 fullscreen & remove Tauri IPC handler from external tab WebViews
    harden_external_tab_webview(&webview);
    // Attach native WebKit WKContentRuleList AdBlock & YouTube AdBlock rules
    apply_content_blockers(&webview, adblock_enabled, youtube_adblock_enabled);
    if (initial_zoom - 1.0).abs() > 0.005 {
        set_webview_page_zoom(&webview, initial_zoom);
    }
    if initial_muted {
        set_webview_muted(&webview, true);
    }
    if is_youtube_embed_url(url_str) {
        navigate_webview_with_referer(&webview, url_str, "https://www.youtube.com/");
    }
    // Restore native back/forward + scroll state if this tab was previously put to sleep
    let saved_interaction_state = {
        let state = app.state::<BrowserState>();
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
        g.tab_interaction_states.remove(tab_id)
    };
    if let Some(bytes) = saved_interaction_state {
        restore_webview_interaction_state(&webview, &bytes);
    }

    Ok(())
}

/// Closes a child WKWebView so macOS reclaims its WebContent process memory immediately.
/// When `save_state` is true (sleeping a tab), captures its native `interactionState` first.
pub(crate) fn destroy_tab_webview_saving_state(app: &AppHandle, tab_id: &str, save_state: bool) {
    if let Some(wv) = app.get_webview(tab_id) {
        if save_state {
            if let Some(bytes) = capture_webview_interaction_state(&wv) {
                let state = app.state::<BrowserState>();
                let mut g = crate::sync_util::lock_or_recover(&state.inner);
                g.tab_interaction_states.insert(tab_id.to_string(), bytes);
            }
        } else {
            let state = app.state::<BrowserState>();
            let mut g = crate::sync_util::lock_or_recover(&state.inner);
            g.tab_interaction_states.remove(tab_id);
        }
        let _ = wv.close();
    } else if !save_state {
        let state = app.state::<BrowserState>();
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
        g.tab_interaction_states.remove(tab_id);
    }
}

pub(crate) fn destroy_tab_webview(app: &AppHandle, tab_id: &str) {
    destroy_tab_webview_saving_state(app, tab_id, false);
}

/// Enforces `settings.max_awake_tabs` using LRU eviction on non-protected inactive tabs.
pub fn enforce_awake_cap(app: &AppHandle) -> usize {
    let state = app.state::<BrowserState>();
    let to_sleep: Vec<String> = {
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
        // Ensure split view always allows at least 2 awake tabs so both panes stay live
        let min_cap = if g.split_tab_id.is_some() { 2 } else { 1 };
        let cap = g.settings.max_awake_tabs.max(min_cap);
        let active_id = g.active_tab_id.clone();
        let split_id = g.split_tab_id.clone();
        let keep_domains = g.settings.keep_awake_domains.clone();

        let mut victims: Vec<String> = Vec::new();
        loop {
            let awake_web_count = g
                .tabs
                .iter()
                .filter(|t| t.status == TabStatus::Awake && t.url != NEWTAB_URL)
                .count();
            if awake_web_count <= cap {
                break;
            }
            // Pick oldest last_active_ms among eligible tabs
            let candidate_idx = g
                .tabs
                .iter()
                .enumerate()
                .filter(|(_, t)| {
                    t.status == TabStatus::Awake
                        && t.url != NEWTAB_URL
                        && active_id.as_deref() != Some(t.id.as_str())
                        && split_id.as_deref() != Some(t.id.as_str())
                        && !t.pinned
                        && !t.keep_awake
                        && !t.has_dirty_form
                        && !(t.playing_audio && !t.muted)
                        && !host_matches_keep_awake(&t.url, &keep_domains)
                })
                .min_by_key(|(_, t)| t.last_active_ms)
                .map(|(i, _)| i);

            let Some(idx) = candidate_idx else {
                break;
            };
            g.tabs[idx].status = TabStatus::Sleeping;
            g.tabs[idx].loading = false;
            g.tabs[idx].playing_audio = false;
            g.total_slept_count += 1;
            victims.push(g.tabs[idx].id.clone());
        }
        victims
    };

    let count = to_sleep.len();
    for id in &to_sleep {
        destroy_tab_webview_saving_state(app, id, true);
    }
    if count > 0 {
        state.persist(app);
        state.emit_state(app);
    }
    count
}

/// Sweeps tabs idle longer than `settings.idle_sleep_minutes`.
pub fn sleep_idle_tabs(app: &AppHandle) -> usize {
    let state = app.state::<BrowserState>();
    let now = now_ms();
    let to_sleep: Vec<String> = {
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
        if g.settings.idle_sleep_minutes == 0 {
            return 0;
        }
        let threshold_ms = g.settings.idle_sleep_minutes.saturating_mul(60_000);
        let active_id = g.active_tab_id.clone();
        let split_id = g.split_tab_id.clone();
        let keep_domains = g.settings.keep_awake_domains.clone();

        let mut victims = Vec::new();
        for tab in &mut g.tabs {
            if tab.status == TabStatus::Awake
                && tab.url != NEWTAB_URL
                && active_id.as_deref() != Some(tab.id.as_str())
                && split_id.as_deref() != Some(tab.id.as_str())
                && !tab.pinned
                && !tab.keep_awake
                && !tab.has_dirty_form
                && !(tab.playing_audio && !tab.muted)
                && !host_matches_keep_awake(&tab.url, &keep_domains)
                && now.saturating_sub(tab.last_active_ms) >= threshold_ms
            {
                tab.status = TabStatus::Sleeping;
                tab.loading = false;
                tab.playing_audio = false;
                victims.push(tab.id.clone());
            }
        }
        g.total_slept_count += victims.len() as u64;
        victims
    };

    let count = to_sleep.len();
    for id in &to_sleep {
        destroy_tab_webview_saving_state(app, id, true);
    }
    if count > 0 {
        state.persist(app);
        state.emit_state(app);
    }
    count
}

pub fn create_tab_internal(
    app: &AppHandle,
    raw_url: Option<String>,
    activate: bool,
) -> Result<String, String> {
    create_tab_with_options_internal(app, raw_url, activate, false)
}

pub fn create_tab_with_options_internal(
    app: &AppHandle,
    raw_url: Option<String>,
    activate: bool,
    private: bool,
) -> Result<String, String> {
    let state = app.state::<BrowserState>();
    let now = now_ms();

    let (tab_id, final_url) = {
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
        let id = format!("tab-{}", g.next_tab_num);
        g.next_tab_num += 1;

        let raw_normalized = match raw_url {
            Some(u) if !u.trim().is_empty() => {
                normalize_input_to_url(&u, &g.settings.search_engine)
            }
            _ => NEWTAB_URL.to_string(),
        };
        let url = if g.settings.strip_tracking_params && raw_normalized != NEWTAB_URL {
            let (cleaned, removed) = strip_tracking_params(&raw_normalized);
            g.stripped_trackers_count += removed as u64;
            cleaned
        } else {
            raw_normalized
        };

        if g.focus_active
            && url != NEWTAB_URL
            && is_domain_focus_blocked(&url, &g.settings.focus_blocked_domains)
        {
            g.focus_blocked_notice = Some(title_from_url(&url));
            return Err("Blocked during active Focus session.".to_string());
        }

        let title = if url == NEWTAB_URL && private {
            "Private Tab".to_string()
        } else {
            title_from_url(&url)
        };
        let ws_id = g.active_workspace_id.clone();
        let zoom = host_key(&url)
            .and_then(|h| g.domain_zooms.get(&h).copied())
            .unwrap_or(1.0);

        g.tabs.push(TabInfo {
            id: id.clone(),
            url: url.clone(),
            title,
            status: TabStatus::Awake,
            pinned: false,
            loading: url != NEWTAB_URL,
            playing_audio: false,
            muted: false,
            workspace_id: ws_id.clone(),
            zoom,
            private,
            reader_mode: false,
            yt_lite_mode: false,
            playback_rate: 1.0,
            keep_awake: false,
            scroll_y: 0.0,
            has_dirty_form: false,
            last_active_ms: now,
        });
        if activate {
            g.active_tab_id = Some(id.clone());
            g.mru_tab_ids.retain(|x| x != &id);
            g.mru_tab_ids.insert(0, id.clone());
            g.mru_tab_ids.truncate(20);
            if let Some(ws) = g.workspaces.iter_mut().find(|w| w.id == ws_id) {
                ws.active_tab_id = Some(id.clone());
            }
            g.overlay_open = false;
            g.overlay_panel = "none".to_string();
        }
        (id, url)
    };

    if final_url != NEWTAB_URL {
        ensure_tab_webview(app, &tab_id, &final_url)?;
        enforce_awake_cap(app);
    }

    sync_layout(app);
    state.persist(app);
    state.emit_state(app);
    Ok(tab_id)
}

pub fn switch_tab_internal(app: &AppHandle, tab_id: &str) -> Result<(), String> {
    let state = app.state::<BrowserState>();
    let now = now_ms();

    let target_ws: Option<String> = {
        let g = crate::sync_util::lock_or_recover(&state.inner);
        g.tabs
            .iter()
            .find(|t| t.id == tab_id)
            .map(|t| t.workspace_id.clone())
    };
    let Some(tab_ws) = target_ws else {
        return Err(format!("Tab not found: {tab_id}"));
    };

    // If switching to a tab from another workspace (e.g., via Command Palette), switch workspace first
    let current_ws = {
        let g = crate::sync_util::lock_or_recover(&state.inner);
        g.active_workspace_id.clone()
    };
    if tab_ws != current_ws {
        switch_workspace_internal(app, &tab_ws)?;
    }

    let (needs_wake_url, exists, prev_to_snapshot) = {
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
        let prev_active_for_snap = g.active_tab_id.clone().filter(|p| p != tab_id);
        // Stamp last_active_ms on previous active tab as we leave it
        if let Some(prev_id) = g.active_tab_id.clone() {
            if let Some(prev) = g.tabs.iter_mut().find(|t| t.id == prev_id) {
                prev.last_active_ms = now;
            }
        }
        // If user clicks the tab currently in the split right pane, swap panes cleanly instead of duplicating
        if g.split_tab_id.as_deref() == Some(tab_id) {
            let prev_active = g.active_tab_id.clone();
            g.active_tab_id = Some(tab_id.to_string());
            g.mru_tab_ids.retain(|x| x != tab_id);
            g.mru_tab_ids.insert(0, tab_id.to_string());
            g.mru_tab_ids.truncate(20);
            g.split_tab_id = prev_active;
            let ws_id = g.active_workspace_id.clone();
            if let Some(ws) = g.workspaces.iter_mut().find(|w| w.id == ws_id) {
                ws.active_tab_id = Some(tab_id.to_string());
            }
            g.overlay_open = false;
            g.overlay_panel = "none".to_string();
            let wake_url = g.tabs.iter_mut().find(|t| t.id == tab_id).and_then(|t| {
                t.last_active_ms = now;
                if t.url != NEWTAB_URL {
                    t.status = TabStatus::Awake;
                    Some(t.url.clone())
                } else {
                    None
                }
            });
            (wake_url, true, prev_active_for_snap)
        } else if let Some(tab) = g.tabs.iter_mut().find(|t| t.id == tab_id) {
            tab.last_active_ms = now;
            let wake_url = if tab.url != NEWTAB_URL {
                tab.status = TabStatus::Awake;
                Some(tab.url.clone())
            } else {
                None
            };
            g.active_tab_id = Some(tab_id.to_string());
            g.mru_tab_ids.retain(|x| x != tab_id);
            g.mru_tab_ids.insert(0, tab_id.to_string());
            g.mru_tab_ids.truncate(20);
            let ws_id = g.active_workspace_id.clone();
            if let Some(ws) = g.workspaces.iter_mut().find(|w| w.id == ws_id) {
                ws.active_tab_id = Some(tab_id.to_string());
            }
            g.overlay_open = false;
            g.overlay_panel = "none".to_string();
            (wake_url, true, prev_active_for_snap)
        } else {
            (None, false, None)
        }
    };

    if let Some(prev_id) = prev_to_snapshot {
        snapshot_tab_page_state(app, &prev_id);
    }

    if !exists {
        return Err(format!("Tab not found: {tab_id}"));
    }

    if let Some(url) = needs_wake_url {
        ensure_tab_webview(app, tab_id, &url)?;
        enforce_awake_cap(app);
    }

    sync_layout(app);
    state.persist(app);
    state.emit_state(app);
    Ok(())
}

pub fn close_tab_internal(app: &AppHandle, tab_id: &str) -> Result<(), String> {
    let state = app.state::<BrowserState>();
    let now = now_ms();

    let next_wake: Option<(String, String)> = {
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
        let Some(pos) = g.tabs.iter().position(|t| t.id == tab_id) else {
            return Ok(());
        };
        let removed = g.tabs.remove(pos);

        // Save to recently closed tabs ring buffer (skip blank New Tabs and ephemeral Private tabs)
        if removed.url != NEWTAB_URL && !removed.private {
            g.closed_tabs.push(ClosedTab {
                url: removed.url.clone(),
                title: removed.title.clone(),
                workspace_id: removed.workspace_id.clone(),
                closed_at_ms: now,
            });
            if g.closed_tabs.len() > MAX_CLOSED_TABS {
                let overflow = g.closed_tabs.len() - MAX_CLOSED_TABS;
                g.closed_tabs.drain(0..overflow);
            }
        }

        if g.split_tab_id.as_deref() == Some(tab_id) {
            g.split_tab_id = None;
        }

        let active_ws = g.active_workspace_id.clone();
        let ws_tab_indices: Vec<usize> = g
            .tabs
            .iter()
            .enumerate()
            .filter(|(_, t)| t.workspace_id == active_ws)
            .map(|(i, _)| i)
            .collect();

        if ws_tab_indices.is_empty() {
            let new_id = format!("tab-{}", g.next_tab_num);
            g.next_tab_num += 1;
            g.tabs.push(TabInfo {
                id: new_id.clone(),
                url: NEWTAB_URL.to_string(),
                title: "New Tab".to_string(),
                status: TabStatus::Awake,
                pinned: false,
                loading: false,
                playing_audio: false,
                muted: false,
                workspace_id: active_ws.clone(),
                zoom: 1.0,
                private: false,
                reader_mode: false,
            yt_lite_mode: false,
                playback_rate: 1.0,
                keep_awake: false,
                scroll_y: 0.0,
                has_dirty_form: false,
                last_active_ms: now,
            });
            g.active_tab_id = Some(new_id.clone());
            if let Some(ws) = g.workspaces.iter_mut().find(|w| w.id == active_ws) {
                ws.active_tab_id = Some(new_id);
            }
            None
        } else if g.active_tab_id.as_deref() == Some(tab_id) {
            // If we were in split view, promote the split tab to active
            let promoted_split = g.split_tab_id.take();
            let chosen_idx = promoted_split
                .as_ref()
                .and_then(|sid| g.tabs.iter().position(|t| &t.id == sid))
                .unwrap_or_else(|| {
                    ws_tab_indices
                        .iter()
                        .copied()
                        .find(|&idx| idx >= pos)
                        .unwrap_or_else(|| *ws_tab_indices.last().unwrap())
                });

            let next_tab = &mut g.tabs[chosen_idx];
            next_tab.last_active_ms = now;
            let next_id = next_tab.id.clone();
            let wake = if next_tab.url != NEWTAB_URL {
                next_tab.status = TabStatus::Awake;
                Some((next_id.clone(), next_tab.url.clone()))
            } else {
                None
            };
            g.active_tab_id = Some(next_id.clone());
            if let Some(ws) = g.workspaces.iter_mut().find(|w| w.id == active_ws) {
                ws.active_tab_id = Some(next_id);
            }
            wake
        } else {
            None
        }
    };

    destroy_tab_webview(app, tab_id);

    if let Some((wake_id, wake_url)) = next_wake {
        ensure_tab_webview(app, &wake_id, &wake_url)?;
        enforce_awake_cap(app);
    }

    sync_layout(app);
    state.persist(app);
    state.emit_state(app);
    Ok(())
}

pub fn navigate_active_internal(app: &AppHandle, raw_input: &str) -> Result<(), String> {
    let state = app.state::<BrowserState>();
    let now = now_ms();

    let (tab_id, target_url, target_zoom) = {
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
        let engine = g.settings.search_engine.clone();
        let raw_url = normalize_input_to_url(raw_input, &engine);
        let url = if g.settings.strip_tracking_params && raw_url != NEWTAB_URL {
            let (cleaned, removed) = strip_tracking_params(&raw_url);
            g.stripped_trackers_count += removed as u64;
            cleaned
        } else {
            raw_url
        };
        if g.focus_active
            && url != NEWTAB_URL
            && is_domain_focus_blocked(&url, &g.settings.focus_blocked_domains)
        {
            g.focus_blocked_notice = Some(title_from_url(&url));
            drop(g);
            state.emit_state(app);
            return Ok(());
        }
        let active_id = g
            .active_tab_id
            .clone()
            .ok_or_else(|| "No active tab".to_string())?;
        let domain_zoom = host_key(&url)
            .and_then(|h| g.domain_zooms.get(&h).copied())
            .unwrap_or(1.0);

        if let Some(tab) = g.tabs.iter_mut().find(|t| t.id == active_id) {
            tab.url = url.clone();
            tab.title = if url == NEWTAB_URL && tab.private {
                "Private Tab".to_string()
            } else {
                title_from_url(&url)
            };
            tab.status = TabStatus::Awake;
            tab.loading = url != NEWTAB_URL;
            tab.reader_mode = false;
                tab.yt_lite_mode = false;
            tab.zoom = domain_zoom;
            tab.last_active_ms = now;
        }
        g.overlay_open = false;
        g.overlay_panel = "none".to_string();
        g.omnibox_suggestions_open = false;
        (active_id, url, domain_zoom)
    };

    if target_url == NEWTAB_URL {
        destroy_tab_webview(app, &tab_id);
    } else if let Some(wv) = app.get_webview(&tab_id) {
        if is_youtube_embed_url(&target_url) {
            navigate_webview_with_referer(&wv, &target_url, "https://www.youtube.com/");
        } else {
            let parsed = Url::parse(&target_url).map_err(|e| format!("Invalid URL: {e}"))?;
            wv.navigate(parsed)
                .map_err(|e| format!("Navigation failed: {e}"))?;
        }
        set_webview_page_zoom(&wv, target_zoom);
    } else {
        ensure_tab_webview(app, &tab_id, &target_url)?;
        enforce_awake_cap(app);
    }

    sync_layout(app);
    state.persist(app);
    state.emit_state(app);
    Ok(())
}

pub fn sleep_tab_internal(app: &AppHandle, tab_id: &str) {
    let state = app.state::<BrowserState>();
    let should_destroy = {
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
        if g.split_tab_id.as_deref() == Some(tab_id) {
            g.split_tab_id = None;
        }
        if let Some(tab) = g.tabs.iter_mut().find(|t| t.id == tab_id) {
            if tab.url != NEWTAB_URL && tab.status == TabStatus::Awake {
                tab.status = TabStatus::Sleeping;
                tab.loading = false;
                tab.playing_audio = false;
                g.total_slept_count += 1;
                true
            } else {
                false
            }
        } else {
            false
        }
    };

    if should_destroy {
        destroy_tab_webview_saving_state(app, tab_id, true);
        sync_layout(app);
        state.persist(app);
        state.emit_state(app);
    }
}

pub fn sleep_all_inactive_internal(app: &AppHandle) -> usize {
    let state = app.state::<BrowserState>();
    let victims: Vec<String> = {
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
        let active_id = g.active_tab_id.clone();
        let split_id = g.split_tab_id.clone();
        let mut list = Vec::new();
        for tab in &mut g.tabs {
            if tab.status == TabStatus::Awake
                && tab.url != NEWTAB_URL
                && active_id.as_deref() != Some(tab.id.as_str())
                && split_id.as_deref() != Some(tab.id.as_str())
                && !tab.pinned
            {
                tab.status = TabStatus::Sleeping;
                tab.loading = false;
                tab.playing_audio = false;
                list.push(tab.id.clone());
            }
        }
        g.total_slept_count += list.len() as u64;
        list
    };

    let count = victims.len();
    for id in &victims {
        destroy_tab_webview_saving_state(app, id, true);
    }
    if count > 0 {
        state.persist(app);
        state.emit_state(app);
    }
    count
}

pub fn toggle_pin_internal(app: &AppHandle, tab_id: &str) {
    let state = app.state::<BrowserState>();
    {
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
        if let Some(tab) = g.tabs.iter_mut().find(|t| t.id == tab_id) {
            tab.pinned = !tab.pinned;
        }
    }
    state.persist(app);
    state.emit_state(app);
}

pub fn nav_action_internal(app: &AppHandle, action: &str) {
    let state = app.state::<BrowserState>();
    let active_id = {
        let g = crate::sync_util::lock_or_recover(&state.inner);
        g.active_tab_id.clone()
    };
    let Some(tab_id) = active_id else {
        return;
    };
    if let Some(wv) = app.get_webview(&tab_id) {
        let js = match action {
            "back" => "window.history.back()",
            "forward" => "window.history.forward()",
            "reload" => "window.location.reload()",
            "stop" => "window.stop()",
            _ => return,
        };
        let _ = wv.eval(js);
    }
}

pub fn cycle_tab_internal(app: &AppHandle, delta: isize) {
    let state = app.state::<BrowserState>();
    let next_id = {
        let g = crate::sync_util::lock_or_recover(&state.inner);
        let ws_tabs: Vec<&TabInfo> = g
            .tabs
            .iter()
            .filter(|t| t.workspace_id == g.active_workspace_id)
            .collect();
        if ws_tabs.len() <= 1 {
            return;
        }
        let current = g
            .active_tab_id
            .as_ref()
            .and_then(|aid| ws_tabs.iter().position(|t| &t.id == aid))
            .unwrap_or(0) as isize;
        let len = ws_tabs.len() as isize;
        let next = ((current + delta) % len + len) % len;
        ws_tabs[next as usize].id.clone()
    };
    let _ = switch_tab_internal(app, &next_id);
}

pub fn switch_tab_by_index_internal(app: &AppHandle, index_1_based: usize) {
    let state = app.state::<BrowserState>();
    let target = {
        let g = crate::sync_util::lock_or_recover(&state.inner);
        let ws_tabs: Vec<&TabInfo> = g
            .tabs
            .iter()
            .filter(|t| t.workspace_id == g.active_workspace_id)
            .collect();
        if ws_tabs.is_empty() {
            return;
        }
        if index_1_based == 9 {
            ws_tabs.last().map(|t| t.id.clone())
        } else {
            ws_tabs
                .get(index_1_based.saturating_sub(1))
                .map(|t| t.id.clone())
        }
    };
    if let Some(id) = target {
        let _ = switch_tab_internal(app, &id);
    }
}

/// Sweeps inactive background tabs immediately when macOS free RAM dips below threshold.
pub fn sleep_low_ram_tabs(app: &AppHandle) -> usize {
    let state = app.state::<BrowserState>();
    let victims: Vec<String> = {
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
        let active_id = g.active_tab_id.clone();
        let split_id = g.split_tab_id.clone();
        let keep_domains = g.settings.keep_awake_domains.clone();
        let mut list = Vec::new();
        for tab in &mut g.tabs {
            if tab.status == TabStatus::Awake
                && tab.url != NEWTAB_URL
                && active_id.as_deref() != Some(tab.id.as_str())
                && split_id.as_deref() != Some(tab.id.as_str())
                && !tab.pinned
                && !tab.keep_awake
                && !tab.has_dirty_form
                && !(tab.playing_audio && !tab.muted)
                && !host_matches_keep_awake(&tab.url, &keep_domains)
            {
                tab.status = TabStatus::Sleeping;
                tab.loading = false;
                tab.playing_audio = false;
                list.push(tab.id.clone());
            }
        }
        g.total_slept_count += list.len() as u64;
        list
    };

    let count = victims.len();
    for id in &victims {
        destroy_tab_webview_saving_state(app, id, true);
    }
    if count > 0 {
        state.persist(app);
        state.emit_state(app);
    }
    count
}

/// Toggles native macOS Picture-in-Picture on the active web tab's playing/largest video.
pub fn toggle_pip_internal(app: &AppHandle) {
    let _ = eval_on_active_tab(app, PIP_TOGGLE_JS);
}

/// Mutes or unmutes a specific tab's WebView audio without needing to switch to it.
pub fn toggle_mute_tab_internal(app: &AppHandle, tab_id: &str) {
    let state = app.state::<BrowserState>();
    let next_muted = {
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
        if let Some(tab) = g.tabs.iter_mut().find(|t| t.id == tab_id) {
            tab.muted = !tab.muted;
            Some(tab.muted)
        } else {
            None
        }
    };
    if let Some(muted) = next_muted {
        if let Some(wv) = app.get_webview(tab_id) {
            set_webview_muted(&wv, muted);
        }
        state.emit_state(app);
    }
}

/// Syncs SPA URL updates (YouTube / Chess.com pushState), SponsorBlock, tab audio badges,
/// RAM telemetry, low-RAM auto-sleep, and idle tab sweeps.
/// Throttles polling when the main window is unfocused to save CPU & battery.
pub fn background_tick(app: &AppHandle, tick_num: u64) {
    let state = app.state::<BrowserState>();
    let is_focused = state.window_focused.load(Ordering::Relaxed);

    // Every tick (~2s): check active tab URL for SPA pushState changes & SponsorBlock sync
    let (active_tab_id, awake_web_ids) = {
        let g = crate::sync_util::lock_or_recover(&state.inner);
        let awake_ids: Vec<String> = g
            .tabs
            .iter()
            .filter(|t| t.status == TabStatus::Awake && t.url != NEWTAB_URL)
            .map(|t| t.id.clone())
            .collect();
        (g.active_tab_id.clone(), awake_ids)
    };
    let mut url_changed = false;
    let mut changed_tab_url: Option<(String, String, String, bool)> = None;
    if let Some(ref aid) = active_tab_id {
        if is_focused && tick_num % 5 == 0 {
            snapshot_tab_page_state(app, aid);
        }
        if let Some(wv) = app.get_webview(aid) {
            if let Ok(live_url) = wv.url() {
                let s = live_url.to_string();
                if s.starts_with("http://") || s.starts_with("https://") {
                    let mut g = crate::sync_util::lock_or_recover(&state.inner);
                    if let Some(tab) = g.tabs.iter_mut().find(|t| &t.id == aid) {
                        if tab.url != s {
                            tab.url = s.clone();
                            url_changed = true;
                            changed_tab_url = Some((aid.clone(), s, tab.title.clone(), tab.private));
                        }
                    }
                }
            }
        }
    }
    if let Some((tid, new_url, title, is_priv)) = changed_tab_url {
        if !is_priv {
            if let Some(hist) = app.try_state::<HistoryState>() {
                hist.record_visit(&new_url, &title, now_ms());
            }
        }
        if new_url.contains("youtube.com") || new_url.contains("youtu.be") {
            sync_tab_sponsorblock(app, &tid, &new_url);
        }
    }

    // Focus / Pomodoro Timer check (ticks every ~2s while active)
    let mut focus_updated = false;
    {
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
        if g.focus_active {
            if now_ms() >= g.focus_ends_at_ms {
                g.focus_active = false;
                g.focus_ends_at_ms = 0;
                g.focus_blocked_notice = None;
                drop(g);
                set_focus_content_blocker(app, Vec::new(), false);
                focus_updated = true;
            } else {
                focus_updated = true;
            }
        }
    }

    // Refresh native WebKit audio playback state (~4s when focused, ~10s when unfocused)
    let poll_audio = (is_focused && tick_num % 2 == 0) || (!is_focused && tick_num % 5 == 0);
    if poll_audio && !awake_web_ids.is_empty() {
        let app_audio = app.clone();
        let _ = app.run_on_main_thread(move || {
            for tid in awake_web_ids {
                if let Some(wv) = app_audio.get_webview(&tid) {
                    query_webview_playing_audio(&wv, tid, app_audio.clone());
                }
            }
        });
    }

    // Refresh RAM telemetry & enforce Auto-Sleep on Low Mac RAM (~6s focused, ~30s unfocused)
    let mut stats_updated = false;
    let stats_interval = if is_focused { 3 } else { 15 };
    if tick_num % stats_interval == 0 {
        let app_rss = read_app_rss_mb();
        let breakdown = read_system_memory_breakdown();
        let sys_free = breakdown.as_ref().map(|b| b.available_mb);
        let should_low_ram_sleep = {
            let mut g = crate::sync_util::lock_or_recover(&state.inner);
            g.cached_app_rss_mb = app_rss;
            g.cached_system_free_mb = sys_free;
            let threshold = g.settings.low_ram_sleep_mb;
            let low = breakdown
                .as_ref()
                .is_some_and(|b| is_under_memory_pressure(b, threshold));
            g.low_ram_active = low;
            low
        };
        if should_low_ram_sleep {
            let app_low = app.clone();
            let _ = app.run_on_main_thread(move || {
                sleep_low_ram_tabs(&app_low);
            });
            crate::adblock::flush_webkit_memory_cache(app);
        }
        stats_updated = true;
    }

    // Every 30 ticks (~60s): flush dirty history to disk (also flushed on WindowEvent::CloseRequested)
    if tick_num % 30 == 0 {
        if let Some(hist) = app.try_state::<HistoryState>() {
            hist.persist_if_dirty(app);
        }
    }

    // Every 7 ticks (~14s): run idle tab sleep sweep
    if tick_num % 7 == 0 {
        let app_main = app.clone();
        let _ = app.run_on_main_thread(move || {
            sleep_idle_tabs(&app_main);
        });
    }

    // Every 15 ticks (~30s): auto-lock Bitwarden CLI session after 15 minutes idle
    if tick_num % 15 == 0 {
        if let Some(bw) = app.try_state::<crate::bitwarden::BitwardenState>() {
            if bw.auto_lock_if_idle(now_ms(), 15 * 60 * 1000) {
                emit_toast(app, "Bitwarden vault auto-locked after inactivity");
            }
        }
    }

    if url_changed {
        state.emit_state(app);
    } else if stats_updated || focus_updated {
        state.emit_stats(app);
    }
}

pub fn update_settings_internal(app: &AppHandle, new_settings: BrowserSettings) {
    let state = app.state::<BrowserState>();
    let (
        adblock_on,
        yt_adblock_on,
        sponsorblock_on,
        hide_shorts_on,
        yt_home,
        yt_comments,
        yt_sidebar,
        video_mem_saver,
        video_max_quality,
        video_block_60fps,
        keyboard_hints_on,
        focus_active,
        focus_domains,
        awake_tabs,
    ) = {
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
        let bw_url = if new_settings.bitwarden_url.trim().is_empty() {
            "https://vault.bitwarden.com".to_string()
        } else {
            new_settings.bitwarden_url.trim().to_string()
        };
        let max_quality = match new_settings.video_max_quality.as_str() {
            "auto" | "1080p" | "720p" | "480p" => new_settings.video_max_quality.clone(),
            _ => "1080p".to_string(),
        };
        g.settings = BrowserSettings {
            max_awake_tabs: new_settings.max_awake_tabs.clamp(1, 12),
            idle_sleep_minutes: new_settings.idle_sleep_minutes.min(180),
            strict_popup_blocker: new_settings.strict_popup_blocker,
            adblock_enabled: new_settings.adblock_enabled,
            adblock_paused_domains: new_settings.adblock_paused_domains,
            youtube_adblock_enabled: new_settings.youtube_adblock_enabled,
            sponsorblock_enabled: new_settings.sponsorblock_enabled,
            hide_youtube_shorts: new_settings.hide_youtube_shorts,
            yt_hide_home_feed: new_settings.yt_hide_home_feed,
            yt_hide_comments: new_settings.yt_hide_comments,
            yt_hide_sidebar: new_settings.yt_hide_sidebar,
            video_memory_saver: new_settings.video_memory_saver,
            video_max_quality: max_quality,
            video_block_60fps: new_settings.video_block_60fps,
            strip_tracking_params: new_settings.strip_tracking_params,
            auto_reject_cookies: new_settings.auto_reject_cookies,
            dark_mode_domains: new_settings.dark_mode_domains,
            focus_blocked_domains: new_settings.focus_blocked_domains,
            low_ram_sleep_mb: new_settings.low_ram_sleep_mb.min(4096),
            bitwarden_url: bw_url,
            show_bookmarks_bar: new_settings.show_bookmarks_bar,
            keyboard_hints_enabled: new_settings.keyboard_hints_enabled,
            background_tabs_open_sleeping: new_settings.background_tabs_open_sleeping,
            sleep_on_startup: new_settings.sleep_on_startup,
            search_engine: new_settings.search_engine,
            keep_awake_domains: new_settings.keep_awake_domains,
            quick_links: new_settings.quick_links,
        };
        let awake: Vec<(String, String)> = g
            .tabs
            .iter()
            .filter(|t| t.status == TabStatus::Awake && t.url != NEWTAB_URL)
            .map(|t| (t.id.clone(), t.url.clone()))
            .collect();
        (
            g.settings.adblock_enabled,
            g.settings.youtube_adblock_enabled,
            g.settings.sponsorblock_enabled,
            g.settings.hide_youtube_shorts,
            g.settings.yt_hide_home_feed,
            g.settings.yt_hide_comments,
            g.settings.yt_hide_sidebar,
            g.settings.video_memory_saver,
            g.settings.video_max_quality.clone(),
            g.settings.video_block_60fps,
            g.settings.keyboard_hints_enabled,
            g.focus_active,
            g.settings.focus_blocked_domains.clone(),
            awake,
        )
    };
    sync_content_blockers_to_all_tabs(app, adblock_on, yt_adblock_on);
    if focus_active {
        set_focus_content_blocker(app, focus_domains, true);
    }

    // Apply Clean YouTube (Shorts / Home Feed / Comments / Sidebar), Video Memory Saver & SponsorBlock toggles live
    let clean_js = youtube_clean_toggle_js(hide_shorts_on, yt_home, yt_comments, yt_sidebar);
    let video_mem_js = video_memory_saver_js(video_mem_saver, &video_max_quality, video_block_60fps);
    let hints_cfg_js = link_hints_config_js(keyboard_hints_on);
    for (tid, url) in awake_tabs {
        if let Some(wv) = app.get_webview(&tid) {
            let _ = wv.eval(&hints_cfg_js);
            let _ = wv.eval(&video_mem_js);
            if url.contains("youtube.com") || url.contains("youtube-nocookie.com") || url.contains("youtu.be") {
                let _ = wv.eval(&clean_js);
                if !sponsorblock_on {
                    let _ = wv.eval(
                        "window.__wbSetSponsorSegments && window.__wbSetSponsorSegments(null, []);",
                    );
                }
            }
        }
        if sponsorblock_on && (url.contains("youtube.com") || url.contains("youtube-nocookie.com") || url.contains("youtu.be")) {
            sync_tab_sponsorblock(app, &tid, &url);
        }
    }

    let sec_labels: Vec<String> = {
        let g = crate::sync_util::lock_or_recover(&state.inner);
        g.secondary_windows.keys().cloned().collect()
    };
    for sec_label in sec_labels {
        if let Some(wv) = app.get_webview(&format!("{sec_label}-content")) {
            let _ = wv.eval(&hints_cfg_js);
            let _ = wv.eval(&video_mem_js);
        }
    }

    enforce_awake_cap(app);
    state.persist(app);
    state.emit_state(app);
}


pub fn reopen_closed_tab_internal(app: &AppHandle) -> Result<Option<String>, String> {
    let state = app.state::<BrowserState>();
    let popped = {
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
        let active_ws = g.active_workspace_id.clone();
        if let Some(idx) = g
            .closed_tabs
            .iter()
            .rposition(|c| c.workspace_id == active_ws)
        {
            Some(g.closed_tabs.remove(idx))
        } else {
            g.closed_tabs.pop()
        }
    };
    let Some(closed) = popped else {
        return Ok(None);
    };
    let id = create_tab_internal(app, Some(closed.url), true)?;
    Ok(Some(id))
}

// ─── Workspaces / Tab Spaces ───


pub fn emit_toast(app: &AppHandle, message: &str) {
    if let Some(chrome) = app.get_webview(CHROME_WEBVIEW_LABEL) {
        let _ = chrome.emit("toast", message);
    } else {
        let _ = app.emit("toast", message);
    }
}

/// Asynchronously reads scrollY and dirty-form state from a live tab WebView.
pub fn snapshot_tab_page_state(app: &AppHandle, tab_id: &str) {
    let app_clone = app.clone();
    let tid = tab_id.to_string();
    let _ = app.run_on_main_thread(move || {
        let Some(wv) = app_clone.get_webview(&tid) else {
            return;
        };
        let app_cb = app_clone.clone();
        let tid_cb = tid.clone();
        eval_webview_js_string(&wv, TAB_PAGE_STATE_JS.to_string(), move |res| {
            let Some(json_str) = res else { return };
            let Ok(v) = serde_json::from_str::<serde_json::Value>(&json_str) else {
                return;
            };
            let scroll_y = v.get("scrollY").and_then(|x| x.as_f64()).unwrap_or(0.0);
            let dirty = v.get("dirty").and_then(|x| x.as_bool()).unwrap_or(false);
            let state = app_cb.state::<BrowserState>();
            let mut g = crate::sync_util::lock_or_recover(&state.inner);
            if let Some(tab) = g.tabs.iter_mut().find(|t| t.id == tid_cb) {
                tab.scroll_y = scroll_y;
                tab.has_dirty_form = dirty;
            }
        });
    });
}


pub fn toggle_keep_awake_tab_internal(app: &AppHandle, tab_id: &str) {
    let state = app.state::<BrowserState>();
    let next = {
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
        if let Some(tab) = g.tabs.iter_mut().find(|t| t.id == tab_id) {
            tab.keep_awake = !tab.keep_awake;
            Some(tab.keep_awake)
        } else {
            None
        }
    };
    if let Some(val) = next {
        state.persist(app);
        state.emit_state(app);
        emit_toast(
            app,
            if val {
                "Tab locked awake"
            } else {
                "Tab can auto-sleep again"
            },
        );
    }
}

/// Opens a background tab via ⌘+Click; sleeps immediately (0 MB) when `background_tabs_open_sleeping` is enabled.

pub fn create_background_tab_internal(app: &AppHandle, raw_url: String) -> Result<String, String> {
    let state = app.state::<BrowserState>();
    let open_sleeping = {
        let g = crate::sync_util::lock_or_recover(&state.inner);
        g.settings.background_tabs_open_sleeping
    };
    if !open_sleeping {
        let id = create_tab_internal(app, Some(raw_url), false)?;
        emit_toast(app, "Opened in background tab");
        return Ok(id);
    }

    let now = now_ms();
    let tab_id = {
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
        let id = format!("tab-{}", g.next_tab_num);
        g.next_tab_num += 1;
        let url = normalize_input_to_url(&raw_url, &g.settings.search_engine);
        let title = title_from_url(&url);
        let ws_id = g.active_workspace_id.clone();
        let zoom = host_key(&url)
            .and_then(|h| g.domain_zooms.get(&h).copied())
            .unwrap_or(1.0);
        g.tabs.push(TabInfo {
            id: id.clone(),
            url,
            title,
            status: TabStatus::Sleeping,
            pinned: false,
            loading: false,
            playing_audio: false,
            muted: false,
            workspace_id: ws_id,
            zoom,
            private: false,
            reader_mode: false,
            yt_lite_mode: false,
            playback_rate: 1.0,
            keep_awake: false,
            scroll_y: 0.0,
            has_dirty_form: false,
            last_active_ms: now,
        });
        id
    };
    state.persist(app);
    state.emit_state(app);
    emit_toast(app, "Opened sleeping tab (0 MB)");
    Ok(tab_id)
}

pub fn reorder_tab_internal(app: &AppHandle, tab_id: &str, target_tab_id: &str) {
    if tab_id == target_tab_id {
        return;
    }
    let state = app.state::<BrowserState>();
    let changed = {
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
        let Some(from_idx) = g.tabs.iter().position(|t| t.id == tab_id) else {
            return;
        };
        let Some(to_idx) = g.tabs.iter().position(|t| t.id == target_tab_id) else {
            return;
        };
        if g.tabs[from_idx].workspace_id != g.tabs[to_idx].workspace_id {
            return;
        }
        let item = g.tabs.remove(from_idx);
        let insert_idx = if from_idx < to_idx { to_idx } else { to_idx };
        g.tabs.insert(insert_idx, item);
        true
    };
    if changed {
        state.persist(app);
        state.emit_state(app);
    }
}

pub fn duplicate_tab_internal(app: &AppHandle, tab_id: &str) -> Result<String, String> {
    let state = app.state::<BrowserState>();
    let (url, is_priv) = {
        let g = crate::sync_util::lock_or_recover(&state.inner);
        let Some(tab) = g.tabs.iter().find(|t| t.id == tab_id) else {
            return Err(format!("Tab not found: {tab_id}"));
        };
        (tab.url.clone(), tab.private)
    };
    create_tab_with_options_internal(app, Some(url), true, is_priv)
}

pub fn close_other_tabs_internal(app: &AppHandle, keep_tab_id: &str) {
    let state = app.state::<BrowserState>();
    let to_close: Vec<String> = {
        let g = crate::sync_util::lock_or_recover(&state.inner);
        let Some(keep_ws) = g.tabs.iter().find(|t| t.id == keep_tab_id).map(|t| t.workspace_id.clone()) else {
            return;
        };
        g.tabs
            .iter()
            .filter(|t| t.workspace_id == keep_ws && t.id != keep_tab_id && !t.pinned)
            .map(|t| t.id.clone())
            .collect()
    };
    for id in to_close {
        let _ = close_tab_internal(app, &id);
    }
}

pub fn close_tabs_to_right_internal(app: &AppHandle, tab_id: &str) {
    let state = app.state::<BrowserState>();
    let to_close: Vec<String> = {
        let g = crate::sync_util::lock_or_recover(&state.inner);
        let Some(anchor) = g.tabs.iter().find(|t| t.id == tab_id) else {
            return;
        };
        let ws_id = anchor.workspace_id.clone();
        let ws_tabs: Vec<&TabInfo> = g.tabs.iter().filter(|t| t.workspace_id == ws_id).collect();
        let Some(pos) = ws_tabs.iter().position(|t| t.id == tab_id) else {
            return;
        };
        ws_tabs[pos + 1..]
            .iter()
            .filter(|t| !t.pinned)
            .map(|t| t.id.clone())
            .collect()
    };
    for id in to_close {
        let _ = close_tab_internal(app, &id);
    }
}

pub fn switch_mru_tab_internal(app: &AppHandle) {
    let state = app.state::<BrowserState>();
    let target: Option<String> = {
        let g = crate::sync_util::lock_or_recover(&state.inner);
        let active_id = g.active_tab_id.as_deref();
        let ws_id = g.active_workspace_id.as_str();
        g.mru_tab_ids
            .iter()
            .find(|id| {
                Some(id.as_str()) != active_id
                    && g.tabs
                        .iter()
                        .any(|t| &t.id == *id && t.workspace_id == ws_id)
            })
            .cloned()
    };
    if let Some(tid) = target {
        let _ = switch_tab_internal(app, &tid);
    } else {
        cycle_tab_internal(app, 1);
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_domains_urls_and_searches() {
        assert_eq!(normalize_input_to_url("chess.com", "google"), "https://chess.com");
        assert_eq!(
            normalize_input_to_url("https://www.youtube.com/watch?v=1", "google"),
            "https://www.youtube.com/watch?v=1"
        );
        assert_eq!(
            normalize_input_to_url("localhost:3000", "google"),
            "http://localhost:3000"
        );
        assert_eq!(
            normalize_input_to_url("watch anime online", "duckduckgo"),
            "https://duckduckgo.com/?q=watch+anime+online"
        );
        assert_eq!(normalize_input_to_url("", "google"), NEWTAB_URL);
    }

    #[test]
    fn matches_keep_awake_domains() {
        let domains = vec!["chess.com".to_string(), "music.youtube.com".to_string()];
        assert!(host_matches_keep_awake("https://www.chess.com/play", &domains));
        assert!(host_matches_keep_awake("https://chess.com/game", &domains));
        assert!(!host_matches_keep_awake("https://www.youtube.com/watch?v=1", &domains));
        assert!(host_matches_keep_awake("https://music.youtube.com/", &domains));
    }
}
