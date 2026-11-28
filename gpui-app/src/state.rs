//! `state.json`: last selection and preferences, stored beside the library.
//! Keys are snake_case like the Tauri build; unknown keys (SteamGridDB key,
//! language, pending uninstalls, ...) are carried through untouched.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct State {
    #[serde(default)]
    pub last_id: Option<String>,
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

fn default_theme() -> String {
    "night".into()
}

impl Default for State {
    fn default() -> Self {
        Self {
            last_id: None,
            theme: default_theme(),
            extra: Map::new(),
        }
    }
}

pub fn state_path(library: &Path) -> PathBuf {
    library.with_file_name("state.json")
}

/// A missing or unreadable state file just means defaults; it never blocks startup.
pub fn load(path: &Path) -> State {
    fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

pub fn save(path: &Path, state: &State) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let mut text = serde_json::to_string_pretty(state).map_err(|e| e.to_string())?;
    text.push('\n');
    fs::write(path, text).map_err(|e| format!("Couldn't save your settings. {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_unknown_keys() {
        let text = r#"{"last_id":"a","theme":"skeu","language":"vi","hide_cover_labels":true}"#;
        let state: State = serde_json::from_str(text).unwrap();
        assert_eq!(state.theme, "skeu");
        let out = serde_json::to_string(&state).unwrap();
        assert!(out.contains("\"language\":\"vi\"") && out.contains("hide_cover_labels"));
    }

    #[test]
    fn defaults_to_night() {
        let state: State = serde_json::from_str("{}").unwrap();
        assert_eq!(state.theme, "night");
    }
}
