use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::models::PersistedState;

pub fn config_dir() -> PathBuf {
    let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    base.join("stream-any")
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
    let json = serde_json::to_vec_pretty(state)
        .map_err(|e| format!("Failed to serialize state: {e}"))?;
    fs::write(&tmp, json).map_err(|e| format!("Failed to write state: {e}"))?;
    fs::rename(&tmp, &path).map_err(|e| format!("Failed to finalize state save: {e}"))?;
    Ok(())
}

pub fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
