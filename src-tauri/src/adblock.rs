use tauri::{AppHandle, Manager};

pub const GENERAL_ADBLOCK_ID: &str = "com.mework.workbrowser.adblock.general.v1";
pub const YOUTUBE_ADBLOCK_ID: &str = "com.mework.workbrowser.adblock.youtube.v1";
const MAX_EXTRA_ADBLOCK_HOSTS: usize = 2500;
const PETER_LOWE_HOSTS_URL: &str =
    "https://pgl.yoyo.org/adservers/serverlist.php?hostformat=hosts&showintro=0&mimetype=plaintext";

/// Parses a standard hosts file (`127.0.0.1 host` or `0.0.0.0 host`) into clean lowercase hostnames.
pub fn parse_hosts_list(raw: &str, max_hosts: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for line in raw.lines() {
        let trimmed = line.split('#').next().unwrap_or("").trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(first) = parts.next() else {
            continue;
        };
        let host = if first == "127.0.0.1" || first == "0.0.0.0" {
            match parts.next() {
                Some(h) => h,
                None => continue,
            }
        } else {
            continue;
        };
        let h = host.trim().to_ascii_lowercase();
        if h.is_empty()
            || h == "localhost"
            || h == "localhost.localdomain"
            || h == "local"
            || !h.contains('.')
            || h.len() > 253
            || !h
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
        {
            continue;
        }
        if seen.insert(h.clone()) {
            out.push(h);
            if out.len() >= max_hosts {
                break;
            }
        }
    }
    out
}

fn adblock_hosts_path(app: &AppHandle) -> Option<std::path::PathBuf> {
    let dir = app.path().app_data_dir().ok()?;
    let _ = std::fs::create_dir_all(&dir);
    Some(dir.join("adblock_hosts.txt"))
}

pub fn load_cached_extra_hosts(app: &AppHandle) -> Vec<String> {
    let Some(path) = adblock_hosts_path(app) else {
        return Vec::new();
    };
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    raw.lines()
        .map(|l| l.trim().to_ascii_lowercase())
        .filter(|l| !l.is_empty() && l.contains('.'))
        .take(MAX_EXTRA_ADBLOCK_HOSTS)
        .collect()
}

pub fn update_adblock_host_list(app: &AppHandle) -> Result<usize, String> {
    let output = std::process::Command::new("/usr/bin/curl")
        .args(["-fsSL", "--max-time", "10", PETER_LOWE_HOSTS_URL])
        .output()
        .map_err(|e| format!("Failed to launch curl: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "Failed to download filter list: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let body = String::from_utf8_lossy(&output.stdout);
    let hosts = parse_hosts_list(&body, MAX_EXTRA_ADBLOCK_HOSTS);
    if hosts.is_empty() {
        return Err("Downloaded filter list contained no valid hosts.".to_string());
    }
    let path =
        adblock_hosts_path(app).ok_or_else(|| "Unable to resolve app data directory.".to_string())?;
    std::fs::write(&path, hosts.join("\n"))
        .map_err(|e| format!("Failed to save filter list: {e}"))?;
    let count = hosts.len();
    recompile_general_adblock(app);
    Ok(count)
}

/// Native WebKit Content Blocker rules (Safari WKContentRuleList format) for general web ads & trackers.
/// Deliberately excludes Google auth/workspace and Bitwarden domains so logins and autofill never break.
#[cfg(test)]
pub fn general_adblock_rules_json() -> String {
    general_adblock_rules_json_with_config(&[], &[])
}

pub fn general_adblock_rules_json_with_config(
    paused_domains: &[String],
    extra_hosts: &[String],
) -> String {
    let ad_hosts: &[&str] = &[
        "doubleclick.net",
        "googlesyndication.com",
        "googleadservices.com",
        "adservice.google.com",
        "pagead2.googlesyndication.com",
        "tpc.googlesyndication.com",
        "securepubads.g.doubleclick.net",
        "imasdk.googleapis.com",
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
        "criteo.net",
        "smartadserver.com",
        "mgid.com",
        "revcontent.com",
        "clickadu.com",
        "ad-maven.com",
        "admaven.com",
        "monetag.com",
        "pushame.com",
        "notifpush.com",
        "amazon-adsystem.com",
        "moatads.com",
        "casalemedia.com",
        "indexww.com",
        "yieldmo.com",
        "sharethrough.com",
        "33across.com",
        "adsrvr.org",
        "adform.net",
        "bidswitch.net",
        "media.net",
        "zedo.com",
        "adroll.com",
        "quantserve.com",
        "scorecardresearch.com",
        "chartbeat.net",
        "hotjar.com",
        "fullstory.com",
        "clarity.ms",
        "static.ads-twitter.com",
        "ads.linkedin.com",
        "an.facebook.com",
        "s0.2mdn.net",
        "adtrafficquality.google",
    ];

    let mut protected_vec: Vec<String> = vec![
        "*accounts.google.com",
        "*myaccount.google.com",
        "*mail.google.com",
        "*docs.google.com",
        "*drive.google.com",
        "*calendar.google.com",
        "*meet.google.com",
        "*vault.bitwarden.com",
        "*vault.bitwarden.eu",
        "*identity.bitwarden.com",
        "*identity.bitwarden.eu",
    ]
    .into_iter()
    .map(|s| s.to_string())
    .collect();
    for d in paused_domains {
        let clean = d.trim().to_ascii_lowercase();
        let clean = clean.strip_prefix("www.").unwrap_or(&clean);
        if !clean.is_empty() && clean.contains('.') {
            let entry = format!("*{clean}");
            if !protected_vec.contains(&entry) {
                protected_vec.push(entry);
            }
        }
    }
    let protected_domains = serde_json::json!(protected_vec);

    let mut seen_hosts = std::collections::HashSet::new();
    let mut all_hosts: Vec<String> = Vec::with_capacity(ad_hosts.len() + extra_hosts.len());
    for h in ad_hosts {
        let s = h.to_ascii_lowercase();
        if seen_hosts.insert(s.clone()) {
            all_hosts.push(s);
        }
    }
    for h in extra_hosts {
        let s = h.trim().to_ascii_lowercase();
        if !s.is_empty() && s.contains('.') && seen_hosts.insert(s.clone()) {
            all_hosts.push(s);
            if all_hosts.len() >= MAX_EXTRA_ADBLOCK_HOSTS + ad_hosts.len() {
                break;
            }
        }
    }

    let mut rules: Vec<serde_json::Value> = Vec::with_capacity(all_hosts.len() + 6);

    for host in &all_hosts {
        let escaped = host.replace('.', "\\.");
        rules.push(serde_json::json!({
            "trigger": {
                "url-filter": format!("^https?://([a-z0-9-]+\\.)*{escaped}/"),
                "load-type": ["third-party"],
                "unless-domain": protected_domains
            },
            "action": {
                "type": "block"
            }
        }));
    }

    // Cosmetic hiding for standard ad slots & sponsored widgets across the web
    rules.push(serde_json::json!({
        "trigger": {
            "url-filter": "^https?://",
            "unless-domain": protected_domains
        },
        "action": {
            "type": "css-display-none",
            "selector": "ins.adsbygoogle, .adsbygoogle, iframe[id^='google_ads_iframe'], div[id^='google_ads_iframe'], div[id^='div-gpt-ad'], .OUTBRAIN, .ob-widget, .taboola-widget, [id^='taboola-'], .mgbox, .ad-slot, .ad-banner, .ad-wrapper"
        }
    }));

    serde_json::to_string(&rules).unwrap_or_else(|_| "[]".to_string())
}

/// Native WebKit Content Blocker rules scoped specifically to YouTube ad endpoints & cosmetic ad containers.
/// Never blocks googlevideo.com or /youtubei/v1/player so video playback remains intact.
pub fn youtube_adblock_rules_json() -> String {
    let yt_domains = serde_json::json!(["*youtube.com", "*youtu.be", "*music.youtube.com"]);

    let rules = serde_json::json!([
        {
            "trigger": {
                "url-filter": "^https?://([a-z0-9-]+\\.)*(youtube\\.com|youtube-nocookie\\.com)/(pagead|api/stats/ads|ptracking|get_midroll_info)",
                "if-domain": yt_domains
            },
            "action": { "type": "block" }
        },
        {
            "trigger": {
                "url-filter": "^https?://([a-z0-9-]+\\.)*(doubleclick\\.net|googlesyndication\\.com|googleadservices\\.com|2mdn\\.net)/",
                "if-domain": yt_domains
            },
            "action": { "type": "block" }
        },
        {
            "trigger": {
                "url-filter": "^https?://www\\.youtube\\.com/youtubei/v1/log_event",
                "if-domain": yt_domains
            },
            "action": { "type": "block" }
        },
        {
            "trigger": {
                "url-filter": "^https?://",
                "if-domain": yt_domains
            },
            "action": {
                "type": "css-display-none",
                "selector": "ytd-ad-slot-renderer, ytd-in-feed-ad-layout-renderer, ytd-banner-promo-renderer, ytd-promoted-sparkles-web-renderer, ytd-promoted-video-renderer, ytd-display-ad-renderer, ytd-companion-slot-renderer, ytd-action-companion-ad-renderer, ytd-statement-banner-renderer, ytd-brand-video-shelf-renderer, ytd-merch-shelf-renderer, #masthead-ad, #player-ads, .ytp-ad-overlay-container, .ytp-ad-text-overlay, .ytp-ad-image-overlay, .ytp-ad-module, .ytd-mealbar-promo-renderer, ytd-enforcement-message-view-model, tp-yt-paper-dialog:has(ytd-enforcement-message-view-model)"
            }
        }
    ]);

    serde_json::to_string(&rules).unwrap_or_else(|_| "[]".to_string())
}

/// Lightweight injected script for YouTube ad stripping & fallback auto-skipping.
/// Exits immediately on non-YouTube origins with zero overhead.
pub const YOUTUBE_ADBLOCK_JS: &str = r#"
(() => {
  const host = (location.hostname || '').toLowerCase();
  if (!/(^|\.)youtube\.com$|(^|\.)youtu\.be$/.test(host)) return;
  if (window.__wbYtAdblockInstalled) return;
  window.__wbYtAdblockInstalled = true;

  const AD_KEYS = [
    'adPlacements',
    'playerAds',
    'adSlots',
    'adBreakHeartbeatParams',
    'adBreakParams',
  ];

  function pruneAds(obj) {
    if (!obj || typeof obj !== 'object') return obj;
    for (let i = 0; i < AD_KEYS.length; i++) {
      const k = AD_KEYS[i];
      if (k in obj) {
        obj[k] = Array.isArray(obj[k]) ? [] : undefined;
      }
    }
    if (obj.playerResponse && typeof obj.playerResponse === 'object') {
      pruneAds(obj.playerResponse);
    }
    return obj;
  }

  // 1. Prune ytInitialPlayerResponse as soon as YouTube defines it
  try {
    let initialVal = window.ytInitialPlayerResponse;
    if (initialVal) pruneAds(initialVal);
    Object.defineProperty(window, 'ytInitialPlayerResponse', {
      configurable: true,
      get() { return initialVal; },
      set(v) { initialVal = pruneAds(v); }
    });
  } catch (_) {}

  // 2. Prune JSON.parse outputs containing YouTube ad keys
  try {
    const origParse = JSON.parse;
    JSON.parse = function(text, reviver) {
      const res = origParse.call(this, text, reviver);
      if (res && typeof res === 'object') {
        if ('adPlacements' in res || 'playerAds' in res || 'adSlots' in res || 'playerResponse' in res) {
          pruneAds(res);
        }
      }
      return res;
    };
  } catch (_) {}

  // 3. Prune fetch / Response.json payloads for YouTube player/next endpoints
  try {
    const origJson = Response.prototype.json;
    Response.prototype.json = function() {
      return origJson.apply(this, arguments).then((data) => {
        if (data && typeof data === 'object') {
          if ('adPlacements' in data || 'playerAds' in data || 'adSlots' in data || 'playerResponse' in data) {
            pruneAds(data);
          }
        }
        return data;
      });
    };
  } catch (_) {}

  // 4. Belt-and-suspenders cosmetic style + anti-adblock dialog suppression
  function injectStyle() {
    if (document.getElementById('wb-yt-adblock-style')) return;
    const style = document.createElement('style');
    style.id = 'wb-yt-adblock-style';
    style.textContent = `
      ytd-ad-slot-renderer,
      ytd-in-feed-ad-layout-renderer,
      ytd-banner-promo-renderer,
      ytd-promoted-sparkles-web-renderer,
      ytd-promoted-video-renderer,
      ytd-display-ad-renderer,
      ytd-companion-slot-renderer,
      ytd-action-companion-ad-renderer,
      ytd-statement-banner-renderer,
      ytd-brand-video-shelf-renderer,
      #masthead-ad,
      #player-ads,
      .ytp-ad-overlay-container,
      .ytp-ad-text-overlay,
      .ytp-ad-image-overlay,
      .ytp-ad-module,
      ytd-enforcement-message-view-model,
      tp-yt-paper-dialog:has(ytd-enforcement-message-view-model) {
        display: none !important;
      }
    `;
    (document.head || document.documentElement).appendChild(style);
  }

  // 5. Fallback instant skip/seek if a server-side ad still triggers in the HTML5 player
  let savedMuted = null;
  let savedRate = null;

  function sweepAdPlayer() {
    const player = document.querySelector('.html5-video-player');
    const video = player ? player.querySelector('video.html5-main-video') : null;

    // Dismiss any anti-adblock modal & resume video
    const enforcement = document.querySelector('ytd-enforcement-message-view-model');
    if (enforcement) {
      const dialog = enforcement.closest('tp-yt-paper-dialog');
      if (dialog) dialog.remove();
      else enforcement.remove();
      const backdrop = document.querySelector('tp-yt-iron-overlay-backdrop');
      if (backdrop) backdrop.remove();
      if (video && video.paused) {
        try { video.play(); } catch (_) {}
      }
    }

    if (!player) return;
    const isAd = player.classList.contains('ad-showing') || player.classList.contains('ad-interrupting');

    const skipBtn = document.querySelector(
      '.ytp-skip-ad-button, .ytp-ad-skip-button, .ytp-ad-skip-button-modern, .ytp-ad-skip-button-slot button'
    );
    if (skipBtn) {
      try { skipBtn.click(); } catch (_) {}
    }

    if (isAd && video) {
      if (savedMuted === null) savedMuted = video.muted;
      if (savedRate === null) savedRate = video.playbackRate || 1;
      video.muted = true;
      if (Number.isFinite(video.duration) && video.duration > 0) {
        video.currentTime = video.duration;
      } else {
        try { video.playbackRate = 16; } catch (_) {}
      }
    } else if (!isAd && video && savedMuted !== null) {
      video.muted = savedMuted;
      if (savedRate !== null && video.playbackRate > 4) {
        video.playbackRate = savedRate;
      }
      savedMuted = null;
      savedRate = null;
    }
  }

  function startObserver() {
    injectStyle();
    sweepAdPlayer();
    const obs = new MutationObserver(() => sweepAdPlayer());
    obs.observe(document.documentElement, {
      childList: true,
      subtree: true,
      attributes: true,
      attributeFilter: ['class']
    });
    setInterval(sweepAdPlayer, 600);
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', startObserver, { once: true });
  } else {
    startObserver();
  }
})();
"#;

/// Small initialization script injected on external web tabs so they don't expose Tauri/WKWebView
/// bridge globals to Google Sign-In or third-party sites.
pub const CLEAN_WEBVIEW_ENV_JS: &str = r#"
(() => {
  try {
    if (window.__TAURI_INTERNALS__) {
      delete window.__TAURI_INTERNALS__;
    }
  } catch (_) {}
  if (!window.__wbDirtyFormHooked) {
    window.__wbDirtyFormHooked = true;
    window.__wbDirtyForm = false;
    const markDirty = (e) => {
      const t = e && e.target;
      if (!t || !t.tagName) return;
      const tag = t.tagName;
      if (tag === 'TEXTAREA' || t.isContentEditable) {
        window.__wbDirtyForm = (t.value || t.textContent || '').trim().length > 0;
      } else if (tag === 'INPUT') {
        const ty = (t.type || 'text').toLowerCase();
        if (ty === 'text' || ty === 'email' || ty === 'search' || ty === 'url' || ty === 'tel' || ty === 'number') {
          if ((t.value || '').trim().length > 0) window.__wbDirtyForm = true;
        }
      }
    };
    document.addEventListener('input', markDirty, true);
    document.addEventListener('submit', () => { window.__wbDirtyForm = false; }, true);
  }
})();
"#;

/// Queries scroll position & dirty-form state for invisible tab sleeping and scroll restore.
pub const TAB_PAGE_STATE_JS: &str = r#"(() => {
  try {
    const sy = Math.round(window.scrollY || document.documentElement.scrollTop || 0);
    return JSON.stringify({ scrollY: sy, dirty: !!window.__wbDirtyForm });
  } catch (_) {
    return JSON.stringify({ scrollY: 0, dirty: false });
  }
})()"#;

/// Restores saved scroll position immediately and once more after SPA hydration.
pub fn build_restore_scroll_js(scroll_y: f64) -> String {
    let y = scroll_y.max(0.0).round() as i64;
    format!(
        r#"(() => {{
  const target = {y};
  if (target <= 0) return;
  const apply = () => {{ try {{ window.scrollTo(0, target); }} catch (_) {{}} }};
  apply();
  setTimeout(apply, 180);
  setTimeout(apply, 600);
}})()"#
    )
}

/// Built-in SponsorBlock player hook (segments are fetched & cached by Rust using privacy-preserving
/// SHA-256 prefixes and pushed via `window.__wbSetSponsorSegments` to bypass YouTube CSP/CORS).
pub const YOUTUBE_SPONSORBLOCK_JS: &str = r#"
(() => {
  const host = (location.hostname || '').toLowerCase();
  if (!/(^|\.)youtube\.com$|(^|\.)youtu\.be$/.test(host)) return;
  if (window.__wbSponsorBlockInstalled) return;
  window.__wbSponsorBlockInstalled = true;

  let activeVideoId = null;
  let segments = [];
  let skippedKeys = new Set();
  let toastTimer = null;

  const LABELS = {
    sponsor: 'Sponsor',
    selfpromo: 'Self-Promo',
    interaction: 'Reminder',
    intro: 'Intro',
    outro: 'Outro',
  };

  function currentWatchId() {
    try {
      const u = new URL(location.href);
      if (u.pathname === '/watch') return u.searchParams.get('v');
    } catch (_) {}
    return null;
  }

  function showSkipToast(label, savedSecs, undoStart) {
    const player = document.querySelector('.html5-video-player') || document.body;
    if (!player) return;
    let el = document.getElementById('wb-sb-toast');
    if (!el) {
      el = document.createElement('div');
      el.id = 'wb-sb-toast';
      Object.assign(el.style, {
        position: 'absolute',
        right: '16px',
        bottom: '68px',
        zIndex: '2147483640',
        display: 'flex',
        alignItems: 'center',
        gap: '10px',
        padding: '8px 12px',
        borderRadius: '10px',
        background: 'rgba(13, 16, 23, 0.92)',
        border: '1px solid rgba(56, 189, 248, 0.45)',
        color: '#eef2ff',
        fontFamily: '-apple-system, BlinkMacSystemFont, system-ui, sans-serif',
        fontSize: '12.5px',
        fontWeight: '600',
        boxShadow: '0 8px 24px rgba(0,0,0,0.45)',
        pointerEvents: 'auto',
      });
      player.appendChild(el);
    }
    el.textContent = '';
    const txt = document.createElement('span');
    txt.textContent = `⏭ Skipped ${label} (${Math.max(1, Math.round(savedSecs))}s)`;
    const undo = document.createElement('button');
    undo.textContent = 'Undo';
    Object.assign(undo.style, {
      border: 'none',
      borderRadius: '6px',
      padding: '3px 8px',
      background: '#38bdf8',
      color: '#06131f',
      fontSize: '11.5px',
      fontWeight: '700',
      cursor: 'pointer',
    });
    undo.onclick = (e) => {
      e.stopPropagation();
      const v = document.querySelector('video.html5-main-video');
      if (v) {
        v.currentTime = undoStart;
        v.play().catch(() => {});
      }
      el.remove();
    };
    el.appendChild(txt);
    el.appendChild(undo);

    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = setTimeout(() => {
      if (el && el.parentNode) el.remove();
    }, 3600);
  }

  window.__wbSetSponsorSegments = (videoId, newSegments) => {
    if (videoId !== activeVideoId) {
      activeVideoId = videoId;
      skippedKeys = new Set();
    }
    segments = Array.isArray(newSegments) ? newSegments : [];
  };

  function checkSponsorSkip() {
    if (!segments.length) return;
    const vidNow = currentWatchId();
    if (!vidNow || vidNow !== activeVideoId) return;
    const player = document.querySelector('.html5-video-player');
    if (player && (player.classList.contains('ad-showing') || player.classList.contains('ad-interrupting'))) {
      return;
    }
    const video = document.querySelector('video.html5-main-video');
    if (!video || video.paused) return;
    const t = video.currentTime;
    for (let i = 0; i < segments.length; i++) {
      const s = segments[i];
      const key = `${activeVideoId}:${s.start.toFixed(1)}:${s.end.toFixed(1)}`;
      if (skippedKeys.has(key)) continue;
      if (t >= s.start && t < s.end - 0.35) {
        skippedKeys.add(key);
        video.currentTime = s.end;
        showSkipToast(LABELS[s.category] || 'Sponsor', s.end - s.start, s.start);
        break;
      }
    }
  }

  setInterval(checkSponsorSkip, 350);
})();
"#;

/// CSS hiding YouTube Shorts shelves, Shorts nav entries, promo banners & endscreen clutter.
pub const YOUTUBE_CLEAN_CSS: &str = r#"
ytd-reel-shelf-renderer,
ytd-rich-shelf-renderer[is-shorts],
ytd-rich-section-renderer:has(ytd-rich-shelf-renderer[is-shorts]),
grid-shelf-view-model:has(ytm-shorts-lockup-view-model),
ytm-shorts-lockup-view-model,
ytm-shorts-lockup-view-model-v2,
ytd-guide-entry-renderer:has(a[title="Shorts"]),
ytd-mini-guide-entry-renderer:has(a[title="Shorts"]),
ytd-video-renderer:has(a[href^="/shorts/"]),
ytd-rich-item-renderer:has(a[href^="/shorts/"]),
ytd-inline-survey-renderer,
ytd-brand-video-singleton-renderer,
ytd-primetime-promo-renderer,
ytd-rich-section-renderer:has(ytd-statement-banner-renderer),
.ytp-ce-element,
.ytp-endscreen-content {
  display: none !important;
}
"#;

/// Builds a JS snippet that enables or disables YouTube Shorts, Home Feed, Comments & Sidebar hiding live.
pub fn youtube_clean_toggle_js(
    hide_shorts: bool,
    hide_home_feed: bool,
    hide_comments: bool,
    hide_sidebar: bool,
) -> String {
    let mut css = String::new();
    if hide_shorts {
        css.push_str(YOUTUBE_CLEAN_CSS);
    }
    if hide_home_feed {
        css.push_str(
            "\nytd-browse[page-subtype=\"home\"] #contents.ytd-rich-grid-renderer,\n\
             ytd-browse[page-subtype=\"home\"] ytd-feed-filter-chip-bar-renderer,\n\
             ytd-browse[page-subtype=\"home\"] ytd-rich-grid-renderer { display: none !important; }\n",
        );
    }
    if hide_comments {
        css.push_str("\n#comments, ytd-comments#comments { display: none !important; }\n");
    }
    if hide_sidebar {
        css.push_str(
            "\n#secondary, #secondary-inner, ytd-watch-next-secondary-results-renderer, #related { display: none !important; }\n\
             ytd-watch-flexy:not([fullscreen]) #primary.ytd-watch-flexy { max-width: 100% !important; }\n",
        );
    }

    if !css.is_empty() {
        let css_json = serde_json::to_string(&css).unwrap_or_else(|_| "\"\"".to_string());
        format!(
            r#"(() => {{
  const host = (location.hostname || '').toLowerCase();
  if (!/(^|\.)youtube\.com$|(^|\.)youtu\.be$/.test(host)) return;
  const apply = () => {{
    let style = document.getElementById('wb-yt-clean-style');
    if (!style) {{
      style = document.createElement('style');
      style.id = 'wb-yt-clean-style';
      (document.head || document.documentElement).appendChild(style);
    }}
    style.textContent = {css_json};
  }};
  if (document.head || document.documentElement) apply();
  else document.addEventListener('DOMContentLoaded', apply, {{ once: true }});
}})();"#
        )
    } else {
        r#"(() => {
  const el = document.getElementById('wb-yt-clean-style');
  if (el) el.remove();
})();"#
            .to_string()
    }
}

/// Captures ⌥+Click / ⇧+Click on http(s) links for Hover Peek, and ⌘+Click for background tab opening.
pub const PEEK_LINK_CLICK_JS: &str = r#"
(() => {
  if (window.__wbPeekClickInstalled) return;
  window.__wbPeekClickInstalled = true;

  document.addEventListener('click', (e) => {
    if (e.button !== 0) return;
    const t = e.target;
    if (t && (t.tagName === 'INPUT' || t.tagName === 'TEXTAREA' || t.isContentEditable)) return;
    const link = t && t.closest ? t.closest('a[href]') : null;
    if (!link) return;
    const href = link.href || '';
    if (!href.startsWith('http://') && !href.startsWith('https://')) return;

    const isPeek = e.altKey || (e.shiftKey && !e.metaKey && !e.ctrlKey);
    const isBgTab = e.metaKey && !e.altKey && !e.shiftKey && !e.ctrlKey;
    if (!isPeek && !isBgTab) return;

    e.preventDefault();
    e.stopPropagation();
    e.stopImmediatePropagation();
    if (isPeek) {
      window.location.href = 'wb-peek://open?url=' + encodeURIComponent(href);
    } else {
      window.location.href = 'wb-bg-tab://open?url=' + encodeURIComponent(href);
    }
  }, true);
})();
"#;

/// Lightweight per-site Dark Mode stylesheet (smart invert that keeps media/images natural).
pub fn dark_mode_toggle_js(enabled: bool) -> String {
    if enabled {
        r#"(() => {
  const apply = () => {
    let st = document.getElementById('wb-dark-mode-style');
    if (!st) {
      st = document.createElement('style');
      st.id = 'wb-dark-mode-style';
      (document.head || document.documentElement).appendChild(st);
    }
    st.textContent = `
      html {
        filter: invert(0.92) hue-rotate(180deg) !important;
        background: #12151f !important;
        color-scheme: dark !important;
      }
      img, video, picture, canvas, iframe, [style*="background-image"] {
        filter: invert(1) hue-rotate(180deg) !important;
      }
    `;
  };
  if (document.head || document.documentElement) apply();
  else document.addEventListener('DOMContentLoaded', apply, { once: true });
})();"#
            .to_string()
    } else {
        r#"(() => {
  const st = document.getElementById('wb-dark-mode-style');
  if (st) st.remove();
})();"#
            .to_string()
    }
}

/// Distraction-free Reader Mode toggle overlay (dark / sepia / light themes + font controls).
pub const READER_MODE_TOGGLE_JS: &str = r#"
(() => {
  const existing = document.getElementById('wb-reader-root');
  if (existing) {
    existing.remove();
    document.documentElement.style.overflow = '';
    document.body.style.overflow = '';
    return 'off';
  }

  function pickContentRoot() {
    const direct = document.querySelector('article, main, [role="main"], .post-content, .article-content, .entry-content, #mw-content-text');
    if (direct && (direct.innerText || '').trim().length > 260) return direct;
    let best = document.body;
    let bestScore = 0;
    const candidates = document.querySelectorAll('article, main, section, div');
    for (const el of candidates) {
      const pCount = el.querySelectorAll(':scope > p').length;
      const textLen = (el.innerText || '').trim().length;
      const score = pCount * 120 + Math.min(textLen, 8000) * 0.15;
      if (score > bestScore && textLen > 240) {
        bestScore = score;
        best = el;
      }
    }
    return best;
  }

  const source = pickContentRoot();
  const clone = source.cloneNode(true);
  clone.querySelectorAll('script, style, noscript, iframe, nav, aside, footer, form, button, svg, .ad, [class*="sidebar"], [class*="cookie"], [class*="newsletter"], [class*="share"]').forEach((n) => n.remove());

  const titleEl = document.querySelector('article h1, main h1, h1');
  const titleText = (titleEl && titleEl.textContent.trim()) || document.title || location.hostname;
  const words = (clone.innerText || '').trim().split(/\s+/).filter(Boolean).length;
  const mins = Math.max(1, Math.round(words / 220));

  const root = document.createElement('div');
  root.id = 'wb-reader-root';
  root.dataset.theme = 'dark';
  let fontSize = 18;

  const style = document.createElement('style');
  style.textContent = `
    #wb-reader-root {
      position: fixed; inset: 0; z-index: 2147483646;
      overflow-y: auto; padding: 48px 24px 80px;
      font-family: -apple-system, BlinkMacSystemFont, "New York", Georgia, serif;
      line-height: 1.72; transition: background 140ms ease, color 140ms ease;
    }
    #wb-reader-root[data-theme="dark"] { background: #10141f; color: #e5eaf5; }
    #wb-reader-root[data-theme="sepia"] { background: #f5efe0; color: #362c1f; }
    #wb-reader-root[data-theme="light"] { background: #ffffff; color: #18181b; }
    #wb-reader-bar {
      position: fixed; top: 14px; right: 20px; z-index: 2147483647;
      display: flex; gap: 6px; padding: 6px 8px; border-radius: 10px;
      background: rgba(15, 19, 29, 0.9); border: 1px solid rgba(255,255,255,0.14);
      backdrop-filter: blur(10px); font-family: -apple-system, system-ui, sans-serif;
    }
    #wb-reader-bar button {
      border: 1px solid rgba(255,255,255,0.16); border-radius: 6px; padding: 4px 9px;
      background: rgba(255,255,255,0.08); color: #eef2ff; font-size: 12px; font-weight: 600; cursor: pointer;
    }
    #wb-reader-bar button:hover { background: rgba(56,189,248,0.28); }
    #wb-reader-article { max-width: 700px; margin: 24px auto 0; }
    #wb-reader-article h1.wb-r-title { font-size: 2em; line-height: 1.22; margin-bottom: 10px; font-weight: 800; }
    #wb-reader-meta { font-family: -apple-system, system-ui, sans-serif; font-size: 13px; opacity: 0.65; margin-bottom: 28px; padding-bottom: 14px; border-bottom: 1px solid currentColor; }
    #wb-reader-body img { max-width: 100%; height: auto; border-radius: 8px; margin: 16px 0; }
    #wb-reader-body pre, #wb-reader-body code { font-family: ui-monospace, Menlo, monospace; font-size: 0.88em; }
    #wb-reader-body pre { overflow-x: auto; padding: 12px; border-radius: 8px; background: rgba(128,128,128,0.16); }
    #wb-reader-body a { color: #38bdf8; }
    #wb-reader-body p { margin: 0 0 1.1em; }
  `;
  root.appendChild(style);

  const bar = document.createElement('div');
  bar.id = 'wb-reader-bar';

  const makeBtn = (label, onClick) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.textContent = label;
    b.onclick = onClick;
    return b;
  };

  const article = document.createElement('article');
  article.id = 'wb-reader-article';
  article.style.fontSize = fontSize + 'px';

  bar.appendChild(makeBtn('A-', () => { fontSize = Math.max(14, fontSize - 2); article.style.fontSize = fontSize + 'px'; }));
  bar.appendChild(makeBtn('A+', () => { fontSize = Math.min(28, fontSize + 2); article.style.fontSize = fontSize + 'px'; }));
  bar.appendChild(makeBtn('Dark', () => { root.dataset.theme = 'dark'; }));
  bar.appendChild(makeBtn('Sepia', () => { root.dataset.theme = 'sepia'; }));
  bar.appendChild(makeBtn('Light', () => { root.dataset.theme = 'light'; }));
  bar.appendChild(makeBtn('Exit', () => {
    root.remove();
    document.documentElement.style.overflow = '';
    document.body.style.overflow = '';
  }));
  root.appendChild(bar);

  const h1 = document.createElement('h1');
  h1.className = 'wb-r-title';
  h1.textContent = titleText;
  article.appendChild(h1);

  const meta = document.createElement('div');
  meta.id = 'wb-reader-meta';
  meta.textContent = `${location.hostname.replace(/^www\./, '')} · ${mins} min read (${words} words)`;
  article.appendChild(meta);

  const bodyWrap = document.createElement('div');
  bodyWrap.id = 'wb-reader-body';
  bodyWrap.innerHTML = clone.innerHTML;
  article.appendChild(bodyWrap);

  root.appendChild(article);
  document.documentElement.style.overflow = 'hidden';
  document.body.style.overflow = 'hidden';
  document.documentElement.appendChild(root);
  return 'on';
})();
"#;

/// Builds JS to control HTML5 video/audio playback on any tab (even in the background).
pub fn build_media_control_js(action: &str) -> String {
    let act_json = serde_json::to_string(action).unwrap_or_else(|_| "\"toggle\"".to_string());
    format!(
        r#"(() => {{
  const act = {act_json};
  const media = Array.from(document.querySelectorAll('video, audio'));
  if (!media.length) return;
  const active = media.find((m) => !m.paused && !m.ended) || media[0];
  if (!active) return;

  if (act === 'toggle') {{
    if (active.paused) active.play().catch(() => {{}});
    else active.pause();
  }} else if (act === 'skip-forward') {{
    const ytNext = document.querySelector('.ytp-next-button');
    if (ytNext && location.hostname.includes('youtube.com') && active.duration && active.currentTime > active.duration - 20) {{
      ytNext.click();
    }} else {{
      active.currentTime = Math.min(active.duration || (active.currentTime + 15), active.currentTime + 15);
    }}
  }} else if (act === 'skip-back') {{
    active.currentTime = Math.max(0, active.currentTime - 10);
  }}
}})();"#
    )
}

/// Builds JS to set HTML5 video/audio playback speed and persist it across SPA track changes,
/// displaying a crisp 1-second HUD toast inside the page.
pub fn build_playback_rate_js(rate: f64) -> String {
    format!(
        r#"(() => {{
  const rate = {rate:.2};
  window.__wbPlaybackRate = rate;
  const applyAll = () => {{
    document.querySelectorAll('video, audio').forEach((m) => {{
      try {{ m.playbackRate = window.__wbPlaybackRate || 1.0; }} catch (_) {{}}
    }});
  }};
  applyAll();
  if (!window.__wbPlaybackRateHooked) {{
    window.__wbPlaybackRateHooked = true;
    document.addEventListener('play', (e) => {{
      if (e.target && typeof e.target.playbackRate === 'number' && window.__wbPlaybackRate) {{
        e.target.playbackRate = window.__wbPlaybackRate;
      }}
    }}, true);
  }}
  let toast = document.getElementById('wb-speed-toast');
  if (!toast) {{
    toast = document.createElement('div');
    toast.id = 'wb-speed-toast';
    Object.assign(toast.style, {{
      position: 'fixed', top: '18px', right: '20px', zIndex: '2147483647',
      padding: '6px 12px', borderRadius: '999px', background: 'rgba(13,16,24,0.92)',
      border: '1px solid rgba(56,189,248,0.55)', color: '#eef2ff',
      fontFamily: '-apple-system, system-ui, sans-serif', fontSize: '13px', fontWeight: '700',
      boxShadow: '0 8px 24px rgba(0,0,0,0.45)', pointerEvents: 'none', transition: 'opacity 180ms ease'
    }});
    (document.body || document.documentElement).appendChild(toast);
  }}
  toast.textContent = '⚡ ' + (Math.round(rate * 100) / 100) + '×';
  toast.style.opacity = '1';
  clearTimeout(window.__wbSpeedToastTimer);
  window.__wbSpeedToastTimer = setTimeout(() => {{
    if (toast) toast.style.opacity = '0';
  }}, 1100);
}})();"#
    )
}

/// Toggles native macOS Picture-in-Picture on the active/largest HTML5 video in the tab.
pub const PIP_TOGGLE_JS: &str = r#"
(() => {
  function collectVideos(doc, out) {
    try {
      doc.querySelectorAll('video').forEach((v) => out.push(v));
      doc.querySelectorAll('iframe').forEach((f) => {
        try {
          if (f.contentDocument) collectVideos(f.contentDocument, out);
        } catch (_) {}
      });
    } catch (_) {}
  }

  const videos = [];
  collectVideos(document, videos);
  if (!videos.length) return;

  // If any video is currently in PiP, exit PiP
  for (const v of videos) {
    if (v.webkitPresentationMode === 'picture-in-picture') {
      try { v.webkitSetPresentationMode('inline'); return; } catch (_) {}
    }
  }
  if (document.pictureInPictureElement) {
    try { document.exitPictureInPicture(); return; } catch (_) {}
  }

  // Prefer actively playing video, otherwise largest visible video with loaded media
  const scored = videos
    .map((v) => {
      const r = v.getBoundingClientRect();
      const area = Math.max(0, r.width * r.height);
      const playing = !v.paused && !v.ended && v.readyState >= 2;
      return { v, score: (playing ? 1e9 : 0) + (v.readyState >= 1 ? 1e6 : 0) + area };
    })
    .sort((a, b) => b.score - a.score);

  const target = scored[0]?.v;
  if (!target) return;

  try {
    target.disablePictureInPicture = false;
    target.removeAttribute('disablePictureInPicture');
  } catch (_) {}

  if (typeof target.webkitSetPresentationMode === 'function') {
    try {
      target.webkitSetPresentationMode('picture-in-picture');
      return;
    } catch (_) {}
  }
  if (typeof target.requestPictureInPicture === 'function') {
    target.requestPictureInPicture().catch(() => {});
  }
})();
"#;

#[cfg(target_os = "macos")]
mod macos {
    use super::{
        general_adblock_rules_json_with_config, load_cached_extra_hosts,
        youtube_adblock_rules_json, GENERAL_ADBLOCK_ID, YOUTUBE_ADBLOCK_ID,
    };
    use block2::RcBlock;
    use objc2::rc::Retained;
    use objc2::MainThreadMarker;
    use objc2_foundation::{NSError, NSString};
    use objc2_web_kit::{WKContentRuleList, WKContentRuleListStore, WKWebView};
    use std::cell::RefCell;
    use tauri::{AppHandle, Manager};

    #[derive(Default)]
    struct CompiledLists {
        general: Option<Retained<WKContentRuleList>>,
        youtube: Option<Retained<WKContentRuleList>>,
        focus: Option<Retained<WKContentRuleList>>,
        focus_active: bool,
    }

    thread_local! {
        static RULE_LISTS: RefCell<CompiledLists> = RefCell::new(CompiledLists::default());
    }

    /// Compiles both native WebKit content blocker lists on the main thread and applies them
    /// to any already-open tab WebViews once ready.
    pub fn compile_rule_lists(app: &AppHandle) {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let Some(store) = (unsafe { WKContentRuleListStore::defaultStore(mtm) }) else {
            return;
        };

        // Compile General AdBlock rules (incorporating paused domains & cached extra hosts)
        compile_general_list(app, &store);

        // Compile YouTube AdBlock rules
        {
            let id = NSString::from_str(YOUTUBE_ADBLOCK_ID);
            let json = NSString::from_str(&youtube_adblock_rules_json());
            let app_clone = app.clone();
            let block = RcBlock::new(
                move |list: *mut WKContentRuleList, _err: *mut NSError| {
                    if !list.is_null() {
                        if let Some(retained) = unsafe { Retained::retain(list) } {
                            RULE_LISTS.with(|cell| {
                                cell.borrow_mut().youtube = Some(retained);
                            });
                            sync_all_tabs_from_state(&app_clone);
                        }
                    }
                },
            );
            unsafe {
                store.compileContentRuleListForIdentifier_encodedContentRuleList_completionHandler(
                    Some(&id),
                    Some(&json),
                    Some(&block),
                );
            }
        }
    }

    pub fn compile_general_list(app: &AppHandle, store: &WKContentRuleListStore) {
        let paused = {
            let state = app.state::<crate::tabs::BrowserState>();
            let g = crate::sync_util::lock_or_recover(&state.inner);
            g.settings.adblock_paused_domains.clone()
        };
        let extra = load_cached_extra_hosts(app);
        let id = NSString::from_str(GENERAL_ADBLOCK_ID);
        let json = NSString::from_str(&general_adblock_rules_json_with_config(&paused, &extra));
        let app_clone = app.clone();
        let block = RcBlock::new(
            move |list: *mut WKContentRuleList, _err: *mut NSError| {
                if !list.is_null() {
                    if let Some(retained) = unsafe { Retained::retain(list) } {
                        RULE_LISTS.with(|cell| {
                            cell.borrow_mut().general = Some(retained);
                        });
                        sync_all_tabs_from_state(&app_clone);
                    }
                }
            },
        );
        unsafe {
            store.compileContentRuleListForIdentifier_encodedContentRuleList_completionHandler(
                Some(&id),
                Some(&json),
                Some(&block),
            );
        }
    }

    pub fn recompile_general_list(app: &AppHandle) {
        let app_clone = app.clone();
        let _ = app.run_on_main_thread(move || {
            let Some(mtm) = MainThreadMarker::new() else {
                return;
            };
            let Some(store) = (unsafe { WKContentRuleListStore::defaultStore(mtm) }) else {
                return;
            };
            compile_general_list(&app_clone, &store);
        });
    }

    /// Captures a WKWebView's native `interactionState` (back/forward list + scroll/form state)
    /// as raw bytes (capped at 4 MB). Safe no-op on macOS < 12.
    pub fn capture_interaction_state(webview: &tauri::Webview) -> Option<Vec<u8>> {
        use objc2::runtime::{AnyObject, Bool};
        use objc2::{msg_send, sel};
        use std::sync::{Arc, Mutex};

        const MAX_STATE_BYTES: usize = 4 * 1024 * 1024;
        let result: Arc<Mutex<Option<Vec<u8>>>> = Arc::new(Mutex::new(None));
        let res_cb = result.clone();

        let _ = webview.with_webview(move |platform_wv| unsafe {
            let wk_ptr: *mut AnyObject = platform_wv.inner().cast();
            if wk_ptr.is_null() {
                return;
            }
            let has_sel: Bool = msg_send![wk_ptr, respondsToSelector: sel!(interactionState)];
            if !has_sel.as_bool() {
                return;
            }
            let data: *mut AnyObject = msg_send![wk_ptr, interactionState];
            if data.is_null() {
                return;
            }
            let has_bytes: Bool = msg_send![data, respondsToSelector: sel!(bytes)];
            let has_len: Bool = msg_send![data, respondsToSelector: sel!(length)];
            if !has_bytes.as_bool() || !has_len.as_bool() {
                return;
            }
            let len: usize = msg_send![data, length];
            if len == 0 || len > MAX_STATE_BYTES {
                return;
            }
            let ptr: *const u8 = msg_send![data, bytes];
            if ptr.is_null() {
                return;
            }
            let slice = std::slice::from_raw_parts(ptr, len);
            *crate::sync_util::lock_or_recover(&res_cb) = Some(slice.to_vec());
        });

        let out = crate::sync_util::lock_or_recover(&result).take();
        out
    }

    /// Restores a previously captured WKWebView `interactionState` blob.
    pub fn restore_interaction_state(webview: &tauri::Webview, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        let owned = bytes.to_vec();
        let _ = webview.with_webview(move |platform_wv| unsafe {
            use objc2::runtime::{AnyObject, Bool};
            use objc2::{class, msg_send, sel};

            let wk_ptr: *mut AnyObject = platform_wv.inner().cast();
            if wk_ptr.is_null() {
                return;
            }
            let has_sel: Bool = msg_send![wk_ptr, respondsToSelector: sel!(setInteractionState:)];
            if !has_sel.as_bool() {
                return;
            }
            let data: *mut AnyObject = msg_send![
                class!(NSData),
                dataWithBytes: owned.as_ptr(),
                length: owned.len()
            ];
            if !data.is_null() {
                let _: () = msg_send![wk_ptr, setInteractionState: data];
            }
        });
    }

    fn sync_all_tabs_from_state(app: &AppHandle) {
        let state = app.state::<crate::tabs::BrowserState>();
        let (general_on, youtube_on, tab_ids) = {
            let g = crate::sync_util::lock_or_recover(&state.inner);
            let ids: Vec<String> = g.tabs.iter().map(|t| t.id.clone()).collect();
            (
                g.settings.adblock_enabled,
                g.settings.youtube_adblock_enabled,
                ids,
            )
        };
        for id in tab_ids {
            if let Some(wv) = app.get_webview(&id) {
                apply_to_webview(&wv, general_on, youtube_on);
            }
        }
    }

    /// Attaches or detaches the compiled WKContentRuleLists on a given tab WebView.
    pub fn apply_to_webview(
        webview: &tauri::Webview,
        general_enabled: bool,
        youtube_enabled: bool,
    ) {
        let _ = webview.with_webview(move |platform_wv| unsafe {
            let wk_ptr: *mut WKWebView = platform_wv.inner().cast();
            if wk_ptr.is_null() {
                return;
            }
            let wk: &WKWebView = &*wk_ptr;
            let config = wk.configuration();
            let controller = config.userContentController();

            RULE_LISTS.with(|cell| {
                let lists = cell.borrow();
                if let Some(ref general_list) = lists.general {
                    if general_enabled {
                        controller.addContentRuleList(general_list);
                    } else {
                        controller.removeContentRuleList(general_list);
                    }
                }
                if let Some(ref yt_list) = lists.youtube {
                    if youtube_enabled {
                        controller.addContentRuleList(yt_list);
                    } else {
                        controller.removeContentRuleList(yt_list);
                    }
                }
                if let Some(ref focus_list) = lists.focus {
                    if lists.focus_active {
                        controller.addContentRuleList(focus_list);
                    } else {
                        controller.removeContentRuleList(focus_list);
                    }
                }
            });
        });
    }

    /// Compiles and activates (or deactivates) the Focus Mode WKContentRuleList across all awake tabs.
    pub fn set_focus_blocker(app: &AppHandle, blocked_domains: Vec<String>, active: bool) {
        let app_clone = app.clone();
        let _ = app.run_on_main_thread(move || {
            if !active {
                RULE_LISTS.with(|cell| {
                    cell.borrow_mut().focus_active = false;
                });
                sync_all_tabs_from_state(&app_clone);
                return;
            }
            let Some(mtm) = MainThreadMarker::new() else {
                return;
            };
            let Some(store) = (unsafe { WKContentRuleListStore::defaultStore(mtm) }) else {
                return;
            };
            let id = NSString::from_str(crate::focus::FOCUS_BLOCK_LIST_ID);
            let json = NSString::from_str(&crate::focus::focus_blocker_rules_json(&blocked_domains));
            let app_cb = app_clone.clone();
            let block = RcBlock::new(
                move |list: *mut WKContentRuleList, _err: *mut NSError| {
                    if !list.is_null() {
                        if let Some(retained) = unsafe { Retained::retain(list) } {
                            RULE_LISTS.with(|cell| {
                                let mut b = cell.borrow_mut();
                                b.focus = Some(retained);
                                b.focus_active = true;
                            });
                            sync_all_tabs_from_state(&app_cb);
                        }
                    }
                },
            );
            unsafe {
                store.compileContentRuleListForIdentifier_encodedContentRuleList_completionHandler(
                    Some(&id),
                    Some(&json),
                    Some(&block),
                );
            }
        });
    }

    unsafe fn harden_platform_wkwebview(ptr: *mut std::ffi::c_void) {
        use objc2::runtime::{AnyObject, Bool};
        use objc2::{msg_send, sel};

        let wk_ptr: *mut WKWebView = ptr.cast();
        if wk_ptr.is_null() {
            return;
        }
        let wk: &WKWebView = &*wk_ptr;
        wk.setAllowsBackForwardNavigationGestures(true);
        let wk_obj: *mut AnyObject = ptr.cast();
        let can_inspect: Bool = msg_send![wk_obj, respondsToSelector: sel!(setInspectable:)];
        if can_inspect.as_bool() {
            let _: () = msg_send![wk_obj, setInspectable: Bool::YES];
        }
        let config = wk.configuration();
        let prefs = config.preferences();
        prefs.setElementFullscreenEnabled(true);
        let prefs_obj: *const AnyObject = &*prefs as *const _ as *const AnyObject;
        let can_dev: Bool =
            msg_send![prefs_obj, respondsToSelector: sel!(_setDeveloperExtrasEnabled:)];
        if can_dev.as_bool() {
            let _: () = msg_send![prefs_obj, _setDeveloperExtrasEnabled: Bool::YES];
        }
        let controller = config.userContentController();
        let ipc_name = NSString::from_str("ipc");
        controller.removeScriptMessageHandlerForName(&ipc_name);
    }

    pub fn open_devtools(webview: &tauri::Webview) {
        let _ = webview.with_webview(|platform_wv| unsafe {
            use objc2::runtime::{AnyObject, Bool};
            use objc2::{msg_send, sel};

            let wk_obj: *mut AnyObject = platform_wv.inner().cast();
            if wk_obj.is_null() {
                return;
            }
            let has_inspector: Bool = msg_send![wk_obj, respondsToSelector: sel!(_inspector)];
            if !has_inspector.as_bool() {
                return;
            }
            let inspector: *mut AnyObject = msg_send![wk_obj, _inspector];
            if inspector.is_null() {
                return;
            }
            let can_show: Bool = msg_send![inspector, respondsToSelector: sel!(show)];
            if can_show.as_bool() {
                let _: () = msg_send![inspector, show];
            }
        });
    }

    /// Strips Tauri's `ipc` WKScriptMessageHandler from external web tabs & OAuth popups so
    /// `window.webkit.messageHandlers` stays clean (prevents Google Sign-In WebView detection
    /// and prevents untrusted websites from seeing Tauri's IPC channel).
    pub fn harden_external_webview(webview: &tauri::Webview) {
        let _ = webview.with_webview(|platform_wv| unsafe {
            harden_platform_wkwebview(platform_wv.inner());
        });
    }

    pub fn harden_external_webview_window(win: &tauri::WebviewWindow) {
        let _ = win.with_webview(|platform_wv| unsafe {
            harden_platform_wkwebview(platform_wv.inner());
        });
    }

    pub fn set_page_zoom(webview: &tauri::Webview, zoom: f64) {
        let _ = webview.with_webview(move |platform_wv| unsafe {
            let wk_ptr: *mut WKWebView = platform_wv.inner().cast();
            if wk_ptr.is_null() {
                return;
            }
            let wk: &WKWebView = &*wk_ptr;
            wk.setPageZoom(zoom);
        });
    }

    /// Evaluates JavaScript in a WKWebView and delivers any returned NSString to `on_result`.
    /// Keeps external web tabs completely isolated from Tauri IPC while allowing chrome features
    /// like Find-in-Page match counting.
    pub fn eval_js_string<F>(webview: &tauri::Webview, js: String, on_result: F)
    where
        F: Fn(Option<String>) + Send + 'static,
    {
        let _ = webview.with_webview(move |platform_wv| unsafe {
            use objc2::runtime::{AnyObject, Bool};
            use objc2::{msg_send, sel};

            let wk_ptr: *mut AnyObject = platform_wv.inner().cast();
            if wk_ptr.is_null() {
                on_result(None);
                return;
            }
            let ns_js = NSString::from_str(&js);
            let block = RcBlock::new(move |val: *mut AnyObject, _err: *mut AnyObject| {
                let mut out: Option<String> = None;
                if !val.is_null() {
                    let is_str: Bool = msg_send![val, respondsToSelector: sel!(UTF8String)];
                    if is_str.as_bool() {
                        let ptr: *const std::ffi::c_char = msg_send![val, UTF8String];
                        if !ptr.is_null() {
                            out = Some(
                                std::ffi::CStr::from_ptr(ptr)
                                    .to_string_lossy()
                                    .into_owned(),
                            );
                        }
                    }
                }
                on_result(out);
            });
            let _: () = msg_send![
                wk_ptr,
                evaluateJavaScript: &*ns_js,
                completionHandler: &*block
            ];
        });
    }

    /// Queries native WebKit `WKMediaPlaybackState` on the given tab WebView and updates
    /// `tab.playing_audio` in `BrowserState` only if it changed.
    pub fn query_playing_audio(webview: &tauri::Webview, tab_id: String, app: AppHandle) {
        let _ = webview.with_webview(move |platform_wv| unsafe {
            let wk_ptr: *mut WKWebView = platform_wv.inner().cast();
            if wk_ptr.is_null() {
                return;
            }
            let wk: &WKWebView = &*wk_ptr;
            let app_cb = app.clone();
            let tid = tab_id.clone();
            let block = RcBlock::new(move |state: objc2_web_kit::WKMediaPlaybackState| {
                let is_playing = state == objc2_web_kit::WKMediaPlaybackState::Playing;
                let browser = app_cb.state::<crate::tabs::BrowserState>();
                let changed = {
                    let mut g = crate::sync_util::lock_or_recover(&browser.inner);
                    if let Some(tab) = g.tabs.iter_mut().find(|t| t.id == tid) {
                        if tab.playing_audio != is_playing {
                            tab.playing_audio = is_playing;
                            true
                        } else {
                            false
                        }
                    } else {
                        false
                    }
                };
                if changed {
                    browser.emit_state(&app_cb);
                }
            });
            wk.requestMediaPlaybackStateWithCompletionHandler(&block);
        });
    }

    /// Mutes or unmutes all audio in a tab WebView using Safari/WebKit's native `_setPageMuted:`
    /// selector (verified safely via `respondsToSelector:`), with a JS media-element fallback.
    pub fn set_tab_muted(webview: &tauri::Webview, muted: bool) {
        let wv_fallback = webview.clone();
        let _ = webview.with_webview(move |platform_wv| unsafe {
            use objc2::runtime::{AnyObject, Bool};
            use objc2::{msg_send, sel};

            let wk_ptr: *mut AnyObject = platform_wv.inner().cast();
            let mut handled_natively = false;
            if !wk_ptr.is_null() {
                let can_mute: Bool = msg_send![wk_ptr, respondsToSelector: sel!(_setPageMuted:)];
                if can_mute.as_bool() {
                    // WKMediaMutedState: 0 = None, 1 = AudioMuted
                    let mask: usize = if muted { 1 } else { 0 };
                    let _: () = msg_send![wk_ptr, _setPageMuted: mask];
                    handled_natively = true;
                }
            }
            if !handled_natively {
                let js = format!(
                    "document.querySelectorAll('video,audio').forEach(m => {{ m.muted = {}; }});",
                    if muted { "true" } else { "false" }
                );
                let _ = wv_fallback.eval(&js);
            }
        });
    }

    /// Applies current AdBlock rules to every currently awake tab WebView.
    pub fn sync_all_tab_webviews(app: &AppHandle, general_enabled: bool, youtube_enabled: bool) {
        let app_clone = app.clone();
        let _ = app.run_on_main_thread(move || {
            let state = app_clone.state::<crate::tabs::BrowserState>();
            let tab_ids: Vec<String> = {
                let g = crate::sync_util::lock_or_recover(&state.inner);
                g.tabs.iter().map(|t| t.id.clone()).collect()
            };
            for id in tab_ids {
                if let Some(wv) = app_clone.get_webview(&id) {
                    apply_to_webview(&wv, general_enabled, youtube_enabled);
                }
            }
        });
    }

    /// Checks whether a Google session cookie (`SID`, `HSID`, `SAPISID`, or `__Secure-1PSID`)
    /// exists in WebKit's shared persistent `WKWebsiteDataStore.defaultDataStore()`.
    /// Only inspects cookie domain/name locally and updates a boolean flag in BrowserState.
    pub fn check_google_session_async(app: &AppHandle) {
        let app_clone = app.clone();
        let _ = app.run_on_main_thread(move || {
            let Some(mtm) = MainThreadMarker::new() else {
                return;
            };
            let store = unsafe { objc2_web_kit::WKWebsiteDataStore::defaultDataStore(mtm) };
            let cookie_store = unsafe { store.httpCookieStore() };
            let app_cb = app_clone.clone();
            let block = RcBlock::new(
                move |cookies: std::ptr::NonNull<
                    objc2_foundation::NSArray<objc2_foundation::NSHTTPCookie>,
                >| {
                    let array = unsafe { cookies.as_ref() };
                    let mut signed_in = false;
                    for cookie in array.iter() {
                        let domain = cookie.domain().to_string().to_lowercase();
                        let name = cookie.name().to_string();
                        let is_google = domain == "google.com"
                            || domain == ".google.com"
                            || domain.ends_with(".google.com");
                        let is_auth_cookie = name == "SID"
                            || name == "HSID"
                            || name == "SAPISID"
                            || name == "__Secure-1PSID"
                            || name == "__Secure-3PSID";
                        if is_google && is_auth_cookie {
                            signed_in = true;
                            break;
                        }
                    }

                    let state = app_cb.state::<crate::tabs::BrowserState>();
                    let changed = {
                        let mut g = crate::sync_util::lock_or_recover(&state.inner);
                        if g.google_signed_in != signed_in {
                            g.google_signed_in = signed_in;
                            true
                        } else {
                            false
                        }
                    };
                    if changed {
                        state.emit_state(&app_cb);
                    }
                },
            );
            unsafe {
                cookie_store.getAllCookies(&block);
            }
        });
    }
}

pub fn init_content_blockers(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    macos::compile_rule_lists(app);
    #[cfg(not(target_os = "macos"))]
    let _ = app;
}

pub fn apply_content_blockers(
    webview: &tauri::Webview,
    general_enabled: bool,
    youtube_enabled: bool,
) {
    #[cfg(target_os = "macos")]
    macos::apply_to_webview(webview, general_enabled, youtube_enabled);
    #[cfg(not(target_os = "macos"))]
    let _ = (webview, general_enabled, youtube_enabled);
}

pub fn harden_external_tab_webview(webview: &tauri::Webview) {
    #[cfg(target_os = "macos")]
    macos::harden_external_webview(webview);
    #[cfg(not(target_os = "macos"))]
    let _ = webview;
}

pub fn harden_external_auth_window(win: &tauri::WebviewWindow) {
    #[cfg(target_os = "macos")]
    macos::harden_external_webview_window(win);
    #[cfg(not(target_os = "macos"))]
    let _ = win;
}

pub fn open_webview_devtools(webview: &tauri::Webview) {
    #[cfg(target_os = "macos")]
    macos::open_devtools(webview);
    #[cfg(not(target_os = "macos"))]
    let _ = webview;
}

pub fn set_webview_page_zoom(webview: &tauri::Webview, zoom: f64) {
    #[cfg(target_os = "macos")]
    macos::set_page_zoom(webview, zoom);
    #[cfg(not(target_os = "macos"))]
    let _ = (webview, zoom);
}

pub fn eval_webview_js_string<F>(webview: &tauri::Webview, js: String, on_result: F)
where
    F: Fn(Option<String>) + Send + 'static,
{
    #[cfg(target_os = "macos")]
    macos::eval_js_string(webview, js, on_result);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (webview, js);
        on_result(None);
    }
}

/// Builds a self-contained Find-in-Page JS snippet that highlights all matches via CSS Custom
/// Highlight API (non-destructive to React/YouTube DOMs) with a `window.find` fallback,
/// scrolls the active match into view, and returns `{"current":n,"total":m}`.
pub fn build_find_in_page_js(query: &str, direction: i32, reset: bool) -> String {
    let q_json = serde_json::to_string(query).unwrap_or_else(|_| "\"\"".to_string());
    format!(
        r#"(() => {{
  const query = {q_json};
  const dir = {direction};
  const reset = {reset};
  const ensureStyle = () => {{
    if (document.getElementById('wb-find-style')) return;
    const st = document.createElement('style');
    st.id = 'wb-find-style';
    st.textContent = `
      ::highlight(wb-find-all) {{ background-color: rgba(250, 204, 21, 0.45); color: #0f172a; }}
      ::highlight(wb-find-active) {{ background-color: #fb923c; color: #090d16; }}
    `;
    (document.head || document.documentElement).appendChild(st);
  }};

  const clearHighlights = () => {{
    try {{
      if (typeof CSS !== 'undefined' && CSS.highlights) {{
        CSS.highlights.delete('wb-find-all');
        CSS.highlights.delete('wb-find-active');
      }}
    }} catch (_) {{}}
    window.__wbFindState = null;
  }};

  if (!query) {{
    clearHighlights();
    return JSON.stringify({{ current: 0, total: 0 }});
  }}

  const canHighlight = typeof CSS !== 'undefined' && CSS.highlights && typeof Highlight !== 'undefined';
  if (!canHighlight) {{
    const found = window.find(query, false, dir < 0, true, false, false, false);
    return JSON.stringify({{ current: found ? 1 : 0, total: found ? 1 : 0 }});
  }}

  ensureStyle();
  const qLower = query.toLowerCase();
  const prev = window.__wbFindState;

  let ranges = [];
  let idx = 0;

  if (!reset && prev && prev.query === qLower && Array.isArray(prev.ranges) && prev.ranges.length > 0 && prev.ranges[0].startContainer.isConnected) {{
    ranges = prev.ranges;
    idx = (prev.idx + (dir === 0 ? 0 : dir) + ranges.length) % ranges.length;
  }} else {{
    const skipTags = new Set(['SCRIPT', 'STYLE', 'NOSCRIPT', 'TEMPLATE', 'SVG', 'TEXTAREA']);
    const walker = document.createTreeWalker(document.body || document.documentElement, NodeFilter.SHOW_TEXT, {{
      acceptNode(node) {{
        if (!node.nodeValue || !node.nodeValue.trim()) return NodeFilter.FILTER_REJECT;
        const p = node.parentElement;
        if (!p || skipTags.has(p.tagName)) return NodeFilter.FILTER_REJECT;
        if (p.offsetParent === null && p.tagName !== 'BODY') {{
          const cs = getComputedStyle(p);
          if (cs.display === 'none' || cs.visibility === 'hidden') return NodeFilter.FILTER_REJECT;
        }}
        return NodeFilter.FILTER_ACCEPT;
      }}
    }});
    let node;
    const MAX_MATCHES = 2000;
    while ((node = walker.nextNode()) && ranges.length < MAX_MATCHES) {{
      const text = node.nodeValue.toLowerCase();
      let pos = 0;
      while ((pos = text.indexOf(qLower, pos)) !== -1 && ranges.length < MAX_MATCHES) {{
        const r = document.createRange();
        r.setStart(node, pos);
        r.setEnd(node, pos + qLower.length);
        ranges.push(r);
        pos += qLower.length;
      }}
    }}
    idx = dir < 0 && ranges.length > 0 ? ranges.length - 1 : 0;
  }}

  if (ranges.length === 0) {{
    clearHighlights();
    return JSON.stringify({{ current: 0, total: 0 }});
  }}

  window.__wbFindState = {{ query: qLower, ranges, idx }};
  try {{
    CSS.highlights.set('wb-find-all', new Highlight(...ranges));
    CSS.highlights.set('wb-find-active', new Highlight(ranges[idx]));
  }} catch (_) {{}}

  try {{
    const activeRange = ranges[idx];
    const rect = activeRange.getBoundingClientRect();
    const inView = rect.top >= 40 && rect.bottom <= (window.innerHeight - 40);
    if (!inView) {{
      const el = activeRange.startContainer.parentElement;
      if (el && el.scrollIntoView) {{
        el.scrollIntoView({{ block: 'center', inline: 'nearest', behavior: 'instant' }});
      }}
    }}
  }} catch (_) {{}}

  return JSON.stringify({{ current: idx + 1, total: ranges.length }});
}})()"#
    )
}

pub fn query_webview_playing_audio(webview: &tauri::Webview, tab_id: String, app: AppHandle) {
    #[cfg(target_os = "macos")]
    macos::query_playing_audio(webview, tab_id, app);
    #[cfg(not(target_os = "macos"))]
    let _ = (webview, tab_id, app);
}

pub fn set_webview_muted(webview: &tauri::Webview, muted: bool) {
    #[cfg(target_os = "macos")]
    macos::set_tab_muted(webview, muted);
    #[cfg(not(target_os = "macos"))]
    let _ = (webview, muted);
}

pub fn sync_content_blockers_to_all_tabs(
    app: &AppHandle,
    general_enabled: bool,
    youtube_enabled: bool,
) {
    #[cfg(target_os = "macos")]
    macos::sync_all_tab_webviews(app, general_enabled, youtube_enabled);
    #[cfg(not(target_os = "macos"))]
    let _ = (app, general_enabled, youtube_enabled);
}

pub fn set_focus_content_blocker(app: &AppHandle, blocked_domains: Vec<String>, active: bool) {
    #[cfg(target_os = "macos")]
    macos::set_focus_blocker(app, blocked_domains, active);
    #[cfg(not(target_os = "macos"))]
    let _ = (app, blocked_domains, active);
}

pub fn refresh_google_session_status(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    macos::check_google_session_async(app);
    #[cfg(not(target_os = "macos"))]
    let _ = app;
}

pub fn recompile_general_adblock(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    macos::recompile_general_list(app);
    #[cfg(not(target_os = "macos"))]
    let _ = app;
}

pub fn capture_webview_interaction_state(webview: &tauri::Webview) -> Option<Vec<u8>> {
    #[cfg(target_os = "macos")]
    {
        macos::capture_interaction_state(webview)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = webview;
        None
    }
}

pub fn restore_webview_interaction_state(webview: &tauri::Webview, bytes: &[u8]) {
    #[cfg(target_os = "macos")]
    macos::restore_interaction_state(webview, bytes);
    #[cfg(not(target_os = "macos"))]
    let _ = (webview, bytes);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_valid_webkit_rule_list(raw: &str) {
        let parsed: serde_json::Value = serde_json::from_str(raw).expect("valid JSON");
        let arr = parsed.as_array().expect("rule list must be array");
        assert!(!arr.is_empty(), "rule list must not be empty");
        for rule in arr {
            let trigger = rule.get("trigger").expect("rule must have trigger");
            let action = rule.get("action").expect("rule must have action");
            assert!(
                trigger.get("url-filter").and_then(|v| v.as_str()).is_some(),
                "trigger must have url-filter"
            );
            assert!(
                !(trigger.get("if-domain").is_some() && trigger.get("unless-domain").is_some()),
                "WebKit forbids combining if-domain and unless-domain in one rule"
            );
            let action_type = action
                .get("type")
                .and_then(|v| v.as_str())
                .expect("action must have type");
            assert!(
                action_type == "block" || action_type == "css-display-none",
                "unexpected action type: {action_type}"
            );
        }
    }

    #[test]
    fn general_adblock_rules_conform_to_webkit_schema() {
        let json = general_adblock_rules_json();
        assert_valid_webkit_rule_list(&json);
        assert!(json.contains("doubleclick"));
        assert!(json.contains("*accounts.google.com"));
        assert!(json.contains("*vault.bitwarden.com"));
    }

    #[test]
    fn youtube_adblock_rules_conform_to_webkit_schema() {
        let json = youtube_adblock_rules_json();
        assert_valid_webkit_rule_list(&json);
        assert!(json.contains("ytd-ad-slot-renderer"));
        assert!(!json.contains("googlevideo.com"));
    }

    #[test]
    fn parses_hosts_list_and_respects_paused_domains() {
        let sample = "# comment\n127.0.0.1 localhost\n127.0.0.1 ads.example.com\n0.0.0.0 tracker.test # inline\n127.0.0.1 ads.example.com\n";
        let hosts = parse_hosts_list(sample, 100);
        assert_eq!(hosts, vec!["ads.example.com", "tracker.test"]);

        let json = general_adblock_rules_json_with_config(&["news.ycombinator.com".into()], &hosts);
        assert_valid_webkit_rule_list(&json);
        assert!(json.contains("*news.ycombinator.com"));
        assert!(json.contains("ads\\\\.example\\\\.com"));
        assert!(json.contains("tracker\\\\.test"));
    }
}
