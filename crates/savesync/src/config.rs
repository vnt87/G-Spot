//! `savesync.json`: everything sync needs to remember on this PC.
//! It is a separate file because the Tauri app rewrites `state.json` from a
//! fixed field set and would drop fields it doesn't know.

use crate::{DEFAULT_SIZE_CAP_MB, Result, hex};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

pub const CONFIG_VERSION: u32 = 1;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct GameSync {
    pub enabled: bool,
    /// The shared identity of this game across PCs.
    pub key: Option<String>,
    /// A save folder the user picked, used when no manifest entry matches.
    pub manual_dir: Option<String>,
    /// The content hash this PC last synced.
    pub baseline: Option<String>,
    pub last_status: Option<String>,
    pub last_synced_utc: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct SyncConfig {
    pub version: u32,
    pub enabled: bool,
    pub folder: Option<String>,
    pub device_id: String,
    pub device_name: String,
    pub size_cap_mb: u64,
    pub manifest_etag: Option<String>,
    pub manifest_fetched_utc: Option<i64>,
    pub games: BTreeMap<String, GameSync>,
    /// Games whose push failed and should be retried.
    pub pending_pushes: Vec<String>,
}

impl Default for SyncConfig {
    fn default() -> Self {
        Self {
            version: CONFIG_VERSION,
            enabled: false,
            folder: None,
            device_id: String::new(),
            device_name: String::new(),
            size_cap_mb: DEFAULT_SIZE_CAP_MB,
            manifest_etag: None,
            manifest_fetched_utc: None,
            games: BTreeMap::new(),
            pending_pushes: Vec::new(),
        }
    }
}

/// A random-looking id with no extra dependency: hash time, process id and a
/// stack address.
pub fn new_device_id() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let marker = 0u8;
    let mut hasher = Sha256::new();
    hasher.update(nanos.to_le_bytes());
    hasher.update(std::process::id().to_le_bytes());
    hasher.update((&marker as *const u8 as usize).to_le_bytes());
    hex(&hasher.finalize())[..16].to_string()
}

impl SyncConfig {
    /// Reads the file, or returns defaults when it doesn't exist. Always
    /// returns a config with a device id and name.
    pub fn load(path: &Path, default_device_name: &str) -> Result<SyncConfig> {
        let mut config = match fs::read_to_string(path) {
            Ok(text) => serde_json::from_str::<SyncConfig>(&text)
                .map_err(|error| format!("Couldn't read {}. {error}", path.display()))?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => SyncConfig::default(),
            Err(error) => return Err(format!("Couldn't read {}. {error}", path.display())),
        };
        if config.version > CONFIG_VERSION {
            return Err("Save sync settings were made by a newer G-Spot.".into());
        }
        if config.device_id.trim().is_empty() {
            config.device_id = new_device_id();
        }
        if config.device_name.trim().is_empty() {
            config.device_name = default_device_name.trim().to_string();
        }
        if config.device_name.is_empty() {
            config.device_name = "This PC".into();
        }
        if config.size_cap_mb == 0 {
            config.size_cap_mb = DEFAULT_SIZE_CAP_MB;
        }
        Ok(config)
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let json = serde_json::to_string_pretty(self).map_err(|error| error.to_string())?;
        let mut temporary = path.as_os_str().to_owned();
        temporary.push(".tmp");
        let temporary = std::path::PathBuf::from(temporary);
        fs::write(&temporary, json + "\n")
            .map_err(|error| format!("Couldn't write {}. {error}", temporary.display()))?;
        fs::rename(&temporary, path)
            .map_err(|error| format!("Couldn't write {}. {error}", path.display()))
    }

    pub fn game(&self, id: &str) -> Option<&GameSync> {
        self.games.get(id)
    }

    pub fn game_mut(&mut self, id: &str) -> &mut GameSync {
        self.games.entry(id.to_string()).or_default()
    }

    pub fn size_cap_bytes(&self) -> u64 {
        self.size_cap_mb.saturating_mul(1024 * 1024)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn missing_file_gives_defaults_with_identity() {
        let dir = tempdir().unwrap();
        let config = SyncConfig::load(&dir.path().join("savesync.json"), "DESKTOP-1").unwrap();
        assert!(!config.enabled);
        assert_eq!(config.device_name, "DESKTOP-1");
        assert_eq!(config.device_id.len(), 16);
        assert_eq!(config.size_cap_mb, 200);
    }

    #[test]
    fn save_and_load_round_trip_keeps_identity() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("savesync.json");
        let mut config = SyncConfig::load(&path, "PC").unwrap();
        config.enabled = true;
        config.folder = Some(r"\\nas\saves".into());
        config.game_mut("gog-1").baseline = Some("abc".into());
        config.save(&path).unwrap();
        let again = SyncConfig::load(&path, "other").unwrap();
        assert_eq!(config, again);
    }

    #[test]
    fn device_ids_differ() {
        assert_ne!(new_device_id(), {
            std::thread::sleep(std::time::Duration::from_millis(2));
            new_device_id()
        });
    }

    #[test]
    fn newer_versions_are_refused() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("savesync.json");
        fs::write(&path, r#"{"version": 99}"#).unwrap();
        assert!(SyncConfig::load(&path, "PC").is_err());
    }
}
