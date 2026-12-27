use crate::bookmarks::BookmarkState;
use crate::history::HistoryState;
use crate::persistence::QuickLink;
use crate::tabs::{create_workspace_internal, now_ms, BrowserState};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use tauri::{AppHandle, Manager};
use url::Url;

const CHROME_EPOCH_OFFSET_MS: i64 = 11_644_473_600_000;

#[derive(Debug, Clone, Serialize)]
pub struct ChromeProfileInfo {
    pub dir_name: String,
    pub name: String,
    pub user_name: String,
    pub has_bookmarks: bool,
    pub has_history: bool,
    pub has_preferences: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct MappedExtension {
    pub id: String,
    pub name: String,
    pub mapped_to: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ChromeImportOptions {
    pub profile_dir: String,
    pub import_bookmarks: bool,
    pub import_history: bool,
    pub import_zooms: bool,
    pub import_search_engine: bool,
    pub import_quick_links: bool,
    pub map_extensions: bool,
    pub create_workspace: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ChromeImportSummary {
    pub profile_name: String,
    pub bookmarks_added: usize,
    pub history_added: usize,
    pub zooms_added: usize,
    pub quick_links_added: usize,
    pub search_engine_set: Option<String>,
    pub mapped_extensions: Vec<MappedExtension>,
    pub created_workspace_name: Option<String>,
}

fn chrome_base_dir() -> Option<PathBuf> {
    let home = std::env::var("HOME").ok()?;
    let path = PathBuf::from(home).join("Library/Application Support/Google/Chrome");
    if path.is_dir() {
        Some(path)
    } else {
        None
    }
}

pub fn list_chrome_profiles() -> Vec<ChromeProfileInfo> {
    let Some(base) = chrome_base_dir() else {
        return Vec::new();
    };

    let mut profiles: Vec<ChromeProfileInfo> = Vec::new();
    let local_state_path = base.join("Local State");
    if let Ok(raw) = fs::read_to_string(&local_state_path) {
        if let Ok(json) = serde_json::from_str::<Value>(&raw) {
            if let Some(cache) = json
                .get("profile")
                .and_then(|p| p.get("info_cache"))
                .and_then(|c| c.as_object())
            {
                for (dir_name, entry) in cache {
                    let pdir = base.join(dir_name);
                    if !pdir.is_dir() {
                        continue;
                    }
                    let name = entry
                        .get("name")
                        .and_then(|v| v.as_str())
                        .unwrap_or(dir_name)
                        .to_string();
                    let user_name = entry
                        .get("user_name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    profiles.push(ChromeProfileInfo {
                        dir_name: dir_name.clone(),
                        name,
                        user_name,
                        has_bookmarks: pdir.join("Bookmarks").is_file(),
                        has_history: pdir.join("History").is_file(),
                        has_preferences: pdir.join("Preferences").is_file(),
                    });
                }
            }
        }
    }

    // Fallback if Local State wasn't readable but Default profile exists
    if profiles.is_empty() {
        let default_dir = base.join("Default");
        if default_dir.is_dir() {
            profiles.push(ChromeProfileInfo {
                dir_name: "Default".to_string(),
                name: "Default".to_string(),
                user_name: String::new(),
                has_bookmarks: default_dir.join("Bookmarks").is_file(),
                has_history: default_dir.join("History").is_file(),
                has_preferences: default_dir.join("Preferences").is_file(),
            });
        }
    }

    profiles.sort_by(|a, b| {
        if a.dir_name == "Default" {
            std::cmp::Ordering::Less
        } else if b.dir_name == "Default" {
            std::cmp::Ordering::Greater
        } else {
            a.name.to_lowercase().cmp(&b.name.to_lowercase())
        }
    });
    profiles
}

pub fn chrome_time_to_unix_ms(chrome_us: i64) -> u64 {
    if chrome_us <= 0 {
        return 0;
    }
    let ms = (chrome_us / 1000) - CHROME_EPOCH_OFFSET_MS;
    if ms < 0 {
        0
    } else {
        ms as u64
    }
}

fn collect_bookmarks_recursive(
    node: &Value,
    folder: &str,
    out: &mut Vec<(String, String, String, u64)>,
) {
    let node_type = node.get("type").and_then(|v| v.as_str()).unwrap_or("");
    match node_type {
        "url" => {
            if let Some(url) = node.get("url").and_then(|v| v.as_str()) {
                if url.starts_with("http://") || url.starts_with("https://") {
                    let title = node
                        .get("name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let date_added_us = node
                        .get("date_added")
                        .and_then(|v| {
                            v.as_str()
                                .and_then(|s| s.parse::<i64>().ok())
                                .or_else(|| v.as_i64())
                        })
                        .unwrap_or(0);
                    out.push((
                        title,
                        url.to_string(),
                        folder.to_string(),
                        chrome_time_to_unix_ms(date_added_us),
                    ));
                }
            }
        }
        "folder" => {
            let name = node
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or(folder)
                .trim();
            let next_folder = if name.is_empty() { folder } else { name };
            if let Some(children) = node.get("children").and_then(|v| v.as_array()) {
                for child in children {
                    collect_bookmarks_recursive(child, next_folder, out);
                }
            }
        }
        _ => {}
    }
}

pub fn parse_chrome_bookmarks_json(raw: &str) -> Vec<(String, String, String, u64)> {
    let Ok(json) = serde_json::from_str::<Value>(raw) else {
        return Vec::new();
    };
    let Some(roots) = json.get("roots").and_then(|r| r.as_object()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for key in ["bookmark_bar", "other", "synced"] {
        if let Some(root) = roots.get(key) {
            let label = match key {
                "bookmark_bar" => "Bookmarks Bar",
                "other" => "Other Bookmarks",
                _ => "Mobile Bookmarks",
            };
            collect_bookmarks_recursive(root, label, &mut out);
        }
    }
    out
}

pub fn parse_chrome_zooms_from_prefs(prefs: &Value) -> HashMap<String, f64> {
    let mut out = HashMap::new();
    let Some(per_host) = prefs
        .get("partition")
        .and_then(|p| p.get("per_host_zoom_levels"))
        .and_then(|v| v.as_object())
    else {
        return out;
    };
    for (_partition_key, host_map) in per_host {
        let Some(entries) = host_map.as_object() else {
            continue;
        };
        for (host, val) in entries {
            let level = val
                .get("zoom_level")
                .and_then(|v| v.as_f64())
                .or_else(|| val.as_f64());
            let Some(lv) = level else { continue };
            let factor = 1.2_f64.powf(lv);
            if (0.5..=3.0).contains(&factor) && (factor - 1.0).abs() > 0.02 {
                let rounded = (factor * 100.0).round() / 100.0;
                out.insert(host.to_lowercase(), rounded);
            }
        }
    }
    out
}

pub fn parse_chrome_search_engine(prefs: &Value) -> Option<String> {
    let data = prefs
        .get("default_search_provider_data")
        .and_then(|d| d.get("template_url_data"))?;
    let short_name = data
        .get("short_name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_lowercase();
    let url = data
        .get("url")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_lowercase();

    if short_name.contains("duckduckgo") || url.contains("duckduckgo.com") {
        Some("duckduckgo".to_string())
    } else if short_name.contains("brave") || url.contains("search.brave.com") {
        Some("brave".to_string())
    } else if short_name.contains("google") || url.contains("google.") {
        Some("google".to_string())
    } else {
        None
    }
}

pub fn inspect_chrome_extensions(prefs: &Value) -> (Vec<MappedExtension>, HashSet<&'static str>) {
    let mut mapped = Vec::new();
    let mut toggles = HashSet::new();

    let Some(settings) = prefs
        .get("extensions")
        .and_then(|e| e.get("settings"))
        .and_then(|s| s.as_object())
    else {
        return (mapped, toggles);
    };

    for (ext_id, entry) in settings {
        let state = entry.get("state").and_then(|v| v.as_i64()).unwrap_or(1);
        if state == 0 {
            continue;
        }
        let manifest_name = entry
            .get("manifest")
            .and_then(|m| m.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let name_lc = manifest_name.to_lowercase();

        let (label, toggle_key): (Option<&str>, Option<&'static str>) =
            if ext_id == "cjpalhdlnbpafiamejdnhcphjbkeiagm"
                || name_lc.contains("ublock")
                || name_lc.contains("adblock")
            {
                (Some("Native WebKit AdBlock + YouTube AdBlock"), Some("adblock"))
            } else if ext_id == "mnjggcdmjocbbbhaepdhchncahnbgone"
                || name_lc.contains("sponsorblock")
            {
                (Some("Native SponsorBlock"), Some("sponsorblock"))
            } else if name_lc.contains("unhook") || name_lc.contains("youtube shorts") {
                (Some("Hide YouTube Shorts"), Some("hide_shorts"))
            } else if ext_id == "eimadpbcbfnmbkopoojfekhnkhdbieeh"
                || name_lc.contains("dark reader")
            {
                (Some("Per-Site Dark Mode (⌘⇧D)"), None)
            } else if ext_id == "nngceckbapebfimnlniiiahkandclblb"
                || name_lc.contains("bitwarden")
            {
                (Some("Built-in Bitwarden (⌘⇧L / ⌘⇧B)"), None)
            } else if name_lc.contains("clearurl") {
                (Some("URL Tracking Stripper"), Some("strip_trackers"))
            } else if name_lc.contains("consent")
                || name_lc.contains("care about cookies")
            {
                (Some("Cookie Banner Auto-Reject"), Some("cookie_reject"))
            } else if name_lc.contains("tampermonkey") || name_lc.contains("stylus") {
                (Some("Built-in Userscripts / Mini-Stylus"), None)
            } else {
                (None, None)
            };

        if let Some(lbl) = label {
            let display_name = if manifest_name.is_empty() || manifest_name.starts_with("__MSG_") {
                ext_id.clone()
            } else {
                manifest_name.to_string()
            };
            mapped.push(MappedExtension {
                id: ext_id.clone(),
                name: display_name,
                mapped_to: lbl.to_string(),
            });
            if let Some(tk) = toggle_key {
                toggles.insert(tk);
            }
        }
    }
    (mapped, toggles)
}

#[derive(Debug, Deserialize)]
struct ChromeHistoryRow {
    url: Option<String>,
    title: Option<String>,
    visit_count: Option<u32>,
    last_visit_time: Option<i64>,
}

fn read_chrome_history_sqlite(history_path: &Path) -> Result<Vec<(String, String, u32, u64)>, String> {
    if !history_path.is_file() {
        return Ok(Vec::new());
    }
    let tmp_path = std::env::temp_dir().join(format!(
        "wb_chrome_hist_{}_{}.db",
        std::process::id(),
        now_ms()
    ));
    fs::copy(history_path, &tmp_path)
        .map_err(|e| format!("Failed to copy Chrome History database: {e}"))?;

    let output = Command::new("/usr/bin/sqlite3")
        .arg("-json")
        .arg(&tmp_path)
        .arg("SELECT url, title, visit_count, last_visit_time FROM urls WHERE hidden = 0 AND (url LIKE 'http://%' OR url LIKE 'https://%') ORDER BY last_visit_time DESC LIMIT 1500;")
        .output();

    let _ = fs::remove_file(&tmp_path);

    let out = output.map_err(|e| format!("Failed to execute sqlite3: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!("sqlite3 failed: {}", stderr.trim()));
    }

    let stdout = String::from_utf8_lossy(&out.stdout);
    let trimmed = stdout.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let rows: Vec<ChromeHistoryRow> =
        serde_json::from_str(trimmed).map_err(|e| format!("Invalid sqlite3 JSON: {e}"))?;

    let mut out_rows = Vec::with_capacity(rows.len());
    for row in rows {
        let Some(url) = row.url else { continue };
        let title = row.title.unwrap_or_default();
        let visits = row.visit_count.unwrap_or(1).max(1);
        let ts_ms = chrome_time_to_unix_ms(row.last_visit_time.unwrap_or(0));
        out_rows.push((url, title, visits, ts_ms));
    }
    Ok(out_rows)
}

pub fn import_chrome_profile(
    app: &AppHandle,
    options: ChromeImportOptions,
) -> Result<ChromeImportSummary, String> {
    let base = chrome_base_dir()
        .ok_or_else(|| "Google Chrome profile directory not found on this Mac.".to_string())?;
    let profile_path = base.join(&options.profile_dir);
    if !profile_path.is_dir() {
        return Err(format!("Chrome profile not found: {}", options.profile_dir));
    }

    let profile_info = list_chrome_profiles()
        .into_iter()
        .find(|p| p.dir_name == options.profile_dir);
    let profile_name = profile_info
        .as_ref()
        .map(|p| p.name.clone())
        .unwrap_or_else(|| options.profile_dir.clone());

    let mut bookmarks_added = 0usize;
    let mut history_added = 0usize;
    let mut zooms_added = 0usize;
    let mut quick_links_added = 0usize;
    let mut search_engine_set: Option<String> = None;
    let mut mapped_extensions: Vec<MappedExtension> = Vec::new();
    let mut created_workspace_name: Option<String> = None;

    // 1. Bookmarks
    if options.import_bookmarks {
        let bm_path = profile_path.join("Bookmarks");
        if let Ok(raw) = fs::read_to_string(&bm_path) {
            let parsed = parse_chrome_bookmarks_json(&raw);
            if let Some(bm_state) = app.try_state::<BookmarkState>() {
                bookmarks_added = bm_state.bulk_merge(app, parsed);
            }
        }
    }

    // 2. History (also reused for Top Sites -> Quick Links)
    let mut history_rows: Vec<(String, String, u32, u64)> = Vec::new();
    if options.import_history || options.import_quick_links {
        if let Ok(rows) = read_chrome_history_sqlite(&profile_path.join("History")) {
            history_rows = rows;
        }
    }
    if options.import_history && !history_rows.is_empty() {
        if let Some(hist_state) = app.try_state::<HistoryState>() {
            history_added = hist_state.bulk_merge(app, history_rows.clone());
        }
    }

    // 3. Preferences (zooms, search engine, extension mapping)
    let prefs_json: Option<Value> = fs::read_to_string(profile_path.join("Preferences"))
        .ok()
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok());

    let browser_state = app.state::<BrowserState>();
    {
        let mut g = crate::sync_util::lock_or_recover(&browser_state.inner);

        if let Some(ref prefs) = prefs_json {
            if options.import_zooms {
                let zooms = parse_chrome_zooms_from_prefs(prefs);
                for (host, factor) in zooms {
                    if !g.domain_zooms.contains_key(&host) {
                        g.domain_zooms.insert(host, factor);
                        zooms_added += 1;
                    }
                }
            }
            if options.import_search_engine {
                if let Some(engine) = parse_chrome_search_engine(prefs) {
                    g.settings.search_engine = engine.clone();
                    search_engine_set = Some(engine);
                }
            }
            if options.map_extensions {
                let (ext_list, toggles) = inspect_chrome_extensions(prefs);
                if toggles.contains("adblock") {
                    g.settings.adblock_enabled = true;
                    g.settings.youtube_adblock_enabled = true;
                }
                if toggles.contains("sponsorblock") {
                    g.settings.sponsorblock_enabled = true;
                }
                if toggles.contains("hide_shorts") {
                    g.settings.hide_youtube_shorts = true;
                }
                if toggles.contains("strip_trackers") {
                    g.settings.strip_tracking_params = true;
                }
                if toggles.contains("cookie_reject") {
                    g.settings.auto_reject_cookies = true;
                }
                mapped_extensions = ext_list;
            }
        }

        if options.import_quick_links && !history_rows.is_empty() {
            let mut domain_counts: HashMap<String, (u32, String, String)> = HashMap::new();
            for (url_str, title, visits, _) in &history_rows {
                let Ok(parsed) = Url::parse(url_str) else {
                    continue;
                };
                let Some(host) = parsed.host_str() else {
                    continue;
                };
                let host_clean = host.strip_prefix("www.").unwrap_or(host).to_lowercase();
                if host_clean.is_empty()
                    || host_clean.contains("google.com") && url_str.contains("/search")
                {
                    continue;
                }
                let origin = format!("{}://{}", parsed.scheme(), host);
                let label = if title.trim().is_empty() {
                    host_clean.clone()
                } else {
                    host_clean.split('.').next().unwrap_or(&host_clean).to_string()
                };
                let entry = domain_counts
                    .entry(host_clean.clone())
                    .or_insert((0, origin, label));
                entry.0 = entry.0.saturating_add(*visits);
            }
            let mut top: Vec<(String, u32, String, String)> = domain_counts
                .into_iter()
                .map(|(h, (v, u, l))| (h, v, u, l))
                .collect();
            top.sort_by(|a, b| b.1.cmp(&a.1));

            let existing_hosts: HashSet<String> = g
                .settings
                .quick_links
                .iter()
                .filter_map(|q| {
                    Url::parse(&q.url)
                        .ok()
                        .and_then(|u| u.host_str().map(|h| h.strip_prefix("www.").unwrap_or(h).to_lowercase()))
                })
                .collect();
            let accents = ["#38bdf8", "#a78bfa", "#34d399", "#f59e0b", "#f472b6", "#60a5fa"];
            let mut added_links = 0usize;
            for (host, _, origin, label) in top {
                if added_links >= 6 {
                    break;
                }
                if existing_hosts.contains(&host) {
                    continue;
                }
                let mut chars = label.chars();
                let pretty = match chars.next() {
                    Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                    None => host.clone(),
                };
                g.settings.quick_links.push(QuickLink {
                    title: pretty,
                    url: origin,
                    accent: accents[added_links % accents.len()].to_string(),
                });
                added_links += 1;
            }
            quick_links_added = added_links;
        }
    }

    // 4. Optional dedicated isolated Workspace named after the Chrome profile
    if options.create_workspace {
        let ws_name = format!("Chrome: {profile_name}");
        if create_workspace_internal(app, ws_name.clone(), Some("#38bdf8".to_string())).is_ok() {
            created_workspace_name = Some(ws_name);
        }
    }

    browser_state.persist(app);
    browser_state.emit_state(app);

    Ok(ChromeImportSummary {
        profile_name,
        bookmarks_added,
        history_added,
        zooms_added,
        quick_links_added,
        search_engine_set,
        mapped_extensions,
        created_workspace_name,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_chrome_timestamp_to_unix_ms() {
        // 2024-01-01T00:00:00Z = 1704067200000 ms
        let unix_ms = 1_704_067_200_000i64;
        let chrome_us = (unix_ms + CHROME_EPOCH_OFFSET_MS) * 1000;
        assert_eq!(chrome_time_to_unix_ms(chrome_us), unix_ms as u64);
        assert_eq!(chrome_time_to_unix_ms(0), 0);
    }

    #[test]
    fn parses_bookmarks_json_recursively() {
        let sample = r#"{
            "roots": {
                "bookmark_bar": {
                    "type": "folder",
                    "name": "Bookmarks Bar",
                    "children": [
                        { "type": "url", "name": "GitHub", "url": "https://github.com", "date_added": "13348540800000000" },
                        {
                            "type": "folder",
                            "name": "Dev",
                            "children": [
                                { "type": "url", "name": "Docs", "url": "https://docs.rs" }
                            ]
                        }
                    ]
                }
            }
        }"#;
        let parsed = parse_chrome_bookmarks_json(sample);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].0, "GitHub");
        assert_eq!(parsed[1].2, "Dev");
    }

    #[test]
    fn parses_zooms_search_and_extensions_from_prefs() {
        let prefs: Value = serde_json::from_str(
            r#"{
                "partition": {
                    "per_host_zoom_levels": {
                        "0": {
                            "github.com": { "zoom_level": 1.0 },
                            "example.com": { "zoom_level": 0.0 }
                        }
                    }
                },
                "default_search_provider_data": {
                    "template_url_data": {
                        "short_name": "DuckDuckGo",
                        "url": "https://duckduckgo.com/?q={searchTerms}"
                    }
                },
                "extensions": {
                    "settings": {
                        "mnjggcdmjocbbbhaepdhchncahnbgone": {
                            "state": 1,
                            "manifest": { "name": "SponsorBlock for YouTube" }
                        }
                    }
                }
            }"#,
        )
        .unwrap();

        let zooms = parse_chrome_zooms_from_prefs(&prefs);
        assert_eq!(zooms.get("github.com").copied(), Some(1.2));
        assert!(!zooms.contains_key("example.com"));
        assert_eq!(parse_chrome_search_engine(&prefs), Some("duckduckgo".to_string()));
        let (exts, toggles) = inspect_chrome_extensions(&prefs);
        assert_eq!(exts.len(), 1);
        assert!(toggles.contains("sponsorblock"));
    }
}
