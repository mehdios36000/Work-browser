use super::*;

pub fn switch_workspace_internal(app: &AppHandle, workspace_id: &str) -> Result<(), String> {
    let state = app.state::<BrowserState>();
    let now = now_ms();

    let (slept_ids, wake_target) = {
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
        if g.active_workspace_id == workspace_id {
            return Ok(());
        }
        if !g.workspaces.iter().any(|w| w.id == workspace_id) {
            return Err(format!("Workspace not found: {workspace_id}"));
        }

        // Remember active tab in old workspace
        let old_ws_id = g.active_workspace_id.clone();
        let old_active = g.active_tab_id.clone();
        if let Some(old_ws) = g.workspaces.iter_mut().find(|w| w.id == old_ws_id) {
            old_ws.active_tab_id = old_active;
        }

        // Clear transient split & find bar when changing spaces
        g.split_tab_id = None;
        g.find_bar_open = false;
        g.omnibox_suggestions_open = false;

        // Sleep all eligible awake tabs in the old workspace to free RAM immediately
        let mut victims: Vec<String> = Vec::new();
        for tab in &mut g.tabs {
            if tab.workspace_id == old_ws_id
                && tab.status == TabStatus::Awake
                && tab.url != NEWTAB_URL
                && !tab.pinned
                && !(tab.playing_audio && !tab.muted)
            {
                tab.status = TabStatus::Sleeping;
                tab.loading = false;
                tab.playing_audio = false;
                victims.push(tab.id.clone());
            }
        }
        g.total_slept_count += victims.len() as u64;

        g.active_workspace_id = workspace_id.to_string();

        // Ensure target workspace has at least one tab
        if !g.tabs.iter().any(|t| t.workspace_id == workspace_id) {
            let new_id = format!("tab-{}", g.next_tab_num);
            g.next_tab_num += 1;
            g.tabs.push(TabInfo {
                id: new_id.clone(),
                url: NEWTAB_URL.to_string(),
                title: "New Tab".to_string(),
                status: TabStatus::Awake,
                pinned: false,
                loading: false,
                playing_audio: false,
                muted: false,
                workspace_id: workspace_id.to_string(),
                zoom: 1.0,
                private: false,
                reader_mode: false,
                yt_lite_mode: false,
                playback_rate: 1.0,
                keep_awake: false,
                scroll_y: 0.0,
                has_dirty_form: false,
                last_active_ms: now,
            });
            if let Some(ws) = g.workspaces.iter_mut().find(|w| w.id == workspace_id) {
                ws.active_tab_id = Some(new_id.clone());
            }
            g.active_tab_id = Some(new_id);
            g.overlay_open = false;
            g.overlay_panel = "none".to_string();
            (victims, None)
        } else {
            let preferred = g
                .workspaces
                .iter()
                .find(|w| w.id == workspace_id)
                .and_then(|w| w.active_tab_id.clone())
                .filter(|aid| {
                    g.tabs
                        .iter()
                        .any(|t| &t.id == aid && t.workspace_id == workspace_id)
                })
                .or_else(|| {
                    g.tabs
                        .iter()
                        .find(|t| t.workspace_id == workspace_id)
                        .map(|t| t.id.clone())
                });

            let mut wake: Option<(String, String)> = None;
            if let Some(ref tid) = preferred {
                if let Some(tab) = g.tabs.iter_mut().find(|t| &t.id == tid) {
                    tab.last_active_ms = now;
                    if tab.url != NEWTAB_URL {
                        tab.status = TabStatus::Awake;
                        wake = Some((tab.id.clone(), tab.url.clone()));
                    }
                }
            }
            g.active_tab_id = preferred.clone();
            if let Some(ws) = g.workspaces.iter_mut().find(|w| w.id == workspace_id) {
                ws.active_tab_id = preferred;
            }
            g.overlay_open = false;
            g.overlay_panel = "none".to_string();
            (victims, wake)
        }
    };

    for id in &slept_ids {
        destroy_tab_webview_saving_state(app, id, true);
    }

    if let Some((wake_id, wake_url)) = wake_target {
        ensure_tab_webview(app, &wake_id, &wake_url)?;
        enforce_awake_cap(app);
    }

    sync_layout(app);
    state.persist(app);
    state.emit_state(app);
    Ok(())
}

pub fn create_workspace_internal(
    app: &AppHandle,
    name: String,
    color: Option<String>,
) -> Result<String, String> {
    let clean_name = name.trim();
    if clean_name.is_empty() {
        return Err("Workspace name cannot be empty.".to_string());
    }
    let palette = ["#38bdf8", "#a78bfa", "#34d399", "#fbbf24", "#f472b6", "#fb923c"];
    let state = app.state::<BrowserState>();
    let ws_id = {
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
        let num = g.next_workspace_num;
        g.next_workspace_num += 1;
        let id = format!("ws-{num}");
        let chosen_color = color
            .filter(|c| !c.trim().is_empty())
            .unwrap_or_else(|| palette[(num as usize) % palette.len()].to_string());
        g.workspaces.push(Workspace {
            id: id.clone(),
            name: clean_name.to_string(),
            color: chosen_color,
            active_tab_id: None,
            isolated_profile: true,
        });
        id
    };
    switch_workspace_internal(app, &ws_id)?;
    Ok(ws_id)
}

pub fn rename_workspace_internal(
    app: &AppHandle,
    workspace_id: &str,
    name: String,
) -> Result<(), String> {
    let clean = name.trim();
    if clean.is_empty() {
        return Err("Workspace name cannot be empty.".to_string());
    }
    let state = app.state::<BrowserState>();
    {
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
        let Some(ws) = g.workspaces.iter_mut().find(|w| w.id == workspace_id) else {
            return Err("Workspace not found.".to_string());
        };
        ws.name = clean.to_string();
    }
    state.persist(app);
    state.emit_state(app);
    Ok(())
}

pub fn delete_workspace_internal(app: &AppHandle, workspace_id: &str) -> Result<(), String> {
    let state = app.state::<BrowserState>();
    let fallback_ws = {
        let g = crate::sync_util::lock_or_recover(&state.inner);
        if g.workspaces.len() <= 1 {
            return Err("Cannot delete the last workspace.".to_string());
        }
        g.workspaces
            .iter()
            .find(|w| w.id != workspace_id)
            .map(|w| w.id.clone())
            .ok_or_else(|| "No fallback workspace".to_string())?
    };

    let was_active = {
        let g = crate::sync_util::lock_or_recover(&state.inner);
        g.active_workspace_id == workspace_id
    };
    if was_active {
        switch_workspace_internal(app, &fallback_ws)?;
    }

    let slept_ids: Vec<String> = {
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
        let active_id = g.active_tab_id.clone();
        let mut victims = Vec::new();
        for tab in &mut g.tabs {
            if tab.workspace_id == workspace_id {
                tab.workspace_id = fallback_ws.clone();
                if tab.status == TabStatus::Awake
                    && tab.url != NEWTAB_URL
                    && active_id.as_deref() != Some(tab.id.as_str())
                {
                    tab.status = TabStatus::Sleeping;
                    tab.loading = false;
                    tab.playing_audio = false;
                    victims.push(tab.id.clone());
                }
            }
        }
        g.workspaces.retain(|w| w.id != workspace_id);
        victims
    };

    for id in &slept_ids {
        destroy_tab_webview_saving_state(app, id, true);
    }
    sync_layout(app);
    state.persist(app);
    state.emit_state(app);
    Ok(())
}

pub fn move_tab_to_workspace_internal(
    app: &AppHandle,
    tab_id: &str,
    target_workspace_id: &str,
) -> Result<(), String> {
    let state = app.state::<BrowserState>();
    let now = now_ms();
    let (sleep_moved, next_wake) = {
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
        if !g.workspaces.iter().any(|w| w.id == target_workspace_id) {
            return Err("Target workspace not found.".to_string());
        }
        let active_ws = g.active_workspace_id.clone();
        let mut should_sleep_moved = false;
        let Some(tab) = g.tabs.iter_mut().find(|t| t.id == tab_id) else {
            return Err("Tab not found.".to_string());
        };
        if tab.workspace_id == target_workspace_id {
            return Ok(());
        }
        tab.workspace_id = target_workspace_id.to_string();
        if target_workspace_id != active_ws
            && tab.status == TabStatus::Awake
            && tab.url != NEWTAB_URL
            && !tab.pinned
            && !(tab.playing_audio && !tab.muted)
        {
            tab.status = TabStatus::Sleeping;
            tab.loading = false;
            tab.playing_audio = false;
            should_sleep_moved = true;
            g.total_slept_count += 1;
        }

        if g.split_tab_id.as_deref() == Some(tab_id) && target_workspace_id != active_ws {
            g.split_tab_id = None;
        }

        let mut wake: Option<(String, String)> = None;
        if g.active_tab_id.as_deref() == Some(tab_id) && target_workspace_id != active_ws {
            if let Some(next) = g.tabs.iter_mut().find(|t| t.workspace_id == active_ws) {
                next.last_active_ms = now;
                let nid = next.id.clone();
                if next.url != NEWTAB_URL {
                    next.status = TabStatus::Awake;
                    wake = Some((nid.clone(), next.url.clone()));
                }
                g.active_tab_id = Some(nid.clone());
                if let Some(ws) = g.workspaces.iter_mut().find(|w| w.id == active_ws) {
                    ws.active_tab_id = Some(nid);
                }
            } else {
                let new_id = format!("tab-{}", g.next_tab_num);
                g.next_tab_num += 1;
                g.tabs.push(TabInfo {
                    id: new_id.clone(),
                    url: NEWTAB_URL.to_string(),
                    title: "New Tab".to_string(),
                    status: TabStatus::Awake,
                    pinned: false,
                    loading: false,
                    playing_audio: false,
                    muted: false,
                    workspace_id: active_ws.clone(),
                    zoom: 1.0,
                    private: false,
                    reader_mode: false,
                yt_lite_mode: false,
                    playback_rate: 1.0,
                    keep_awake: false,
                    scroll_y: 0.0,
                    has_dirty_form: false,
                    last_active_ms: now,
                });
                g.active_tab_id = Some(new_id.clone());
                if let Some(ws) = g.workspaces.iter_mut().find(|w| w.id == active_ws) {
                    ws.active_tab_id = Some(new_id);
                }
            }
        }

        (should_sleep_moved, wake)
    };

    if sleep_moved {
        destroy_tab_webview_saving_state(app, tab_id, true);
    }
    if let Some((wid, wurl)) = next_wake {
        ensure_tab_webview(app, &wid, &wurl)?;
        enforce_awake_cap(app);
    }

    sync_layout(app);
    state.persist(app);
    state.emit_state(app);
    Ok(())
}

pub fn cycle_workspace_internal(app: &AppHandle, delta: isize) {
    let state = app.state::<BrowserState>();
    let target = {
        let g = crate::sync_util::lock_or_recover(&state.inner);
        if g.workspaces.len() <= 1 {
            return;
        }
        let cur = g
            .workspaces
            .iter()
            .position(|w| w.id == g.active_workspace_id)
            .unwrap_or(0) as isize;
        let len = g.workspaces.len() as isize;
        let next = ((cur + delta) % len + len) % len;
        g.workspaces[next as usize].id.clone()
    };
    let _ = switch_workspace_internal(app, &target);
}

// ─── Split View (2 WebViews Side-by-Side) ───


pub fn toggle_workspace_isolated_internal(app: &AppHandle, workspace_id: &str) {
    if workspace_id == DEFAULT_WORKSPACE_ID {
        emit_toast(app, "Default Work space always uses the main profile");
        return;
    }
    let state = app.state::<BrowserState>();
    let next = {
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
        if let Some(ws) = g.workspaces.iter_mut().find(|w| w.id == workspace_id) {
            ws.isolated_profile = !ws.isolated_profile;
            Some((ws.name.clone(), ws.isolated_profile))
        } else {
            None
        }
    };
    if let Some((name, iso)) = next {
        state.persist(app);
        state.emit_state(app);
        emit_toast(
            app,
            &format!(
                "{name}: {} (applies to newly woken tabs)",
                if iso {
                    "Isolated profile ON"
                } else {
                    "Shared profile"
                }
            ),
        );
    }
}

