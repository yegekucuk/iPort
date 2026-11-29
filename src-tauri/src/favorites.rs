use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

const FAVORITES_FILE_NAME: &str = "favorites.json";
static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Default, Serialize, Deserialize)]
struct FavoritesFile {
    version: u32,
    keys: Vec<String>,
}

pub fn resolve_favorites_path(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .app_config_dir()
        .ok()
        .map(|dir| dir.join(FAVORITES_FILE_NAME))
}

pub fn normalize_favorite_key(key: &str) -> Option<String> {
    let trimmed = key.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_ascii_lowercase())
    }
}

pub fn load_favorites_from_path(path: &Path) -> HashSet<String> {
    let Ok(raw) = fs::read_to_string(path) else {
        return HashSet::new();
    };
    let Ok(parsed) = serde_json::from_str::<FavoritesFile>(&raw) else {
        return HashSet::new();
    };
    parsed
        .keys
        .into_iter()
        .filter_map(|k| normalize_favorite_key(&k))
        .collect()
}

pub fn save_favorites_to_path(path: &Path, favorites: &HashSet<String>) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("Failed to create config directory: {err}"))?;
    }

    let mut keys: Vec<String> = favorites.iter().cloned().collect();
    keys.sort();

    let payload = FavoritesFile { version: 1, keys };
    let serialized = serde_json::to_string_pretty(&payload)
        .map_err(|err| format!("Failed to serialize favorites: {err}"))?;

    let tmp_seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_name = format!(
        "{}.{}.{}.tmp",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(FAVORITES_FILE_NAME),
        std::process::id(),
        tmp_seq
    );
    let tmp_path = path.with_file_name(tmp_name);

    if let Err(err) = fs::write(&tmp_path, &serialized) {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!("Failed to write favorites file: {err}"));
    }

    if let Err(rename_err) = fs::rename(&tmp_path, path) {
        #[cfg(target_os = "windows")]
        {
            // On Windows, `fs::rename` can fail when replacing an existing destination.
            // Fall back to overwriting the destination directly before removing the temp file.
            let write_res = fs::write(path, &serialized);
            let _ = fs::remove_file(&tmp_path);
            return write_res.map_err(|err| {
                format!("Failed to persist favorites file ({rename_err}; fallback: {err})")
            });
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = fs::remove_file(&tmp_path);
            return Err(format!("Failed to persist favorites file: {rename_err}"));
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn saves_and_loads_normalized_favorites_round_trip() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("iport-fav-test-{nanos}"));
        let file = dir.join("favorites.json");

        let mut favs = HashSet::new();
        favs.insert("tcp:3000:project:web-admin".to_string());
        favs.insert("tcp:5432:docker:postgres-dev".to_string());

        save_favorites_to_path(&file, &favs).expect("save favorites");
        let loaded = load_favorites_from_path(&file);
        assert_eq!(loaded, favs);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_or_corrupt_file_returns_empty_set() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("iport-fav-corrupt-{nanos}"));
        let file = dir.join("favorites.json");
        assert!(load_favorites_from_path(&file).is_empty());

        fs::create_dir_all(&dir).unwrap();
        fs::write(&file, "{not valid json").unwrap();
        assert!(load_favorites_from_path(&file).is_empty());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn cleans_up_temp_file_when_rename_fails() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let parent = std::env::temp_dir().join(format!("iport-fav-err-{nanos}"));
        let dir_target = parent.join("favorites.json");
        fs::create_dir_all(&dir_target).unwrap();

        let mut favs = HashSet::new();
        favs.insert("tcp:3000:proc:node".to_string());

        let res = save_favorites_to_path(&dir_target, &favs);
        assert!(res.is_err());

        let remaining_tmp: Vec<_> = fs::read_dir(&parent)
            .unwrap()
            .flatten()
            .filter(|entry| entry.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(
            remaining_tmp.is_empty(),
            "temp files should be cleaned up on save failure"
        );

        let _ = fs::remove_dir_all(&parent);
    }
}
