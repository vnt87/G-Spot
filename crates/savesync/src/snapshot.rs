//! Snapshot packing, hashing and safe restore.

use crate::paths::{LocalFile, Roots, resolve_entry};
use crate::{Result, hex};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::Path;
use std::time::UNIX_EPOCH;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

pub const SNAPSHOT_VERSION: u32 = 1;

/// The sidecar written next to each snapshot archive. Its presence means the
/// archive upload finished.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotMeta {
    pub version: u32,
    pub key: String,
    pub hash: String,
    #[serde(default)]
    pub parents: Vec<String>,
    pub device_id: String,
    pub device_name: String,
    pub created_utc: i64,
    pub size: u64,
    pub file_count: usize,
}

impl SnapshotMeta {
    /// File stem shared by the archive and its sidecar. Sorts by creation time.
    pub fn id(&self) -> String {
        let device: String = self.device_id.chars().take(8).collect();
        let hash: String = self.hash.chars().take(8).collect();
        format!("{:012}-{device}-{hash}", self.created_utc.max(0))
    }
}

/// What the save set looks like right now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fingerprint {
    pub hash: String,
    pub size: u64,
    pub files: usize,
    /// Newest file modification time, seconds since the epoch.
    pub newest_mtime: Option<i64>,
}

fn combine(entries: &mut [(String, String)]) -> String {
    entries.sort();
    let mut hasher = Sha256::new();
    for (name, digest) in entries.iter() {
        hasher.update(name.as_bytes());
        hasher.update([0]);
        hasher.update(digest.as_bytes());
        hasher.update([b'\n']);
    }
    hex(&hasher.finalize())
}

fn hash_reader(reader: &mut impl Read) -> io::Result<(String, u64)> {
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let read = reader.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        total += read as u64;
    }
    Ok((hex(&hasher.finalize()), total))
}

pub fn fingerprint(files: &[LocalFile]) -> Result<Fingerprint> {
    let mut entries = Vec::with_capacity(files.len());
    let mut size = 0u64;
    let mut newest: Option<i64> = None;
    for file in files {
        let mut handle = File::open(&file.path)
            .map_err(|error| format!("Couldn't read {}. {error}", file.path.display()))?;
        let (digest, bytes) = hash_reader(&mut handle)
            .map_err(|error| format!("Couldn't read {}. {error}", file.path.display()))?;
        size += bytes;
        if let Ok(modified) = fs::metadata(&file.path).and_then(|meta| meta.modified()) {
            if let Ok(since) = modified.duration_since(UNIX_EPOCH) {
                let secs = since.as_secs() as i64;
                newest = Some(newest.map_or(secs, |current| current.max(secs)));
            }
        }
        entries.push((file.name.clone(), digest));
    }
    Ok(Fingerprint {
        hash: combine(&mut entries),
        size,
        files: files.len(),
        newest_mtime: newest,
    })
}

fn zip_error(error: zip::result::ZipError) -> String {
    format!("Couldn't use the snapshot archive. {error}")
}

pub fn write_snapshot(files: &[LocalFile], dest: &Path) -> Result<()> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let out = File::create(dest)
        .map_err(|error| format!("Couldn't write {}. {error}", dest.display()))?;
    let mut writer = ZipWriter::new(out);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for file in files {
        writer.start_file(file.name.as_str(), options).map_err(zip_error)?;
        let mut source = File::open(&file.path)
            .map_err(|error| format!("Couldn't read {}. {error}", file.path.display()))?;
        io::copy(&mut source, &mut writer)
            .map_err(|error| format!("Couldn't read {}. {error}", file.path.display()))?;
    }
    writer.finish().map_err(zip_error)?;
    Ok(())
}

/// The tree hash of an archive, computed with the same algorithm as
/// [`fingerprint`] so a pulled snapshot can be verified before it is applied.
pub fn archive_hash(zip_path: &Path) -> Result<String> {
    let file = File::open(zip_path)
        .map_err(|error| format!("Couldn't read {}. {error}", zip_path.display()))?;
    let mut archive = ZipArchive::new(file).map_err(zip_error)?;
    let mut entries = Vec::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(zip_error)?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().to_string();
        let (digest, _) = hash_reader(&mut entry).map_err(|error| error.to_string())?;
        entries.push((name, digest));
    }
    Ok(combine(&mut entries))
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct RestoreReport {
    pub written: usize,
    pub removed: usize,
}

/// Applies an archive to this PC. Every entry is validated and mapped through
/// `roots` first; nothing is written if any entry is unsafe or has no local
/// folder. Local save files that are not in the archive are removed so the
/// result matches the snapshot exactly (callers back up first).
pub fn restore_snapshot(
    zip_path: &Path,
    roots: &Roots,
    current: &[LocalFile],
) -> Result<RestoreReport> {
    let file = File::open(zip_path)
        .map_err(|error| format!("Couldn't read {}. {error}", zip_path.display()))?;
    let mut archive = ZipArchive::new(file).map_err(zip_error)?;

    let mut plan = Vec::new();
    let mut names = HashSet::new();
    for index in 0..archive.len() {
        let entry = archive.by_index(index).map_err(zip_error)?;
        if entry.is_dir() {
            continue;
        }
        let destination = resolve_entry(entry.name(), roots)?;
        names.insert(entry.name().to_string());
        plan.push((index, destination));
    }

    let mut report = RestoreReport::default();
    for (index, destination) in plan {
        let mut entry = archive.by_index(index).map_err(zip_error)?;
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent)
                .map_err(|error| format!("Couldn't create {}. {error}", parent.display()))?;
        }
        let mut temporary = destination.clone().into_os_string();
        temporary.push(".gspot-tmp");
        let temporary = std::path::PathBuf::from(temporary);
        {
            let mut out = File::create(&temporary)
                .map_err(|error| format!("Couldn't write {}. {error}", temporary.display()))?;
            io::copy(&mut entry, &mut out)
                .map_err(|error| format!("Couldn't write {}. {error}", temporary.display()))?;
        }
        if destination.exists() {
            let _ = fs::remove_file(&destination);
        }
        fs::rename(&temporary, &destination)
            .map_err(|error| format!("Couldn't write {}. {error}", destination.display()))?;
        report.written += 1;
    }

    for local in current {
        if !names.contains(&local.name) && fs::remove_file(&local.path).is_ok() {
            report.removed += 1;
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::expand;
    use std::io::Write;
    use tempfile::tempdir;

    fn roots_for(dir: &Path) -> Roots {
        Roots::new().with("home", dir)
    }

    fn write(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    #[test]
    fn hash_ignores_location_but_not_content() {
        let a = tempdir().unwrap();
        let b = tempdir().unwrap();
        write(&a.path().join("Game/s1.dat"), "one");
        write(&b.path().join("Game/s1.dat"), "one");
        let fa = fingerprint(&expand("<home>/Game", &roots_for(a.path()))).unwrap();
        let fb = fingerprint(&expand("<home>/Game", &roots_for(b.path()))).unwrap();
        assert_eq!(fa.hash, fb.hash);
        write(&b.path().join("Game/s1.dat"), "two");
        let fc = fingerprint(&expand("<home>/Game", &roots_for(b.path()))).unwrap();
        assert_ne!(fa.hash, fc.hash);
    }

    #[test]
    fn archive_hash_matches_fingerprint_and_restore_round_trips() {
        let source = tempdir().unwrap();
        write(&source.path().join("Game/a.sav"), "alpha");
        write(&source.path().join("Game/sub/b.sav"), "beta");
        let files = expand("<home>/Game", &roots_for(source.path()));
        let fp = fingerprint(&files).unwrap();

        let work = tempdir().unwrap();
        let zip = work.path().join("snap.zip");
        write_snapshot(&files, &zip).unwrap();
        assert_eq!(archive_hash(&zip).unwrap(), fp.hash);

        let target = tempdir().unwrap();
        write(&target.path().join("Game/stale.sav"), "stale");
        let roots = roots_for(target.path());
        let current = expand("<home>/Game", &roots);
        let report = restore_snapshot(&zip, &roots, &current).unwrap();
        assert_eq!(report.written, 2);
        assert_eq!(report.removed, 1);
        assert!(!target.path().join("Game/stale.sav").exists());
        let after = fingerprint(&expand("<home>/Game", &roots)).unwrap();
        assert_eq!(after.hash, fp.hash);
    }

    #[test]
    fn restore_rejects_zip_slip_entries_without_writing_anything() {
        let work = tempdir().unwrap();
        let zip_path = work.path().join("evil.zip");
        {
            let mut writer = ZipWriter::new(File::create(&zip_path).unwrap());
            let options =
                SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
            writer.start_file("home/ok.txt", options).unwrap();
            writer.write_all(b"ok").unwrap();
            writer.start_file("home/../escaped.txt", options).unwrap();
            writer.write_all(b"bad").unwrap();
            writer.finish().unwrap();
        }
        let target = tempdir().unwrap();
        let error = restore_snapshot(&zip_path, &roots_for(target.path()), &[]).unwrap_err();
        assert!(error.contains("unsafe"), "{error}");
        assert!(!target.path().join("ok.txt").exists());
        assert!(!target.path().parent().unwrap().join("escaped.txt").exists());
    }

    #[test]
    fn snapshot_ids_sort_by_time() {
        let make = |created| SnapshotMeta {
            version: 1,
            key: "k".into(),
            hash: "abcdef0123456789".into(),
            parents: vec![],
            device_id: "deadbeefcafe".into(),
            device_name: "pc".into(),
            created_utc: created,
            size: 1,
            file_count: 1,
        };
        assert!(make(9).id() < make(10).id());
        assert_eq!(make(10).id(), "000000000010-deadbeef-abcdef01");
    }
}
