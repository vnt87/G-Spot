//! Two simulated PCs sharing saves through a git remote: the real sync engine
//! writes snapshots into each PC's sync folder (a clone), and the git module
//! moves the folders (ADR 0002). The "remote" is a local bare repository.

use gspot_savesync::git::{self, GIT_TIMEOUT};
use gspot_savesync::paths::Roots;
use gspot_savesync::sync::{Action, Env, GameRef, Outcome, run};
use gspot_savesync::{SyncConfig, transport::FolderTransport};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use tempfile::{TempDir, tempdir};

fn git_ok(dir: &Path, args: &[&str]) -> bool {
    Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .is_ok_and(|o| o.status.success())
}

/// Skip (rather than fail) where git can't use a local remote at all.
fn local_remotes_work() -> bool {
    let dir = tempdir().unwrap();
    let works = git_ok(dir.path(), &["init", "--bare", "-b", "main", "r.git"])
        && git_ok(dir.path(), &["clone", "r.git", "c"]);
    if !works {
        eprintln!("skipped: git can't use a local remote in this environment");
    }
    works
}

struct Pc {
    folder: PathBuf,
    saves: TempDir,
    data: TempDir,
    cfg: SyncConfig,
}

impl Pc {
    fn new(root: &Path, remote: &Path, name: &str) -> Pc {
        assert!(git_ok(root, &["clone", remote.to_str().unwrap(), name]));
        let folder = root.join(name);
        assert!(git_ok(&folder, &["symbolic-ref", "HEAD", "refs/heads/main"]));
        assert!(git_ok(&folder, &["config", "user.name", "Test"]));
        assert!(git_ok(&folder, &["config", "user.email", "t@example.com"]));
        let mut cfg = SyncConfig::default();
        cfg.device_id = gspot_savesync::config::new_device_id();
        std::thread::sleep(Duration::from_millis(5));
        cfg.device_name = name.into();
        cfg.enabled = true;
        cfg.folder = Some(folder.display().to_string());
        let saves = tempdir().unwrap();
        let entry = cfg.game_mut("custom-smoke");
        entry.enabled = true;
        entry.key = Some("Smoke Game".into());
        entry.manual_dir = Some(saves.path().display().to_string());
        Pc {
            folder,
            saves,
            data: tempdir().unwrap(),
            cfg,
        }
    }

    fn sync(&mut self, now: i64) -> Outcome {
        let transport = FolderTransport::new(&self.folder);
        let env = Env {
            data_dir: self.data.path(),
            transport: &transport,
            manifest: None,
            roots: Roots::new(),
            now,
            game_running: false,
        };
        let game = GameRef {
            id: "custom-smoke",
            title: "Smoke Game",
            exe: r"C:\Games\Smoke\smoke.exe",
        };
        run(&env, &mut self.cfg, &game, Action::Sync).unwrap()
    }

    fn git_push(&self) {
        let outcome = git::push(&self.folder, "G-Spot save sync", GIT_TIMEOUT).unwrap();
        assert!(outcome.ok, "push failed: {outcome:?}");
    }

    fn git_pull(&self) {
        let outcome = git::pull(&self.folder, GIT_TIMEOUT).unwrap();
        assert!(outcome.ok, "pull failed: {outcome:?}");
    }

    fn write(&self, name: &str, text: &str) {
        std::fs::write(self.saves.path().join(name), text).unwrap();
    }

    fn read(&self, name: &str) -> Option<String> {
        std::fs::read_to_string(self.saves.path().join(name)).ok()
    }
}

#[test]
fn saves_travel_between_two_pcs_through_a_git_remote() {
    if !local_remotes_work() {
        return;
    }
    let root = tempdir().unwrap();
    // Set GSPOT_GIT_REMOTE to the URL of an empty repository to run this
    // against a real host (for example a private GitHub repo) instead.
    let remote = match std::env::var("GSPOT_GIT_REMOTE") {
        Ok(url) if !url.trim().is_empty() => PathBuf::from(url),
        _ => {
            assert!(git_ok(root.path(), &["init", "--bare", "-b", "main", "remote.git"]));
            root.path().join("remote.git")
        }
    };
    let mut a = Pc::new(root.path(), &remote, "pc-a");
    let mut b = Pc::new(root.path(), &remote, "pc-b");

    // PC A plays, syncs into its folder, and pushes.
    a.write("slot1.sav", "level 5");
    assert!(matches!(a.sync(1_000), Outcome::Pushed { .. }));
    a.git_push();

    // PC B pulls the folder, then G-Spot restores the saves.
    b.git_pull();
    assert!(matches!(b.sync(2_000), Outcome::Pulled { .. }));
    assert_eq!(b.read("slot1.sav").as_deref(), Some("level 5"));

    // PC B plays on and pushes; PC A catches up.
    b.write("slot1.sav", "level 9");
    assert!(matches!(b.sync(3_000), Outcome::Pushed { .. }));
    b.git_push();
    a.git_pull();
    assert!(matches!(a.sync(4_000), Outcome::Pulled { .. }));
    assert_eq!(a.read("slot1.sav").as_deref(), Some("level 9"));

    // Everything is in step and the remote holds the same history.
    assert!(matches!(a.sync(5_000), Outcome::UpToDate));
    assert!(matches!(b.sync(5_000), Outcome::UpToDate));
    let head = |dir: &Path| {
        let out = Command::new("git")
            .args(["rev-parse", "main"])
            .current_dir(dir)
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    };
    if remote.is_dir() {
        assert_eq!(head(&remote), head(&b.folder));
    }
}
