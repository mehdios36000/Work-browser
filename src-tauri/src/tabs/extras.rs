use super::*;

pub(crate) fn unique_download_path(dir: &PathBuf, suggested: &str) -> PathBuf {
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


pub fn adjust_zoom_internal(app: &AppHandle, delta: i32) {
    let state = app.state::<BrowserState>();
    let target: Option<(String, f64)> = {
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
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
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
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
        let g = crate::sync_util::lock_or_recover(&state.inner);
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
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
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
                    let mut g = crate::sync_util::lock_or_recover(&st.inner);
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
            let mut g = crate::sync_util::lock_or_recover(&state.inner);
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
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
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
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
        g.bitwarden_drawer_wide = !g.bitwarden_drawer_wide;
    }
    sync_layout(app);
    state.emit_state(app);
}

pub fn open_google_account_internal(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<BrowserState>();
    let (existing_id, signed_in) = {
        let g = crate::sync_util::lock_or_recover(&state.inner);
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
        let g = crate::sync_util::lock_or_recover(&state.inner);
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
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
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
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
        g.settings.quick_links.retain(|q| q.url != url);
    }
    state.persist(app);
    state.emit_state(app);
}

// ─── Hover Peek / Little Arc Popover ───


pub fn toggle_dark_mode_site_internal(app: &AppHandle) {
    let state = app.state::<BrowserState>();
    let target: Option<(String, bool)> = {
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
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
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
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

pub fn toggle_youtube_lite_internal(app: &AppHandle) {
    let state = app.state::<BrowserState>();
    let (active_id, url) = {
        let g = crate::sync_util::lock_or_recover(&state.inner);
        let Some(aid) = g.active_tab_id.clone() else {
            return;
        };
        let Some(tab) = g.tabs.iter().find(|t| t.id == aid) else {
            return;
        };
        if tab.url == NEWTAB_URL || tab.status != TabStatus::Awake {
            emit_toast(app, "Open a YouTube video to toggle Lite Mode");
            return;
        }
        (aid, tab.url.clone())
    };

    let Some(video_id) = crate::sponsorblock::extract_youtube_video_id(&url) else {
        emit_toast(app, "Open a YouTube video to toggle Lite Mode");
        return;
    };

    // If the tab is currently on a legacy /embed/ URL, switch cleanly back to /watch
    if crate::sponsorblock::is_youtube_embed_url(&url) {
        {
            let mut g = crate::sync_util::lock_or_recover(&state.inner);
            if let Some(tab) = g.tabs.iter_mut().find(|t| t.id == active_id) {
                tab.yt_lite_mode = false;
            }
        }
        let watch_url = format!("https://www.youtube.com/watch?v={video_id}");
        let _ = navigate_active_internal(app, &watch_url);
        emit_toast(app, "Full YouTube Mode");
        return;
    }

    let enabled = {
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
        let Some(tab) = g.tabs.iter_mut().find(|t| t.id == active_id) else {
            return;
        };
        tab.yt_lite_mode = !tab.yt_lite_mode;
        tab.yt_lite_mode
    };

    if let Some(wv) = app.get_webview(&active_id) {
        let _ = wv.eval(&youtube_lite_mode_js(enabled));
    }
    emit_toast(
        app,
        if enabled {
            "Lite YouTube Mode (low RAM)"
        } else {
            "Full YouTube Mode"
        },
    );
    state.emit_state(app);
}

pub fn toggle_link_hints_internal(app: &AppHandle) {
    let state = app.state::<BrowserState>();
    let active_id = {
        let g = crate::sync_util::lock_or_recover(&state.inner);
        let Some(aid) = g.active_tab_id.clone() else {
            return;
        };
        let is_valid = g
            .tabs
            .iter()
            .any(|t| t.id == aid && t.url != NEWTAB_URL && t.status == TabStatus::Awake);
        if !is_valid {
            return;
        }
        aid
    };
    if let Some(wv) = app.get_webview(&active_id) {
        let _ = wv.set_focus();
        let _ = wv.eval(TOGGLE_LINK_HINTS_JS);
    }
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
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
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
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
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
        destroy_tab_webview_saving_state(app, id, true);
    }
    set_focus_content_blocker(app, blocked_domains, true);
    sync_layout(app);
    state.emit_state(app);
}

pub fn stop_focus_session_internal(app: &AppHandle) {
    let state = app.state::<BrowserState>();
    {
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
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
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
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
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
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


pub fn open_devtools_active_internal(app: &AppHandle) {
    let state = app.state::<BrowserState>();
    let active_id = {
        let g = crate::sync_util::lock_or_recover(&state.inner);
        g.active_tab_id.clone()
    };
    if let Some(tid) = active_id {
        if let Some(wv) = app.get_webview(&tid) {
            open_webview_devtools(&wv);
        }
    }
}


pub fn copy_active_url_internal(app: &AppHandle) {
    let state = app.state::<BrowserState>();
    let url = {
        let g = crate::sync_util::lock_or_recover(&state.inner);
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


pub fn toggle_bookmark_active_internal(app: &AppHandle) {
    let state = app.state::<BrowserState>();
    let active = {
        let g = crate::sync_util::lock_or_recover(&state.inner);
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
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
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

/// Toggles the active tab's root host in `settings.adblock_paused_domains` and recompiles
/// the native WKContentRuleList asynchronously.
pub fn toggle_adblock_site_internal(app: &AppHandle) {
    let state = app.state::<BrowserState>();
    let result = {
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
        let active_url = g
            .active_tab_id
            .as_ref()
            .and_then(|aid| g.tabs.iter().find(|t| &t.id == aid))
            .map(|t| t.url.clone());
        let Some(url) = active_url.filter(|u| u != NEWTAB_URL) else {
            return;
        };
        let Some(host) = host_key(&url) else {
            return;
        };
        let paused = &mut g.settings.adblock_paused_domains;
        let is_now_paused = if let Some(pos) = paused.iter().position(|d| d.eq_ignore_ascii_case(&host)) {
            paused.remove(pos);
            false
        } else {
            paused.push(host.clone());
            true
        };
        (host, is_now_paused)
    };
    crate::adblock::recompile_general_adblock(app);
    state.persist(app);
    state.emit_state(app);
    emit_toast(
        app,
        &if result.1 {
            format!("AdBlock paused on {}", result.0)
        } else {
            format!("AdBlock enabled on {}", result.0)
        },
    );
}

fn emit_secondary_nav_update(app: &AppHandle, win_label: &str, snap: &SecondaryWindowState) {
    if let Some(chrome) = app.get_webview(&format!("{win_label}-chrome")) {
        let _ = chrome.emit("sec-nav-update", snap);
    }
}

pub fn sync_secondary_window_layout(app: &AppHandle, win_label: &str) {
    let Some(window) = app.get_window(win_label) else {
        return;
    };
    let Ok(size) = window.inner_size() else {
        return;
    };
    let scale = window.scale_factor().unwrap_or(1.0);
    let logical: LogicalSize<f64> = size.to_logical(scale);
    let w = logical.width.max(320.0);
    let h = logical.height.max(200.0);
    let content_h = (h - SECONDARY_CHROME_HEIGHT).max(1.0);

    if let Some(chrome) = app.get_webview(&format!("{win_label}-chrome")) {
        let _ = chrome.set_position(LogicalPosition::new(0.0, 0.0));
        let _ = chrome.set_size(LogicalSize::new(w, SECONDARY_CHROME_HEIGHT));
    }
    if let Some(content) = app.get_webview(&format!("{win_label}-content")) {
        let _ = content.set_position(LogicalPosition::new(0.0, SECONDARY_CHROME_HEIGHT));
        let _ = content.set_size(LogicalSize::new(w, content_h));
    }
}

pub fn focused_secondary_window_label(app: &AppHandle) -> Option<String> {
    let state = app.state::<BrowserState>();
    let labels: Vec<String> = {
        let g = crate::sync_util::lock_or_recover(&state.inner);
        g.secondary_windows.keys().cloned().collect()
    };
    for label in labels {
        if let Some(win) = app.get_window(&label) {
            if win.is_focused().unwrap_or(false) {
                return Some(label);
            }
        }
    }
    None
}

pub fn sec_get_state_internal(app: &AppHandle, win_label: &str) -> SecondaryWindowState {
    let state = app.state::<BrowserState>();
    let g = crate::sync_util::lock_or_recover(&state.inner);
    g.secondary_windows
        .get(win_label)
        .cloned()
        .unwrap_or(SecondaryWindowState {
            url: String::new(),
            title: "Work Browser".to_string(),
            loading: false,
        })
}

pub fn sec_navigate_internal(app: &AppHandle, win_label: &str, input: &str) -> Result<(), String> {
    let state = app.state::<BrowserState>();
    let engine = {
        let g = crate::sync_util::lock_or_recover(&state.inner);
        g.settings.search_engine.clone()
    };
    let target = normalize_input_to_url(input, &engine);
    if target == NEWTAB_URL {
        return Ok(());
    }
    let parsed = Url::parse(&target).map_err(|e| format!("Invalid URL: {e}"))?;
    let snap = {
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
        let entry = g
            .secondary_windows
            .entry(win_label.to_string())
            .or_insert_with(|| SecondaryWindowState {
                url: target.clone(),
                title: title_from_url(&target),
                loading: true,
            });
        entry.url = target.clone();
        entry.loading = true;
        entry.clone()
    };
    emit_secondary_nav_update(app, win_label, &snap);
    if let Some(content) = app.get_webview(&format!("{win_label}-content")) {
        let _ = content.navigate(parsed);
        let _ = content.set_focus();
    }
    Ok(())
}

pub fn sec_nav_action_internal(app: &AppHandle, win_label: &str, action: &str) {
    let Some(content) = app.get_webview(&format!("{win_label}-content")) else {
        return;
    };
    match action {
        "back" => {
            let _ = content.eval("window.history.back();");
        }
        "forward" => {
            let _ = content.eval("window.history.forward();");
        }
        "reload" => {
            let _ = content.reload();
        }
        _ => {}
    }
}

pub fn sec_toggle_hints_internal(app: &AppHandle, win_label: &str) {
    if let Some(content) = app.get_webview(&format!("{win_label}-content")) {
        let _ = content.set_focus();
        let _ = content.eval(TOGGLE_LINK_HINTS_JS);
    }
}

pub fn sec_copy_url_internal(app: &AppHandle, win_label: &str) {
    let url = sec_get_state_internal(app, win_label).url;
    if url.is_empty() {
        return;
    }
    #[cfg(target_os = "macos")]
    {
        use std::io::Write;
        use std::process::{Command, Stdio};
        if let Ok(mut child) = Command::new("pbcopy").stdin(Stdio::piped()).spawn() {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(url.as_bytes());
            }
            let _ = child.wait();
        }
    }
}

pub fn sec_open_devtools_internal(app: &AppHandle, win_label: &str) {
    if let Some(content) = app.get_webview(&format!("{win_label}-content")) {
        open_webview_devtools(&content);
    }
}

pub fn sec_close_window_internal(app: &AppHandle, win_label: &str) {
    if let Some(win) = app.get_window(win_label) {
        let _ = win.close();
    }
}

pub fn sec_move_to_main_internal(app: &AppHandle, win_label: &str) -> Result<(), String> {
    let url = sec_get_state_internal(app, win_label).url;
    let opt_url = if url.is_empty() { None } else { Some(url) };
    create_tab_internal(app, opt_url, true)?;
    if let Some(main_win) = app.get_window(MAIN_WINDOW_LABEL) {
        let _ = main_win.set_focus();
    }
    sec_close_window_internal(app, win_label);
    Ok(())
}

/// Opens a secondary native browser window (`⌘N` or Pop Tab Out) with its own lightweight
/// interactive toolbar (`secondary.html`) and content WKWebView sharing the persistent
/// WKWebsiteDataStore and native AdBlock content rules.
pub fn open_secondary_window_internal(app: &AppHandle, raw_url: Option<String>) -> Result<String, String> {
    let state = app.state::<BrowserState>();
    let (
        label,
        target_url,
        adblock_on,
        yt_adblock_on,
        video_mem_saver,
        video_max_quality,
        video_block_60fps,
        auto_reject_cookies,
        keyboard_hints_on,
    ) = {
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
        let n = g.next_auth_win_num;
        g.next_auth_win_num += 1;
        let engine = g.settings.search_engine.clone();
        let url_str = raw_url
            .map(|u| normalize_input_to_url(&u, &engine))
            .filter(|u| u != NEWTAB_URL)
            .unwrap_or_else(|| match engine.as_str() {
                "duckduckgo" => "https://duckduckgo.com".to_string(),
                "bing" => "https://www.bing.com".to_string(),
                "brave" => "https://search.brave.com".to_string(),
                _ => "https://www.google.com".to_string(),
            });
        (
            format!("win-{n}"),
            url_str,
            g.settings.adblock_enabled,
            g.settings.youtube_adblock_enabled,
            g.settings.video_memory_saver,
            g.settings.video_max_quality.clone(),
            g.settings.video_block_60fps,
            g.settings.auto_reject_cookies,
            g.settings.keyboard_hints_enabled,
        )
    };

    let parsed = Url::parse(&target_url).map_err(|e| format!("Invalid URL: {e}"))?;
    let title = title_from_url(&target_url);
    let init_w = 1100.0;
    let init_h = 760.0;

    let window = tauri::window::WindowBuilder::new(app, &label)
        .title(&format!("{title} — Work Browser"))
        .inner_size(init_w, init_h)
        .min_inner_size(520.0, 380.0)
        .center()
        .build()
        .map_err(|e| format!("Failed to open window: {e}"))?;

    {
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
        g.secondary_windows.insert(
            label.clone(),
            SecondaryWindowState {
                url: target_url.clone(),
                title: title.clone(),
                loading: true,
            },
        );
    }

    let chrome_label = format!("{label}-chrome");
    let chrome_builder = WebviewBuilder::new(
        &chrome_label,
        WebviewUrl::App(format!("secondary.html?win={label}").into()),
    );
    window
        .add_child(
            chrome_builder,
            LogicalPosition::new(0.0, 0.0),
            LogicalSize::new(init_w, SECONDARY_CHROME_HEIGHT),
        )
        .map_err(|e| format!("Failed to create secondary toolbar: {e}"))?;

    let content_label = format!("{label}-content");
    let app_nav = app.clone();
    let label_nav = label.clone();
    let app_load = app.clone();
    let label_load = label.clone();
    let app_title = app.clone();
    let label_title = label.clone();

    let mut content_builder = WebviewBuilder::new(&content_label, WebviewUrl::External(parsed))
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

    if !keyboard_hints_on {
        content_builder = content_builder.initialization_script(link_hints_config_js(false));
    }
    if yt_adblock_on {
        content_builder = content_builder.initialization_script(YOUTUBE_ADBLOCK_JS);
    }
    if auto_reject_cookies {
        content_builder = content_builder.initialization_script(COOKIE_AUTO_REJECT_JS);
    }

    content_builder = content_builder
        .on_navigation(move |nav_url| {
            let scheme = nav_url.scheme();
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
            if scheme == "http" || scheme == "https" {
                let st = app_nav.state::<BrowserState>();
                let snap = {
                    let mut g = crate::sync_util::lock_or_recover(&st.inner);
                    if let Some(entry) = g.secondary_windows.get_mut(&label_nav) {
                        entry.url = nav_url.to_string();
                        entry.loading = true;
                        Some(entry.clone())
                    } else {
                        None
                    }
                };
                if let Some(s) = snap {
                    emit_secondary_nav_update(&app_nav, &label_nav, &s);
                }
                return true;
            }
            scheme == "about" || scheme == "blob" || scheme == "data"
        })
        .on_page_load(move |_wv, payload| {
            let url_str = payload.url().to_string();
            let is_loading = matches!(payload.event(), tauri::webview::PageLoadEvent::Started);
            let st = app_load.state::<BrowserState>();
            let snap = {
                let mut g = crate::sync_util::lock_or_recover(&st.inner);
                if let Some(entry) = g.secondary_windows.get_mut(&label_load) {
                    if url_str.starts_with("http://") || url_str.starts_with("https://") {
                        entry.url = url_str;
                    }
                    entry.loading = is_loading;
                    Some(entry.clone())
                } else {
                    None
                }
            };
            if let Some(s) = snap {
                emit_secondary_nav_update(&app_load, &label_load, &s);
            }
        })
        .on_document_title_changed(move |_wv, doc_title| {
            let clean = doc_title.trim();
            if clean.is_empty() {
                return;
            }
            let st = app_title.state::<BrowserState>();
            let snap = {
                let mut g = crate::sync_util::lock_or_recover(&st.inner);
                if let Some(entry) = g.secondary_windows.get_mut(&label_title) {
                    entry.title = clean.to_string();
                    Some(entry.clone())
                } else {
                    None
                }
            };
            if let Some(win) = app_title.get_window(&label_title) {
                let _ = win.set_title(&format!("{clean} — Work Browser"));
            }
            if let Some(s) = snap {
                emit_secondary_nav_update(&app_title, &label_title, &s);
            }
        });

    let content_wv = window
        .add_child(
            content_builder,
            LogicalPosition::new(0.0, SECONDARY_CHROME_HEIGHT),
            LogicalSize::new(init_w, (init_h - SECONDARY_CHROME_HEIGHT).max(1.0)),
        )
        .map_err(|e| format!("Failed to create secondary content view: {e}"))?;

    harden_external_tab_webview(&content_wv);
    apply_content_blockers(&content_wv, adblock_on, yt_adblock_on);

    let app_resize = app.clone();
    let label_resize = label.clone();
    window.on_window_event(move |event| match event {
        WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
            sync_secondary_window_layout(&app_resize, &label_resize);
        }
        WindowEvent::Destroyed => {
            let st = app_resize.state::<BrowserState>();
            let mut g = crate::sync_util::lock_or_recover(&st.inner);
            g.secondary_windows.remove(&label_resize);
        }
        _ => {}
    });

    Ok(label)
}

/// Pops an existing tab out into its own secondary native window and closes it from the main window.
pub fn pop_tab_to_window_internal(app: &AppHandle, tab_id: &str) -> Result<(), String> {
    let url = {
        let state = app.state::<BrowserState>();
        let g = crate::sync_util::lock_or_recover(&state.inner);
        g.tabs
            .iter()
            .find(|t| t.id == tab_id)
            .map(|t| t.url.clone())
    };
    let Some(u) = url else {
        return Err("Tab not found".to_string());
    };
    open_secondary_window_internal(app, if u == NEWTAB_URL { None } else { Some(u) })?;
    close_tab_internal(app, tab_id)
}

