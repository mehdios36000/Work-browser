use super::*;

pub(crate) fn window_logical_size(app: &AppHandle) -> Option<(f64, f64)> {
    let window = app.get_window(MAIN_WINDOW_LABEL)?;
    let size = window.inner_size().ok()?;
    let scale = window.scale_factor().unwrap_or(1.0);
    let logical: LogicalSize<f64> = size.to_logical(scale);
    Some((logical.width.max(320.0), logical.height.max(200.0)))
}

pub(crate) fn compute_bitwarden_drawer_geometry(window_w: f64, wide: bool) -> (f64, f64) {
    let drawer_w = if wide {
        (window_w * 0.72)
            .clamp(720.0, 960.0)
            .min((window_w - 180.0).max(400.0))
    } else {
        (window_w * 0.45)
            .clamp(460.0, 620.0)
            .min((window_w - 280.0).max(340.0))
    };
    // Give Bitwarden Web Vault a guaranteed >= 760px CSS viewport so its sidebar & table never clip
    let page_zoom = (drawer_w / 760.0).clamp(0.72, 1.0);
    (drawer_w, page_zoom)
}


pub(crate) fn compute_peek_geometry(w: f64, h: f64, top_h: f64) -> (f64, f64, f64, f64) {
    let card_w = (w * 0.80)
        .clamp(520.0, 1040.0)
        .min((w - 48.0).max(320.0));
    let card_x = ((w - card_w) / 2.0).max(16.0);
    let card_header_h = 44.0;
    let body_y = top_h + 24.0 + card_header_h;
    let body_h = (h - body_y - 28.0).max(200.0);
    (card_x, body_y, card_w, body_h)
}

/// Synchronizes bounds and visibility of the chrome webview, optional Bitwarden drawer,
/// optional Hover Peek popover, optional Split View secondary pane, and all child tab webviews.
pub fn sync_layout(app: &AppHandle) {
    let Some((w, h)) = window_logical_size(app) else {
        return;
    };
    let state = app.state::<BrowserState>();
    let (
        overlay_open,
        peek_open,
        bitwarden_drawer_open,
        bitwarden_drawer_wide,
        find_bar_open,
        omnibox_suggestions_open,
        chrome_menu_open,
        show_bookmarks_bar,
        video_memory_saver,
        active_web_tab_id,
        split_tab_id,
        split_web_tab_id,
        split_ratio,
        all_tabs,
    ) = {
        let g = crate::sync_util::lock_or_recover(&state.inner);
        let active_web = g.active_tab_id.as_ref().and_then(|aid| {
            g.tabs.iter().find(|t| &t.id == aid).and_then(|t| {
                if t.status == TabStatus::Awake && t.url != NEWTAB_URL {
                    Some(t.id.clone())
                } else {
                    None
                }
            })
        });
        let valid_split = g.split_tab_id.as_ref().and_then(|sid| {
            if g.active_tab_id.as_deref() == Some(sid.as_str()) {
                return None;
            }
            g.tabs
                .iter()
                .find(|t| &t.id == sid && t.workspace_id == g.active_workspace_id)
                .map(|t| t.id.clone())
        });
        let split_web = valid_split.as_ref().and_then(|sid| {
            g.tabs.iter().find(|t| &t.id == sid).and_then(|t| {
                if t.status == TabStatus::Awake && t.url != NEWTAB_URL {
                    Some(t.id.clone())
                } else {
                    None
                }
            })
        });
        let tabs_info: Vec<(String, bool)> = g
            .tabs
            .iter()
            .map(|t| (t.id.clone(), !(t.playing_audio && !t.muted)))
            .collect();
        (
            g.overlay_open,
            g.peek_url.is_some(),
            g.bitwarden_drawer_open,
            g.bitwarden_drawer_wide,
            g.find_bar_open,
            g.omnibox_suggestions_open,
            g.chrome_menu_open,
            g.settings.show_bookmarks_bar,
            g.settings.video_memory_saver,
            active_web,
            valid_split,
            split_web,
            g.split_ratio.clamp(0.25, 0.75),
            tabs_info,
        )
    };

    let show_peek = !overlay_open && peek_open;
    let has_split = !overlay_open && !show_peek && split_tab_id.is_some();
    let show_content =
        !overlay_open && !show_peek && (active_web_tab_id.is_some() || split_web_tab_id.is_some());
    let show_drawer = !overlay_open && !show_peek && bitwarden_drawer_open;
    let (drawer_w, drawer_zoom) = if show_drawer {
        compute_bitwarden_drawer_geometry(w, bitwarden_drawer_wide)
    } else {
        (0.0, 1.0)
    };

    let extra_top = (if find_bar_open && !overlay_open && !show_peek {
        SUBBAR_HEIGHT
    } else {
        0.0
    }) + (if omnibox_suggestions_open && !overlay_open {
        SUBBAR_HEIGHT
    } else {
        0.0
    }) + (if show_bookmarks_bar && !overlay_open && !show_peek {
        BOOKMARKS_BAR_HEIGHT
    } else {
        0.0
    });
    let top_h = CHROME_HEIGHT + extra_top;
    let content_w = (w - drawer_w).max(180.0);
    let content_h = (h - top_h).max(1.0);

    if let Some(chrome) = app.get_webview(CHROME_WEBVIEW_LABEL) {
        // Keep chrome full-height when showing NewTab/Overlay, Hover Peek backdrop, Context Menu, or Split View
        let target_h = if show_content && !has_split && !chrome_menu_open { top_h } else { h };
        let _ = chrome.set_position(LogicalPosition::new(0.0, 0.0));
        let _ = chrome.set_size(LogicalSize::new(w, target_h));
    }

    let left_w = if has_split {
        let max_left = (content_w - 200.0 - SPLIT_DIVIDER_W).max(200.0);
        (content_w * split_ratio - SPLIT_DIVIDER_W / 2.0).clamp(200.0, max_left)
    } else {
        content_w
    };
    let right_x = left_w + SPLIT_DIVIDER_W;
    let right_w = (content_w - right_x).max(160.0);

    for (tab_id, can_suspend_media) in all_tabs {
        if let Some(wv) = app.get_webview(&tab_id) {
            if !overlay_open && !show_peek && active_web_tab_id.as_deref() == Some(tab_id.as_str()) {
                let _ = wv.set_position(LogicalPosition::new(0.0, top_h));
                let _ = wv.set_size(LogicalSize::new(left_w, content_h));
                let _ = wv.show();
                set_webview_media_suspended(&wv, false);
            } else if has_split && split_web_tab_id.as_deref() == Some(tab_id.as_str()) {
                let _ = wv.set_position(LogicalPosition::new(right_x, top_h));
                let _ = wv.set_size(LogicalSize::new(right_w, content_h));
                let _ = wv.show();
                set_webview_media_suspended(&wv, false);
            } else {
                let _ = wv.hide();
                if video_memory_saver && can_suspend_media {
                    set_webview_media_suspended(&wv, true);
                }
            }
        }
    }

    if let Some(bw_wv) = app.get_webview(BITWARDEN_WEBVIEW_LABEL) {
        if show_drawer {
            let _ = bw_wv.set_position(LogicalPosition::new(content_w, top_h));
            let _ = bw_wv.set_size(LogicalSize::new(drawer_w, content_h));
            set_webview_page_zoom(&bw_wv, drawer_zoom);
            let _ = bw_wv.show();
        } else {
            let _ = bw_wv.hide();
        }
    }

    if let Some(peek_wv) = app.get_webview(PEEK_WEBVIEW_LABEL) {
        if show_peek {
            let (px, py, pw, ph) = compute_peek_geometry(w, h, top_h);
            let _ = peek_wv.set_position(LogicalPosition::new(px, py));
            let _ = peek_wv.set_size(LogicalSize::new(pw, ph));
            let _ = peek_wv.show();
        } else {
            let _ = peek_wv.hide();
        }
    }
}

/// Creates a child WKWebView for a tab if it does not already exist.

pub fn set_overlay_panel_internal(app: &AppHandle, panel: &str) {
    let normalized = match panel {
        "settings" => "settings",
        "bitwarden" => "bitwarden",
        "palette" => "palette",
        "stats" => "stats",
        _ => "none",
    };
    let state = app.state::<BrowserState>();
    {
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
        g.overlay_panel = normalized.to_string();
        g.overlay_open = normalized != "none";
        if g.overlay_open {
            // Only hide the Bitwarden Web Vault drawer (never destroy it so login persists!)
            g.bitwarden_drawer_open = false;
            g.omnibox_suggestions_open = false;
        }
    }
    sync_layout(app);
    state.emit_state(app);
}

pub fn set_omnibox_suggestions_open_internal(app: &AppHandle, open: bool) {
    let state = app.state::<BrowserState>();
    let changed = {
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
        if g.omnibox_suggestions_open != open {
            g.omnibox_suggestions_open = open;
            true
        } else {
            false
        }
    };
    if changed {
        sync_layout(app);
    }
}

/// Reopens the most recently closed tab (preferring the active workspace, falling back to any space).

pub fn set_chrome_menu_open_internal(app: &AppHandle, open: bool) {
    let state = app.state::<BrowserState>();
    let changed = {
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
        if g.chrome_menu_open != open {
            g.chrome_menu_open = open;
            true
        } else {
            false
        }
    };
    if changed {
        sync_layout(app);
    }
}

