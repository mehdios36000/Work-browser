use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Manager};
use url::Url;

const MAX_BOOKMARKS: usize = 2500;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BookmarkItem {
    pub id: String,
    pub title: String,
    pub url: String,
    #[serde(default)]
    pub folder: String,
    pub created_at_ms: u64,
}

#[derive(Default)]
struct BookmarkInner {
    items: Vec<BookmarkItem>,
    next_id: u64,
}

#[derive(Clone, Default)]
pub struct BookmarkState {
    inner: Arc<Mutex<BookmarkInner>>,
}

fn bookmarks_file_path(app: &AppHandle) -> Option<PathBuf> {
    let dir = app.path().app_data_dir().ok()?;
    let _ = fs::create_dir_all(&dir);
    Some(dir.join("browser_bookmarks.json"))
}

fn normalize_bookmark_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
        return None;
    }
    Url::parse(trimmed).ok().map(|_| trimmed.to_string())
}

fn fallback_title(url_str: &str) -> String {
    Url::parse(url_str)
        .ok()
        .and_then(|u| {
            u.host_str()
                .map(|h| h.strip_prefix("www.").unwrap_or(h).to_string())
        })
        .unwrap_or_else(|| url_str.to_string())
}

impl BookmarkState {
    pub fn initialize(app: &AppHandle) -> Self {
        let items: Vec<BookmarkItem> = bookmarks_file_path(app)
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|raw| serde_json::from_str::<Vec<BookmarkItem>>(&raw).ok())
            .unwrap_or_default();
        let next_id = items
            .iter()
            .filter_map(|b| b.id.strip_prefix("bm-").and_then(|s| s.parse::<u64>().ok()))
            .max()
            .unwrap_or(0)
            + 1;
        Self {
            inner: Arc::new(Mutex::new(BookmarkInner { items, next_id })),
        }
    }

    pub fn persist(&self, app: &AppHandle) {
        let snapshot = {
            let g = crate::sync_util::lock_or_recover(&self.inner);
            g.items.clone()
        };
        let Some(path) = bookmarks_file_path(app) else {
            return;
        };
        if let Ok(json) = serde_json::to_string(&snapshot) {
            let tmp = path.with_extension("json.tmp");
            if fs::write(&tmp, json).is_ok() {
                let _ = fs::rename(&tmp, &path);
            }
        }
    }

    pub fn list(&self) -> Vec<BookmarkItem> {
        let g = crate::sync_util::lock_or_recover(&self.inner);
        g.items.clone()
    }

    pub fn stats(&self, app: &AppHandle) -> (usize, usize, u64) {
        let count = {
            let g = crate::sync_util::lock_or_recover(&self.inner);
            g.items.len()
        };
        let bytes = bookmarks_file_path(app)
            .and_then(|p| fs::metadata(p).ok())
            .map(|m| m.len())
            .unwrap_or(0);
        (count, MAX_BOOKMARKS, bytes)
    }

    pub fn is_bookmarked(&self, url: &str) -> bool {
        let trimmed = url.trim();
        let g = crate::sync_util::lock_or_recover(&self.inner);
        g.items.iter().any(|b| b.url == trimmed)
    }

    pub fn add(&self, app: &AppHandle, title: &str, url: &str, folder: &str, now_ms: u64) -> Option<BookmarkItem> {
        let clean_url = normalize_bookmark_url(url)?;
        let clean_title = {
            let t = title.trim();
            if t.is_empty() || t == "New Tab" {
                fallback_title(&clean_url)
            } else {
                t.to_string()
            }
        };
        let clean_folder = folder.trim().to_string();

        let created = {
            let mut g = crate::sync_util::lock_or_recover(&self.inner);
            if let Some(existing) = g.items.iter_mut().find(|b| b.url == clean_url) {
                existing.title = clean_title;
                if !clean_folder.is_empty() {
                    existing.folder = clean_folder;
                }
                existing.clone()
            } else {
                let id = format!("bm-{}", g.next_id);
                g.next_id += 1;
                let item = BookmarkItem {
                    id,
                    title: clean_title,
                    url: clean_url,
                    folder: clean_folder,
                    created_at_ms: now_ms,
                };
                g.items.insert(0, item.clone());
                g.items.truncate(MAX_BOOKMARKS);
                item
            }
        };
        self.persist(app);
        Some(created)
    }

    pub fn remove_by_url(&self, app: &AppHandle, url: &str) -> bool {
        let trimmed = url.trim();
        let removed = {
            let mut g = crate::sync_util::lock_or_recover(&self.inner);
            let before = g.items.len();
            g.items.retain(|b| b.url != trimmed);
            g.items.len() != before
        };
        if removed {
            self.persist(app);
        }
        removed
    }

    pub fn remove_by_id(&self, app: &AppHandle, id: &str) -> bool {
        let removed = {
            let mut g = crate::sync_util::lock_or_recover(&self.inner);
            let before = g.items.len();
            g.items.retain(|b| b.id != id);
            g.items.len() != before
        };
        if removed {
            self.persist(app);
        }
        removed
    }

    /// Toggles bookmark state for a URL; returns `true` if now bookmarked, `false` if removed.
    pub fn toggle(&self, app: &AppHandle, title: &str, url: &str, now_ms: u64) -> Option<bool> {
        let clean_url = normalize_bookmark_url(url)?;
        if self.is_bookmarked(&clean_url) {
            self.remove_by_url(app, &clean_url);
            Some(false)
        } else {
            self.add(app, title, &clean_url, "Bookmarks Bar", now_ms)?;
            Some(true)
        }
    }

    pub fn search(&self, query: &str, limit: usize) -> Vec<BookmarkItem> {
        let g = crate::sync_util::lock_or_recover(&self.inner);
        search_bookmarks(&g.items, query, limit)
    }

    /// Merges imported bookmarks, deduplicating by URL. Returns the count of newly added items.
    pub fn bulk_merge(&self, app: &AppHandle, incoming: Vec<(String, String, String, u64)>) -> usize {
        let added = {
            let mut g = crate::sync_util::lock_or_recover(&self.inner);
            let mut count = 0usize;
            for (title, url, folder, created_at_ms) in incoming {
                let Some(clean_url) = normalize_bookmark_url(&url) else {
                    continue;
                };
                if g.items.iter().any(|b| b.url == clean_url) {
                    continue;
                }
                if g.items.len() >= MAX_BOOKMARKS {
                    break;
                }
                let id = format!("bm-{}", g.next_id);
                g.next_id += 1;
                let clean_title = {
                    let t = title.trim();
                    if t.is_empty() {
                        fallback_title(&clean_url)
                    } else {
                        t.to_string()
                    }
                };
                g.items.push(BookmarkItem {
                    id,
                    title: clean_title,
                    url: clean_url,
                    folder: folder.trim().to_string(),
                    created_at_ms,
                });
                count += 1;
            }
            count
        };
        if added > 0 {
            self.persist(app);
        }
        added
    }
}

pub fn search_bookmarks(items: &[BookmarkItem], query: &str, limit: usize) -> Vec<BookmarkItem> {
    let q = query.trim().to_lowercase();
    let tokens: Vec<&str> = q.split_whitespace().collect();

    let mut scored: Vec<(f64, &BookmarkItem)> = items
        .iter()
        .filter_map(|item| {
            if tokens.is_empty() {
                return Some((1.0, item));
            }
            let title_lc = item.title.to_lowercase();
            let url_lc = item.url.to_lowercase();
            let folder_lc = item.folder.to_lowercase();
            let mut score = 0.0;
            for tok in &tokens {
                if title_lc.starts_with(tok) {
                    score += 120.0;
                } else if title_lc.contains(tok) {
                    score += 80.0;
                } else if url_lc.contains(tok) {
                    score += 55.0;
                } else if folder_lc.contains(tok) {
                    score += 30.0;
                } else {
                    return None;
                }
            }
            Some((score, item))
        })
        .collect();

    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    scored.into_iter().take(limit).map(|(_, b)| b.clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn searches_and_ranks_bookmarks() {
        let items = vec![
            BookmarkItem {
                id: "bm-1".into(),
                title: "Rust Docs".into(),
                url: "https://doc.rust-lang.org".into(),
                folder: "Dev".into(),
                created_at_ms: 100,
            },
            BookmarkItem {
                id: "bm-2".into(),
                title: "GitHub".into(),
                url: "https://github.com/rust-lang".into(),
                folder: "Code".into(),
                created_at_ms: 200,
            },
        ];
        let hits = search_bookmarks(&items, "rust", 5);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].title, "Rust Docs");
        assert!(search_bookmarks(&items, "dev", 5).len() == 1);
        assert!(search_bookmarks(&items, "nonexistent", 5).is_empty());
    }
}
