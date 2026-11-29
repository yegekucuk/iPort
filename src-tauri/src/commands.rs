use tauri::{AppHandle, State};

use crate::actions;
use crate::models::{ActionResult, PortSnapshot, SystemThemeInfo};
use crate::monitor::{refresh_and_sync, refresh_now, toggle_favorite_and_sync, AppState};
use crate::tray;

#[tauri::command]
pub async fn get_port_snapshot(state: State<'_, AppState>) -> Result<PortSnapshot, String> {
    let latest = state.latest.read().await.clone();
    if latest.timestamp_ms > 0 {
        return Ok(latest);
    }
    Ok(refresh_now(&state).await)
}

#[tauri::command]
pub async fn refresh_ports(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<PortSnapshot, String> {
    Ok(refresh_and_sync(&app, &state).await)
}

#[tauri::command]
pub async fn get_favorites(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    Ok(state.sorted_favorites().await)
}

#[tauri::command]
pub async fn toggle_favorite(
    app: AppHandle,
    state: State<'_, AppState>,
    favorite_key: String,
) -> Result<Vec<String>, String> {
    toggle_favorite_and_sync(&app, &state, &favorite_key).await
}

#[tauri::command]
pub fn get_system_theme() -> SystemThemeInfo {
    actions::read_system_theme()
}

#[tauri::command]
pub fn stop_process(pid: u32) -> ActionResult {
    actions::stop_process(pid)
}

#[tauri::command]
pub fn kill_process(pid: u32) -> ActionResult {
    actions::kill_process(pid)
}

#[tauri::command]
pub fn stop_processes(pids: Vec<u32>) -> ActionResult {
    actions::stop_processes(&pids)
}

#[tauri::command]
pub fn kill_processes(pids: Vec<u32>) -> ActionResult {
    actions::kill_processes(&pids)
}

#[tauri::command]
pub fn open_in_browser(
    app: AppHandle,
    port: u16,
    bind_address: String,
    use_https: Option<bool>,
) -> ActionResult {
    actions::open_in_browser(&app, port, &bind_address, use_https)
}

#[tauri::command]
pub fn reveal_in_folder(app: AppHandle, path: String) -> ActionResult {
    actions::reveal_in_folder(&app, &path)
}

#[tauri::command]
pub fn hide_tray_popover(app: AppHandle) {
    tray::hide_popover(&app);
}

#[tauri::command]
pub fn open_main_window(app: AppHandle) {
    tray::hide_popover(&app);
    tray::show_main_window(&app);
}

#[tauri::command]
pub fn quit_app(app: AppHandle) {
    tray::quit_app(&app);
}

#[tauri::command]
pub fn resize_tray_popover(app: AppHandle, height: f64) {
    tray::resize_popover(&app, height);
}

#[tauri::command]
pub async fn copy_to_clipboard(text: String) -> ActionResult {
    tokio::task::spawn_blocking(move || actions::copy_to_clipboard(&text))
        .await
        .unwrap_or_else(|err| ActionResult {
            ok: false,
            message: format!("Failed to copy to clipboard: {err}"),
            requires_elevation: false,
        })
}
