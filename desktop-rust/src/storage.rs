use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::models::{HomeCache, PersistedState};

pub fn config_dir() -> PathBuf {
    let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    base.join("stream-any")
}

pub fn cache_dir() -> PathBuf {
    let base = dirs::cache_dir().unwrap_or_else(config_dir);
    base.join("stream-any")
}

pub fn home_cache_path() -> PathBuf {
    cache_dir().join("home-cache.json")
}

pub fn posters_cache_dir() -> PathBuf {
    cache_dir().join("posters")
}

pub fn video_cache_dir() -> PathBuf {
    cache_dir().join("video-cache")
}

pub fn video_cache_bytes() -> u64 {
    path_size_bytes(&video_cache_dir())
}

pub fn clear_video_cache() {
    let _ = fs::remove_dir_all(video_cache_dir());
}

pub fn state_file_path() -> PathBuf {
    config_dir().join("state.json")
}

pub fn downloads_dir() -> PathBuf {
    let base = dirs::download_dir().unwrap_or_else(config_dir);
    base.join("StreamAny")
}

pub fn load_state() -> PersistedState {
    let path = state_file_path();
    let Ok(raw) = fs::read_to_string(&path) else {
        return PersistedState::default();
    };
    serde_json::from_str::<PersistedState>(&raw).unwrap_or_default()
}

pub fn save_state(state: &PersistedState) -> Result<(), String> {
    let dir = config_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create config dir: {e}"))?;
    let path = state_file_path();
    let tmp = dir.join("state.json.tmp");
    let json = serde_json::to_vec(state)
        .map_err(|e| format!("Failed to serialize state: {e}"))?;
    fs::write(&tmp, json).map_err(|e| format!("Failed to write state: {e}"))?;
    fs::rename(&tmp, &path).map_err(|e| format!("Failed to finalize state save: {e}"))?;
    Ok(())
}

/// Persists pre-serialized `state.json` bytes on a background thread without cloning the full struct.
pub fn save_state_bytes_async(json: Vec<u8>) {
    static SAVE_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    let _ = std::thread::Builder::new()
        .name("stream-any-state-save".into())
        .stack_size(512 * 1024)
        .spawn(move || {
            let _guard = SAVE_LOCK.get_or_init(|| Mutex::new(())).lock();
            let dir = config_dir();
            if fs::create_dir_all(&dir).is_err() {
                return;
            }
            let path = state_file_path();
            let tmp = dir.join("state.json.tmp");
            if fs::write(&tmp, &json).is_ok() {
                let _ = fs::rename(&tmp, &path);
            }
        });
}

pub fn load_home_cache() -> HomeCache {
    let path = home_cache_path();
    let Ok(raw) = fs::read_to_string(&path) else {
        return HomeCache::default();
    };
    serde_json::from_str::<HomeCache>(&raw).unwrap_or_default()
}

pub fn save_home_cache(cache: &HomeCache) -> Result<(), String> {
    let dir = cache_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create cache dir: {e}"))?;
    let path = home_cache_path();
    let tmp = dir.join("home-cache.json.tmp");
    let json = serde_json::to_vec(cache)
        .map_err(|e| format!("Failed to serialize home cache: {e}"))?;
    fs::write(&tmp, json).map_err(|e| format!("Failed to write home cache: {e}"))?;
    fs::rename(&tmp, &path).map_err(|e| format!("Failed to finalize home cache: {e}"))?;
    Ok(())
}

pub fn disk_cache_bytes() -> u64 {
    let hc = fs::metadata(home_cache_path()).map(|m| m.len()).unwrap_or(0);
    hc.saturating_add(path_size_bytes(&posters_cache_dir()))
        .saturating_add(video_cache_bytes())
}

pub fn clear_disk_cache() {
    let _ = fs::remove_file(home_cache_path());
    let _ = fs::remove_dir_all(posters_cache_dir());
    clear_video_cache();
}

fn path_size_bytes(path: &Path) -> u64 {
    let mut total = 0u64;
    let Ok(entries) = fs::read_dir(path) else {
        return 0;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if let Ok(m) = entry.metadata() {
            if m.is_file() {
                total = total.saturating_add(m.len());
            } else if m.is_dir() {
                total = total.saturating_add(path_size_bytes(&p));
            }
        }
    }
    total
}

pub fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
