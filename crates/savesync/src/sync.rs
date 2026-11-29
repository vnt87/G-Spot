//! Orchestration: resolve a game's saves, decide, then push or pull.

use crate::config::SyncConfig;
use crate::engine::{self, ConflictPolicy, Decision};
use crate::manifest::{Manifest, ManifestGame};
use crate::paths::{self, CUSTOM, LocalFile, Roots};
use crate::snapshot::{
    Fingerprint, SNAPSHOT_VERSION, SnapshotMeta, archive_hash, fingerprint, restore_snapshot,
    write_snapshot,
};
use crate::transport::{DeviceInfo, Transport};
use crate::{KEEP_VERSIONS, Result, eligible, slug};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

const CHECK_TIMEOUT: Duration = Duration::from_secs(5);

/// Everything a sync run needs from the host.
pub struct Env<'a> {
    /// Holds `savesync/backups` and `savesync/tmp`.
    pub data_dir: &'a Path,
    pub transport: &'a dyn Transport,
    pub manifest: Option<&'a Manifest>,
    /// Folder placeholders for this PC (see [`Roots::windows_from_env`]).
    pub roots: Roots,
    pub now: i64,
    /// Sync is refused while the game process is running.
    pub game_running: bool,
}

pub struct GameRef<'a> {
    pub id: &'a str,
    pub title: &'a str,
    pub exe: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Action {
    Sync,
    Push,
    Pull,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Choice {
    KeepLocal,
    UseRemote,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ChoiceReason {
    FirstSync,
    Conflict,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalSummary {
    pub size: u64,
    pub files: usize,
    pub newest_utc: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteSummary {
    pub device_name: String,
    pub created_utc: i64,
    pub size: u64,
    pub files: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Outcome {
    UpToDate,
    Pushed { conflict: bool },
    Pulled { conflict: bool, backup: Option<String> },
    Restored { backup: Option<String> },
    NeedsChoice {
        reason: ChoiceReason,
        local: LocalSummary,
        remote: RemoteSummary,
    },
    Skipped { reason: String },
    TooLarge { size: u64, cap: u64 },
    NeedsLocation,
    Unsupported,
    Unreachable { message: String },
}

impl Outcome {
    /// The short status string stored per game and shown as a card badge.
    pub fn status(&self) -> Option<&'static str> {
        match self {
            Outcome::UpToDate
            | Outcome::Pushed { .. }
            | Outcome::Pulled { .. }
            | Outcome::Restored { .. } => Some("synced"),
            Outcome::NeedsChoice {
                reason: ChoiceReason::Conflict,
                ..
            } => Some("conflict"),
            Outcome::NeedsChoice { .. } => Some("needs-choice"),
            Outcome::TooLarge { .. } => Some("too-large"),
            Outcome::NeedsLocation => Some("needs-location"),
            Outcome::Unsupported => Some("unsupported"),
            Outcome::Unreachable { .. } => Some("offline"),
            Outcome::Skipped { .. } => None,
        }
    }
}

struct Ready {
    key: String,
    roots: Roots,
    patterns: Vec<String>,
    files: Vec<LocalFile>,
    /// `None` when this PC has no save files for the game.
    fp: Option<Fingerprint>,
    snaps: Vec<SnapshotMeta>,
}

enum Prep {
    Ready(Box<Ready>),
    Done(Outcome),
}

fn skipped(reason: &str) -> Prep {
    Prep::Done(Outcome::Skipped {
        reason: reason.into(),
    })
}

pub fn find_manifest_game<'a>(
    manifest: &'a Manifest,
    game: &GameRef,
    key: Option<&str>,
) -> Option<(&'a String, &'a ManifestGame)> {
    if let Some(key) = key {
        if let Some(found) = manifest.find_by_name(key) {
            return Some(found);
        }
    }
    if let Some(id) = game.id.strip_prefix("gog-") {
        if let Some(found) = manifest.find_by_gog_id(id) {
            return Some(found);
        }
    }
    manifest.find_by_title(game.title)
}

/// The key a game would sync under, and whether a manifest entry matched.
pub fn suggest_key(env_manifest: Option<&Manifest>, game: &GameRef, current: Option<&str>) -> String {
    if let Some(current) = current.filter(|key| !key.trim().is_empty()) {
        return current.to_string();
    }
    env_manifest
        .and_then(|manifest| find_manifest_game(manifest, game, None))
        .map(|(name, _)| name.clone())
        .unwrap_or_else(|| game.title.trim().to_string())
}

fn prepare(env: &Env, cfg: &SyncConfig, game: &GameRef) -> Result<Prep> {
    if !eligible(game.id, game.exe) {
        return Ok(skipped("The store handles this game's saves."));
    }
    if !cfg.enabled || cfg.folder.as_deref().is_none_or(|f| f.trim().is_empty()) {
        return Ok(skipped("Save sync is off."));
    }
    let Some(entry) = cfg.game(game.id).filter(|entry| entry.enabled) else {
        return Ok(skipped("Save sync is off for this game."));
    };
    if env.game_running {
        return Ok(skipped("The game is running."));
    }

    let key = suggest_key(env.manifest, game, entry.key.as_deref());
    let manual = entry
        .manual_dir
        .as_deref()
        .map(str::trim)
        .filter(|dir| !dir.is_empty());

    let mut roots = env.roots.clone();
    if !game.exe.trim().is_empty() {
        roots = roots.with_install(Path::new(game.exe.trim()));
    }
    let patterns: Vec<String> = if let Some(dir) = manual {
        roots = roots.with(CUSTOM, dir);
        vec![format!("<{CUSTOM}>")]
    } else {
        match env
            .manifest
            .and_then(|manifest| find_manifest_game(manifest, game, Some(&key)))
        {
            Some((_, found)) if !found.files.is_empty() => found.files.clone(),
            Some((_, found)) if found.has_registry => return Ok(Prep::Done(Outcome::Unsupported)),
            _ => return Ok(Prep::Done(Outcome::NeedsLocation)),
        }
    };

    let files = paths::expand_all(&patterns, &roots);
    let fp = if files.is_empty() {
        None
    } else {
        Some(fingerprint(&files)?)
    };
    if let Some(fp) = &fp {
        let cap = cfg.size_cap_bytes();
        if fp.size > cap {
            return Ok(Prep::Done(Outcome::TooLarge { size: fp.size, cap }));
        }
    }

    if let Err(message) = env.transport.check(CHECK_TIMEOUT) {
        return Ok(Prep::Done(Outcome::Unreachable { message }));
    }
    let snaps = env.transport.list_snapshots(&key)?;
    Ok(Prep::Ready(Box::new(Ready {
        key,
        roots,
        patterns,
        files,
        fp,
        snaps,
    })))
}

fn tmp_zip(env: &Env, tag: &str) -> PathBuf {
    env.data_dir
        .join("savesync")
        .join("tmp")
        .join(format!("{}-{tag}.zip", env.now))
}

fn backups_dir(data_dir: &Path, key: &str) -> PathBuf {
    data_dir.join("savesync").join("backups").join(slug(key))
}

fn backup_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("zip"))
        .collect();
    files.sort();
    files
}

/// Snapshots the current local saves so any overwrite can be undone.
fn make_backup(env: &Env, key: &str, files: &[LocalFile]) -> Result<Option<String>> {
    if files.is_empty() {
        return Ok(None);
    }
    let dir = backups_dir(env.data_dir, key);
    let mut stamp = env.now.max(0);
    let path = loop {
        let candidate = dir.join(format!("{stamp:012}.zip"));
        if !candidate.exists() {
            break candidate;
        }
        stamp += 1;
    };
    write_snapshot(files, &path)?;
    let existing = backup_files(&dir);
    if existing.len() > KEEP_VERSIONS {
        for old in &existing[..existing.len() - KEEP_VERSIONS] {
            let _ = fs::remove_file(old);
        }
    }
    Ok(path.file_stem().map(|s| s.to_string_lossy().into_owned()))
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BackupInfo {
    pub id: String,
    pub created_utc: i64,
    pub size: u64,
}

/// Local backups for a game, newest first.
pub fn list_backups(data_dir: &Path, key: &str) -> Vec<BackupInfo> {
    let mut out: Vec<BackupInfo> = backup_files(&backups_dir(data_dir, key))
        .into_iter()
        .filter_map(|path| {
            let id = path.file_stem()?.to_string_lossy().into_owned();
            let created_utc = id.parse().ok()?;
            let size = fs::metadata(&path).ok()?.len();
            Some(BackupInfo {
                id,
                created_utc,
                size,
            })
        })
        .collect();
    out.reverse();
    out
}

fn record(cfg: &mut SyncConfig, game: &GameRef, outcome: &Outcome, now: i64) {
    if cfg.game(game.id).is_none() {
        return;
    }
    if let Some(status) = outcome.status() {
        let entry = cfg.game_mut(game.id);
        entry.last_status = Some(status.into());
        if status == "synced" {
            entry.last_synced_utc = Some(now);
        }
    }
    if matches!(outcome, Outcome::Unreachable { .. }) {
        // A failed attempt after play should be retried later.
        if !cfg.pending_pushes.iter().any(|id| id == game.id) {
            cfg.pending_pushes.push(game.id.to_string());
        }
    } else if outcome.status().is_some() {
        cfg.pending_pushes.retain(|id| id != game.id);
    }
}

fn push_state(
    env: &Env,
    cfg: &mut SyncConfig,
    game: &GameRef,
    key: &str,
    files: &[LocalFile],
    fp: &Fingerprint,
    snaps: &[SnapshotMeta],
) -> Result<()> {
    let parents: Vec<String> = engine::heads(snaps).iter().map(SnapshotMeta::id).collect();
    let temporary = tmp_zip(env, "push");
    write_snapshot(files, &temporary)?;
    let meta = SnapshotMeta {
        version: SNAPSHOT_VERSION,
        key: key.to_string(),
        hash: fp.hash.clone(),
        parents,
        device_id: cfg.device_id.clone(),
        device_name: cfg.device_name.clone(),
        created_utc: env.now,
        size: fp.size,
        file_count: fp.files,
    };
    let result = env.transport.put_snapshot(&meta, &temporary);
    let _ = fs::remove_file(&temporary);
    result?;

    let mut all = snaps.to_vec();
    all.push(meta);
    prune_remote(env, &all);
    let _ = env.transport.put_device(&DeviceInfo {
        id: cfg.device_id.clone(),
        name: cfg.device_name.clone(),
        last_seen_utc: env.now,
    });
    cfg.game_mut(game.id).baseline = Some(fp.hash.clone());
    Ok(())
}

/// Keeps the newest few snapshots plus every unresolved head.
fn prune_remote(env: &Env, all: &[SnapshotMeta]) {
    let mut keep: Vec<String> = engine::heads(all).iter().map(SnapshotMeta::id).collect();
    let mut newest: Vec<&SnapshotMeta> = all.iter().collect();
    newest.sort_by_key(|snapshot| std::cmp::Reverse(snapshot.id()));
    keep.extend(newest.iter().take(KEEP_VERSIONS).map(|s| s.id()));
    for snapshot in all {
        if !keep.contains(&snapshot.id()) {
            let _ = env.transport.delete_snapshot(snapshot);
        }
    }
}

/// Applies a remote head. Returns the id of the local backup that was taken.
fn pull(
    env: &Env,
    cfg: &mut SyncConfig,
    game: &GameRef,
    ready: &Ready,
    head: &SnapshotMeta,
) -> Result<Option<String>> {
    let backup = make_backup(env, &ready.key, &ready.files)?;
    let temporary = tmp_zip(env, "pull");
    env.transport.get_snapshot(head, &temporary)?;
    let verified = archive_hash(&temporary).and_then(|hash| {
        if hash == head.hash {
            Ok(())
        } else {
            Err("The snapshot failed its integrity check, so it was not applied.".to_string())
        }
    });
    let restored = verified
        .and_then(|_| restore_snapshot(&temporary, &ready.roots, &ready.files).map(|_| ()));
    let _ = fs::remove_file(&temporary);
    restored?;
    cfg.game_mut(game.id).baseline = Some(head.hash.clone());

    // Several heads: record the merge so the folder has a single head again.
    if engine::heads(&ready.snaps).len() > 1 {
        let files = paths::expand_all(&ready.patterns, &ready.roots);
        if !files.is_empty() {
            let fp = fingerprint(&files)?;
            push_state(env, cfg, game, &ready.key, &files, &fp, &ready.snaps)?;
        }
    }
    Ok(backup)
}

fn local_summary(fp: &Fingerprint) -> LocalSummary {
    LocalSummary {
        size: fp.size,
        files: fp.files,
        newest_utc: fp.newest_mtime,
    }
}

fn remote_summary(head: &SnapshotMeta) -> RemoteSummary {
    RemoteSummary {
        device_name: head.device_name.clone(),
        created_utc: head.created_utc,
        size: head.size,
        files: head.file_count,
    }
}

fn finish(cfg: &mut SyncConfig, game: &GameRef, now: i64, outcome: Outcome) -> Outcome {
    record(cfg, game, &outcome, now);
    outcome
}

fn do_push(
    env: &Env,
    cfg: &mut SyncConfig,
    game: &GameRef,
    ready: &Ready,
    conflict: bool,
) -> Result<Outcome> {
    let Some(fp) = &ready.fp else {
        return Ok(Outcome::Skipped {
            reason: "No save files were found on this PC.".into(),
        });
    };
    push_state(env, cfg, game, &ready.key, &ready.files, fp, &ready.snaps)?;
    Ok(Outcome::Pushed { conflict })
}

fn do_pull(
    env: &Env,
    cfg: &mut SyncConfig,
    game: &GameRef,
    ready: &Ready,
    head: &SnapshotMeta,
    conflict: bool,
) -> Result<Outcome> {
    let backup = pull(env, cfg, game, ready, head)?;
    Ok(Outcome::Pulled { conflict, backup })
}

/// Runs one sync action for a game. The caller saves `cfg` afterwards.
pub fn run(env: &Env, cfg: &mut SyncConfig, game: &GameRef, action: Action) -> Result<Outcome> {
    let ready = match prepare(env, cfg, game)? {
        Prep::Done(outcome) => return Ok(finish(cfg, game, env.now, outcome)),
        Prep::Ready(ready) => *ready,
    };
    let heads = engine::heads(&ready.snaps);
    let outcome = match action {
        Action::Push => match (&ready.fp, heads.as_slice()) {
            (Some(fp), [head]) if head.hash == fp.hash => {
                cfg.game_mut(game.id).baseline = Some(fp.hash.clone());
                Outcome::UpToDate
            }
            _ => do_push(env, cfg, game, &ready, false)?,
        },
        Action::Pull => match heads.first() {
            Some(head) => do_pull(env, cfg, game, &ready, head, false)?,
            None => Outcome::Skipped {
                reason: "The sync folder has no saves for this game yet.".into(),
            },
        },
        Action::Sync => {
            let local = ready.fp.as_ref().map(|fp| fp.hash.as_str());
            let baseline = cfg.game(game.id).and_then(|g| g.baseline.clone());
            match engine::decide(local, baseline.as_deref(), &ready.snaps) {
                Decision::UpToDate => {
                    if let Some(fp) = &ready.fp {
                        cfg.game_mut(game.id).baseline = Some(fp.hash.clone());
                    }
                    Outcome::UpToDate
                }
                Decision::Push => do_push(env, cfg, game, &ready, false)?,
                Decision::Pull { head } => do_pull(env, cfg, game, &ready, &head, false)?,
                Decision::AskFirstSync { head } => Outcome::NeedsChoice {
                    reason: ChoiceReason::FirstSync,
                    local: local_summary(ready.fp.as_ref().expect("first sync needs local data")),
                    remote: remote_summary(&head),
                },
                Decision::Conflict { heads } => {
                    let newest = &heads[0];
                    let local_newest = ready.fp.as_ref().and_then(|fp| fp.newest_mtime);
                    match engine::conflict_policy(local_newest, newest.created_utc) {
                        ConflictPolicy::KeepLocal => do_push(env, cfg, game, &ready, true)?,
                        ConflictPolicy::KeepRemote => {
                            do_pull(env, cfg, game, &ready, newest, true)?
                        }
                        ConflictPolicy::Ask => Outcome::NeedsChoice {
                            reason: ChoiceReason::Conflict,
                            local: local_summary(
                                ready.fp.as_ref().expect("a conflict needs local data"),
                            ),
                            remote: remote_summary(newest),
                        },
                    }
                }
            }
        }
    };
    Ok(finish(cfg, game, env.now, outcome))
}

/// Applies the user's answer to a first-sync or conflict prompt.
pub fn resolve(env: &Env, cfg: &mut SyncConfig, game: &GameRef, choice: Choice) -> Result<Outcome> {
    let ready = match prepare(env, cfg, game)? {
        Prep::Done(outcome) => return Ok(finish(cfg, game, env.now, outcome)),
        Prep::Ready(ready) => *ready,
    };
    let heads = engine::heads(&ready.snaps);
    let outcome = match choice {
        Choice::KeepLocal => do_push(env, cfg, game, &ready, false)?,
        Choice::UseRemote => match heads.first() {
            Some(head) => do_pull(env, cfg, game, &ready, head, false)?,
            None => Outcome::Skipped {
                reason: "The sync folder has no saves for this game yet.".into(),
            },
        },
    };
    Ok(finish(cfg, game, env.now, outcome))
}

/// Restores a local backup. The current saves are backed up first.
pub fn restore_backup(
    env: &Env,
    cfg: &mut SyncConfig,
    game: &GameRef,
    backup_id: &str,
) -> Result<Outcome> {
    if !backup_id.chars().all(|ch| ch.is_ascii_digit()) {
        return Err("That backup doesn't exist.".into());
    }
    let ready = match prepare(env, cfg, game)? {
        // Restoring is a local operation, so an unreachable folder doesn't matter.
        Prep::Done(Outcome::Unreachable { .. }) => return restore_offline(env, cfg, game, backup_id),
        Prep::Done(outcome) => return Ok(outcome),
        Prep::Ready(ready) => *ready,
    };
    restore_with(env, &ready.key, &ready.roots, &ready.files, backup_id)
}

fn restore_offline(
    env: &Env,
    cfg: &SyncConfig,
    game: &GameRef,
    backup_id: &str,
) -> Result<Outcome> {
    let entry = cfg.game(game.id).cloned().unwrap_or_default();
    let key = suggest_key(env.manifest, game, entry.key.as_deref());
    let mut roots = env.roots.clone();
    if !game.exe.trim().is_empty() {
        roots = roots.with_install(Path::new(game.exe.trim()));
    }
    let patterns: Vec<String> = if let Some(dir) = entry.manual_dir.as_deref().filter(|d| !d.is_empty()) {
        roots = roots.with(CUSTOM, dir);
        vec![format!("<{CUSTOM}>")]
    } else {
        env.manifest
            .and_then(|manifest| find_manifest_game(manifest, game, Some(&key)))
            .map(|(_, found)| found.files.clone())
            .unwrap_or_default()
    };
    let files = paths::expand_all(&patterns, &roots);
    restore_with(env, &key, &roots, &files, backup_id)
}

fn restore_with(
    env: &Env,
    key: &str,
    roots: &Roots,
    files: &[LocalFile],
    backup_id: &str,
) -> Result<Outcome> {
    let path = backups_dir(env.data_dir, key).join(format!("{backup_id}.zip"));
    if !path.is_file() {
        return Err("That backup doesn't exist.".into());
    }
    let backup = make_backup(env, key, files)?;
    restore_snapshot(&path, roots, files)?;
    Ok(Outcome::Restored { backup })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::FolderTransport;
    use std::fs::File;
    use tempfile::{TempDir, tempdir};

    /// One simulated PC: its own saves, data dir and config; shares the folder.
    struct Device {
        saves: TempDir,
        data: TempDir,
        cfg: SyncConfig,
        game_id: &'static str,
    }

    impl Device {
        fn new(name: &str, game_id: &'static str, folder: &Path) -> Device {
            let mut cfg = SyncConfig::default();
            cfg.device_id = crate::config::new_device_id();
            std::thread::sleep(Duration::from_millis(2));
            cfg.device_name = name.into();
            cfg.enabled = true;
            cfg.folder = Some(folder.display().to_string());
            let saves = tempdir().unwrap();
            let entry = cfg.game_mut(game_id);
            entry.enabled = true;
            entry.key = Some("Test Game".into());
            entry.manual_dir = Some(saves.path().display().to_string());
            Device {
                saves,
                data: tempdir().unwrap(),
                cfg,
                game_id,
            }
        }

        fn write(&self, name: &str, text: &str, mtime: i64) {
            let path = self.saves.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, text).unwrap();
            let when = std::time::UNIX_EPOCH + Duration::from_secs(mtime as u64);
            File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(when)
                .unwrap();
        }

        fn read(&self, name: &str) -> Option<String> {
            fs::read_to_string(self.saves.path().join(name)).ok()
        }

        fn run(&mut self, folder: &Path, now: i64, action: Action) -> Outcome {
            let transport = FolderTransport::new(folder);
            let env = Env {
                data_dir: self.data.path(),
                transport: &transport,
                manifest: None,
                roots: Roots::new(),
                now,
                game_running: false,
            };
            let game = GameRef {
                id: self.game_id,
                title: "Test Game",
                exe: r"C:\Games\Test\test.exe",
            };
            run(&env, &mut self.cfg, &game, action).unwrap()
        }

        fn resolve(&mut self, folder: &Path, now: i64, choice: Choice) -> Outcome {
            let transport = FolderTransport::new(folder);
            let env = Env {
                data_dir: self.data.path(),
                transport: &transport,
                manifest: None,
                roots: Roots::new(),
                now,
                game_running: false,
            };
            let game = GameRef {
                id: self.game_id,
                title: "Test Game",
                exe: r"C:\Games\Test\test.exe",
            };
            resolve(&env, &mut self.cfg, &game, choice).unwrap()
        }

        fn backups(&self) -> usize {
            list_backups(self.data.path(), "Test Game").len()
        }
    }

    fn snapshots(folder: &Path) -> Vec<SnapshotMeta> {
        FolderTransport::new(folder)
            .list_snapshots("Test Game")
            .unwrap()
    }

    #[test]
    fn push_then_pull_moves_a_save_between_devices() {
        let folder = tempdir().unwrap();
        let mut a = Device::new("A", "custom-a", folder.path());
        let mut b = Device::new("B", "custom-b", folder.path());

        a.write("slot1.sav", "level 3", 1_000);
        assert_eq!(
            a.run(folder.path(), 2_000, Action::Sync),
            Outcome::Pushed { conflict: false }
        );
        assert_eq!(snapshots(folder.path()).len(), 1);

        // B has no saves, so it simply restores.
        let outcome = b.run(folder.path(), 3_000, Action::Sync);
        assert_eq!(
            outcome,
            Outcome::Pulled {
                conflict: false,
                backup: None
            }
        );
        assert_eq!(b.read("slot1.sav").as_deref(), Some("level 3"));
        // Nothing to do afterwards, on either side.
        assert_eq!(b.run(folder.path(), 3_001, Action::Sync), Outcome::UpToDate);
        assert_eq!(a.run(folder.path(), 3_002, Action::Sync), Outcome::UpToDate);
        assert_eq!(a.cfg.game("custom-a").unwrap().last_status.as_deref(), Some("synced"));
    }

    #[test]
    fn a_later_change_flows_one_way_and_backs_up_the_overwritten_saves() {
        let folder = tempdir().unwrap();
        let mut a = Device::new("A", "custom-a", folder.path());
        let mut b = Device::new("B", "custom-b", folder.path());
        a.write("slot1.sav", "v1", 1_000);
        a.run(folder.path(), 2_000, Action::Sync);
        b.run(folder.path(), 3_000, Action::Sync);

        a.write("slot1.sav", "v2", 4_000);
        a.write("slot2.sav", "new", 4_000);
        assert_eq!(
            a.run(folder.path(), 5_000, Action::Sync),
            Outcome::Pushed { conflict: false }
        );
        let outcome = b.run(folder.path(), 6_000, Action::Sync);
        assert!(matches!(outcome, Outcome::Pulled { conflict: false, backup: Some(_) }));
        assert_eq!(b.read("slot1.sav").as_deref(), Some("v2"));
        assert_eq!(b.read("slot2.sav").as_deref(), Some("new"));
        assert_eq!(b.backups(), 1);
    }

    #[test]
    fn first_sync_with_data_on_both_sides_asks() {
        let folder = tempdir().unwrap();
        let mut a = Device::new("A", "custom-a", folder.path());
        let mut b = Device::new("B", "custom-b", folder.path());
        a.write("slot1.sav", "from A", 1_000);
        a.run(folder.path(), 2_000, Action::Sync);
        b.write("slot1.sav", "from B", 1_500);

        match b.run(folder.path(), 3_000, Action::Sync) {
            Outcome::NeedsChoice { reason, local, remote } => {
                assert_eq!(reason, ChoiceReason::FirstSync);
                assert_eq!(local.files, 1);
                assert_eq!(remote.device_name, "A");
            }
            other => panic!("expected a prompt, got {other:?}"),
        }
        // Nothing changed yet.
        assert_eq!(b.read("slot1.sav").as_deref(), Some("from B"));

        let outcome = b.resolve(folder.path(), 4_000, Choice::UseRemote);
        assert!(matches!(outcome, Outcome::Pulled { backup: Some(_), .. }));
        assert_eq!(b.read("slot1.sav").as_deref(), Some("from A"));
        assert_eq!(b.backups(), 1, "the losing local saves must be kept");
    }

    #[test]
    fn keeping_local_on_first_sync_pushes_it() {
        let folder = tempdir().unwrap();
        let mut a = Device::new("A", "custom-a", folder.path());
        let mut b = Device::new("B", "custom-b", folder.path());
        a.write("slot1.sav", "from A", 1_000);
        a.run(folder.path(), 2_000, Action::Sync);
        b.write("slot1.sav", "from B", 1_500);
        b.run(folder.path(), 3_000, Action::Sync);
        assert_eq!(
            b.resolve(folder.path(), 4_000, Choice::KeepLocal),
            Outcome::Pushed { conflict: false }
        );
        let heads = engine::heads(&snapshots(folder.path()));
        assert_eq!(heads.len(), 1, "the new snapshot supersedes the old head");
        assert_eq!(heads[0].device_name, "B");
    }

    #[test]
    fn conflicts_keep_the_newer_side_and_back_up_the_other() {
        let folder = tempdir().unwrap();
        let mut a = Device::new("A", "custom-a", folder.path());
        let mut b = Device::new("B", "custom-b", folder.path());
        a.write("slot1.sav", "base", 1_000);
        a.run(folder.path(), 2_000, Action::Sync);
        b.run(folder.path(), 3_000, Action::Sync);

        // Both change after the last sync. A pushes at t=5000.
        a.write("slot1.sav", "A edit", 4_900);
        assert_eq!(
            a.run(folder.path(), 5_000, Action::Sync),
            Outcome::Pushed { conflict: false }
        );
        // B's edit is older than A's push: remote wins, B's saves are backed up.
        b.write("slot1.sav", "B edit", 4_000);
        let outcome = b.run(folder.path(), 6_000, Action::Sync);
        assert!(matches!(outcome, Outcome::Pulled { conflict: true, backup: Some(_) }));
        assert_eq!(b.read("slot1.sav").as_deref(), Some("A edit"));
        assert_eq!(b.backups(), 1);

        // Now the reverse: B edits later than anything remote, A edited earlier.
        a.write("slot1.sav", "A edit 2", 7_000);
        b.write("slot1.sav", "B edit 2", 9_000);
        a.run(folder.path(), 8_000, Action::Sync);
        let outcome = b.run(folder.path(), 10_000, Action::Sync);
        assert_eq!(outcome, Outcome::Pushed { conflict: true });
        assert_eq!(engine::heads(&snapshots(folder.path())).len(), 1);
        // A picks the winner up on its next sync.
        assert!(matches!(
            a.run(folder.path(), 11_000, Action::Sync),
            Outcome::Pulled { .. }
        ));
        assert_eq!(a.read("slot1.sav").as_deref(), Some("B edit 2"));
    }

    #[test]
    fn near_simultaneous_conflicts_ask() {
        let folder = tempdir().unwrap();
        let mut a = Device::new("A", "custom-a", folder.path());
        let mut b = Device::new("B", "custom-b", folder.path());
        a.write("slot1.sav", "base", 1_000);
        a.run(folder.path(), 2_000, Action::Sync);
        b.run(folder.path(), 3_000, Action::Sync);
        a.write("slot1.sav", "A", 4_990);
        a.run(folder.path(), 5_000, Action::Sync);
        b.write("slot1.sav", "B", 5_001);
        match b.run(folder.path(), 6_000, Action::Sync) {
            Outcome::NeedsChoice { reason, .. } => assert_eq!(reason, ChoiceReason::Conflict),
            other => panic!("expected a conflict prompt, got {other:?}"),
        }
        assert_eq!(b.cfg.game("custom-b").unwrap().last_status.as_deref(), Some("conflict"));
    }

    #[test]
    fn concurrent_pushes_make_two_heads_that_a_later_sync_collapses() {
        let folder = tempdir().unwrap();
        let mut a = Device::new("A", "custom-a", folder.path());
        let mut b = Device::new("B", "custom-b", folder.path());
        a.write("slot1.sav", "base", 1_000);
        a.run(folder.path(), 2_000, Action::Sync);
        b.run(folder.path(), 3_000, Action::Sync);

        // Both push without having seen the other (a cloud folder that hasn't synced yet).
        a.write("slot1.sav", "A edit", 4_000);
        b.write("slot1.sav", "B edit", 4_100);
        a.run(folder.path(), 5_000, Action::Sync);
        // Simulate B not seeing A's snapshot yet by pushing with stale knowledge:
        // hide A's new snapshot from B, push, then restore it.
        let a_new = snapshots(folder.path()).pop().unwrap();
        let hidden = tempdir().unwrap();
        let transport = FolderTransport::new(folder.path());
        let zip = hidden.path().join("a.zip");
        transport.get_snapshot(&a_new, &zip).unwrap();
        transport.delete_snapshot(&a_new).unwrap();
        b.run(folder.path(), 5_500, Action::Sync);
        transport.put_snapshot(&a_new, &zip).unwrap();

        assert_eq!(engine::heads(&snapshots(folder.path())).len(), 2);
        // The next sync sees a conflict and collapses it to one head.
        let outcome = a.run(folder.path(), 9_000, Action::Sync);
        assert!(matches!(outcome, Outcome::Pushed { conflict: true } | Outcome::Pulled { conflict: true, .. }), "{outcome:?}");
        assert_eq!(engine::heads(&snapshots(folder.path())).len(), 1);
    }

    #[test]
    fn remote_history_is_pruned_but_heads_survive() {
        let folder = tempdir().unwrap();
        let mut a = Device::new("A", "custom-a", folder.path());
        for round in 0..9 {
            a.write("slot1.sav", &format!("v{round}"), 1_000 + round);
            a.run(folder.path(), 2_000 + round * 10, Action::Sync);
        }
        let all = snapshots(folder.path());
        assert_eq!(all.len(), KEEP_VERSIONS);
        assert_eq!(engine::heads(&all).len(), 1);
    }

    #[test]
    fn backups_are_capped_and_restorable() {
        let folder = tempdir().unwrap();
        let mut a = Device::new("A", "custom-a", folder.path());
        let mut b = Device::new("B", "custom-b", folder.path());
        for round in 0..8i64 {
            a.write("slot1.sav", &format!("v{round}"), 1_000 + round);
            a.run(folder.path(), 2_000 + round * 10, Action::Sync);
            b.run(folder.path(), 2_005 + round * 10, Action::Sync);
        }
        assert_eq!(b.backups(), KEEP_VERSIONS);

        let id = list_backups(b.data.path(), "Test Game")[0].id.clone();
        let transport = FolderTransport::new(folder.path());
        let env = Env {
            data_dir: b.data.path(),
            transport: &transport,
            manifest: None,
            roots: Roots::new(),
            now: 99_999,
            game_running: false,
        };
        let game = GameRef {
            id: "custom-b",
            title: "Test Game",
            exe: r"C:\Games\Test\test.exe",
        };
        let outcome = restore_backup(&env, &mut b.cfg, &game, &id).unwrap();
        assert!(matches!(outcome, Outcome::Restored { backup: Some(_) }));
        assert_eq!(b.read("slot1.sav").as_deref(), Some("v6"));
        assert!(restore_backup(&env, &mut b.cfg, &game, "../x").is_err());
        assert!(restore_backup(&env, &mut b.cfg, &game, "123").is_err());
    }

    #[test]
    fn guards_skip_instead_of_syncing() {
        let folder = tempdir().unwrap();
        let mut a = Device::new("A", "custom-a", folder.path());
        a.write("slot1.sav", "x", 1_000);

        // Game running.
        let transport = FolderTransport::new(folder.path());
        let mut env = Env {
            data_dir: a.data.path(),
            transport: &transport,
            manifest: None,
            roots: Roots::new(),
            now: 2_000,
            game_running: true,
        };
        let game = GameRef { id: "custom-a", title: "Test Game", exe: r"C:\g\t.exe" };
        let outcome = run(&env, &mut a.cfg, &game, Action::Sync).unwrap();
        assert!(matches!(outcome, Outcome::Skipped { .. }));
        assert!(snapshots(folder.path()).is_empty());

        // Ineligible stores never sync even when enabled in the config.
        env.game_running = false;
        let steam = GameRef { id: "steam-440", title: "TF2", exe: "steam://rungameid/440" };
        a.cfg.game_mut("steam-440").enabled = true;
        let outcome = run(&env, &mut a.cfg, &steam, Action::Sync).unwrap();
        assert!(matches!(outcome, Outcome::Skipped { .. }));

        // Sync disabled for the game.
        a.cfg.game_mut("custom-a").enabled = false;
        let outcome = run(&env, &mut a.cfg, &game, Action::Sync).unwrap();
        assert!(matches!(outcome, Outcome::Skipped { .. }));
    }

    #[test]
    fn oversized_saves_are_reported_not_synced() {
        let folder = tempdir().unwrap();
        let mut a = Device::new("A", "custom-a", folder.path());
        a.cfg.size_cap_mb = 1;
        a.write("big.sav", &"x".repeat(2 * 1024 * 1024), 1_000);
        let outcome = a.run(folder.path(), 2_000, Action::Sync);
        assert!(matches!(outcome, Outcome::TooLarge { .. }));
        assert!(snapshots(folder.path()).is_empty());
        assert_eq!(a.cfg.game("custom-a").unwrap().last_status.as_deref(), Some("too-large"));
    }

    #[test]
    fn an_unreachable_folder_queues_a_retry_and_never_errors() {
        let folder = tempdir().unwrap();
        let missing = folder.path().join("offline");
        let mut a = Device::new("A", "custom-a", &missing);
        a.write("slot1.sav", "x", 1_000);
        let outcome = a.run(&missing, 2_000, Action::Sync);
        assert!(matches!(outcome, Outcome::Unreachable { .. }));
        assert_eq!(a.cfg.pending_pushes, vec!["custom-a".to_string()]);

        fs::create_dir_all(&missing).unwrap();
        assert_eq!(
            a.run(&missing, 3_000, Action::Sync),
            Outcome::Pushed { conflict: false }
        );
        assert!(a.cfg.pending_pushes.is_empty());
    }

    #[test]
    fn manifest_games_resolve_by_gog_id_and_report_unsupported_registry_games() {
        let manifest = Manifest::from_yaml(
            r#"
Foo Game:
  files:
    "<home>/Saves/Foo":
      tags: [save]
  gog:
    id: 777
Reg Game:
  registry:
    HKEY_CURRENT_USER/Software/Reg:
      tags: [save]
"#,
        )
        .unwrap();
        let folder = tempdir().unwrap();
        let home = tempdir().unwrap();
        fs::create_dir_all(home.path().join("Saves/Foo")).unwrap();
        fs::write(home.path().join("Saves/Foo/a.sav"), "a").unwrap();

        let data = tempdir().unwrap();
        let mut cfg = SyncConfig::default();
        cfg.enabled = true;
        cfg.folder = Some(folder.path().display().to_string());
        cfg.device_id = "devdevdevdev".into();
        cfg.device_name = "A".into();
        cfg.game_mut("gog-777").enabled = true;
        cfg.game_mut("gog-888").enabled = true;

        let transport = FolderTransport::new(folder.path());
        let env = Env {
            data_dir: data.path(),
            transport: &transport,
            manifest: Some(&manifest),
            roots: Roots::new().with("home", home.path()),
            now: 100,
            game_running: false,
        };
        let foo = GameRef { id: "gog-777", title: "Whatever Title", exe: r"C:\GOG\Foo\foo.exe" };
        assert_eq!(
            run(&env, &mut cfg, &foo, Action::Sync).unwrap(),
            Outcome::Pushed { conflict: false }
        );
        assert_eq!(
            FolderTransport::new(folder.path()).list_snapshots("Foo Game").unwrap().len(),
            1
        );

        let reg = GameRef { id: "gog-888", title: "Reg Game", exe: r"C:\GOG\Reg\reg.exe" };
        assert_eq!(run(&env, &mut cfg, &reg, Action::Sync).unwrap(), Outcome::Unsupported);

        let unknown = GameRef { id: "custom-zzz", title: "Nobody Knows", exe: r"C:\x\x.exe" };
        cfg.game_mut("custom-zzz").enabled = true;
        assert_eq!(run(&env, &mut cfg, &unknown, Action::Sync).unwrap(), Outcome::NeedsLocation);
    }
}
