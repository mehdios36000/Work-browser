use super::*;

pub fn set_split_tab_internal(app: &AppHandle, tab_id: Option<String>) -> Result<(), String> {
    let state = app.state::<BrowserState>();
    let now = now_ms();

    let Some(tid) = tab_id else {
        {
            let mut g = crate::sync_util::lock_or_recover(&state.inner);
            g.split_tab_id = None;
        }
        sync_layout(app);
        state.emit_state(app);
        return Ok(());
    };

    let wake_url: Option<String> = {
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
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
        let g = crate::sync_util::lock_or_recover(&state.inner);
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
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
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
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
        g.split_ratio = clamped;
    }
    sync_layout(app);
}

// ─── Page Zoom (⌘+, ⌘-, ⌘0) ───


pub fn open_peek_internal(app: &AppHandle, raw_url: String) -> Result<(), String> {
    let state = app.state::<BrowserState>();
    let (final_url, adblock_on, yt_adblock_on, auto_reject, keyboard_hints_on) = {
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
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
            g.settings.keyboard_hints_enabled,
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
            .initialization_script(CLEAN_WEBVIEW_ENV_JS)
            .initialization_script(LINK_HINTS_JS);
        if !keyboard_hints_on {
            builder = builder.initialization_script(link_hints_config_js(false));
        }
        if auto_reject {
            builder = builder.initialization_script(COOKIE_AUTO_REJECT_JS);
        }
        builder = builder
            .on_navigation(move |nav_url| {
                let s = nav_url.scheme();
                if s == "http" || s == "https" {
                    let st = app_nav.state::<BrowserState>();
                    {
                        let mut g = crate::sync_util::lock_or_recover(&st.inner);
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
                        let mut g = crate::sync_util::lock_or_recover(&st.inner);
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
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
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
        let g = crate::sync_util::lock_or_recover(&state.inner);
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

