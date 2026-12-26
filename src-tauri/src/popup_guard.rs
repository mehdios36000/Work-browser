use serde::Serialize;
use url::Url;

#[derive(Debug, Clone, Serialize)]
pub struct BlockedPopup {
    pub id: u64,
    pub url: String,
    pub host: String,
    pub source_tab_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PopupDecision {
    OpenInNewTab,
    OpenAuthPopup,
    Block,
}

const KNOWN_AD_HOSTS: &[&str] = &[
    "doubleclick.net",
    "googlesyndication.com",
    "googleadservices.com",
    "popads.net",
    "popcash.net",
    "propellerads.com",
    "exoclick.com",
    "adsterra.com",
    "juicyads.com",
    "hilltopads.net",
    "trafficjunky.net",
    "onclickalgo.com",
    "acscdn.com",
    "outbrain.com",
    "taboola.com",
    "adnxs.com",
    "pubmatic.com",
    "rubiconproject.com",
    "openx.net",
    "criteo.com",
    "smartadserver.com",
    "mgid.com",
    "revcontent.com",
    "clickadu.com",
    "ad-maven.com",
    "admaven.com",
    "monetag.com",
    "pushame.com",
    "notifpush.com",
    "bet365.com",
    "1xbet.com",
];

const TRUSTED_LINK_HUBS: &[&str] = &[
    "google.com",
    "duckduckgo.com",
    "bing.com",
    "search.brave.com",
    "startpage.com",
    "youtube.com",
    "chess.com",
    "github.com",
    "reddit.com",
    "wikipedia.org",
    "bitwarden.com",
    "bitwarden.eu",
];

const AUTH_POPUP_HOSTS: &[&str] = &[
    "accounts.google.com",
    "accounts.youtube.com",
    "appleid.apple.com",
    "login.microsoftonline.com",
    "login.live.com",
    "id.twitch.tv",
    "identity.bitwarden.com",
    "identity.bitwarden.eu",
    "vault.bitwarden.com",
    "vault.bitwarden.eu",
    "auth0.com",
    "okta.com",
];

fn is_auth_popup_url(target_url: &Url, target_host_lc: &str) -> bool {
    if AUTH_POPUP_HOSTS
        .iter()
        .any(|h| target_host_lc == *h || target_host_lc.ends_with(&format!(".{h}")))
    {
        return true;
    }
    let path_lc = target_url.path().to_lowercase();
    let query_lc = target_url.query().unwrap_or("").to_lowercase();
    path_lc.contains("/oauth")
        || path_lc.contains("/authorize")
        || path_lc.contains("/o/oauth2")
        || path_lc.contains("/gsi/")
        || query_lc.contains("redirect_uri=")
        || query_lc.contains("client_id=")
}

fn root_domain(host: &str) -> String {
    let h = host.to_lowercase();
    let parts: Vec<&str> = h.split('.').collect();
    if parts.len() >= 2 {
        format!("{}.{}", parts[parts.len() - 2], parts[parts.len() - 1])
    } else {
        h
    }
}

pub fn evaluate_popup(
    target_url: &Url,
    source_url: &str,
    strict_mode: bool,
) -> PopupDecision {
    let scheme = target_url.scheme();
    if scheme != "http" && scheme != "https" {
        return PopupDecision::Block;
    }

    let Some(target_host) = target_url.host_str() else {
        return PopupDecision::Block;
    };
    let target_host_lc = target_host.to_lowercase();

    // Always block known ad / pop-under networks
    if KNOWN_AD_HOSTS
        .iter()
        .any(|ad| target_host_lc == *ad || target_host_lc.ends_with(&format!(".{ad}")))
    {
        return PopupDecision::Block;
    }

    // Block obvious tracking/redirect query signatures
    let url_lc = target_url.as_str().to_lowercase();
    if url_lc.contains("popunder")
        || url_lc.contains("/adclick")
        || url_lc.contains("clickid=")
        || url_lc.contains("zoneid=")
    {
        return PopupDecision::Block;
    }

    // Preserve window.opener for Google Sign-In & OAuth popups so auth handshakes succeed
    if is_auth_popup_url(target_url, &target_host_lc) {
        return PopupDecision::OpenAuthPopup;
    }

    if !strict_mode {
        return PopupDecision::OpenInNewTab;
    }

    let source_parsed = Url::parse(source_url).ok();
    let source_host = source_parsed
        .as_ref()
        .and_then(|u| u.host_str())
        .unwrap_or("")
        .to_lowercase();

    if source_host.is_empty() {
        return PopupDecision::OpenInNewTab;
    }

    // Same root domain is allowed (e.g., chess.com opening analysis in a new tab)
    if root_domain(&source_host) == root_domain(&target_host_lc) {
        return PopupDecision::OpenInNewTab;
    }

    // Links opened from trusted hubs (search engines, YouTube, Chess.com, etc.) are allowed
    if TRUSTED_LINK_HUBS
        .iter()
        .any(|hub| source_host == *hub || source_host.ends_with(&format!(".{hub}")))
    {
        return PopupDecision::OpenInNewTab;
    }

    // Cross-origin popup from unknown/streaming site in strict mode -> block & notify user
    PopupDecision::Block
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_known_ad_networks_even_when_relaxed() {
        let u = Url::parse("https://cdn.popads.net/click?id=1").unwrap();
        assert_eq!(
            evaluate_popup(&u, "https://example-stream.tv/watch", false),
            PopupDecision::Block
        );
    }

    #[test]
    fn blocks_cross_origin_popup_from_streaming_site_in_strict_mode() {
        let u = Url::parse("https://random-casino.xyz/bonus").unwrap();
        assert_eq!(
            evaluate_popup(&u, "https://my-shows.to/episode-1", true),
            PopupDecision::Block
        );
    }

    #[test]
    fn allows_same_domain_new_tab_on_chess_com() {
        let u = Url::parse("https://www.chess.com/analysis/game/live/123").unwrap();
        assert_eq!(
            evaluate_popup(&u, "https://www.chess.com/play/online", true),
            PopupDecision::OpenInNewTab
        );
    }

    #[test]
    fn allows_external_links_from_youtube_or_google() {
        let u = Url::parse("https://github.com/tauri-apps/tauri").unwrap();
        assert_eq!(
            evaluate_popup(&u, "https://www.youtube.com/watch?v=abc", true),
            PopupDecision::OpenInNewTab
        );
    }

    #[test]
    fn routes_google_oauth_popups_to_auth_window() {
        let u = Url::parse("https://accounts.google.com/o/oauth2/v2/auth?client_id=123").unwrap();
        assert_eq!(
            evaluate_popup(&u, "https://www.chess.com/login", true),
            PopupDecision::OpenAuthPopup
        );
    }
}
