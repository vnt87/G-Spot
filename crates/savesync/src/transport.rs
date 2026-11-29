//! Where snapshots live. The folder backend is the only one in v1; the trait
//! leaves room for direct p2p or WebDAV.

use crate::snapshot::SnapshotMeta;
use crate::{Result, slug};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DeviceInfo {
    pub id: String,
    pub name: String,
    pub last_seen_utc: i64,
}

/// A game that already has snapshots in the sync folder.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RemoteGame {
    pub key: String,
    pub snapshots: usize,
    pub newest_utc: i64,
    pub device_name: String,
}

pub trait Transport {
    /// Fails if the destination can't be reached within `timeout`.
    fn check(&self, timeout: Duration) -> Result<()>;
    fn list_games(&self) -> Result<Vec<RemoteGame>>;
    /// Complete snapshots for one key, oldest first.
    fn list_snapshots(&self, key: &str) -> Result<Vec<SnapshotMeta>>;
    fn put_snapshot(&self, meta: &SnapshotMeta, zip: &Path) -> Result<()>;
    fn get_snapshot(&self, meta: &SnapshotMeta, dest: &Path) -> Result<()>;
    fn delete_snapshot(&self, meta: &SnapshotMeta) -> Result<()>;
    fn put_device(&self, device: &DeviceInfo) -> Result<()>;
}

pub struct FolderTransport {
    root: PathBuf,
}

impl FolderTransport {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    fn game_dir(&self, key: &str) -> PathBuf {
        self.root.join("games").join(slug(key))
    }

    fn read_metas(dir: &Path) -> Vec<SnapshotMeta> {
        let Ok(entries) = fs::read_dir(dir) else {
            return Vec::new();
        };
        let mut metas = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
                continue;
            }
            let Ok(text) = fs::read_to_string(&path) else {
                continue;
            };
            let Ok(meta) = serde_json::from_str::<SnapshotMeta>(&text) else {
                continue;
            };
            if path.with_extension("zip").is_file() {
                metas.push(meta);
            }
        }
        metas.sort_by_key(SnapshotMeta::id);
        metas
    }
}

fn io_error(action: &str, path: &Path, error: std::io::Error) -> String {
    format!("Couldn't {action} {}. {error}", path.display())
}

/// Writes a file under a temporary name and renames it into place, so other
/// devices never see a partly written file.
fn write_atomic(dest: &Path, write: impl FnOnce(&Path) -> std::io::Result<()>) -> Result<()> {
    let mut temporary = dest.as_os_str().to_owned();
    temporary.push(".part");
    let temporary = PathBuf::from(temporary);
    write(&temporary).map_err(|error| io_error("write", &temporary, error))?;
    fs::rename(&temporary, dest).map_err(|error| io_error("write", dest, error))
}

impl Transport for FolderTransport {
    fn check(&self, timeout: Duration) -> Result<()> {
        let root = self.root.clone();
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = sender.send(fs::read_dir(&root).map(|_| ()));
        });
        match receiver.recv_timeout(timeout) {
            Ok(Ok(())) => Ok(()),
            Ok(Err(error)) => Err(format!(
                "Couldn't open the sync folder {}. {error}",
                self.root.display()
            )),
            Err(_) => Err(format!(
                "The sync folder {} didn't respond.",
                self.root.display()
            )),
        }
    }

    fn list_games(&self) -> Result<Vec<RemoteGame>> {
        let games = self.root.join("games");
        let Ok(entries) = fs::read_dir(&games) else {
            return Ok(Vec::new());
        };
        let mut out = Vec::new();
        for entry in entries.flatten() {
            let metas = Self::read_metas(&entry.path());
            let Some(newest) = metas.last() else {
                continue;
            };
            out.push(RemoteGame {
                key: newest.key.clone(),
                snapshots: metas.len(),
                newest_utc: newest.created_utc,
                device_name: newest.device_name.clone(),
            });
        }
        out.sort_by(|a, b| a.key.to_lowercase().cmp(&b.key.to_lowercase()));
        Ok(out)
    }

    fn list_snapshots(&self, key: &str) -> Result<Vec<SnapshotMeta>> {
        let mut metas = Self::read_metas(&self.game_dir(key));
        metas.retain(|meta| meta.key == key);
        Ok(metas)
    }

    fn put_snapshot(&self, meta: &SnapshotMeta, zip: &Path) -> Result<()> {
        let dir = self.game_dir(&meta.key);
        fs::create_dir_all(&dir).map_err(|error| io_error("create", &dir, error))?;
        let archive = dir.join(format!("{}.zip", meta.id()));
        write_atomic(&archive, |temporary| fs::copy(zip, temporary).map(|_| ()))?;
        // The sidecar is the commit marker, so it is written last.
        let sidecar = dir.join(format!("{}.json", meta.id()));
        let json = serde_json::to_string_pretty(meta).map_err(|error| error.to_string())?;
        write_atomic(&sidecar, |temporary| fs::write(temporary, json + "\n"))
    }

    fn get_snapshot(&self, meta: &SnapshotMeta, dest: &Path) -> Result<()> {
        let archive = self.game_dir(&meta.key).join(format!("{}.zip", meta.id()));
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|error| io_error("create", parent, error))?;
        }
        fs::copy(&archive, dest)
            .map(|_| ())
            .map_err(|error| io_error("read", &archive, error))
    }

    fn delete_snapshot(&self, meta: &SnapshotMeta) -> Result<()> {
        let dir = self.game_dir(&meta.key);
        let sidecar = dir.join(format!("{}.json", meta.id()));
        fs::remove_file(&sidecar).map_err(|error| io_error("remove", &sidecar, error))?;
        let archive = dir.join(format!("{}.zip", meta.id()));
        fs::remove_file(&archive).map_err(|error| io_error("remove", &archive, error))
    }

    fn put_device(&self, device: &DeviceInfo) -> Result<()> {
        let dir = self.root.join("devices");
        fs::create_dir_all(&dir).map_err(|error| io_error("create", &dir, error))?;
        let file = dir.join(format!("{}.json", slug(&device.id)));
        let json = serde_json::to_string_pretty(device).map_err(|error| error.to_string())?;
        write_atomic(&file, |temporary| fs::write(temporary, json + "\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn meta(key: &str, created: i64, device: &str) -> SnapshotMeta {
        SnapshotMeta {
            version: 1,
            key: key.into(),
            hash: format!("hash{created}"),
            parents: vec![],
            device_id: device.into(),
            device_name: device.into(),
            created_utc: created,
            size: 3,
            file_count: 1,
        }
    }

    #[test]
    fn put_list_get_delete_round_trip() {
        let root = tempdir().unwrap();
        let work = tempdir().unwrap();
        let zip = work.path().join("a.zip");
        fs::write(&zip, b"zipdata").unwrap();
        let transport = FolderTransport::new(root.path());

        let first = meta("Foo Game", 10, "aaaaaaaa");
        let second = meta("Foo Game", 20, "bbbbbbbb");
        transport.put_snapshot(&second, &zip).unwrap();
        transport.put_snapshot(&first, &zip).unwrap();

        let listed = transport.list_snapshots("Foo Game").unwrap();
        assert_eq!(listed, vec![first.clone(), second.clone()]);
        assert!(transport.list_snapshots("Other").unwrap().is_empty());

        let games = transport.list_games().unwrap();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].key, "Foo Game");
        assert_eq!(games[0].snapshots, 2);

        let out = work.path().join("copy.zip");
        transport.get_snapshot(&first, &out).unwrap();
        assert_eq!(fs::read(&out).unwrap(), b"zipdata");

        transport.delete_snapshot(&first).unwrap();
        assert_eq!(transport.list_snapshots("Foo Game").unwrap(), vec![second]);
    }

    #[test]
    fn snapshots_without_a_sidecar_are_invisible() {
        let root = tempdir().unwrap();
        let transport = FolderTransport::new(root.path());
        let dir = root.path().join("games/foo-game");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("000000000010-aaaaaaaa-hash10.zip"), b"x").unwrap();
        assert!(transport.list_snapshots("Foo Game").unwrap().is_empty());
        // A sidecar without its archive is also ignored.
        fs::write(
            dir.join("000000000011-aaaaaaaa-hash11.json"),
            serde_json::to_string(&meta("Foo Game", 11, "aaaaaaaa")).unwrap(),
        )
        .unwrap();
        assert!(transport.list_snapshots("Foo Game").unwrap().is_empty());
    }

    #[test]
    fn check_reports_a_missing_folder() {
        let root = tempdir().unwrap();
        let missing = FolderTransport::new(root.path().join("nope"));
        assert!(missing.check(Duration::from_secs(2)).is_err());
        assert!(
            FolderTransport::new(root.path())
                .check(Duration::from_secs(2))
                .is_ok()
        );
    }
}
