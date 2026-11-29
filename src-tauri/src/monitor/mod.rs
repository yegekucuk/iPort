use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock as StdRwLock};
use std::time::Duration;

use tauri::{AppHandle, Emitter};
use tokio::sync::{Mutex as AsyncMutex, RwLock};

use crate::enrichers::docker::fetch_docker_snapshot;
use crate::favorites::{
    load_favorites_from_path, normalize_favorite_key, save_favorites_to_path,
};
use crate::models::PortSnapshot;
use crate::scanner::PortScanner;
use crate::tray;

#[derive(Clone)]
pub struct AppState {
    pub scanner: Arc<Mutex<PortScanner>>,
    pub latest: Arc<RwLock<PortSnapshot>>,
    pub favorites: Arc<StdRwLock<HashSet<String>>>,
    pub favorites_path: Arc<Mutex<Option<PathBuf>>>,
    favorites_op_lock: Arc<AsyncMutex<()>>,
    refresh_lock: Arc<AsyncMutex<()>>,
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
            favorites: Arc::new(StdRwLock::new(HashSet::new())),
            favorites_path: Arc::new(Mutex::new(None)),
            favorites_op_lock: Arc::new(AsyncMutex::new(())),
            refresh_lock: Arc::new(AsyncMutex::new(())),
        }
    }

    pub fn init_favorites_sync(&self, path: Option<PathBuf>) {
        let loaded = path
            .as_deref()
            .map(load_favorites_from_path)
            .unwrap_or_default();

        {
            let mut path_guard = self
                .favorites_path
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            *path_guard = path;
        }

        let mut fav_guard = self
            .favorites
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *fav_guard = loaded;
    }

    pub async fn favorites_snapshot(&self) -> HashSet<String> {
        self.favorites
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    pub async fn sorted_favorites(&self) -> Vec<String> {
        let mut keys: Vec<String> = self
            .favorites
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .iter()
            .cloned()
            .collect();
        keys.sort();
        keys
    }

    async fn toggle_favorite_locked(
        &self,
        favorite_key: &str,
    ) -> Result<(Vec<String>, HashSet<String>), String> {
        let normalized = normalize_favorite_key(favorite_key)
            .ok_or_else(|| "Favorite key cannot be empty.".to_string())?;

        // Build candidate set without mutating in-memory state until persistence succeeds.
        let mut next_set = self
            .favorites
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        if !next_set.remove(&normalized) {
            next_set.insert(normalized);
        }

        let path = {
            self.favorites_path
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .clone()
        };

        if let Some(path) = path {
            let to_save = next_set.clone();
            tokio::task::spawn_blocking(move || save_favorites_to_path(&path, &to_save))
                .await
                .map_err(|err| format!("Favorites persistence task failed: {err}"))??;
        }

        {
            let mut fav_guard = self
                .favorites
                .write()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            *fav_guard = next_set.clone();
        }

        let mut sorted: Vec<String> = next_set.iter().cloned().collect();
        sorted.sort();
        Ok((sorted, next_set))
    }

    pub async fn toggle_favorite(
        &self,
        favorite_key: &str,
    ) -> Result<(Vec<String>, HashSet<String>), String> {
        let _op_guard = self.favorites_op_lock.lock().await;
        self.toggle_favorite_locked(favorite_key).await
    }
}

pub async fn toggle_favorite_and_sync(
    app: &AppHandle,
    state: &AppState,
    favorite_key: &str,
) -> Result<Vec<String>, String> {
    let _op_guard = state.favorites_op_lock.lock().await;
    let (sorted, updated_set) = state.toggle_favorite_locked(favorite_key).await?;
    let snapshot = state.latest.read().await.clone();
    tray::sync_from_snapshot(app, &snapshot, &updated_set);
    let _ = app.emit("favorites:updated", &sorted);
    Ok(sorted)
}

pub async fn refresh_now(state: &AppState) -> PortSnapshot {
    let _refresh_guard = state.refresh_lock.lock().await;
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
    refresh_and_sync_with_theme(app, state, false).await
}

pub async fn refresh_and_sync_with_theme(
    app: &AppHandle,
    state: &AppState,
    force_theme_check: bool,
) -> PortSnapshot {
    let snapshot = refresh_now(state).await;
    let favorites = state.favorites_snapshot().await;
    let _ = app.emit("ports:snapshot", &snapshot);
    tray::sync_from_snapshot(app, &snapshot, &favorites);

    if force_theme_check || tray::should_check_theme(app) {
        if let Ok(theme) = tokio::task::spawn_blocking(tray::detect_panel_theme).await {
            tray::apply_detected_theme(app, theme);
        }
    }

    snapshot
}

pub async fn sync_tray_with_favorites(app: &AppHandle, state: &AppState) {
    let snapshot = state.latest.read().await.clone();
    let favorites = state.favorites_snapshot().await;
    tray::sync_from_snapshot(app, &snapshot, &favorites);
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[tokio::test]
    async fn init_favorites_sync_does_not_panic_inside_tokio_runtime() {
        let state = AppState::new();
        state.init_favorites_sync(None);
        assert!(state.sorted_favorites().await.is_empty());
    }

    #[tokio::test]
    async fn toggle_favorite_rolls_back_in_memory_when_persistence_fails() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir_as_file = std::env::temp_dir().join(format!("iport-fav-dir-{nanos}"));
        std::fs::create_dir_all(&dir_as_file).unwrap();

        let state = AppState::new();
        // Passing an existing directory path as the favorites file forces fs::rename/write to fail.
        state.init_favorites_sync(Some(dir_as_file.clone()));

        let res = state.toggle_favorite("tcp:3000:proc:node").await;
        assert!(res.is_err());
        assert!(
            state.sorted_favorites().await.is_empty(),
            "in-memory favorites must remain unchanged when disk persistence fails"
        );

        let _ = std::fs::remove_dir_all(&dir_as_file);
    }

    #[tokio::test]
    async fn concurrent_toggle_favorites_serialize_without_losing_updates() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("iport-fav-conc-{nanos}"));
        let file = dir.join("favorites.json");

        let state = AppState::new();
        state.init_favorites_sync(Some(file.clone()));

        let mut handles = Vec::new();
        for port in 3000u16..3010u16 {
            let st = state.clone();
            handles.push(tokio::spawn(async move {
                st.toggle_favorite(&format!("tcp:{port}:proc:node")).await
            }));
        }

        for h in handles {
            h.await.unwrap().expect("toggle should succeed");
        }

        let final_mem = state.sorted_favorites().await;
        assert_eq!(final_mem.len(), 10);

        let on_disk = load_favorites_from_path(&file);
        assert_eq!(on_disk.len(), 10);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
