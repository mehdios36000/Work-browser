use serde::Serialize;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Manager};
use url::Url;

#[derive(Debug, Clone, Serialize)]
pub struct UserSnippet {
    pub filename: String,
    pub domain: String, // "global" or e.g. "github.com"
    pub kind: String,   // "css" | "js"
    pub code: String,
}

#[derive(Clone, Default)]
pub struct UserscriptState {
    snippets: Arc<Mutex<Vec<UserSnippet>>>,
}

pub fn userscripts_dir(app: &AppHandle) -> Option<PathBuf> {
    let dir = app.path().app_data_dir().ok()?.join("userscripts");
    let _ = fs::create_dir_all(&dir);
    let readme = dir.join("README.txt");
    if !readme.exists() {
        let _ = fs::write(
            &readme,
            "Work Browser Custom Site CSS & Userscripts\n\
             ==========================================\n\
             Drop .css or .js files in this folder to inject them automatically with zero extension overhead:\n\n\
             - global.css / global.js       -> runs on every website\n\
             - github.com.css               -> runs on github.com and *.github.com\n\
             - news.ycombinator.com.js      -> runs on news.ycombinator.com\n\n\
             Click 'Reload Snippets' in Work Browser Settings after editing files externally.\n",
        );
    }
    Some(dir)
}

fn parse_snippet_filename(filename: &str) -> Option<(String, String)> {
    let lower = filename.to_ascii_lowercase();
    if let Some(stem) = lower.strip_suffix(".css") {
        if !stem.is_empty() && !stem.starts_with('.') {
            return Some((stem.to_string(), "css".to_string()));
        }
    } else if let Some(stem) = lower.strip_suffix(".js") {
        if !stem.is_empty() && !stem.starts_with('.') {
            return Some((stem.to_string(), "js".to_string()));
        }
    }
    None
}

pub fn domain_matches_snippet(host: &str, pattern: &str) -> bool {
    let h = host.to_ascii_lowercase();
    let p = pattern.trim().to_ascii_lowercase();
    if p == "global" || p == "*" {
        return true;
    }
    let clean_p = p.strip_prefix("www.").unwrap_or(&p);
    let clean_h = h.strip_prefix("www.").unwrap_or(&h);
    clean_h == clean_p || clean_h.ends_with(&format!(".{clean_p}"))
}

impl UserscriptState {
    pub fn initialize(app: &AppHandle) -> Self {
        let state = Self::default();
        state.reload(app);
        state
    }

    pub fn reload(&self, app: &AppHandle) -> Vec<UserSnippet> {
        let mut loaded = Vec::new();
        if let Some(dir) = userscripts_dir(app) {
            if let Ok(entries) = fs::read_dir(dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if !path.is_file() {
                        continue;
                    }
                    let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
                        continue;
                    };
                    let Some((domain, kind)) = parse_snippet_filename(name) else {
                        continue;
                    };
                    if let Ok(code) = fs::read_to_string(&path) {
                        // Cap single snippet at 256 KB to protect RAM
                        if code.len() <= 256 * 1024 {
                            loaded.push(UserSnippet {
                                filename: name.to_string(),
                                domain,
                                kind,
                                code,
                            });
                        }
                    }
                }
            }
        }
        loaded.sort_by(|a, b| a.filename.cmp(&b.filename));
        {
            let mut g = crate::sync_util::lock_or_recover(&self.snippets);
            *g = loaded.clone();
        }
        loaded
    }

    pub fn list(&self) -> Vec<UserSnippet> {
        crate::sync_util::lock_or_recover(&self.snippets).clone()
    }

    pub fn stats(&self) -> (usize, usize) {
        let g = crate::sync_util::lock_or_recover(&self.snippets);
        let total_bytes: usize = g.iter().map(|s| s.code.len()).sum();
        (g.len(), total_bytes)
    }

    pub fn save_snippet(
        &self,
        app: &AppHandle,
        domain: &str,
        kind: &str,
        code: &str,
    ) -> Result<Vec<UserSnippet>, String> {
        let clean_domain: String = domain
            .trim()
            .to_ascii_lowercase()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '-')
            .collect();
        if clean_domain.is_empty() {
            return Err("Enter a domain (e.g. github.com) or 'global'.".to_string());
        }
        let ext = match kind {
            "css" => "css",
            "js" => "js",
            _ => return Err("Snippet type must be 'css' or 'js'.".to_string()),
        };
        let dir = userscripts_dir(app).ok_or_else(|| "Unable to access userscripts dir".to_string())?;
        let path = dir.join(format!("{clean_domain}.{ext}"));
        fs::write(&path, code).map_err(|e| format!("Failed to save snippet: {e}"))?;
        Ok(self.reload(app))
    }

    pub fn delete_snippet(&self, app: &AppHandle, filename: &str) -> Result<Vec<UserSnippet>, String> {
        if filename.contains('/') || filename.contains('\\') || filename.contains("..") {
            return Err("Invalid filename".to_string());
        }
        let dir = userscripts_dir(app).ok_or_else(|| "Unable to access userscripts dir".to_string())?;
        let path = dir.join(filename);
        if path.is_file() {
            fs::remove_file(&path).map_err(|e| format!("Failed to delete snippet: {e}"))?;
        }
        Ok(self.reload(app))
    }

    /// Builds an injection JS bundle for all matching custom CSS & JS snippets for `url_str`.
    pub fn build_injection_js_for_url(&self, url_str: &str) -> Option<String> {
        let parsed = Url::parse(url_str).ok()?;
        let host = parsed.host_str()?;
        let g = crate::sync_util::lock_or_recover(&self.snippets);
        let matching: Vec<&UserSnippet> = g
            .iter()
            .filter(|s| domain_matches_snippet(host, &s.domain))
            .collect();
        if matching.is_empty() {
            return None;
        }

        let mut parts = Vec::with_capacity(matching.len());
        for s in matching {
            if s.kind == "css" {
                let id_json = serde_json::to_string(&format!("wb-usercss-{}", s.filename))
                    .unwrap_or_else(|_| "\"wb-usercss\"".to_string());
                let css_json =
                    serde_json::to_string(&s.code).unwrap_or_else(|_| "\"\"".to_string());
                parts.push(format!(
                    "(() => {{\n\
                      const id = {id_json};\n\
                      let el = document.getElementById(id);\n\
                      if (!el) {{\n\
                        el = document.createElement('style');\n\
                        el.id = id;\n\
                        (document.head || document.documentElement).appendChild(el);\n\
                      }}\n\
                      el.textContent = {css_json};\n\
                    }})();"
                ));
            } else {
                let key_json = serde_json::to_string(&format!("__wb_ujs_{}", s.filename))
                    .unwrap_or_else(|_| "\"__wb_ujs\"".to_string());
                parts.push(format!(
                    "(() => {{\n\
                      if (window[{key_json}]) return;\n\
                      window[{key_json}] = true;\n\
                      try {{\n{}\n}} catch (e) {{ console.warn('[WorkBrowser userscript]', e); }}\n\
                    }})();",
                    s.code
                ));
            }
        }
        Some(parts.join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_domains_and_global_snippets() {
        assert!(domain_matches_snippet("github.com", "github.com"));
        assert!(domain_matches_snippet("gist.github.com", "github.com"));
        assert!(domain_matches_snippet("www.reddit.com", "reddit.com"));
        assert!(!domain_matches_snippet("notgithub.com", "github.com"));
        assert!(domain_matches_snippet("anything.org", "global"));
    }

    #[test]
    fn parses_valid_snippet_filenames() {
        assert_eq!(
            parse_snippet_filename("github.com.css"),
            Some(("github.com".to_string(), "css".to_string()))
        );
        assert_eq!(
            parse_snippet_filename("global.js"),
            Some(("global".to_string(), "js".to_string()))
        );
        assert_eq!(parse_snippet_filename("README.txt"), None);
    }
}
