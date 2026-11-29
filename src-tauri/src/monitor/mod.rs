use std::sync::{Arc, Mutex};
use std::time::Duration;

use tauri::{AppHandle, Emitter};
use tokio::sync::RwLock;

use crate::enrichers::docker::fetch_docker_snapshot;
use crate::models::PortSnapshot;
use crate::scanner::PortScanner;
use crate::tray;

#[derive(Clone)]
pub struct AppState {
    pub scanner: Arc<Mutex<PortScanner>>,
    pub latest: Arc<RwLock<PortSnapshot>>,
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

impl AppState {
    pub fn new() -> Self {
        Self {
            scanner: Arc::new(Mutex::new(PortScanner::new())),
            latest: Arc::new(RwLock::new(PortSnapshot::default())),
        }
    }
}

pub async fn refresh_now(state: &AppState) -> PortSnapshot {
    let docker_snapshot = fetch_docker_snapshot().await;
    let scanner = state.scanner.clone();
    let snapshot = tokio::task::spawn_blocking(move || {
        let mut guard = scanner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.scan_with_docker(&docker_snapshot)
    })
    .await
    .unwrap_or_default();

    let mut latest = state.latest.write().await;
    *latest = snapshot.clone();
    snapshot
}

pub async fn refresh_and_sync(app: &AppHandle, state: &AppState) -> PortSnapshot {
    let snapshot = refresh_now(state).await;
    let _ = app.emit("ports:snapshot", &snapshot);
    tray::sync_from_snapshot(app, &snapshot);

    if tray::should_check_theme(app) {
        if let Ok(theme) = tokio::task::spawn_blocking(tray::detect_panel_theme).await {
            tray::apply_detected_theme(app, theme);
        }
    }

    snapshot
}

pub fn start_polling(app: AppHandle, state: AppState) {
    tauri::async_runtime::spawn(async move {
        let _ = refresh_and_sync(&app, &state).await;

        let mut ticker = tokio::time::interval(Duration::from_secs(2));
        // Skip the immediate first tick since we just emitted the initial snapshot.
        ticker.tick().await;

        loop {
            ticker.tick().await;
            let _ = refresh_and_sync(&app, &state).await;
        }
    });
}
