use serde::Serialize;
use url::Url;

pub const FOCUS_BLOCK_LIST_ID: &str = "com.mework.workbrowser.focus.blocker.v1";

#[derive(Debug, Clone, Serialize, Default)]
pub struct FocusSnapshot {
    pub active: bool,
    pub duration_mins: u64,
    pub remaining_secs: u64,
    pub ends_at_ms: u64,
}

/// Checks if a URL matches any domain in `blocked_domains`.
pub fn is_domain_focus_blocked(url_str: &str, blocked_domains: &[String]) -> bool {
    let Ok(parsed) = Url::parse(url_str) else {
        return false;
    };
    let Some(host) = parsed.host_str() else {
        return false;
    };
    let h = host.to_ascii_lowercase();
    blocked_domains.iter().any(|d| {
        let d_lc = d.trim().to_ascii_lowercase();
        let clean = d_lc.strip_prefix("www.").unwrap_or(&d_lc);
        !clean.is_empty() && (h == clean || h.ends_with(&format!(".{clean}")))
    })
}

/// Builds a valid Safari/WebKit WKContentRuleList JSON blocking all distracting domains
/// while a Focus / Pomodoro session is running.
pub fn focus_blocker_rules_json(blocked_domains: &[String]) -> String {
    let mut rules: Vec<serde_json::Value> = Vec::new();
    for raw in blocked_domains {
        let clean = raw
            .trim()
            .to_ascii_lowercase()
            .strip_prefix("www.")
            .unwrap_or(raw.trim())
            .to_ascii_lowercase();
        if clean.is_empty() {
            continue;
        }
        let escaped = clean.replace('.', "\\.");
        rules.push(serde_json::json!({
            "trigger": {
                "url-filter": format!("^https?://([a-z0-9-]+\\.)*{escaped}/")
            },
            "action": {
                "type": "block"
            }
        }));
    }
    if rules.is_empty() {
        // WebKit requires at least one valid rule to compile a content rule list
        rules.push(serde_json::json!({
            "trigger": {
                "url-filter": "^https://workbrowser-focus-noop\\.invalid/"
            },
            "action": { "type": "block" }
        }));
    }
    serde_json::to_string(&rules).unwrap_or_else(|_| "[]".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_and_generates_valid_focus_rules() {
        let domains = vec!["youtube.com".to_string(), "reddit.com".to_string()];
        assert!(is_domain_focus_blocked("https://www.youtube.com/watch?v=1", &domains));
        assert!(is_domain_focus_blocked("https://old.reddit.com/r/rust", &domains));
        assert!(!is_domain_focus_blocked("https://docs.rs/tauri", &domains));

        let json = focus_blocker_rules_json(&domains);
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.as_array().unwrap().len(), 2);
    }
}
