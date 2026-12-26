use crate::adblock::{
    apply_content_blockers, build_find_in_page_js, build_media_control_js, build_playback_rate_js,
    build_restore_scroll_js, dark_mode_toggle_js, eval_webview_js_string,
    harden_external_auth_window, harden_external_tab_webview, open_webview_devtools,
    query_webview_playing_audio, refresh_google_session_status, set_focus_content_blocker,
    set_webview_muted, set_webview_page_zoom, sync_content_blockers_to_all_tabs,
    youtube_clean_toggle_js, CLEAN_WEBVIEW_ENV_JS, PEEK_LINK_CLICK_JS, PIP_TOGGLE_JS,
    READER_MODE_TOGGLE_JS, TAB_PAGE_STATE_JS, YOUTUBE_ADBLOCK_JS, YOUTUBE_SPONSORBLOCK_JS,
};
use crate::bookmarks::BookmarkState;
use crate::focus::{is_domain_focus_blocked, FocusSnapshot};
use crate::history::HistoryState;
use crate::memory::{read_app_rss_mb, read_macos_available_mb, MemoryStats};
use crate::persistence::{
    default_workspaces, load_state, save_state, workspace_data_store_id, BrowserSettings,
    ClosedTab, PersistedState, QuickLink, TabInfo, TabStatus, Workspace, DEFAULT_WORKSPACE_ID,
};
use crate::popup_guard::{evaluate_popup, BlockedPopup, PopupDecision};
use crate::privacy::{strip_tracking_params, COOKIE_AUTO_REJECT_JS};
use crate::sponsorblock::sync_tab_sponsorblock;
use crate::userscripts::UserscriptState;
use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;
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
pub const CHROME_HEIGHT: f64 = 78.0;
pub const BOOKMARKS_BAR_HEIGHT: f64 = 28.0;
pub const SUBBAR_HEIGHT: f64 = 36.0;
pub const SPLIT_DIVIDER_W: f64 = 6.0;
pub const NEWTAB_URL: &str = "about:newtab";

const MAX_CLOSED_TABS: usize = 30;
const ZOOM_LEVELS: &[f64] = &[
    0.5, 0.67, 0.75, 0.8, 0.9, 1.0, 1.1, 1.25, 1.33, 1.5, 1.75, 2.0, 2.5, 3.0,
];
const SPEED_LEVELS: &[f64] = &[0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0];

const SAFARI_USER_AGENT: &str =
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
    pub started_at_ms: u64,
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
    pub cached_app_rss_mb: f64,
    pub cached_system_free_mb: Option<f64>,
}

#[derive(Clone)]
pub struct BrowserState {
    pub inner: Arc<Mutex<BrowserInner>>,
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
                cached_app_rss_mb: 0.0,
                cached_system_free_mb: None,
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
                cached_app_rss_mb: 0.0,
                cached_system_free_mb: None,
            }
        };

        Self {
            inner: Arc::new(Mutex::new(inner)),
        }
    }

    pub fn snapshot(&self) -> BrowserSnapshot {
        let g = self.inner.lock().unwrap();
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
            let g = self.inner.lock().unwrap();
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

fn host_matches_keep_awake(url_str: &str, domains: &[String]) -> bool {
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

fn window_logical_size(app: &AppHandle) -> Option<(f64, f64)> {
    let window = app.get_window(MAIN_WINDOW_LABEL)?;
    let size = window.inner_size().ok()?;
    let scale = window.scale_factor().unwrap_or(1.0);
    let logical: LogicalSize<f64> = size.to_logical(scale);
    Some((logical.width.max(320.0), logical.height.max(200.0)))
}

fn compute_bitwarden_drawer_geometry(window_w: f64, wide: bool) -> (f64, f64) {
    let drawer_w = if wide {
        (window_w * 0.72)
            .clamp(720.0, 960.0)
            .min((window_w - 180.0).max(400.0))
    } else {
        (window_w * 0.45)
            .clamp(460.0, 620.0)
            .min((window_w - 280.0).max(340.0))
    };
    // Give Bitwarden Web Vault a guaranteed >= 760px CSS viewport so its sidebar & table never clip
    let page_zoom = (drawer_w / 760.0).clamp(0.72, 1.0);
    (drawer_w, page_zoom)
}

fn host_key(url_str: &str) -> Option<String> {
    Url::parse(url_str)
        .ok()
        .and_then(|u| u.host_str().map(|h| h.to_lowercase()))
}

fn unique_download_path(dir: &PathBuf, suggested: &str) -> PathBuf {
    let clean_name = suggested
        .rsplit(['/', '\\'])
        .next()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("download");
    let candidate = dir.join(clean_name);
    if !candidate.exists() {
        return candidate;
    }
    let stem = candidate
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("download");
    let ext = candidate.extension().and_then(|s| s.to_str());
    for i in 1..=999 {
        let name = match ext {
            Some(e) => format!("{stem} ({i}).{e}"),
            None => format!("{stem} ({i})"),
        };
        let p = dir.join(name);
        if !p.exists() {
            return p;
        }
    }
    candidate
}

fn compute_peek_geometry(w: f64, h: f64, top_h: f64) -> (f64, f64, f64, f64) {
    let card_w = (w * 0.80)
        .clamp(520.0, 1040.0)
        .min((w - 48.0).max(320.0));
    let card_x = ((w - card_w) / 2.0).max(16.0);
    let card_header_h = 44.0;
    let body_y = top_h + 24.0 + card_header_h;
    let body_h = (h - body_y - 28.0).max(200.0);
    (card_x, body_y, card_w, body_h)
}

/// Synchronizes bounds and visibility of the chrome webview, optional Bitwarden drawer,
/// optional Hover Peek popover, optional Split View secondary pane, and all child tab webviews.
pub fn sync_layout(app: &AppHandle) {
    let Some((w, h)) = window_logical_size(app) else {
        return;
    };
    let state = app.state::<BrowserState>();
    let (
        overlay_open,
        peek_open,
        bitwarden_drawer_open,
        bitwarden_drawer_wide,
        find_bar_open,
        omnibox_suggestions_open,
        chrome_menu_open,
        show_bookmarks_bar,
        active_web_tab_id,
        split_tab_id,
        split_web_tab_id,
        split_ratio,
        all_tab_ids,
    ) = {
        let g = state.inner.lock().unwrap();
        let active_web = g.active_tab_id.as_ref().and_then(|aid| {
            g.tabs.iter().find(|t| &t.id == aid).and_then(|t| {
                if t.status == TabStatus::Awake && t.url != NEWTAB_URL {
                    Some(t.id.clone())
                } else {
                    None
                }
            })
        });
        let valid_split = g.split_tab_id.as_ref().and_then(|sid| {
            if g.active_tab_id.as_deref() == Some(sid.as_str()) {
                return None;
            }
            g.tabs
                .iter()
                .find(|t| &t.id == sid && t.workspace_id == g.active_workspace_id)
                .map(|t| t.id.clone())
        });
        let split_web = valid_split.as_ref().and_then(|sid| {
            g.tabs.iter().find(|t| &t.id == sid).and_then(|t| {
                if t.status == TabStatus::Awake && t.url != NEWTAB_URL {
                    Some(t.id.clone())
                } else {
                    None
                }
            })
        });
        let ids: Vec<String> = g.tabs.iter().map(|t| t.id.clone()).collect();
        (
            g.overlay_open,
            g.peek_url.is_some(),
            g.bitwarden_drawer_open,
            g.bitwarden_drawer_wide,
            g.find_bar_open,
            g.omnibox_suggestions_open,
            g.chrome_menu_open,
            g.settings.show_bookmarks_bar,
            active_web,
            valid_split,
            split_web,
            g.split_ratio.clamp(0.25, 0.75),
            ids,
        )
    };

    let show_peek = !overlay_open && peek_open;
    let has_split = !overlay_open && !show_peek && split_tab_id.is_some();
    let show_content =
        !overlay_open && !show_peek && (active_web_tab_id.is_some() || split_web_tab_id.is_some());
    let show_drawer = !overlay_open && !show_peek && bitwarden_drawer_open;
    let (drawer_w, drawer_zoom) = if show_drawer {
        compute_bitwarden_drawer_geometry(w, bitwarden_drawer_wide)
    } else {
        (0.0, 1.0)
    };

    let extra_top = (if find_bar_open && !overlay_open && !show_peek {
        SUBBAR_HEIGHT
    } else {
        0.0
    }) + (if omnibox_suggestions_open && !overlay_open {
        SUBBAR_HEIGHT
    } else {
        0.0
    }) + (if show_bookmarks_bar && !overlay_open && !show_peek {
        BOOKMARKS_BAR_HEIGHT
    } else {
        0.0
    });
    let top_h = CHROME_HEIGHT + extra_top;
    let content_w = (w - drawer_w).max(180.0);
    let content_h = (h - top_h).max(1.0);

    if let Some(chrome) = app.get_webview(CHROME_WEBVIEW_LABEL) {
        // Keep chrome full-height when showing NewTab/Overlay, Hover Peek backdrop, Context Menu, or Split View
        let target_h = if show_content && !has_split && !chrome_menu_open { top_h } else { h };
        let _ = chrome.set_position(LogicalPosition::new(0.0, 0.0));
        let _ = chrome.set_size(LogicalSize::new(w, target_h));
    }

    let left_w = if has_split {
        let max_left = (content_w - 200.0 - SPLIT_DIVIDER_W).max(200.0);
        (content_w * split_ratio - SPLIT_DIVIDER_W / 2.0).clamp(200.0, max_left)
    } else {
        content_w
    };
    let right_x = left_w + SPLIT_DIVIDER_W;
    let right_w = (content_w - right_x).max(160.0);

    for tab_id in all_tab_ids {
        if let Some(wv) = app.get_webview(&tab_id) {
            if !overlay_open && !show_peek && active_web_tab_id.as_deref() == Some(tab_id.as_str()) {
                let _ = wv.set_position(LogicalPosition::new(0.0, top_h));
                let _ = wv.set_size(LogicalSize::new(left_w, content_h));
                let _ = wv.show();
            } else if has_split && split_web_tab_id.as_deref() == Some(tab_id.as_str()) {
                let _ = wv.set_position(LogicalPosition::new(right_x, top_h));
                let _ = wv.set_size(LogicalSize::new(right_w, content_h));
                let _ = wv.show();
            } else {
                let _ = wv.hide();
            }
        }
    }

    if let Some(bw_wv) = app.get_webview(BITWARDEN_WEBVIEW_LABEL) {
        if show_drawer {
            let _ = bw_wv.set_position(LogicalPosition::new(content_w, top_h));
            let _ = bw_wv.set_size(LogicalSize::new(drawer_w, content_h));
            set_webview_page_zoom(&bw_wv, drawer_zoom);
            let _ = bw_wv.show();
        } else {
            let _ = bw_wv.hide();
        }
    }

    if let Some(peek_wv) = app.get_webview(PEEK_WEBVIEW_LABEL) {
        if show_peek {
            let (px, py, pw, ph) = compute_peek_geometry(w, h, top_h);
            let _ = peek_wv.set_position(LogicalPosition::new(px, py));
            let _ = peek_wv.set_size(LogicalSize::new(pw, ph));
            let _ = peek_wv.show();
        } else {
            let _ = peek_wv.hide();
        }
    }
}

/// Creates a child WKWebView for a tab if it does not already exist.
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
        auto_reject_cookies,
        initial_dark_mode,
        initial_muted,
        initial_zoom,
        is_private,
        ws_isolated_id,
    ) = {
        let state = app.state::<BrowserState>();
        let mut g = state.inner.lock().unwrap();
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
            g.settings.auto_reject_cookies,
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
        .initialization_script(YOUTUBE_SPONSORBLOCK_JS);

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
                return false;
            }
            if scheme == "http" || scheme == "https" {
                let state = app_nav.state::<BrowserState>();
                let (blocked_host, changed) = {
                    let mut g = state.inner.lock().unwrap();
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
                        let mut g = state.inner.lock().unwrap();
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
                        let mut g = state.inner.lock().unwrap();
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
                let mut g = state.inner.lock().unwrap();
                if let Some(tab) = g.tabs.iter_mut().find(|t| t.id == tab_id_load) {
                    tab.loading = is_loading;
                    if is_loading {
                        tab.reader_mode = false;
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
                    let mut g = state.inner.lock().unwrap();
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
                let mut g = state.inner.lock().unwrap();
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
                let g = state.inner.lock().unwrap();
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
                        let mut g = state.inner.lock().unwrap();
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
                        let mut g = state.inner.lock().unwrap();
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

    Ok(())
}

/// Closes a child WKWebView so macOS reclaims its WebContent process memory immediately.
fn destroy_tab_webview(app: &AppHandle, tab_id: &str) {
    if let Some(wv) = app.get_webview(tab_id) {
        let _ = wv.close();
    }
}

/// Enforces `settings.max_awake_tabs` using LRU eviction on non-protected inactive tabs.
pub fn enforce_awake_cap(app: &AppHandle) -> usize {
    let state = app.state::<BrowserState>();
    let to_sleep: Vec<String> = {
        let mut g = state.inner.lock().unwrap();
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
        destroy_tab_webview(app, id);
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
        let mut g = state.inner.lock().unwrap();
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
        destroy_tab_webview(app, id);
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
        let mut g = state.inner.lock().unwrap();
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
        let g = state.inner.lock().unwrap();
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
        let g = state.inner.lock().unwrap();
        g.active_workspace_id.clone()
    };
    if tab_ws != current_ws {
        switch_workspace_internal(app, &tab_ws)?;
    }

    let (needs_wake_url, exists, prev_to_snapshot) = {
        let mut g = state.inner.lock().unwrap();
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
        let mut g = state.inner.lock().unwrap();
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
        let mut g = state.inner.lock().unwrap();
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
        let parsed = Url::parse(&target_url).map_err(|e| format!("Invalid URL: {e}"))?;
        wv.navigate(parsed)
            .map_err(|e| format!("Navigation failed: {e}"))?;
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
        let mut g = state.inner.lock().unwrap();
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
        destroy_tab_webview(app, tab_id);
        sync_layout(app);
        state.persist(app);
        state.emit_state(app);
    }
}

pub fn sleep_all_inactive_internal(app: &AppHandle) -> usize {
    let state = app.state::<BrowserState>();
    let victims: Vec<String> = {
        let mut g = state.inner.lock().unwrap();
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
        destroy_tab_webview(app, id);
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
        let mut g = state.inner.lock().unwrap();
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
        let g = state.inner.lock().unwrap();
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
        let g = state.inner.lock().unwrap();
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
        let g = state.inner.lock().unwrap();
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
        let mut g = state.inner.lock().unwrap();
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
        destroy_tab_webview(app, id);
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
        let mut g = state.inner.lock().unwrap();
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
pub fn background_tick(app: &AppHandle, tick_num: u64) {
    let state = app.state::<BrowserState>();

    // Every tick (~2s): check active tab URL for SPA pushState changes & SponsorBlock sync
    let (active_tab_id, awake_web_ids) = {
        let g = state.inner.lock().unwrap();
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
        if tick_num % 2 == 0 {
            snapshot_tab_page_state(app, aid);
        }
        if let Some(wv) = app.get_webview(aid) {
            if let Ok(live_url) = wv.url() {
                let s = live_url.to_string();
                if s.starts_with("http://") || s.starts_with("https://") {
                    let mut g = state.inner.lock().unwrap();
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
        let mut g = state.inner.lock().unwrap();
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

    // Every tick (~2s): refresh native WebKit audio playback state for awake web tabs
    if !awake_web_ids.is_empty() {
        let app_audio = app.clone();
        let _ = app.run_on_main_thread(move || {
            for tid in awake_web_ids {
                if let Some(wv) = app_audio.get_webview(&tid) {
                    query_webview_playing_audio(&wv, tid, app_audio.clone());
                }
            }
        });
    }

    // Every 3 ticks (~6s): refresh RAM telemetry & enforce Auto-Sleep on Low Mac RAM
    let mut stats_updated = false;
    if tick_num % 3 == 0 {
        let app_rss = read_app_rss_mb();
        let sys_free = read_macos_available_mb();
        let should_low_ram_sleep = {
            let mut g = state.inner.lock().unwrap();
            g.cached_app_rss_mb = app_rss;
            g.cached_system_free_mb = sys_free;
            let threshold = g.settings.low_ram_sleep_mb;
            let low = threshold > 0
                && sys_free.is_some_and(|free_mb| free_mb < threshold as f64);
            g.low_ram_active = low;
            low
        };
        if should_low_ram_sleep {
            let app_low = app.clone();
            let _ = app.run_on_main_thread(move || {
                sleep_low_ram_tabs(&app_low);
            });
        }
        stats_updated = true;
    }

    // Every 5 ticks (~10s): flush dirty history to disk
    if tick_num % 5 == 0 {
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

    if url_changed || stats_updated || focus_updated {
        state.emit_state(app);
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
        focus_active,
        focus_domains,
        awake_tabs,
    ) = {
        let mut g = state.inner.lock().unwrap();
        let bw_url = if new_settings.bitwarden_url.trim().is_empty() {
            "https://vault.bitwarden.com".to_string()
        } else {
            new_settings.bitwarden_url.trim().to_string()
        };
        g.settings = BrowserSettings {
            max_awake_tabs: new_settings.max_awake_tabs.clamp(1, 12),
            idle_sleep_minutes: new_settings.idle_sleep_minutes.min(180),
            strict_popup_blocker: new_settings.strict_popup_blocker,
            adblock_enabled: new_settings.adblock_enabled,
            youtube_adblock_enabled: new_settings.youtube_adblock_enabled,
            sponsorblock_enabled: new_settings.sponsorblock_enabled,
            hide_youtube_shorts: new_settings.hide_youtube_shorts,
            yt_hide_home_feed: new_settings.yt_hide_home_feed,
            yt_hide_comments: new_settings.yt_hide_comments,
            yt_hide_sidebar: new_settings.yt_hide_sidebar,
            strip_tracking_params: new_settings.strip_tracking_params,
            auto_reject_cookies: new_settings.auto_reject_cookies,
            dark_mode_domains: new_settings.dark_mode_domains,
            focus_blocked_domains: new_settings.focus_blocked_domains,
            low_ram_sleep_mb: new_settings.low_ram_sleep_mb.min(4096),
            bitwarden_url: bw_url,
            show_bookmarks_bar: new_settings.show_bookmarks_bar,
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
            g.focus_active,
            g.settings.focus_blocked_domains.clone(),
            awake,
        )
    };
    sync_content_blockers_to_all_tabs(app, adblock_on, yt_adblock_on);
    if focus_active {
        set_focus_content_blocker(app, focus_domains, true);
    }

    // Apply Clean YouTube (Shorts / Home Feed / Comments / Sidebar) & SponsorBlock toggles live
    let clean_js = youtube_clean_toggle_js(hide_shorts_on, yt_home, yt_comments, yt_sidebar);
    for (tid, url) in awake_tabs {
        if url.contains("youtube.com") || url.contains("youtu.be") {
            if let Some(wv) = app.get_webview(&tid) {
                let _ = wv.eval(&clean_js);
                if !sponsorblock_on {
                    let _ = wv.eval(
                        "window.__wbSetSponsorSegments && window.__wbSetSponsorSegments(null, []);",
                    );
                }
            }
            if sponsorblock_on {
                sync_tab_sponsorblock(app, &tid, &url);
            }
        }
    }

    enforce_awake_cap(app);
    state.persist(app);
    state.emit_state(app);
}

pub fn set_overlay_panel_internal(app: &AppHandle, panel: &str) {
    let normalized = match panel {
        "settings" => "settings",
        "bitwarden" => "bitwarden",
        "palette" => "palette",
        _ => "none",
    };
    let state = app.state::<BrowserState>();
    {
        let mut g = state.inner.lock().unwrap();
        g.overlay_panel = normalized.to_string();
        g.overlay_open = normalized != "none";
        if g.overlay_open {
            // Only hide the Bitwarden Web Vault drawer (never destroy it so login persists!)
            g.bitwarden_drawer_open = false;
            g.omnibox_suggestions_open = false;
        }
    }
    sync_layout(app);
    state.emit_state(app);
}

pub fn set_omnibox_suggestions_open_internal(app: &AppHandle, open: bool) {
    let state = app.state::<BrowserState>();
    let changed = {
        let mut g = state.inner.lock().unwrap();
        if g.omnibox_suggestions_open != open {
            g.omnibox_suggestions_open = open;
            true
        } else {
            false
        }
    };
    if changed {
        sync_layout(app);
    }
}

/// Reopens the most recently closed tab (preferring the active workspace, falling back to any space).
pub fn reopen_closed_tab_internal(app: &AppHandle) -> Result<Option<String>, String> {
    let state = app.state::<BrowserState>();
    let popped = {
        let mut g = state.inner.lock().unwrap();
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

pub fn switch_workspace_internal(app: &AppHandle, workspace_id: &str) -> Result<(), String> {
    let state = app.state::<BrowserState>();
    let now = now_ms();

    let (slept_ids, wake_target) = {
        let mut g = state.inner.lock().unwrap();
        if g.active_workspace_id == workspace_id {
            return Ok(());
        }
        if !g.workspaces.iter().any(|w| w.id == workspace_id) {
            return Err(format!("Workspace not found: {workspace_id}"));
        }

        // Remember active tab in old workspace
        let old_ws_id = g.active_workspace_id.clone();
        let old_active = g.active_tab_id.clone();
        if let Some(old_ws) = g.workspaces.iter_mut().find(|w| w.id == old_ws_id) {
            old_ws.active_tab_id = old_active;
        }

        // Clear transient split & find bar when changing spaces
        g.split_tab_id = None;
        g.find_bar_open = false;
        g.omnibox_suggestions_open = false;

        // Sleep all eligible awake tabs in the old workspace to free RAM immediately
        let mut victims: Vec<String> = Vec::new();
        for tab in &mut g.tabs {
            if tab.workspace_id == old_ws_id
                && tab.status == TabStatus::Awake
                && tab.url != NEWTAB_URL
                && !tab.pinned
                && !(tab.playing_audio && !tab.muted)
            {
                tab.status = TabStatus::Sleeping;
                tab.loading = false;
                tab.playing_audio = false;
                victims.push(tab.id.clone());
            }
        }
        g.total_slept_count += victims.len() as u64;

        g.active_workspace_id = workspace_id.to_string();

        // Ensure target workspace has at least one tab
        if !g.tabs.iter().any(|t| t.workspace_id == workspace_id) {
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
                workspace_id: workspace_id.to_string(),
                zoom: 1.0,
                private: false,
                reader_mode: false,
                playback_rate: 1.0,
                keep_awake: false,
                scroll_y: 0.0,
                has_dirty_form: false,
                last_active_ms: now,
            });
            if let Some(ws) = g.workspaces.iter_mut().find(|w| w.id == workspace_id) {
                ws.active_tab_id = Some(new_id.clone());
            }
            g.active_tab_id = Some(new_id);
            g.overlay_open = false;
            g.overlay_panel = "none".to_string();
            (victims, None)
        } else {
            let preferred = g
                .workspaces
                .iter()
                .find(|w| w.id == workspace_id)
                .and_then(|w| w.active_tab_id.clone())
                .filter(|aid| {
                    g.tabs
                        .iter()
                        .any(|t| &t.id == aid && t.workspace_id == workspace_id)
                })
                .or_else(|| {
                    g.tabs
                        .iter()
                        .find(|t| t.workspace_id == workspace_id)
                        .map(|t| t.id.clone())
                });

            let mut wake: Option<(String, String)> = None;
            if let Some(ref tid) = preferred {
                if let Some(tab) = g.tabs.iter_mut().find(|t| &t.id == tid) {
                    tab.last_active_ms = now;
                    if tab.url != NEWTAB_URL {
                        tab.status = TabStatus::Awake;
                        wake = Some((tab.id.clone(), tab.url.clone()));
                    }
                }
            }
            g.active_tab_id = preferred.clone();
            if let Some(ws) = g.workspaces.iter_mut().find(|w| w.id == workspace_id) {
                ws.active_tab_id = preferred;
            }
            g.overlay_open = false;
            g.overlay_panel = "none".to_string();
            (victims, wake)
        }
    };

    for id in &slept_ids {
        destroy_tab_webview(app, id);
    }

    if let Some((wake_id, wake_url)) = wake_target {
        ensure_tab_webview(app, &wake_id, &wake_url)?;
        enforce_awake_cap(app);
    }

    sync_layout(app);
    state.persist(app);
    state.emit_state(app);
    Ok(())
}

pub fn create_workspace_internal(
    app: &AppHandle,
    name: String,
    color: Option<String>,
) -> Result<String, String> {
    let clean_name = name.trim();
    if clean_name.is_empty() {
        return Err("Workspace name cannot be empty.".to_string());
    }
    let palette = ["#38bdf8", "#a78bfa", "#34d399", "#fbbf24", "#f472b6", "#fb923c"];
    let state = app.state::<BrowserState>();
    let ws_id = {
        let mut g = state.inner.lock().unwrap();
        let num = g.next_workspace_num;
        g.next_workspace_num += 1;
        let id = format!("ws-{num}");
        let chosen_color = color
            .filter(|c| !c.trim().is_empty())
            .unwrap_or_else(|| palette[(num as usize) % palette.len()].to_string());
        g.workspaces.push(Workspace {
            id: id.clone(),
            name: clean_name.to_string(),
            color: chosen_color,
            active_tab_id: None,
            isolated_profile: true,
        });
        id
    };
    switch_workspace_internal(app, &ws_id)?;
    Ok(ws_id)
}

pub fn rename_workspace_internal(
    app: &AppHandle,
    workspace_id: &str,
    name: String,
) -> Result<(), String> {
    let clean = name.trim();
    if clean.is_empty() {
        return Err("Workspace name cannot be empty.".to_string());
    }
    let state = app.state::<BrowserState>();
    {
        let mut g = state.inner.lock().unwrap();
        let Some(ws) = g.workspaces.iter_mut().find(|w| w.id == workspace_id) else {
            return Err("Workspace not found.".to_string());
        };
        ws.name = clean.to_string();
    }
    state.persist(app);
    state.emit_state(app);
    Ok(())
}

pub fn delete_workspace_internal(app: &AppHandle, workspace_id: &str) -> Result<(), String> {
    let state = app.state::<BrowserState>();
    let fallback_ws = {
        let g = state.inner.lock().unwrap();
        if g.workspaces.len() <= 1 {
            return Err("Cannot delete the last workspace.".to_string());
        }
        g.workspaces
            .iter()
            .find(|w| w.id != workspace_id)
            .map(|w| w.id.clone())
            .ok_or_else(|| "No fallback workspace".to_string())?
    };

    let was_active = {
        let g = state.inner.lock().unwrap();
        g.active_workspace_id == workspace_id
    };
    if was_active {
        switch_workspace_internal(app, &fallback_ws)?;
    }

    let slept_ids: Vec<String> = {
        let mut g = state.inner.lock().unwrap();
        let active_id = g.active_tab_id.clone();
        let mut victims = Vec::new();
        for tab in &mut g.tabs {
            if tab.workspace_id == workspace_id {
                tab.workspace_id = fallback_ws.clone();
                if tab.status == TabStatus::Awake
                    && tab.url != NEWTAB_URL
                    && active_id.as_deref() != Some(tab.id.as_str())
                {
                    tab.status = TabStatus::Sleeping;
                    tab.loading = false;
                    tab.playing_audio = false;
                    victims.push(tab.id.clone());
                }
            }
        }
        g.workspaces.retain(|w| w.id != workspace_id);
        victims
    };

    for id in &slept_ids {
        destroy_tab_webview(app, id);
    }
    sync_layout(app);
    state.persist(app);
    state.emit_state(app);
    Ok(())
}

pub fn move_tab_to_workspace_internal(
    app: &AppHandle,
    tab_id: &str,
    target_workspace_id: &str,
) -> Result<(), String> {
    let state = app.state::<BrowserState>();
    let now = now_ms();
    let (sleep_moved, next_wake) = {
        let mut g = state.inner.lock().unwrap();
        if !g.workspaces.iter().any(|w| w.id == target_workspace_id) {
            return Err("Target workspace not found.".to_string());
        }
        let active_ws = g.active_workspace_id.clone();
        let mut should_sleep_moved = false;
        let Some(tab) = g.tabs.iter_mut().find(|t| t.id == tab_id) else {
            return Err("Tab not found.".to_string());
        };
        if tab.workspace_id == target_workspace_id {
            return Ok(());
        }
        tab.workspace_id = target_workspace_id.to_string();
        if target_workspace_id != active_ws
            && tab.status == TabStatus::Awake
            && tab.url != NEWTAB_URL
            && !tab.pinned
            && !(tab.playing_audio && !tab.muted)
        {
            tab.status = TabStatus::Sleeping;
            tab.loading = false;
            tab.playing_audio = false;
            should_sleep_moved = true;
            g.total_slept_count += 1;
        }

        if g.split_tab_id.as_deref() == Some(tab_id) && target_workspace_id != active_ws {
            g.split_tab_id = None;
        }

        let mut wake: Option<(String, String)> = None;
        if g.active_tab_id.as_deref() == Some(tab_id) && target_workspace_id != active_ws {
            if let Some(next) = g.tabs.iter_mut().find(|t| t.workspace_id == active_ws) {
                next.last_active_ms = now;
                let nid = next.id.clone();
                if next.url != NEWTAB_URL {
                    next.status = TabStatus::Awake;
                    wake = Some((nid.clone(), next.url.clone()));
                }
                g.active_tab_id = Some(nid.clone());
                if let Some(ws) = g.workspaces.iter_mut().find(|w| w.id == active_ws) {
                    ws.active_tab_id = Some(nid);
                }
            } else {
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
            }
        }

        (should_sleep_moved, wake)
    };

    if sleep_moved {
        destroy_tab_webview(app, tab_id);
    }
    if let Some((wid, wurl)) = next_wake {
        ensure_tab_webview(app, &wid, &wurl)?;
        enforce_awake_cap(app);
    }

    sync_layout(app);
    state.persist(app);
    state.emit_state(app);
    Ok(())
}

pub fn cycle_workspace_internal(app: &AppHandle, delta: isize) {
    let state = app.state::<BrowserState>();
    let target = {
        let g = state.inner.lock().unwrap();
        if g.workspaces.len() <= 1 {
            return;
        }
        let cur = g
            .workspaces
            .iter()
            .position(|w| w.id == g.active_workspace_id)
            .unwrap_or(0) as isize;
        let len = g.workspaces.len() as isize;
        let next = ((cur + delta) % len + len) % len;
        g.workspaces[next as usize].id.clone()
    };
    let _ = switch_workspace_internal(app, &target);
}

// ─── Split View (2 WebViews Side-by-Side) ───

pub fn set_split_tab_internal(app: &AppHandle, tab_id: Option<String>) -> Result<(), String> {
    let state = app.state::<BrowserState>();
    let now = now_ms();

    let Some(tid) = tab_id else {
        {
            let mut g = state.inner.lock().unwrap();
            g.split_tab_id = None;
        }
        sync_layout(app);
        state.emit_state(app);
        return Ok(());
    };

    let wake_url: Option<String> = {
        let mut g = state.inner.lock().unwrap();
        if g.active_tab_id.as_deref() == Some(tid.as_str()) {
            // Clicking split on active tab closes split view if open
            g.split_tab_id = None;
            None
        } else {
            let active_ws = g.active_workspace_id.clone();
            let Some(tab) = g
                .tabs
                .iter_mut()
                .find(|t| t.id == tid && t.workspace_id == active_ws)
            else {
                return Err("Split tab must belong to the active workspace.".to_string());
            };
            tab.last_active_ms = now;
            let wake = if tab.url != NEWTAB_URL {
                tab.status = TabStatus::Awake;
                Some(tab.url.clone())
            } else {
                None
            };
            g.split_tab_id = Some(tid.clone());
            g.overlay_open = false;
            g.overlay_panel = "none".to_string();
            wake
        }
    };

    if let Some(url) = wake_url {
        ensure_tab_webview(app, &tid, &url)?;
        enforce_awake_cap(app);
    }

    sync_layout(app);
    state.emit_state(app);
    Ok(())
}

pub fn toggle_split_view_internal(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<BrowserState>();
    let (already_split, candidate) = {
        let g = state.inner.lock().unwrap();
        if g.split_tab_id.is_some() {
            (true, None)
        } else {
            let active_id = g.active_tab_id.as_deref();
            let active_ws = g.active_workspace_id.as_str();
            // Pick the most recently used other tab in the active workspace (preferring web tabs)
            let best = g
                .tabs
                .iter()
                .filter(|t| t.workspace_id == active_ws && Some(t.id.as_str()) != active_id)
                .max_by_key(|t| (t.url != NEWTAB_URL, t.last_active_ms))
                .map(|t| t.id.clone());
            (false, best)
        }
    };

    if already_split {
        set_split_tab_internal(app, None)
    } else if let Some(cid) = candidate {
        set_split_tab_internal(app, Some(cid))
    } else {
        // Spawn a companion New Tab and place it in the right pane
        let new_id = create_tab_internal(app, None, false)?;
        set_split_tab_internal(app, Some(new_id))
    }
}

pub fn swap_split_panes_internal(app: &AppHandle) {
    let state = app.state::<BrowserState>();
    {
        let mut g = state.inner.lock().unwrap();
        if g.split_tab_id.is_some() && g.active_tab_id.is_some() {
            let prev_active = g.active_tab_id.take();
            let prev_split = g.split_tab_id.take();
            g.active_tab_id = prev_split.clone();
            g.split_tab_id = prev_active;
            let active_ws = g.active_workspace_id.clone();
            if let Some(ws) = g.workspaces.iter_mut().find(|w| w.id == active_ws) {
                ws.active_tab_id = prev_split;
            }
        }
    }
    sync_layout(app);
    state.emit_state(app);
}

pub fn set_split_ratio_internal(app: &AppHandle, ratio: f64) {
    let state = app.state::<BrowserState>();
    let clamped = ratio.clamp(0.25, 0.75);
    {
        let mut g = state.inner.lock().unwrap();
        g.split_ratio = clamped;
    }
    sync_layout(app);
}

// ─── Page Zoom (⌘+, ⌘-, ⌘0) ───

pub fn adjust_zoom_internal(app: &AppHandle, delta: i32) {
    let state = app.state::<BrowserState>();
    let target: Option<(String, f64)> = {
        let mut g = state.inner.lock().unwrap();
        let Some(active_id) = g.active_tab_id.clone() else {
            return;
        };
        let Some(tab) = g.tabs.iter_mut().find(|t| t.id == active_id) else {
            return;
        };
        if tab.url == NEWTAB_URL || tab.status != TabStatus::Awake {
            return;
        }
        let next_zoom = if delta == 0 {
            1.0
        } else {
            let cur = tab.zoom;
            if delta > 0 {
                ZOOM_LEVELS
                    .iter()
                    .copied()
                    .find(|&z| z > cur + 0.01)
                    .unwrap_or(*ZOOM_LEVELS.last().unwrap())
            } else {
                ZOOM_LEVELS
                    .iter()
                    .rev()
                    .copied()
                    .find(|&z| z < cur - 0.01)
                    .unwrap_or(ZOOM_LEVELS[0])
            }
        };
        tab.zoom = next_zoom;
        let url_copy = tab.url.clone();
        if let Some(host) = host_key(&url_copy) {
            if (next_zoom - 1.0).abs() < 0.005 {
                g.domain_zooms.remove(&host);
            } else {
                g.domain_zooms.insert(host, next_zoom);
            }
        }
        Some((active_id, next_zoom))
    };

    if let Some((tab_id, zoom)) = target {
        if let Some(wv) = app.get_webview(&tab_id) {
            set_webview_page_zoom(&wv, zoom);
        }
        state.persist(app);
        state.emit_state(app);
    }
}

// ─── Find in Page (⌘F, ⌘G, ⌘⇧G) ───

pub fn set_find_bar_open_internal(app: &AppHandle, open: bool) {
    let state = app.state::<BrowserState>();
    let active_id = {
        let mut g = state.inner.lock().unwrap();
        g.find_bar_open = open;
        if open {
            g.overlay_open = false;
            g.overlay_panel = "none".to_string();
        }
        g.active_tab_id.clone()
    };

    if !open {
        if let Some(tid) = active_id {
            if let Some(wv) = app.get_webview(&tid) {
                let clear_js = build_find_in_page_js("", 0, true);
                let _ = wv.eval(&clear_js);
            }
        }
    }

    sync_layout(app);
    state.emit_state(app);

    if open {
        if let Some(chrome) = app.get_webview(CHROME_WEBVIEW_LABEL) {
            let _ = chrome.set_focus();
            let _ = chrome.emit("focus-find", ());
        }
    }
}

pub fn find_in_page_internal(app: &AppHandle, query: String, direction: i32, reset: bool) {
    let state = app.state::<BrowserState>();
    let active_id = {
        let g = state.inner.lock().unwrap();
        g.active_tab_id.clone()
    };
    let Some(tab_id) = active_id else {
        return;
    };
    let Some(wv) = app.get_webview(&tab_id) else {
        if let Some(chrome) = app.get_webview(CHROME_WEBVIEW_LABEL) {
            let _ = chrome.emit("find-results", FindResultsPayload { current: 0, total: 0 });
        }
        return;
    };

    let js = build_find_in_page_js(&query, direction, reset);
    let app_cb = app.clone();
    eval_webview_js_string(&wv, js, move |res| {
        let payload = res
            .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
            .map(|v| FindResultsPayload {
                current: v.get("current").and_then(|n| n.as_u64()).unwrap_or(0) as usize,
                total: v.get("total").and_then(|n| n.as_u64()).unwrap_or(0) as usize,
            })
            .unwrap_or(FindResultsPayload { current: 0, total: 0 });

        if let Some(chrome) = app_cb.get_webview(CHROME_WEBVIEW_LABEL) {
            let _ = chrome.emit("find-results", payload);
        }
    });
}

/// Opens or hides the docked Bitwarden Web Vault side-drawer.
/// Hiding keeps the WKWebView warm in memory so your Bitwarden login & unlocked vault stay
/// connected instantly on reopen. Use `sleep_bitwarden_drawer_internal` to explicitly unload it.
pub fn set_bitwarden_drawer_internal(app: &AppHandle, open: bool) -> Result<(), String> {
    let state = app.state::<BrowserState>();
    let (bw_url_str, wide) = {
        let mut g = state.inner.lock().unwrap();
        g.bitwarden_drawer_open = open;
        if open {
            g.overlay_open = false;
            g.overlay_panel = "none".to_string();
        }
        (g.settings.bitwarden_url.clone(), g.bitwarden_drawer_wide)
    };

    if open && app.get_webview(BITWARDEN_WEBVIEW_LABEL).is_none() {
        let parsed = Url::parse(&bw_url_str)
            .or_else(|_| Url::parse("https://vault.bitwarden.com"))
            .map_err(|e| format!("Invalid Bitwarden URL: {e}"))?;
        let window = app
            .get_window(MAIN_WINDOW_LABEL)
            .ok_or_else(|| "Main window missing".to_string())?;
        let (w, h) = window_logical_size(app).unwrap_or((1280.0, 820.0));
        let (drawer_w, drawer_zoom) = compute_bitwarden_drawer_geometry(w, wide);

        let app_popup = app.clone();
        let builder = WebviewBuilder::new(BITWARDEN_WEBVIEW_LABEL, WebviewUrl::External(parsed))
            .user_agent(SAFARI_USER_AGENT)
            .initialization_script(CLEAN_WEBVIEW_ENV_JS)
            .on_new_window(move |target_url, features| {
                let st = app_popup.state::<BrowserState>();
                let auth_label = {
                    let mut g = st.inner.lock().unwrap();
                    let n = g.next_auth_win_num;
                    g.next_auth_win_num += 1;
                    format!("auth-popup-{n}")
                };
                let blank_url: Url = "about:blank".parse().unwrap();
                if let Ok(win) = WebviewWindowBuilder::new(
                    &app_popup,
                    &auth_label,
                    WebviewUrl::External(blank_url),
                )
                .window_features(features)
                .user_agent(SAFARI_USER_AGENT)
                .initialization_script(CLEAN_WEBVIEW_ENV_JS)
                .title(target_url.as_str())
                .inner_size(520.0, 680.0)
                .center()
                .build()
                {
                    harden_external_auth_window(&win);
                    return NewWindowResponse::Create { window: win };
                }
                NewWindowResponse::Deny
            });

        let bw_wv = window
            .add_child(
                builder,
                LogicalPosition::new((w - drawer_w).max(180.0), CHROME_HEIGHT),
                LogicalSize::new(drawer_w, (h - CHROME_HEIGHT).max(1.0)),
            )
            .map_err(|e| format!("Failed to open Bitwarden Web Vault: {e}"))?;
        harden_external_tab_webview(&bw_wv);
        set_webview_page_zoom(&bw_wv, drawer_zoom);
        {
            let mut g = state.inner.lock().unwrap();
            g.bitwarden_vault_awake = true;
        }
    }

    sync_layout(app);
    state.emit_state(app);
    Ok(())
}

/// Explicitly closes & destroys the Bitwarden Web Vault WKWebView to reclaim its RAM.
pub fn sleep_bitwarden_drawer_internal(app: &AppHandle) {
    let state = app.state::<BrowserState>();
    {
        let mut g = state.inner.lock().unwrap();
        g.bitwarden_drawer_open = false;
        g.bitwarden_vault_awake = false;
    }
    if let Some(bw_wv) = app.get_webview(BITWARDEN_WEBVIEW_LABEL) {
        let _ = bw_wv.close();
    }
    sync_layout(app);
    state.emit_state(app);
}

pub fn toggle_bitwarden_drawer_wide_internal(app: &AppHandle) {
    let state = app.state::<BrowserState>();
    {
        let mut g = state.inner.lock().unwrap();
        g.bitwarden_drawer_wide = !g.bitwarden_drawer_wide;
    }
    sync_layout(app);
    state.emit_state(app);
}

pub fn open_google_account_internal(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<BrowserState>();
    let (existing_id, signed_in) = {
        let g = state.inner.lock().unwrap();
        let existing = g
            .tabs
            .iter()
            .find(|t| {
                t.url.contains("accounts.google.com") || t.url.contains("myaccount.google.com")
            })
            .map(|t| t.id.clone());
        (existing, g.google_signed_in)
    };

    if let Some(tab_id) = existing_id {
        switch_tab_internal(app, &tab_id)
    } else {
        let target = if signed_in {
            "https://myaccount.google.com/"
        } else {
            "https://accounts.google.com/ServiceLogin?continue=https%3A%2F%2Fmyaccount.google.com%2F"
        };
        let _ = create_tab_internal(app, Some(target.to_string()), true)?;
        Ok(())
    }
}

pub fn eval_on_active_tab(app: &AppHandle, js: &str) -> Result<(), String> {
    let state = app.state::<BrowserState>();
    let active_id = {
        let g = state.inner.lock().unwrap();
        g.active_tab_id.clone()
    };
    let Some(tab_id) = active_id else {
        return Err("No active tab to autofill.".to_string());
    };
    let Some(wv) = app.get_webview(&tab_id) else {
        return Err("Open a website tab before autofilling.".to_string());
    };
    wv.eval(js).map_err(|e| format!("Autofill failed: {e}"))
}

pub fn add_quick_link_internal(app: &AppHandle, title: String, url: String) {
    let state = app.state::<BrowserState>();
    {
        let mut g = state.inner.lock().unwrap();
        let clean_url = normalize_input_to_url(&url, &g.settings.search_engine);
        if clean_url == NEWTAB_URL {
            return;
        }
        let clean_title = if title.trim().is_empty() {
            title_from_url(&clean_url)
        } else {
            title.trim().to_string()
        };
        g.settings.quick_links.push(QuickLink {
            title: clean_title,
            url: clean_url,
            accent: "#38bdf8".to_string(),
        });
    }
    state.persist(app);
    state.emit_state(app);
}

pub fn remove_quick_link_internal(app: &AppHandle, url: &str) {
    let state = app.state::<BrowserState>();
    {
        let mut g = state.inner.lock().unwrap();
        g.settings.quick_links.retain(|q| q.url != url);
    }
    state.persist(app);
    state.emit_state(app);
}

// ─── Hover Peek / Little Arc Popover ───

pub fn open_peek_internal(app: &AppHandle, raw_url: String) -> Result<(), String> {
    let state = app.state::<BrowserState>();
    let (final_url, adblock_on, yt_adblock_on, auto_reject) = {
        let mut g = state.inner.lock().unwrap();
        let url = if g.settings.strip_tracking_params {
            let (cleaned, removed) = strip_tracking_params(&raw_url);
            g.stripped_trackers_count += removed as u64;
            cleaned
        } else {
            raw_url
        };
        if g.focus_active && is_domain_focus_blocked(&url, &g.settings.focus_blocked_domains) {
            g.focus_blocked_notice = Some(title_from_url(&url));
            drop(g);
            state.emit_state(app);
            return Ok(());
        }
        g.peek_url = Some(url.clone());
        g.peek_title = Some(title_from_url(&url));
        g.overlay_open = false;
        g.overlay_panel = "none".to_string();
        (
            url,
            g.settings.adblock_enabled,
            g.settings.youtube_adblock_enabled,
            g.settings.auto_reject_cookies,
        )
    };

    let parsed = Url::parse(&final_url).map_err(|e| format!("Invalid Peek URL: {e}"))?;

    if let Some(existing) = app.get_webview(PEEK_WEBVIEW_LABEL) {
        let _ = existing.navigate(parsed);
    } else {
        let window = app
            .get_window(MAIN_WINDOW_LABEL)
            .ok_or_else(|| "Main window missing".to_string())?;
        let (w, h) = window_logical_size(app).unwrap_or((1280.0, 820.0));
        let (px, py, pw, ph) = compute_peek_geometry(w, h, CHROME_HEIGHT);

        let app_title = app.clone();
        let app_nav = app.clone();
        let mut builder = WebviewBuilder::new(PEEK_WEBVIEW_LABEL, WebviewUrl::External(parsed))
            .user_agent(SAFARI_USER_AGENT)
            .initialization_script(CLEAN_WEBVIEW_ENV_JS);
        if auto_reject {
            builder = builder.initialization_script(COOKIE_AUTO_REJECT_JS);
        }
        builder = builder
            .on_navigation(move |nav_url| {
                let s = nav_url.scheme();
                if s == "http" || s == "https" {
                    let st = app_nav.state::<BrowserState>();
                    {
                        let mut g = st.inner.lock().unwrap();
                        g.peek_url = Some(nav_url.to_string());
                    }
                    st.emit_state(&app_nav);
                    return true;
                }
                s == "about" || s == "blob" || s == "data"
            })
            .on_document_title_changed(move |_wv, title| {
                let clean = title.trim();
                if !clean.is_empty() {
                    let st = app_title.state::<BrowserState>();
                    {
                        let mut g = st.inner.lock().unwrap();
                        g.peek_title = Some(clean.to_string());
                    }
                    st.emit_state(&app_title);
                }
            });

        let peek_wv = window
            .add_child(
                builder,
                LogicalPosition::new(px, py),
                LogicalSize::new(pw, ph),
            )
            .map_err(|e| format!("Failed to open Peek preview: {e}"))?;
        harden_external_tab_webview(&peek_wv);
        apply_content_blockers(&peek_wv, adblock_on, yt_adblock_on);
    }

    sync_layout(app);
    state.emit_state(app);
    Ok(())
}

pub fn close_peek_internal(app: &AppHandle) {
    let state = app.state::<BrowserState>();
    {
        let mut g = state.inner.lock().unwrap();
        g.peek_url = None;
        g.peek_title = None;
    }
    // Destroy Peek WKWebView immediately so it consumes 0 MB RAM when dismissed
    if let Some(wv) = app.get_webview(PEEK_WEBVIEW_LABEL) {
        let _ = wv.close();
    }
    sync_layout(app);
    state.emit_state(app);
}

pub fn promote_peek_internal(app: &AppHandle, as_split: bool) -> Result<(), String> {
    let state = app.state::<BrowserState>();
    let url = {
        let g = state.inner.lock().unwrap();
        g.peek_url.clone()
    };
    close_peek_internal(app);
    if let Some(target) = url {
        if as_split {
            let new_id = create_tab_internal(app, Some(target), false)?;
            set_split_tab_internal(app, Some(new_id))?;
        } else {
            let _ = create_tab_internal(app, Some(target), true)?;
        }
    }
    Ok(())
}

// ─── Per-Site Dark Mode & Reader Mode ───

pub fn toggle_dark_mode_site_internal(app: &AppHandle) {
    let state = app.state::<BrowserState>();
    let target: Option<(String, bool)> = {
        let mut g = state.inner.lock().unwrap();
        let Some(aid) = g.active_tab_id.clone() else {
            return;
        };
        let Some(url) = g.tabs.iter().find(|t| t.id == aid).map(|t| t.url.clone()) else {
            return;
        };
        if url == NEWTAB_URL {
            return;
        }
        let Some(host) = host_key(&url) else {
            return;
        };
        let clean_host = host.strip_prefix("www.").unwrap_or(&host).to_string();
        let already = g
            .settings
            .dark_mode_domains
            .iter()
            .any(|d| d.eq_ignore_ascii_case(&clean_host));
        if already {
            g.settings
                .dark_mode_domains
                .retain(|d| !d.eq_ignore_ascii_case(&clean_host));
            Some((aid, false))
        } else {
            g.settings.dark_mode_domains.push(clean_host);
            Some((aid, true))
        }
    };

    if let Some((tab_id, enabled)) = target {
        if let Some(wv) = app.get_webview(&tab_id) {
            let _ = wv.eval(&dark_mode_toggle_js(enabled));
        }
        state.persist(app);
        state.emit_state(app);
    }
}

pub fn toggle_reader_mode_internal(app: &AppHandle) {
    let state = app.state::<BrowserState>();
    let active_id = {
        let mut g = state.inner.lock().unwrap();
        let Some(aid) = g.active_tab_id.clone() else {
            return;
        };
        if let Some(tab) = g.tabs.iter_mut().find(|t| t.id == aid) {
            if tab.url == NEWTAB_URL || tab.status != TabStatus::Awake {
                return;
            }
            tab.reader_mode = !tab.reader_mode;
        }
        aid
    };
    if let Some(wv) = app.get_webview(&active_id) {
        let _ = wv.eval(READER_MODE_TOGGLE_JS);
    }
    state.emit_state(app);
}

// ─── Native Downloads Manager Actions ───

pub fn open_download_internal(path: &str) {
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(path).spawn();
    }
    #[cfg(not(target_os = "macos"))]
    let _ = path;
}

pub fn reveal_download_internal(path: &str) {
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open")
            .args(["-R", path])
            .spawn();
    }
    #[cfg(not(target_os = "macos"))]
    let _ = path;
}

pub fn dismiss_download_internal(app: &AppHandle, id: u64) {
    let state = app.state::<BrowserState>();
    {
        let mut g = state.inner.lock().unwrap();
        g.downloads.retain(|d| d.id != id);
    }
    state.emit_state(app);
}

// ─── Focus / Pomodoro Timer + Site Blocker ───

pub fn start_focus_session_internal(app: &AppHandle, duration_mins: u64) {
    let mins = duration_mins.clamp(1, 180);
    let ends_at = now_ms().saturating_add(mins.saturating_mul(60_000));
    let state = app.state::<BrowserState>();
    let (blocked_domains, sleep_distracting) = {
        let mut g = state.inner.lock().unwrap();
        g.focus_active = true;
        g.focus_duration_mins = mins;
        g.focus_ends_at_ms = ends_at;
        g.focus_blocked_notice = None;
        let domains = g.settings.focus_blocked_domains.clone();
        // Automatically sleep any open distracting tabs so you aren't tempted!
        let mut victims = Vec::new();
        for tab in &mut g.tabs {
            if tab.status == TabStatus::Awake
                && tab.url != NEWTAB_URL
                && is_domain_focus_blocked(&tab.url, &domains)
            {
                tab.status = TabStatus::Sleeping;
                tab.loading = false;
                tab.playing_audio = false;
                victims.push(tab.id.clone());
            }
        }
        g.total_slept_count += victims.len() as u64;
        (domains, victims)
    };

    for id in &sleep_distracting {
        destroy_tab_webview(app, id);
    }
    set_focus_content_blocker(app, blocked_domains, true);
    sync_layout(app);
    state.emit_state(app);
}

pub fn stop_focus_session_internal(app: &AppHandle) {
    let state = app.state::<BrowserState>();
    {
        let mut g = state.inner.lock().unwrap();
        g.focus_active = false;
        g.focus_ends_at_ms = 0;
        g.focus_blocked_notice = None;
    }
    set_focus_content_blocker(app, Vec::new(), false);
    state.emit_state(app);
}

pub fn dismiss_focus_notice_internal(app: &AppHandle) {
    let state = app.state::<BrowserState>();
    {
        let mut g = state.inner.lock().unwrap();
        g.focus_blocked_notice = None;
    }
    state.emit_state(app);
}

// ─── Floating Mini Audio Controller & Video Speed Controller ───

pub fn media_control_tab_internal(app: &AppHandle, tab_id: &str, action: &str) {
    if let Some(wv) = app.get_webview(tab_id) {
        let _ = wv.eval(&build_media_control_js(action));
    }
}

pub fn adjust_playback_rate_internal(app: &AppHandle, delta: i32, explicit: Option<f64>) {
    let state = app.state::<BrowserState>();
    let target: Option<(String, f64)> = {
        let mut g = state.inner.lock().unwrap();
        let Some(aid) = g.active_tab_id.clone() else {
            return;
        };
        let Some(tab) = g.tabs.iter_mut().find(|t| t.id == aid) else {
            return;
        };
        if tab.url == NEWTAB_URL || tab.status != TabStatus::Awake {
            return;
        }
        let next_rate = if let Some(r) = explicit {
            r.clamp(0.5, 3.0)
        } else if delta == 0 {
            1.0
        } else if delta > 0 {
            SPEED_LEVELS
                .iter()
                .copied()
                .find(|&s| s > tab.playback_rate + 0.01)
                .unwrap_or(*SPEED_LEVELS.last().unwrap())
        } else {
            SPEED_LEVELS
                .iter()
                .rev()
                .copied()
                .find(|&s| s < tab.playback_rate - 0.01)
                .unwrap_or(SPEED_LEVELS[0])
        };
        tab.playback_rate = next_rate;
        Some((aid, next_rate))
    };

    if let Some((tab_id, rate)) = target {
        if let Some(wv) = app.get_webview(&tab_id) {
            let _ = wv.eval(&build_playback_rate_js(rate));
        }
        state.emit_state(app);
    }
}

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
            let mut g = state.inner.lock().unwrap();
            if let Some(tab) = g.tabs.iter_mut().find(|t| t.id == tid_cb) {
                tab.scroll_y = scroll_y;
                tab.has_dirty_form = dirty;
            }
        });
    });
}

pub fn open_devtools_active_internal(app: &AppHandle) {
    let state = app.state::<BrowserState>();
    let active_id = {
        let g = state.inner.lock().unwrap();
        g.active_tab_id.clone()
    };
    if let Some(tid) = active_id {
        if let Some(wv) = app.get_webview(&tid) {
            open_webview_devtools(&wv);
        }
    }
}

pub fn toggle_keep_awake_tab_internal(app: &AppHandle, tab_id: &str) {
    let state = app.state::<BrowserState>();
    let next = {
        let mut g = state.inner.lock().unwrap();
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
        let g = state.inner.lock().unwrap();
        g.settings.background_tabs_open_sleeping
    };
    if !open_sleeping {
        let id = create_tab_internal(app, Some(raw_url), false)?;
        emit_toast(app, "Opened in background tab");
        return Ok(id);
    }

    let now = now_ms();
    let tab_id = {
        let mut g = state.inner.lock().unwrap();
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
        let mut g = state.inner.lock().unwrap();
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
        let g = state.inner.lock().unwrap();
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
        let g = state.inner.lock().unwrap();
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
        let g = state.inner.lock().unwrap();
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
        let g = state.inner.lock().unwrap();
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

pub fn copy_active_url_internal(app: &AppHandle) {
    let state = app.state::<BrowserState>();
    let url = {
        let g = state.inner.lock().unwrap();
        g.active_tab_id
            .as_ref()
            .and_then(|aid| g.tabs.iter().find(|t| &t.id == aid))
            .map(|t| t.url.clone())
    };
    let Some(u) = url else { return };
    if u == NEWTAB_URL {
        return;
    }
    #[cfg(target_os = "macos")]
    {
        use std::io::Write;
        use std::process::{Command, Stdio};
        if let Ok(mut child) = Command::new("pbcopy").stdin(Stdio::piped()).spawn() {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(u.as_bytes());
            }
            let _ = child.wait();
        }
    }
    emit_toast(app, "Copied URL to clipboard");
}

pub fn set_chrome_menu_open_internal(app: &AppHandle, open: bool) {
    let state = app.state::<BrowserState>();
    let changed = {
        let mut g = state.inner.lock().unwrap();
        if g.chrome_menu_open != open {
            g.chrome_menu_open = open;
            true
        } else {
            false
        }
    };
    if changed {
        sync_layout(app);
    }
}

pub fn toggle_workspace_isolated_internal(app: &AppHandle, workspace_id: &str) {
    if workspace_id == DEFAULT_WORKSPACE_ID {
        emit_toast(app, "Default Work space always uses the main profile");
        return;
    }
    let state = app.state::<BrowserState>();
    let next = {
        let mut g = state.inner.lock().unwrap();
        if let Some(ws) = g.workspaces.iter_mut().find(|w| w.id == workspace_id) {
            ws.isolated_profile = !ws.isolated_profile;
            Some((ws.name.clone(), ws.isolated_profile))
        } else {
            None
        }
    };
    if let Some((name, iso)) = next {
        state.persist(app);
        state.emit_state(app);
        emit_toast(
            app,
            &format!(
                "{name}: {} (applies to newly woken tabs)",
                if iso {
                    "Isolated profile ON"
                } else {
                    "Shared profile"
                }
            ),
        );
    }
}

pub fn toggle_bookmark_active_internal(app: &AppHandle) {
    let state = app.state::<BrowserState>();
    let active = {
        let g = state.inner.lock().unwrap();
        g.active_tab_id
            .as_ref()
            .and_then(|aid| g.tabs.iter().find(|t| &t.id == aid))
            .map(|t| (t.url.clone(), t.title.clone()))
    };
    let Some((url, title)) = active else { return };
    if url == NEWTAB_URL {
        return;
    }
    if let Some(bm) = app.try_state::<BookmarkState>() {
        match bm.toggle(app, &title, &url, now_ms()) {
            Some(true) => emit_toast(app, "Bookmarked page"),
            Some(false) => emit_toast(app, "Removed bookmark"),
            None => {}
        }
        if let Some(chrome) = app.get_webview(CHROME_WEBVIEW_LABEL) {
            let _ = chrome.emit("bookmarks-changed", ());
        }
    }
}

pub fn toggle_bookmarks_bar_internal(app: &AppHandle) {
    let state = app.state::<BrowserState>();
    let next = {
        let mut g = state.inner.lock().unwrap();
        g.settings.show_bookmarks_bar = !g.settings.show_bookmarks_bar;
        g.settings.show_bookmarks_bar
    };
    sync_layout(app);
    state.persist(app);
    state.emit_state(app);
    emit_toast(
        app,
        if next {
            "Bookmarks bar shown"
        } else {
            "Bookmarks bar hidden"
        },
    );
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
