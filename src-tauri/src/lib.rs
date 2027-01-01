mod adblock;
mod bitwarden;
mod bookmarks;
mod chrome_import;
mod focus;
mod hints;
mod history;
mod memory;
mod persistence;
mod popup_guard;
mod privacy;
mod sponsorblock;
mod sync_util;
mod tabs;
mod updater;
mod userscripts;

use crate::adblock::{init_content_blockers, refresh_google_session_status};
use crate::bitwarden::{
    build_autofill_js, clear_touch_id_session, copy_field_to_clipboard, fetch_credentials,
    get_status, list_login_items, lock_vault, login_vault, save_session_for_touch_id, sync_vault,
    unlock_vault, unlock_with_touch_id, BitwardenState, BwLoginItem, BwStatus,
};
use crate::bookmarks::{BookmarkItem, BookmarkState};
use crate::chrome_import::{
    import_chrome_profile as import_chrome_profile_impl,
    list_chrome_profiles as list_chrome_profiles_impl, ChromeImportOptions, ChromeImportSummary,
    ChromeProfileInfo,
};
use crate::history::{HistoryEntry, HistoryState};
use crate::persistence::{BrowserSettings, TabStatus};
use crate::sponsorblock::SponsorBlockCache;
use crate::tabs::{
    add_quick_link_internal, adjust_playback_rate_internal, adjust_zoom_internal, background_tick,
    clear_sleeping_snapshots_internal, close_other_tabs_internal, close_peek_internal,
    close_tab_internal, close_tabs_to_right_internal, collect_nerd_stats_internal,
    copy_active_url_internal, create_tab_internal,
    create_tab_with_options_internal, create_workspace_internal, cycle_tab_internal,
    cycle_workspace_internal, delete_workspace_internal, dismiss_download_internal,
    dismiss_focus_notice_internal, duplicate_tab_internal, emit_toast, ensure_tab_webview,
    eval_on_active_tab, find_in_page_internal, focused_secondary_window_label,
    media_control_tab_internal, move_tab_to_workspace_internal, nav_action_internal,
    navigate_active_internal, now_ms, open_devtools_active_internal, open_download_internal,
    open_google_account_internal, open_nerd_stats_window_internal, open_peek_internal,
    open_secondary_window_internal,
    pop_tab_to_window_internal, promote_peek_internal, remove_quick_link_internal,
    rename_workspace_internal, reopen_closed_tab_internal, reorder_tab_internal,
    reveal_download_internal, sec_close_window_internal, sec_copy_url_internal,
    sec_get_state_internal, sec_move_to_main_internal, sec_nav_action_internal,
    sec_navigate_internal, sec_open_devtools_internal, sec_toggle_hints_internal,
    set_bitwarden_drawer_internal, set_chrome_menu_open_internal,
    set_find_bar_open_internal, set_omnibox_suggestions_open_internal, set_overlay_panel_internal,
    set_split_ratio_internal, set_split_tab_internal, sleep_all_inactive_internal,
    sleep_bitwarden_drawer_internal, sleep_tab_internal, start_focus_session_internal,
    stop_focus_session_internal, swap_split_panes_internal, switch_mru_tab_internal,
    switch_tab_by_index_internal, switch_tab_internal, switch_workspace_internal, sync_layout,
    toggle_adblock_site_internal, toggle_bitwarden_drawer_wide_internal,
    toggle_bookmark_active_internal,
    toggle_bookmarks_bar_internal, toggle_dark_mode_site_internal, toggle_keep_awake_tab_internal,
    toggle_link_hints_internal,
    toggle_mute_tab_internal, toggle_pin_internal, toggle_pip_internal, toggle_reader_mode_internal,
    toggle_split_view_internal, toggle_workspace_isolated_internal, toggle_youtube_lite_internal,
    update_settings_internal,
    BrowserSnapshot, BrowserState, SecondaryWindowState, CHROME_HEIGHT, CHROME_WEBVIEW_LABEL,
    MAIN_WINDOW_LABEL, NEWTAB_URL, STATS_WINDOW_LABEL,
};
use crate::userscripts::{userscripts_dir, UserSnippet, UserscriptState};
use std::time::Duration;
use tauri::menu::{MenuBuilder, MenuItemBuilder, PredefinedMenuItem, SubmenuBuilder};
use tauri::window::WindowBuilder;
use tauri::{
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, WebviewBuilder, WebviewUrl,
    WindowEvent,
};

#[tauri::command]
fn get_browser_state(state: tauri::State<'_, BrowserState>) -> BrowserSnapshot {
    state.snapshot()
}

#[tauri::command]
fn create_tab(
    app: AppHandle,
    url: Option<String>,
    activate: Option<bool>,
) -> Result<String, String> {
    create_tab_internal(&app, url, activate.unwrap_or(true))
}

#[tauri::command]
fn switch_tab(app: AppHandle, tab_id: String) -> Result<(), String> {
    switch_tab_internal(&app, &tab_id)
}

#[tauri::command]
fn close_tab(app: AppHandle, tab_id: String) -> Result<(), String> {
    close_tab_internal(&app, &tab_id)
}

#[tauri::command]
fn navigate_active(app: AppHandle, input: String) -> Result<(), String> {
    navigate_active_internal(&app, &input)
}

#[tauri::command]
fn sleep_tab(app: AppHandle, tab_id: String) {
    sleep_tab_internal(&app, &tab_id);
}

#[tauri::command]
fn wake_tab(app: AppHandle, tab_id: String) -> Result<(), String> {
    switch_tab_internal(&app, &tab_id)
}

#[tauri::command]
fn sleep_all_inactive(app: AppHandle) -> usize {
    sleep_all_inactive_internal(&app)
}

#[tauri::command]
fn toggle_pin_tab(app: AppHandle, tab_id: String) {
    toggle_pin_internal(&app, &tab_id);
}

#[tauri::command]
fn nav_action(app: AppHandle, action: String) {
    nav_action_internal(&app, &action);
}

#[tauri::command]
fn set_overlay_open(app: AppHandle, open: bool) {
    set_overlay_panel_internal(&app, if open { "settings" } else { "none" });
}

#[tauri::command]
fn set_overlay_panel(app: AppHandle, panel: String) {
    set_overlay_panel_internal(&app, &panel);
}

#[tauri::command]
fn set_bitwarden_drawer(app: AppHandle, open: bool) -> Result<(), String> {
    set_bitwarden_drawer_internal(&app, open)
}

#[tauri::command]
fn toggle_bitwarden_drawer_wide(app: AppHandle) {
    toggle_bitwarden_drawer_wide_internal(&app);
}

#[tauri::command]
fn sleep_bitwarden_drawer(app: AppHandle) {
    sleep_bitwarden_drawer_internal(&app);
}

#[tauri::command]
fn toggle_pip(app: AppHandle) {
    toggle_pip_internal(&app);
}

#[tauri::command]
fn toggle_mute_tab(app: AppHandle, tab_id: String) {
    toggle_mute_tab_internal(&app, &tab_id);
}

#[tauri::command]
fn open_google_account(app: AppHandle) -> Result<(), String> {
    open_google_account_internal(&app)
}

#[tauri::command]
async fn bw_get_status(bw_state: tauri::State<'_, BitwardenState>) -> Result<BwStatus, String> {
    let st = bw_state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || get_status(&st))
        .await
        .map_err(|e| format!("Task failed: {e}"))
}

#[tauri::command]
async fn bw_unlock(
    bw_state: tauri::State<'_, BitwardenState>,
    master_password: String,
) -> Result<BwStatus, String> {
    let st = bw_state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || unlock_vault(&st, &master_password))
        .await
        .map_err(|e| format!("Task failed: {e}"))?
}

#[tauri::command]
async fn bw_login(
    bw_state: tauri::State<'_, BitwardenState>,
    email: String,
    master_password: String,
    two_factor_code: Option<String>,
    server_url: Option<String>,
) -> Result<BwStatus, String> {
    let st = bw_state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        login_vault(
            &st,
            &email,
            &master_password,
            two_factor_code.as_deref(),
            server_url.as_deref(),
        )
    })
    .await
    .map_err(|e| format!("Task failed: {e}"))?
}

#[tauri::command]
async fn bw_lock(bw_state: tauri::State<'_, BitwardenState>) -> Result<BwStatus, String> {
    let st = bw_state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || lock_vault(&st))
        .await
        .map_err(|e| format!("Task failed: {e}"))
}

#[tauri::command]
async fn bw_sync(bw_state: tauri::State<'_, BitwardenState>) -> Result<(), String> {
    let st = bw_state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || sync_vault(&st))
        .await
        .map_err(|e| format!("Task failed: {e}"))?
}

#[tauri::command]
async fn bw_list_items(
    bw_state: tauri::State<'_, BitwardenState>,
    url: Option<String>,
    search: Option<String>,
) -> Result<Vec<BwLoginItem>, String> {
    let st = bw_state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        list_login_items(&st, url.as_deref(), search.as_deref())
    })
    .await
    .map_err(|e| format!("Task failed: {e}"))?
}

#[tauri::command]
async fn bw_autofill_active_tab(
    app: AppHandle,
    bw_state: tauri::State<'_, BitwardenState>,
    item_id: String,
) -> Result<(), String> {
    let st = bw_state.inner().clone();
    let (user, pass) =
        tauri::async_runtime::spawn_blocking(move || fetch_credentials(&st, &item_id))
            .await
            .map_err(|e| format!("Task failed: {e}"))??;
    let js = build_autofill_js(&user, &pass);
    set_overlay_panel_internal(&app, "none");
    eval_on_active_tab(&app, &js)
}

#[tauri::command]
async fn bw_copy_field(
    bw_state: tauri::State<'_, BitwardenState>,
    item_id: String,
    field: String,
) -> Result<(), String> {
    let st = bw_state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || copy_field_to_clipboard(&st, &item_id, &field))
        .await
        .map_err(|e| format!("Task failed: {e}"))?
}

#[tauri::command]
fn update_settings(app: AppHandle, settings: BrowserSettings) {
    update_settings_internal(&app, settings);
}

#[tauri::command]
fn allow_last_blocked_popup(app: AppHandle) -> Result<(), String> {
    let state = app.state::<BrowserState>();
    let url = {
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
        g.last_blocked_popup.take().map(|p| p.url)
    };
    state.emit_state(&app);
    if let Some(u) = url {
        create_tab_internal(&app, Some(u), true)?;
    }
    Ok(())
}

#[tauri::command]
fn dismiss_blocked_popup(app: AppHandle) {
    let state = app.state::<BrowserState>();
    {
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
        g.last_blocked_popup = None;
    }
    state.emit_state(&app);
}

#[tauri::command]
fn allow_external_protocol(app: AppHandle) {
    let state = app.state::<BrowserState>();
    let url = {
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
        g.pending_external_protocol.take().map(|p| p.url)
    };
    state.emit_state(&app);
    if let Some(u) = url {
        #[cfg(target_os = "macos")]
        {
            let _ = std::process::Command::new("/usr/bin/open").arg(&u).spawn();
        }
        #[cfg(not(target_os = "macos"))]
        let _ = u;
    }
}

#[tauri::command]
fn dismiss_external_protocol(app: AppHandle) {
    let state = app.state::<BrowserState>();
    {
        let mut g = crate::sync_util::lock_or_recover(&state.inner);
        g.pending_external_protocol = None;
    }
    state.emit_state(&app);
}

#[tauri::command]
fn toggle_adblock_site(app: AppHandle) {
    toggle_adblock_site_internal(&app);
}

#[tauri::command]
async fn update_adblock_lists(app: AppHandle) -> Result<usize, String> {
    let app_bg = app.clone();
    tauri::async_runtime::spawn_blocking(move || crate::adblock::update_adblock_host_list(&app_bg))
        .await
        .map_err(|e| format!("Task failed: {e}"))?
}

#[tauri::command]
fn open_new_window(app: AppHandle, url: Option<String>) -> Result<String, String> {
    open_secondary_window_internal(&app, url)
}

#[tauri::command]
fn sec_get_state(app: AppHandle, win_label: String) -> SecondaryWindowState {
    sec_get_state_internal(&app, &win_label)
}

#[tauri::command]
fn sec_navigate(app: AppHandle, win_label: String, input: String) -> Result<(), String> {
    sec_navigate_internal(&app, &win_label, &input)
}

#[tauri::command]
fn sec_nav_action(app: AppHandle, win_label: String, action: String) {
    sec_nav_action_internal(&app, &win_label, &action);
}

#[tauri::command]
fn sec_toggle_hints(app: AppHandle, win_label: String) {
    sec_toggle_hints_internal(&app, &win_label);
}

#[tauri::command]
fn sec_move_to_main(app: AppHandle, win_label: String) -> Result<(), String> {
    sec_move_to_main_internal(&app, &win_label)
}

#[tauri::command]
fn pop_tab_to_window(app: AppHandle, tab_id: String) -> Result<(), String> {
    pop_tab_to_window_internal(&app, &tab_id)
}

#[tauri::command]
async fn check_for_updates() -> Result<crate::updater::UpdateCheckResult, String> {
    tauri::async_runtime::spawn_blocking(crate::updater::check_latest_release)
        .await
        .map_err(|e| format!("Task failed: {e}"))?
}

#[tauri::command]
fn add_quick_link(app: AppHandle, title: String, url: String) {
    add_quick_link_internal(&app, title, url);
}

#[tauri::command]
fn remove_quick_link(app: AppHandle, url: String) {
    remove_quick_link_internal(&app, &url);
}

#[tauri::command]
fn reopen_closed_tab(app: AppHandle) -> Result<Option<String>, String> {
    reopen_closed_tab_internal(&app)
}

#[tauri::command]
fn search_history(
    history: tauri::State<'_, HistoryState>,
    query: String,
    limit: Option<usize>,
) -> Vec<HistoryEntry> {
    history.search(&query, limit.unwrap_or(15).clamp(1, 50), now_ms())
}

#[tauri::command]
fn clear_history(app: AppHandle, history: tauri::State<'_, HistoryState>) {
    history.clear(&app);
}

#[tauri::command]
fn switch_workspace(app: AppHandle, workspace_id: String) -> Result<(), String> {
    switch_workspace_internal(&app, &workspace_id)
}

#[tauri::command]
fn create_workspace(
    app: AppHandle,
    name: String,
    color: Option<String>,
) -> Result<String, String> {
    create_workspace_internal(&app, name, color)
}

#[tauri::command]
fn rename_workspace(app: AppHandle, workspace_id: String, name: String) -> Result<(), String> {
    rename_workspace_internal(&app, &workspace_id, name)
}

#[tauri::command]
fn delete_workspace(app: AppHandle, workspace_id: String) -> Result<(), String> {
    delete_workspace_internal(&app, &workspace_id)
}

#[tauri::command]
fn move_tab_to_workspace(
    app: AppHandle,
    tab_id: String,
    workspace_id: String,
) -> Result<(), String> {
    move_tab_to_workspace_internal(&app, &tab_id, &workspace_id)
}

#[tauri::command]
fn set_split_tab(app: AppHandle, tab_id: Option<String>) -> Result<(), String> {
    set_split_tab_internal(&app, tab_id)
}

#[tauri::command]
fn toggle_split_view(app: AppHandle) -> Result<(), String> {
    toggle_split_view_internal(&app)
}

#[tauri::command]
fn swap_split_panes(app: AppHandle) {
    swap_split_panes_internal(&app);
}

#[tauri::command]
fn set_split_ratio(app: AppHandle, ratio: f64) {
    set_split_ratio_internal(&app, ratio);
}

#[tauri::command]
fn adjust_zoom(app: AppHandle, delta: i32) {
    adjust_zoom_internal(&app, delta);
}

#[tauri::command]
fn set_find_bar_open(app: AppHandle, open: bool) {
    set_find_bar_open_internal(&app, open);
}

#[tauri::command]
fn find_in_page(app: AppHandle, query: String, direction: i32, reset: bool) {
    find_in_page_internal(&app, query, direction, reset);
}

#[tauri::command]
fn set_omnibox_suggestions_open(app: AppHandle, open: bool) {
    set_omnibox_suggestions_open_internal(&app, open);
}

#[tauri::command]
fn create_private_tab(app: AppHandle, url: Option<String>) -> Result<String, String> {
    create_tab_with_options_internal(&app, url, true, true)
}

#[tauri::command]
fn open_peek(app: AppHandle, url: String) -> Result<(), String> {
    open_peek_internal(&app, url)
}

#[tauri::command]
fn close_peek(app: AppHandle) {
    close_peek_internal(&app);
}

#[tauri::command]
fn promote_peek(app: AppHandle, as_split: Option<bool>) -> Result<(), String> {
    promote_peek_internal(&app, as_split.unwrap_or(false))
}

#[tauri::command]
fn toggle_dark_mode_site(app: AppHandle) {
    toggle_dark_mode_site_internal(&app);
}

#[tauri::command]
fn toggle_reader_mode(app: AppHandle) {
    toggle_reader_mode_internal(&app);
}

#[tauri::command]
fn toggle_youtube_lite(app: AppHandle) {
    toggle_youtube_lite_internal(&app);
}

#[tauri::command]
fn toggle_link_hints(app: AppHandle) {
    toggle_link_hints_internal(&app);
}

#[tauri::command]
fn open_download(path: String) {
    open_download_internal(&path);
}

#[tauri::command]
fn reveal_download(path: String) {
    reveal_download_internal(&path);
}

#[tauri::command]
fn dismiss_download(app: AppHandle, id: u64) {
    dismiss_download_internal(&app, id);
}

#[tauri::command]
fn start_focus_session(app: AppHandle, duration_mins: u64) {
    start_focus_session_internal(&app, duration_mins);
}

#[tauri::command]
fn stop_focus_session(app: AppHandle) {
    stop_focus_session_internal(&app);
}

#[tauri::command]
fn dismiss_focus_notice(app: AppHandle) {
    dismiss_focus_notice_internal(&app);
}

#[tauri::command]
fn media_control_tab(app: AppHandle, tab_id: String, action: String) {
    media_control_tab_internal(&app, &tab_id, &action);
}

#[tauri::command]
fn adjust_playback_rate(app: AppHandle, delta: i32, explicit: Option<f64>) {
    adjust_playback_rate_internal(&app, delta, explicit);
}

#[tauri::command]
fn list_userscripts(us: tauri::State<'_, UserscriptState>) -> Vec<UserSnippet> {
    us.list()
}

#[tauri::command]
fn reload_userscripts(app: AppHandle, us: tauri::State<'_, UserscriptState>) -> Vec<UserSnippet> {
    us.reload(&app)
}

#[tauri::command]
fn save_userscript(
    app: AppHandle,
    us: tauri::State<'_, UserscriptState>,
    domain: String,
    kind: String,
    code: String,
) -> Result<Vec<UserSnippet>, String> {
    us.save_snippet(&app, &domain, &kind, &code)
}

#[tauri::command]
fn delete_userscript(
    app: AppHandle,
    us: tauri::State<'_, UserscriptState>,
    filename: String,
) -> Result<Vec<UserSnippet>, String> {
    us.delete_snippet(&app, &filename)
}

#[tauri::command]
fn open_userscripts_folder(app: AppHandle) {
    if let Some(dir) = userscripts_dir(&app) {
        #[cfg(target_os = "macos")]
        {
            let _ = std::process::Command::new("open").arg(dir).spawn();
        }
        #[cfg(not(target_os = "macos"))]
        let _ = dir;
    }
}

#[tauri::command]
async fn bw_unlock_touch_id(bw_state: tauri::State<'_, BitwardenState>) -> Result<BwStatus, String> {
    let st = bw_state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || unlock_with_touch_id(&st))
        .await
        .map_err(|e| format!("Task failed: {e}"))?
}

#[tauri::command]
async fn bw_enable_touch_id(bw_state: tauri::State<'_, BitwardenState>) -> Result<BwStatus, String> {
    let st = bw_state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || save_session_for_touch_id(&st))
        .await
        .map_err(|e| format!("Task failed: {e}"))?
}

#[tauri::command]
async fn bw_disable_touch_id(bw_state: tauri::State<'_, BitwardenState>) -> Result<BwStatus, String> {
    let st = bw_state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || clear_touch_id_session(&st))
        .await
        .map_err(|e| format!("Task failed: {e}"))?
}

fn quick_autofill_internal(app: &AppHandle) {
    let app_clone = app.clone();
    tauri::async_runtime::spawn(async move {
        let state = app_clone.state::<BrowserState>();
        let active_url = {
            let g = crate::sync_util::lock_or_recover(&state.inner);
            g.active_tab_id
                .as_ref()
                .and_then(|aid| g.tabs.iter().find(|t| &t.id == aid))
                .map(|t| t.url.clone())
        };
        let Some(url) = active_url else { return };
        if url == NEWTAB_URL {
            return;
        }
        let bw_state = app_clone.state::<BitwardenState>().inner().clone();
        let bw_clone = bw_state.clone();
        let mut status = match tauri::async_runtime::spawn_blocking(move || get_status(&bw_clone)).await {
            Ok(s) => s,
            Err(_) => return,
        };
        if status.status == "locked" && status.touch_id_saved {
            let bw_tid = bw_state.clone();
            if let Ok(Ok(unlocked)) =
                tauri::async_runtime::spawn_blocking(move || unlock_with_touch_id(&bw_tid)).await
            {
                status = unlocked;
            }
        }
        if status.status != "unlocked" {
            set_overlay_panel_internal(&app_clone, "bitwarden");
            emit_toast(&app_clone, "Unlock Bitwarden to autofill");
            return;
        }
        let bw_list = bw_state.clone();
        let url_q = url.clone();
        let items = match tauri::async_runtime::spawn_blocking(move || {
            list_login_items(&bw_list, Some(&url_q), None)
        })
        .await
        {
            Ok(Ok(list)) => list,
            _ => {
                set_overlay_panel_internal(&app_clone, "bitwarden");
                emit_toast(&app_clone, "Could not load Bitwarden logins");
                return;
            }
        };
        if items.len() == 1 {
            let item = items[0].clone();
            let item_id = item.id.clone();
            let bw_fetch = bw_state.clone();
            if let Ok(Ok((user, pass))) =
                tauri::async_runtime::spawn_blocking(move || fetch_credentials(&bw_fetch, &item_id)).await
            {
                let js = build_autofill_js(&user, &pass);
                if eval_on_active_tab(&app_clone, &js).is_ok() {
                    emit_toast(&app_clone, &format!("Autofilled {}", item.name));
                }
            }
        } else {
            set_overlay_panel_internal(&app_clone, "bitwarden");
            emit_toast(
                &app_clone,
                if items.is_empty() {
                    "No matching login found in Bitwarden"
                } else {
                    "Multiple logins found — pick one"
                },
            );
        }
    });
}

#[tauri::command]
fn bw_quick_autofill_active_tab(app: AppHandle) {
    quick_autofill_internal(&app);
}

#[tauri::command]
fn open_devtools_active_tab(app: AppHandle) {
    open_devtools_active_internal(&app);
}

#[tauri::command]
async fn get_nerd_stats(app: AppHandle) -> Result<crate::memory::NerdStatsReport, String> {
    collect_nerd_stats_internal(&app).await
}

#[tauri::command]
fn clear_sleeping_snapshots(app: AppHandle) -> usize {
    clear_sleeping_snapshots_internal(&app)
}

#[tauri::command]
fn open_nerd_stats_window(app: AppHandle) -> Result<(), String> {
    open_nerd_stats_window_internal(&app)
}

#[tauri::command]
fn flush_memory_cache(app: AppHandle) {
    crate::adblock::flush_webkit_memory_cache(&app);
    emit_toast(&app, "Trimmed WebKit in-memory cache");
}

#[tauri::command]
fn toggle_keep_awake_tab(app: AppHandle, tab_id: String) {
    toggle_keep_awake_tab_internal(&app, &tab_id);
}

#[tauri::command]
fn reorder_tab(app: AppHandle, tab_id: String, target_tab_id: String) {
    reorder_tab_internal(&app, &tab_id, &target_tab_id);
}

#[tauri::command]
fn duplicate_tab(app: AppHandle, tab_id: String) -> Result<String, String> {
    duplicate_tab_internal(&app, &tab_id)
}

#[tauri::command]
fn close_other_tabs(app: AppHandle, tab_id: String) {
    close_other_tabs_internal(&app, &tab_id);
}

#[tauri::command]
fn close_tabs_to_right(app: AppHandle, tab_id: String) {
    close_tabs_to_right_internal(&app, &tab_id);
}

#[tauri::command]
fn set_chrome_menu_open(app: AppHandle, open: bool) {
    set_chrome_menu_open_internal(&app, open);
}

#[tauri::command]
fn toggle_workspace_isolated(app: AppHandle, workspace_id: String) {
    toggle_workspace_isolated_internal(&app, &workspace_id);
}

#[tauri::command]
fn copy_active_url(app: AppHandle) {
    copy_active_url_internal(&app);
}

#[tauri::command]
fn list_bookmarks(bm: tauri::State<'_, BookmarkState>) -> Vec<BookmarkItem> {
    bm.list()
}

#[tauri::command]
fn toggle_bookmark_active(app: AppHandle) {
    toggle_bookmark_active_internal(&app);
}

#[tauri::command]
fn add_bookmark(
    app: AppHandle,
    bm: tauri::State<'_, BookmarkState>,
    title: String,
    url: String,
    folder: Option<String>,
) -> Option<BookmarkItem> {
    let item = bm.add(&app, &title, &url, folder.as_deref().unwrap_or("Bookmarks Bar"), now_ms());
    if let Some(chrome) = app.get_webview(CHROME_WEBVIEW_LABEL) {
        let _ = chrome.emit("bookmarks-changed", ());
    }
    item
}

#[tauri::command]
fn remove_bookmark(app: AppHandle, bm: tauri::State<'_, BookmarkState>, id: String) {
    bm.remove_by_id(&app, &id);
    if let Some(chrome) = app.get_webview(CHROME_WEBVIEW_LABEL) {
        let _ = chrome.emit("bookmarks-changed", ());
    }
}

#[tauri::command]
fn search_bookmarks(
    bm: tauri::State<'_, BookmarkState>,
    query: String,
    limit: Option<usize>,
) -> Vec<BookmarkItem> {
    bm.search(&query, limit.unwrap_or(15).clamp(1, 50))
}

#[tauri::command]
fn toggle_bookmarks_bar(app: AppHandle) {
    toggle_bookmarks_bar_internal(&app);
}

#[tauri::command]
fn list_chrome_profiles() -> Vec<ChromeProfileInfo> {
    list_chrome_profiles_impl()
}

#[tauri::command]
async fn import_chrome_profile(
    app: AppHandle,
    options: ChromeImportOptions,
) -> Result<ChromeImportSummary, String> {
    tauri::async_runtime::spawn_blocking(move || import_chrome_profile_impl(&app, options))
        .await
        .map_err(|e| format!("Import task failed: {e}"))?
}

fn build_app_menu(app: &AppHandle) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    let app_submenu = SubmenuBuilder::new(app, "Work Browser")
        .item(&PredefinedMenuItem::about(app, None, None)?)
        .separator()
        .item(&PredefinedMenuItem::hide(app, None)?)
        .item(&PredefinedMenuItem::hide_others(app, None)?)
        .item(&PredefinedMenuItem::show_all(app, None)?)
        .separator()
        .item(&PredefinedMenuItem::quit(app, None)?)
        .build()?;

    let new_tab = MenuItemBuilder::with_id("new-tab", "New Tab")
        .accelerator("CmdOrCtrl+T")
        .build(app)?;
    let new_private_tab = MenuItemBuilder::with_id("new-private-tab", "New Private Tab")
        .accelerator("CmdOrCtrl+Shift+N")
        .build(app)?;
    let reopen_tab = MenuItemBuilder::with_id("reopen-closed-tab", "Reopen Closed Tab")
        .accelerator("CmdOrCtrl+Shift+T")
        .build(app)?;
    let close_tab_item = MenuItemBuilder::with_id("close-tab", "Close Tab")
        .accelerator("CmdOrCtrl+W")
        .build(app)?;
    let focus_url = MenuItemBuilder::with_id("focus-url", "Focus Address Bar")
        .accelerator("CmdOrCtrl+L")
        .build(app)?;
    let cmd_palette = MenuItemBuilder::with_id("toggle-palette", "Command Palette")
        .accelerator("CmdOrCtrl+K")
        .build(app)?;
    let toggle_split = MenuItemBuilder::with_id("toggle-split", "Toggle Split View")
        .accelerator("CmdOrCtrl+Shift+\\")
        .build(app)?;
    let sleep_inactive = MenuItemBuilder::with_id("sleep-inactive", "Sleep Inactive Tabs")
        .accelerator("CmdOrCtrl+Shift+S")
        .build(app)?;
    let toggle_bitwarden = MenuItemBuilder::with_id("toggle-bitwarden", "Toggle Bitwarden Vault")
        .accelerator("CmdOrCtrl+Shift+B")
        .build(app)?;
    let bw_autofill_item = MenuItemBuilder::with_id("bw-quick-autofill", "Bitwarden Quick Autofill")
        .accelerator("CmdOrCtrl+Shift+L")
        .build(app)?;
    let toggle_bookmark_item = MenuItemBuilder::with_id("toggle-bookmark", "Bookmark This Page")
        .accelerator("CmdOrCtrl+D")
        .build(app)?;
    let toggle_bm_bar_item = MenuItemBuilder::with_id("toggle-bookmarks-bar", "Toggle Bookmarks Bar")
        .accelerator("CmdOrCtrl+Shift+O")
        .build(app)?;
    let copy_url_item = MenuItemBuilder::with_id("copy-url", "Copy Page URL")
        .accelerator("CmdOrCtrl+Shift+C")
        .build(app)?;
    let print_page_item = MenuItemBuilder::with_id("print-page", "Print / Save as PDF…")
        .accelerator("CmdOrCtrl+P")
        .build(app)?;
    let toggle_pip_item = MenuItemBuilder::with_id("toggle-pip", "Picture-in-Picture")
        .accelerator("CmdOrCtrl+Shift+P")
        .build(app)?;
    let toggle_mute_item = MenuItemBuilder::with_id("toggle-mute", "Mute / Unmute Tab")
        .accelerator("CmdOrCtrl+Shift+M")
        .build(app)?;

    let new_window_item = MenuItemBuilder::with_id("new-window", "New Window")
        .accelerator("CmdOrCtrl+N")
        .build(app)?;

    let file_submenu = SubmenuBuilder::new(app, "File")
        .item(&new_tab)
        .item(&new_window_item)
        .item(&new_private_tab)
        .item(&reopen_tab)
        .item(&close_tab_item)
        .separator()
        .item(&cmd_palette)
        .item(&focus_url)
        .item(&copy_url_item)
        .item(&toggle_bookmark_item)
        .item(&toggle_bm_bar_item)
        .item(&toggle_split)
        .separator()
        .item(&sleep_inactive)
        .item(&toggle_bitwarden)
        .item(&bw_autofill_item)
        .item(&print_page_item)
        .item(&toggle_pip_item)
        .item(&toggle_mute_item)
        .build()?;

    let find_in_page_item = MenuItemBuilder::with_id("find-in-page", "Find in Page…")
        .accelerator("CmdOrCtrl+F")
        .build(app)?;
    let find_next_item = MenuItemBuilder::with_id("find-next", "Find Next")
        .accelerator("CmdOrCtrl+G")
        .build(app)?;
    let find_prev_item = MenuItemBuilder::with_id("find-prev", "Find Previous")
        .accelerator("CmdOrCtrl+Shift+G")
        .build(app)?;

    let edit_submenu = SubmenuBuilder::new(app, "Edit")
        .item(&PredefinedMenuItem::undo(app, None)?)
        .item(&PredefinedMenuItem::redo(app, None)?)
        .separator()
        .item(&PredefinedMenuItem::cut(app, None)?)
        .item(&PredefinedMenuItem::copy(app, None)?)
        .item(&PredefinedMenuItem::paste(app, None)?)
        .item(&PredefinedMenuItem::select_all(app, None)?)
        .separator()
        .item(&find_in_page_item)
        .item(&find_next_item)
        .item(&find_prev_item)
        .build()?;

    let zoom_in = MenuItemBuilder::with_id("zoom-in", "Zoom In")
        .accelerator("CmdOrCtrl+=")
        .build(app)?;
    let zoom_out = MenuItemBuilder::with_id("zoom-out", "Zoom Out")
        .accelerator("CmdOrCtrl+-")
        .build(app)?;
    let zoom_reset = MenuItemBuilder::with_id("zoom-reset", "Actual Size")
        .accelerator("CmdOrCtrl+0")
        .build(app)?;
    let toggle_reader = MenuItemBuilder::with_id("toggle-reader", "Toggle Reader Mode")
        .accelerator("CmdOrCtrl+Shift+R")
        .build(app)?;
    let toggle_yt_lite = MenuItemBuilder::with_id("toggle-yt-lite", "Lite YouTube Mode")
        .accelerator("CmdOrCtrl+Shift+Y")
        .build(app)?;
    let toggle_dark = MenuItemBuilder::with_id("toggle-dark-mode", "Toggle Per-Site Dark Mode")
        .accelerator("CmdOrCtrl+Shift+D")
        .build(app)?;
    let toggle_hints_item = MenuItemBuilder::with_id("toggle-link-hints", "Toggle Keyboard Link Hints (Ctrl)")
        .build(app)?;
    let speed_up = MenuItemBuilder::with_id("speed-up", "Video Speed Up (+0.25×)")
        .accelerator("CmdOrCtrl+Alt+]")
        .build(app)?;
    let speed_down = MenuItemBuilder::with_id("speed-down", "Video Speed Down (-0.25×)")
        .accelerator("CmdOrCtrl+Alt+[")
        .build(app)?;
    let speed_reset = MenuItemBuilder::with_id("speed-reset", "Reset Video Speed (1×)")
        .accelerator("CmdOrCtrl+Alt+\\")
        .build(app)?;

    let open_devtools_item = MenuItemBuilder::with_id("open-devtools", "Web Inspector")
        .accelerator("CmdOrCtrl+Alt+I")
        .build(app)?;
    let toggle_stats_item = MenuItemBuilder::with_id("toggle-stats", "Stats for Nerds")
        .accelerator("CmdOrCtrl+Alt+S")
        .build(app)?;

    let view_submenu = SubmenuBuilder::new(app, "View")
        .item(&zoom_in)
        .item(&zoom_out)
        .item(&zoom_reset)
        .separator()
        .item(&toggle_reader)
        .item(&toggle_yt_lite)
        .item(&toggle_dark)
        .item(&toggle_hints_item)
        .item(&toggle_split)
        .item(&open_devtools_item)
        .item(&toggle_stats_item)
        .separator()
        .item(&speed_up)
        .item(&speed_down)
        .item(&speed_reset)
        .build()?;

    let reload = MenuItemBuilder::with_id("reload", "Reload Page")
        .accelerator("CmdOrCtrl+R")
        .build(app)?;
    let back = MenuItemBuilder::with_id("nav-back", "Back")
        .accelerator("CmdOrCtrl+[")
        .build(app)?;
    let forward = MenuItemBuilder::with_id("nav-forward", "Forward")
        .accelerator("CmdOrCtrl+]")
        .build(app)?;
    let prev_tab = MenuItemBuilder::with_id("prev-tab", "Previous Tab")
        .accelerator("CmdOrCtrl+Alt+Left")
        .build(app)?;
    let next_tab = MenuItemBuilder::with_id("next-tab", "Next Tab")
        .accelerator("CmdOrCtrl+Alt+Right")
        .build(app)?;
    let prev_ws = MenuItemBuilder::with_id("prev-workspace", "Previous Workspace")
        .accelerator("CmdOrCtrl+Shift+[")
        .build(app)?;
    let next_ws = MenuItemBuilder::with_id("next-workspace", "Next Workspace")
        .accelerator("CmdOrCtrl+Shift+]")
        .build(app)?;

    let mru_tab_item = MenuItemBuilder::with_id("mru-tab", "Switch to Last Used Tab")
        .accelerator("Ctrl+Tab")
        .build(app)?;

    let mut nav_builder = SubmenuBuilder::new(app, "Navigate")
        .item(&reload)
        .item(&back)
        .item(&forward)
        .separator()
        .item(&mru_tab_item)
        .item(&prev_tab)
        .item(&next_tab)
        .separator()
        .item(&prev_ws)
        .item(&next_ws)
        .separator();

    for i in 1..=9 {
        let item = MenuItemBuilder::with_id(format!("tab-idx-{i}"), format!("Tab {i}"))
            .accelerator(format!("CmdOrCtrl+{i}"))
            .build(app)?;
        nav_builder = nav_builder.item(&item);
    }
    let nav_submenu = nav_builder.build()?;

    let window_submenu = SubmenuBuilder::new(app, "Window")
        .item(&PredefinedMenuItem::minimize(app, None)?)
        .item(&PredefinedMenuItem::fullscreen(app, None)?)
        .build()?;

    MenuBuilder::new(app)
        .item(&app_submenu)
        .item(&file_submenu)
        .item(&edit_submenu)
        .item(&view_submenu)
        .item(&nav_submenu)
        .item(&window_submenu)
        .build()
}

fn handle_menu_event(app: &AppHandle, id: &str) {
    if let Some(sec_win) = focused_secondary_window_label(app) {
        match id {
            "focus-url" => {
                if let Some(chrome) = app.get_webview(&format!("{sec_win}-chrome")) {
                    let _ = chrome.set_focus();
                    let _ = chrome.emit("sec-focus-omnibox", ());
                }
                return;
            }
            "close-tab" => {
                sec_close_window_internal(app, &sec_win);
                return;
            }
            "reload" => {
                sec_nav_action_internal(app, &sec_win, "reload");
                return;
            }
            "nav-back" => {
                sec_nav_action_internal(app, &sec_win, "back");
                return;
            }
            "nav-forward" => {
                sec_nav_action_internal(app, &sec_win, "forward");
                return;
            }
            "copy-url" => {
                sec_copy_url_internal(app, &sec_win);
                return;
            }
            "print-page" => {
                if let Some(content) = app.get_webview(&format!("{sec_win}-content")) {
                    let _ = content.eval("window.print()");
                }
                return;
            }
            "open-devtools" => {
                sec_open_devtools_internal(app, &sec_win);
                return;
            }
            "toggle-link-hints" => {
                sec_toggle_hints_internal(app, &sec_win);
                return;
            }
            _ => {}
        }
    }

    match id {
        "new-tab" => {
            let _ = create_tab_internal(app, None, true);
            if let Some(chrome) = app.get_webview(CHROME_WEBVIEW_LABEL) {
                let _ = chrome.set_focus();
                let _ = chrome.emit("focus-omnibox", ());
            }
        }
        "new-window" => {
            let _ = open_secondary_window_internal(app, None);
        }
        "close-tab" => {
            if let Some(stats_win) = app.get_webview_window(STATS_WINDOW_LABEL) {
                if stats_win.is_focused().unwrap_or(false) {
                    let _ = stats_win.close();
                    return;
                }
            }
            let state = app.state::<BrowserState>();
            let active = {
                let g = crate::sync_util::lock_or_recover(&state.inner);
                g.active_tab_id.clone()
            };
            if let Some(tab_id) = active {
                let _ = close_tab_internal(app, &tab_id);
            }
        }
        "focus-url" => {
            if let Some(chrome) = app.get_webview(CHROME_WEBVIEW_LABEL) {
                let _ = chrome.set_focus();
                let _ = chrome.emit("focus-omnibox", ());
            }
        }
        "sleep-inactive" => {
            let _ = sleep_all_inactive_internal(app);
        }
        "toggle-bitwarden" => {
            let state = app.state::<BrowserState>();
            let is_open = {
                let g = crate::sync_util::lock_or_recover(&state.inner);
                g.bitwarden_drawer_open || g.overlay_panel == "bitwarden"
            };
            if is_open {
                let _ = set_bitwarden_drawer_internal(app, false);
                set_overlay_panel_internal(app, "none");
            } else {
                let _ = set_bitwarden_drawer_internal(app, true);
            }
        }
        "bw-quick-autofill" => quick_autofill_internal(app),
        "open-devtools" => open_devtools_active_internal(app),
        "toggle-stats" => {
            if let Some(stats_win) = app.get_webview_window(STATS_WINDOW_LABEL) {
                if stats_win.is_focused().unwrap_or(false) {
                    let _ = stats_win.close();
                } else {
                    let _ = stats_win.unminimize();
                    let _ = stats_win.show();
                    let _ = stats_win.set_focus();
                }
                return;
            }
            let state = app.state::<BrowserState>();
            let is_stats = {
                let g = crate::sync_util::lock_or_recover(&state.inner);
                g.overlay_panel == "stats"
            };
            if is_stats {
                set_overlay_panel_internal(app, "none");
            } else {
                set_overlay_panel_internal(app, "stats");
                if let Some(chrome) = app.get_webview(CHROME_WEBVIEW_LABEL) {
                    let _ = chrome.set_focus();
                }
            }
        }
        "toggle-bookmark" => toggle_bookmark_active_internal(app),
        "toggle-bookmarks-bar" => toggle_bookmarks_bar_internal(app),
        "copy-url" => copy_active_url_internal(app),
        "print-page" => {
            let _ = eval_on_active_tab(app, "window.print()");
        }
        "mru-tab" => switch_mru_tab_internal(app),
        "toggle-pip" => {
            toggle_pip_internal(app);
        }
        "toggle-mute" => {
            let state = app.state::<BrowserState>();
            let active = {
                let g = crate::sync_util::lock_or_recover(&state.inner);
                g.active_tab_id.clone()
            };
            if let Some(tab_id) = active {
                toggle_mute_tab_internal(app, &tab_id);
            }
        }
        "new-private-tab" => {
            let _ = create_tab_with_options_internal(app, None, true, true);
            if let Some(chrome) = app.get_webview(CHROME_WEBVIEW_LABEL) {
                let _ = chrome.set_focus();
                let _ = chrome.emit("focus-omnibox", ());
            }
        }
        "toggle-reader" => toggle_reader_mode_internal(app),
        "toggle-yt-lite" => toggle_youtube_lite_internal(app),
        "toggle-dark-mode" => toggle_dark_mode_site_internal(app),
        "toggle-link-hints" => toggle_link_hints_internal(app),
        "speed-up" => adjust_playback_rate_internal(app, 1, None),
        "speed-down" => adjust_playback_rate_internal(app, -1, None),
        "speed-reset" => adjust_playback_rate_internal(app, 0, None),
        "reopen-closed-tab" => {
            let _ = reopen_closed_tab_internal(app);
        }
        "toggle-palette" => {
            let state = app.state::<BrowserState>();
            let is_palette = {
                let g = crate::sync_util::lock_or_recover(&state.inner);
                g.overlay_panel == "palette"
            };
            if is_palette {
                set_overlay_panel_internal(app, "none");
            } else {
                set_overlay_panel_internal(app, "palette");
                if let Some(chrome) = app.get_webview(CHROME_WEBVIEW_LABEL) {
                    let _ = chrome.set_focus();
                    let _ = chrome.emit("focus-palette", ());
                }
            }
        }
        "toggle-split" => {
            let _ = toggle_split_view_internal(app);
        }
        "find-in-page" => {
            set_find_bar_open_internal(app, true);
        }
        "find-next" => {
            if let Some(chrome) = app.get_webview(CHROME_WEBVIEW_LABEL) {
                let _ = chrome.emit("find-step", 1i32);
            }
        }
        "find-prev" => {
            if let Some(chrome) = app.get_webview(CHROME_WEBVIEW_LABEL) {
                let _ = chrome.emit("find-step", -1i32);
            }
        }
        "zoom-in" => adjust_zoom_internal(app, 1),
        "zoom-out" => adjust_zoom_internal(app, -1),
        "zoom-reset" => adjust_zoom_internal(app, 0),
        "prev-workspace" => cycle_workspace_internal(app, -1),
        "next-workspace" => cycle_workspace_internal(app, 1),
        "reload" => nav_action_internal(app, "reload"),
        "nav-back" => nav_action_internal(app, "back"),
        "nav-forward" => nav_action_internal(app, "forward"),
        "prev-tab" => cycle_tab_internal(app, -1),
        "next-tab" => cycle_tab_internal(app, 1),
        other => {
            if let Some(num_str) = other.strip_prefix("tab-idx-") {
                if let Ok(n) = num_str.parse::<usize>() {
                    switch_tab_by_index_internal(app, n);
                }
            }
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            get_browser_state,
            create_tab,
            switch_tab,
            close_tab,
            navigate_active,
            sleep_tab,
            wake_tab,
            sleep_all_inactive,
            toggle_pin_tab,
            nav_action,
            set_overlay_open,
            set_overlay_panel,
            set_bitwarden_drawer,
            toggle_bitwarden_drawer_wide,
            sleep_bitwarden_drawer,
            toggle_pip,
            toggle_mute_tab,
            open_google_account,
            update_settings,
            allow_last_blocked_popup,
            dismiss_blocked_popup,
            allow_external_protocol,
            dismiss_external_protocol,
            toggle_adblock_site,
            update_adblock_lists,
            open_new_window,
            sec_get_state,
            sec_navigate,
            sec_nav_action,
            sec_toggle_hints,
            sec_move_to_main,
            pop_tab_to_window,
            check_for_updates,
            add_quick_link,
            remove_quick_link,
            reopen_closed_tab,
            search_history,
            clear_history,
            switch_workspace,
            create_workspace,
            rename_workspace,
            delete_workspace,
            move_tab_to_workspace,
            set_split_tab,
            toggle_split_view,
            swap_split_panes,
            set_split_ratio,
            adjust_zoom,
            set_find_bar_open,
            find_in_page,
            set_omnibox_suggestions_open,
            create_private_tab,
            open_peek,
            close_peek,
            promote_peek,
            toggle_dark_mode_site,
            toggle_reader_mode,
            toggle_youtube_lite,
            toggle_link_hints,
            open_download,
            reveal_download,
            dismiss_download,
            start_focus_session,
            stop_focus_session,
            dismiss_focus_notice,
            media_control_tab,
            adjust_playback_rate,
            list_userscripts,
            reload_userscripts,
            save_userscript,
            delete_userscript,
            open_userscripts_folder,
            bw_get_status,
            bw_unlock,
            bw_unlock_touch_id,
            bw_enable_touch_id,
            bw_disable_touch_id,
            bw_login,
            bw_lock,
            bw_sync,
            bw_list_items,
            bw_autofill_active_tab,
            bw_quick_autofill_active_tab,
            bw_copy_field,
            open_devtools_active_tab,
            get_nerd_stats,
            clear_sleeping_snapshots,
            open_nerd_stats_window,
            flush_memory_cache,
            toggle_keep_awake_tab,
            reorder_tab,
            duplicate_tab,
            close_other_tabs,
            close_tabs_to_right,
            set_chrome_menu_open,
            toggle_workspace_isolated,
            copy_active_url,
            list_bookmarks,
            toggle_bookmark_active,
            add_bookmark,
            remove_bookmark,
            search_bookmarks,
            toggle_bookmarks_bar,
            list_chrome_profiles,
            import_chrome_profile,
        ])
        .setup(|app| {
            let handle = app.handle().clone();

            // Install native macOS menu bar with global shortcuts
            if let Ok(menu) = build_app_menu(&handle) {
                let _ = app.set_menu(menu);
            }
            app.on_menu_event(|app_handle, event| {
                handle_menu_event(app_handle, event.id().as_ref());
            });

            // Initialize persisted tab, workspace, bookmarks, history, userscripts & settings state
            let browser_state = BrowserState::initialize(&handle);
            let bookmark_state = BookmarkState::initialize(&handle);
            let history_state = HistoryState::initialize(&handle);
            let userscript_state = UserscriptState::initialize(&handle);
            app.manage(browser_state.clone());
            app.manage(bookmark_state);
            app.manage(history_state);
            app.manage(userscript_state);
            app.manage(BitwardenState::default());
            app.manage(SponsorBlockCache::default());

            // Compile native WebKit AdBlock & YouTube AdBlock WKContentRuleLists asynchronously
            init_content_blockers(&handle);
            // Check persistent Google session cookie status asynchronously
            refresh_google_session_status(&handle);

            // Create the native multi-webview host window
            let initial_w = 1280.0;
            let initial_h = 840.0;
            let window = WindowBuilder::new(app, MAIN_WINDOW_LABEL)
                .title("Work Browser")
                .inner_size(initial_w, initial_h)
                .min_inner_size(640.0, 420.0)
                .center()
                .build()?;

            // Create the lightweight browser chrome UI WebView
            let chrome_builder =
                WebviewBuilder::new(CHROME_WEBVIEW_LABEL, WebviewUrl::App("index.html".into()));

            let _chrome = window.add_child(
                chrome_builder,
                LogicalPosition::new(0.0, 0.0),
                LogicalSize::new(initial_w, CHROME_HEIGHT),
            )?;

            // Restore initial awake tab(s) (usually only the active tab when sleep_on_startup is true)
            let tabs_to_open: Vec<(String, String)> = {
                let g = crate::sync_util::lock_or_recover(&browser_state.inner);
                g.tabs
                    .iter()
                    .filter(|t| t.status == TabStatus::Awake && t.url != NEWTAB_URL)
                    .map(|t| (t.id.clone(), t.url.clone()))
                    .collect()
            };
            for (tab_id, tab_url) in tabs_to_open {
                let _ = ensure_tab_webview(&handle, &tab_id, &tab_url);
            }
            sync_layout(&handle);

            // Keep child WebViews perfectly aligned on window resize & DPI scale changes
            let resize_handle = handle.clone();
            window.on_window_event(move |event| match event {
                WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                    sync_layout(&resize_handle);
                }
                WindowEvent::Focused(focused) => {
                    let st = resize_handle.state::<BrowserState>();
                    st.window_focused
                        .store(*focused, std::sync::atomic::Ordering::Relaxed);
                }
                WindowEvent::CloseRequested { .. } => {
                    let st = resize_handle.state::<BrowserState>();
                    st.persist(&resize_handle);
                    if let Some(hist) = resize_handle.try_state::<HistoryState>() {
                        hist.persist_if_dirty(&resize_handle);
                    }
                }
                _ => {}
            });

            // Single ultra-lightweight background thread for SPA URL sync, RAM stats & idle sleep
            let bg_handle = handle.clone();
            std::thread::spawn(move || {
                let mut tick: u64 = 0;
                loop {
                    std::thread::sleep(Duration::from_secs(2));
                    background_tick(&bg_handle, tick);
                    tick = tick.wrapping_add(1);
                }
            });

            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building Work Browser")
        .run(|app_handle, event| {
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Opened { urls } = event {
                if let Some(win) = app_handle.get_window(MAIN_WINDOW_LABEL) {
                    let _ = win.set_focus();
                }
                for u in urls {
                    let s = u.to_string();
                    if s.starts_with("http://") || s.starts_with("https://") {
                        let _ = create_tab_internal(app_handle, Some(s), true);
                    }
                }
            }
            #[cfg(not(target_os = "macos"))]
            let _ = (app_handle, event);
        });
}
