use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Manager};
use url::Url;

const MAX_HISTORY_ENTRIES: usize = 1500;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub url: String,
    pub title: String,
    pub visit_count: u32,
    pub last_visited_ms: u64,
}

#[derive(Default)]
struct HistoryInner {
    entries: Vec<HistoryEntry>,
    dirty: bool,
}

#[derive(Clone, Default)]
pub struct HistoryState {
    inner: Arc<Mutex<HistoryInner>>,
}

fn history_file_path(app: &AppHandle) -> Option<PathBuf> {
    let dir = app.path().app_data_dir().ok()?;
    let _ = fs::create_dir_all(&dir);
    Some(dir.join("browser_history.json"))
}

fn should_record_url(url_str: &str) -> bool {
    if !(url_str.starts_with("http://") || url_str.starts_with("https://")) {
        return false;
    }
    if url_str.len() > 2048 {
        return false;
    }
    if let Ok(parsed) = Url::parse(url_str) {
        if let Some(host) = parsed.host_str() {
            let h = host.to_lowercase();
            // Skip ephemeral OAuth handshakes & blank redirect endpoints
            if h == "accounts.google.com" && parsed.path().contains("ServiceLogin") {
                return false;
            }
        }
    }
    true
}

impl HistoryState {
    pub fn initialize(app: &AppHandle) -> Self {
        let entries = history_file_path(app)
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|raw| serde_json::from_str::<Vec<HistoryEntry>>(&raw).ok())
            .unwrap_or_default();
        Self {
            inner: Arc::new(Mutex::new(HistoryInner {
                entries,
                dirty: false,
            })),
        }
    }

    pub fn record_visit(&self, url: &str, title: &str, now_ms: u64) {
        let clean_url = url.trim();
        if !should_record_url(clean_url) {
            return;
        }
        let clean_title = title.trim();
        let mut g = crate::sync_util::lock_or_recover(&self.inner);
        if let Some(existing) = g.entries.iter_mut().find(|e| e.url == clean_url) {
            existing.visit_count = existing.visit_count.saturating_add(1);
            existing.last_visited_ms = now_ms;
            if !clean_title.is_empty() && clean_title != "New Tab" {
                existing.title = clean_title.to_string();
            }
        } else {
            let fallback_title = if !clean_title.is_empty() && clean_title != "New Tab" {
                clean_title.to_string()
            } else {
                Url::parse(clean_url)
                    .ok()
                    .and_then(|u| u.host_str().map(|h| h.strip_prefix("www.").unwrap_or(h).to_string()))
                    .unwrap_or_else(|| clean_url.to_string())
            };
            g.entries.push(HistoryEntry {
                url: clean_url.to_string(),
                title: fallback_title,
                visit_count: 1,
                last_visited_ms: now_ms,
            });
            if g.entries.len() > MAX_HISTORY_ENTRIES {
                g.entries
                    .sort_by(|a, b| b.last_visited_ms.cmp(&a.last_visited_ms));
                g.entries.truncate(MAX_HISTORY_ENTRIES);
            }
        }
        g.dirty = true;
    }

    pub fn update_title(&self, url: &str, title: &str) {
        let clean_url = url.trim();
        let clean_title = title.trim();
        if clean_title.is_empty() || clean_title == "New Tab" {
            return;
        }
        let mut g = crate::sync_util::lock_or_recover(&self.inner);
        if let Some(existing) = g.entries.iter_mut().find(|e| e.url == clean_url) {
            if existing.title != clean_title {
                existing.title = clean_title.to_string();
                g.dirty = true;
            }
        }
    }

    pub fn stats(&self, app: &AppHandle) -> (usize, usize, u64) {
        let count = {
            let g = crate::sync_util::lock_or_recover(&self.inner);
            g.entries.len()
        };
        let bytes = history_file_path(app)
            .and_then(|p| fs::metadata(p).ok())
            .map(|m| m.len())
            .unwrap_or(0);
        (count, MAX_HISTORY_ENTRIES, bytes)
    }

    pub fn search(&self, query: &str, limit: usize, now_ms: u64) -> Vec<HistoryEntry> {
        let g = crate::sync_util::lock_or_recover(&self.inner);
        search_entries(&g.entries, query, limit, now_ms)
    }

    pub fn clear(&self, app: &AppHandle) {
        {
            let mut g = crate::sync_util::lock_or_recover(&self.inner);
            g.entries.clear();
            g.dirty = true;
        }
        self.persist_if_dirty(app);
    }

    /// Merges imported history rows (url, title, visit_count, last_visited_ms), preserving higher
    /// visit counts and newer timestamps. Returns count of newly added entries.
    pub fn bulk_merge(&self, app: &AppHandle, incoming: Vec<(String, String, u32, u64)>) -> usize {
        let added = {
            let mut g = crate::sync_util::lock_or_recover(&self.inner);
            let mut count = 0usize;
            for (url, title, visits, ts_ms) in incoming {
                let clean_url = url.trim();
                if !should_record_url(clean_url) {
                    continue;
                }
                let clean_title = title.trim();
                let mut updated = false;
                if let Some(existing) = g.entries.iter_mut().find(|e| e.url == clean_url) {
                    if visits > existing.visit_count {
                        existing.visit_count = visits;
                        updated = true;
                    }
                    if ts_ms > existing.last_visited_ms {
                        existing.last_visited_ms = ts_ms;
                        updated = true;
                    }
                    if !clean_title.is_empty() && existing.title.is_empty() {
                        existing.title = clean_title.to_string();
                        updated = true;
                    }
                    if updated {
                        g.dirty = true;
                    }
                } else {
                    let fallback_title = if !clean_title.is_empty() {
                        clean_title.to_string()
                    } else {
                        Url::parse(clean_url)
                            .ok()
                            .and_then(|u| {
                                u.host_str().map(|h| h.strip_prefix("www.").unwrap_or(h).to_string())
                            })
                            .unwrap_or_else(|| clean_url.to_string())
                    };
                    g.entries.push(HistoryEntry {
                        url: clean_url.to_string(),
                        title: fallback_title,
                        visit_count: visits.max(1),
                        last_visited_ms: ts_ms,
                    });
                    count += 1;
                    g.dirty = true;
                }
            }
            if g.entries.len() > MAX_HISTORY_ENTRIES {
                g.entries
                    .sort_by(|a, b| b.last_visited_ms.cmp(&a.last_visited_ms));
                g.entries.truncate(MAX_HISTORY_ENTRIES);
            }
            count
        };
        if added > 0 {
            self.persist_if_dirty(app);
        }
        added
    }

    pub fn persist_if_dirty(&self, app: &AppHandle) {
        let snapshot: Option<Vec<HistoryEntry>> = {
            let mut g = crate::sync_util::lock_or_recover(&self.inner);
            if !g.dirty {
                return;
            }
            g.dirty = false;
            Some(g.entries.clone())
        };
        let Some(entries) = snapshot else {
            return;
        };
        let Some(path) = history_file_path(app) else {
            return;
        };
        if let Ok(json) = serde_json::to_string(&entries) {
            let tmp = path.with_extension("json.tmp");
            if fs::write(&tmp, json).is_ok() {
                let _ = fs::rename(&tmp, &path);
            }
        }
    }
}

pub fn search_entries(
    entries: &[HistoryEntry],
    query: &str,
    limit: usize,
    now_ms: u64,
) -> Vec<HistoryEntry> {
    let q = query.trim().to_lowercase();
    let tokens: Vec<&str> = q.split_whitespace().collect();

    let mut scored: Vec<(f64, &HistoryEntry)> = entries
        .iter()
        .filter_map(|entry| {
            let url_lc = entry.url.to_lowercase();
            let title_lc = entry.title.to_lowercase();
            let host_lc = Url::parse(&entry.url)
                .ok()
                .and_then(|u| u.host_str().map(|h| h.strip_prefix("www.").unwrap_or(h).to_lowercase()))
                .unwrap_or_default();

            let match_score = if tokens.is_empty() {
                1.0
            } else {
                let mut total = 0.0;
                for tok in &tokens {
                    if host_lc.starts_with(tok) {
                        total += 120.0;
                    } else if title_lc.starts_with(tok) {
                        total += 95.0;
                    } else if host_lc.contains(tok) {
                        total += 75.0;
                    } else if title_lc.contains(tok) {
                        total += 55.0;
                    } else if url_lc.contains(tok) {
                        total += 35.0;
                    } else {
                        return None;
                    }
                }
                total
            };

            let age_hours = now_ms.saturating_sub(entry.last_visited_ms) as f64 / 3_600_000.0;
            let recency_bonus = 40.0 / (1.0 + age_hours / 24.0);
            let freq_bonus = ((entry.visit_count as f64).ln_1p()) * 18.0;

            Some((match_score + recency_bonus + freq_bonus, entry))
        })
        .collect();

    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    scored.into_iter().take(limit).map(|(_, e)| e.clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_deduplicates_and_ranks_frecency() {
        let store = HistoryState::default();
        let base = 1_700_000_000_000u64;
        store.record_visit("https://github.com/rust-lang/rust", "Rust Repo", base);
        store.record_visit("https://github.com/rust-lang/rust", "Rust Repo", base + 1000);
        store.record_visit("https://docs.rs/tauri", "Tauri Docs", base + 2000);
        store.record_visit("about:newtab", "New Tab", base + 3000);

        let all = store.search("", 10, base + 5000);
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].url, "https://github.com/rust-lang/rust");
        assert_eq!(all[0].visit_count, 2);

        let hit = store.search("docs", 5, base + 5000);
        assert_eq!(hit.len(), 1);
        assert_eq!(hit[0].title, "Tauri Docs");
    }
}
