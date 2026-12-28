use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

pub const DEFAULT_WORKSPACE_ID: &str = "ws-work";

pub fn default_workspace_id() -> String {
    DEFAULT_WORKSPACE_ID.to_string()
}

pub fn default_zoom() -> f64 {
    1.0
}

pub fn default_playback_rate() -> f64 {
    1.0
}

fn default_focus_blocked_domains() -> Vec<String> {
    vec![
        "youtube.com".to_string(),
        "reddit.com".to_string(),
        "x.com".to_string(),
        "twitter.com".to_string(),
        "twitch.tv".to_string(),
        "chess.com".to_string(),
        "instagram.com".to_string(),
        "tiktok.com".to_string(),
    ]
}

fn default_next_workspace_num() -> u64 {
    4
}

pub fn default_workspaces() -> Vec<Workspace> {
    vec![
        Workspace {
            id: DEFAULT_WORKSPACE_ID.to_string(),
            name: "Work".to_string(),
            color: "#38bdf8".to_string(),
            active_tab_id: None,
            isolated_profile: false,
        },
        Workspace {
            id: "ws-personal".to_string(),
            name: "Personal".to_string(),
            color: "#a78bfa".to_string(),
            active_tab_id: None,
            isolated_profile: false,
        },
        Workspace {
            id: "ws-research".to_string(),
            name: "Research".to_string(),
            color: "#34d399".to_string(),
            active_tab_id: None,
            isolated_profile: false,
        },
    ]
}

/// Computes a deterministic 16-byte UUID (RFC 4122 v4/variant bits set) for a workspace ID
/// so macOS `WKWebsiteDataStore.dataStoreForIdentifier:` maps each workspace to its own
/// persistent cookie jar & localStorage with zero extra RAM for sleeping workspaces.
pub fn workspace_data_store_id(workspace_id: &str) -> [u8; 16] {
    let mut h1: u64 = 0xcbf2_9ce4_8422_2325;
    let mut h2: u64 = 0x8422_2325_cbf2_9ce4;
    for (i, b) in workspace_id.as_bytes().iter().enumerate() {
        h1 ^= (*b as u64).wrapping_add(i as u64);
        h1 = h1.wrapping_mul(0x0000_0100_0000_01b3);
        h2 ^= (*b as u64).wrapping_mul(31).wrapping_add(i as u64);
        h2 = h2.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    }
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&h1.to_be_bytes());
    bytes[8..].copy_from_slice(&h2.to_be_bytes());
    bytes[6] = (bytes[6] & 0x0f) | 0x40; // UUID v4
    bytes[8] = (bytes[8] & 0x3f) | 0x80; // RFC 4122 variant
    bytes
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Workspace {
    pub id: String,
    pub name: String,
    pub color: String,
    #[serde(default)]
    pub active_tab_id: Option<String>,
    #[serde(default)]
    pub isolated_profile: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClosedTab {
    pub url: String,
    pub title: String,
    #[serde(default = "default_workspace_id")]
    pub workspace_id: String,
    pub closed_at_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum TabStatus {
    Awake,
    Sleeping,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TabInfo {
    pub id: String,
    pub url: String,
    pub title: String,
    pub status: TabStatus,
    pub pinned: bool,
    pub loading: bool,
    #[serde(default)]
    pub playing_audio: bool,
    #[serde(default)]
    pub muted: bool,
    #[serde(default = "default_workspace_id")]
    pub workspace_id: String,
    #[serde(default = "default_zoom")]
    pub zoom: f64,
    #[serde(default)]
    pub private: bool,
    #[serde(default)]
    pub reader_mode: bool,
    #[serde(default)]
    pub yt_lite_mode: bool,
    #[serde(default = "default_playback_rate")]
    pub playback_rate: f64,
    #[serde(default)]
    pub keep_awake: bool,
    #[serde(default)]
    pub scroll_y: f64,
    #[serde(skip)]
    pub has_dirty_form: bool,
    pub last_active_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuickLink {
    pub title: String,
    pub url: String,
    pub accent: String,
}

fn default_true() -> bool {
    true
}

fn default_bitwarden_url() -> String {
    "https://vault.bitwarden.com".to_string()
}

fn default_low_ram_sleep_mb() -> u64 {
    1024
}

fn default_video_max_quality() -> String {
    "1080p".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrowserSettings {
    pub max_awake_tabs: usize,
    pub idle_sleep_minutes: u64,
    pub strict_popup_blocker: bool,
    #[serde(default = "default_true")]
    pub adblock_enabled: bool,
    #[serde(default)]
    pub adblock_paused_domains: Vec<String>,
    #[serde(default = "default_true")]
    pub youtube_adblock_enabled: bool,
    #[serde(default = "default_true")]
    pub sponsorblock_enabled: bool,
    #[serde(default = "default_true")]
    pub hide_youtube_shorts: bool,
    #[serde(default)]
    pub yt_hide_home_feed: bool,
    #[serde(default)]
    pub yt_hide_comments: bool,
    #[serde(default)]
    pub yt_hide_sidebar: bool,
    #[serde(default = "default_true")]
    pub video_memory_saver: bool,
    #[serde(default = "default_video_max_quality")]
    pub video_max_quality: String,
    #[serde(default)]
    pub video_block_60fps: bool,
    #[serde(default = "default_true")]
    pub strip_tracking_params: bool,
    #[serde(default = "default_true")]
    pub auto_reject_cookies: bool,
    #[serde(default)]
    pub dark_mode_domains: Vec<String>,
    #[serde(default = "default_focus_blocked_domains")]
    pub focus_blocked_domains: Vec<String>,
    #[serde(default = "default_low_ram_sleep_mb")]
    pub low_ram_sleep_mb: u64,
    #[serde(default = "default_bitwarden_url")]
    pub bitwarden_url: String,
    #[serde(default)]
    pub show_bookmarks_bar: bool,
    #[serde(default = "default_true")]
    pub keyboard_hints_enabled: bool,
    #[serde(default)]
    pub background_tabs_open_sleeping: bool,
    pub sleep_on_startup: bool,
    pub search_engine: String,
    pub keep_awake_domains: Vec<String>,
    pub quick_links: Vec<QuickLink>,
}

impl Default for BrowserSettings {
    fn default() -> Self {
        Self {
            max_awake_tabs: 3,
            idle_sleep_minutes: 5,
            strict_popup_blocker: true,
            adblock_enabled: true,
            adblock_paused_domains: Vec::new(),
            youtube_adblock_enabled: true,
            sponsorblock_enabled: true,
            hide_youtube_shorts: true,
            yt_hide_home_feed: false,
            yt_hide_comments: false,
            yt_hide_sidebar: false,
            video_memory_saver: true,
            video_max_quality: default_video_max_quality(),
            video_block_60fps: false,
            strip_tracking_params: true,
            auto_reject_cookies: true,
            dark_mode_domains: Vec::new(),
            focus_blocked_domains: default_focus_blocked_domains(),
            low_ram_sleep_mb: default_low_ram_sleep_mb(),
            bitwarden_url: default_bitwarden_url(),
            show_bookmarks_bar: false,
            keyboard_hints_enabled: true,
            background_tabs_open_sleeping: false,
            sleep_on_startup: true,
            search_engine: "google".to_string(),
            keep_awake_domains: vec!["chess.com".to_string()],
            quick_links: vec![
                QuickLink {
                    title: "YouTube".to_string(),
                    url: "https://www.youtube.com".to_string(),
                    accent: "#ef4444".to_string(),
                },
                QuickLink {
                    title: "Chess.com".to_string(),
                    url: "https://www.chess.com".to_string(),
                    accent: "#81b64c".to_string(),
                },
                QuickLink {
                    title: "Twitch".to_string(),
                    url: "https://www.twitch.tv".to_string(),
                    accent: "#a855f7".to_string(),
                },
                QuickLink {
                    title: "Google".to_string(),
                    url: "https://www.google.com".to_string(),
                    accent: "#3b82f6".to_string(),
                },
            ],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersistedState {
    pub tabs: Vec<TabInfo>,
    pub active_tab_id: Option<String>,
    pub next_tab_num: u64,
    pub settings: BrowserSettings,
    #[serde(default)]
    pub workspaces: Vec<Workspace>,
    #[serde(default = "default_workspace_id")]
    pub active_workspace_id: String,
    #[serde(default = "default_next_workspace_num")]
    pub next_workspace_num: u64,
    #[serde(default)]
    pub closed_tabs: Vec<ClosedTab>,
    #[serde(default)]
    pub domain_zooms: HashMap<String, f64>,
}

fn state_file_path(app: &AppHandle) -> Option<PathBuf> {
    let dir = app.path().app_data_dir().ok()?;
    let _ = fs::create_dir_all(&dir);
    Some(dir.join("browser_state.json"))
}

pub fn load_state(app: &AppHandle) -> Option<PersistedState> {
    let path = state_file_path(app)?;
    let raw = fs::read_to_string(path).ok()?;
    serde_json::from_str::<PersistedState>(&raw).ok()
}

pub fn save_state(app: &AppHandle, state: &PersistedState) {
    let Some(path) = state_file_path(app) else {
        return;
    };
    if let Ok(json) = serde_json::to_string_pretty(state) {
        let tmp = path.with_extension("json.tmp");
        if fs::write(&tmp, json).is_ok() {
            let _ = fs::rename(&tmp, &path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspace_store_uuid_is_deterministic_and_v4() {
        let a = workspace_data_store_id("ws-personal");
        let b = workspace_data_store_id("ws-personal");
        let c = workspace_data_store_id("ws-research");
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert_eq!(a[6] & 0xf0, 0x40);
        assert_eq!(a[8] & 0xc0, 0x80);
    }
}
