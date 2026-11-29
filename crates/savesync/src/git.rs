//! Git-assisted sync (ADR 0002). Runs the user's own `git` against the sync
//! folder when the host asks. No shell, fixed arguments, no prompts, a
//! timeout, no force push. Authentication belongs to git; this module never
//! sees a token and strips credentials from anything it reports.

use crate::Result;
use serde::Serialize;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// How long one git command may run before it is killed.
pub const GIT_TIMEOUT: Duration = Duration::from_secs(60);
const PROBE_TIMEOUT: Duration = Duration::from_secs(10);
const OUTPUT_LIMIT: usize = 4096;

#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitStatus {
    pub available: bool,
    pub is_repo: bool,
    pub has_origin: bool,
    pub branch: Option<String>,
    /// Uncommitted changes, including new files.
    pub dirty: bool,
    pub ahead: u32,
    pub behind: u32,
    pub rebasing: bool,
    /// Why Pull and Push are unavailable, when they are.
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitStep {
    pub command: String,
    pub ok: bool,
    pub output: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitOutcome {
    pub ok: bool,
    pub summary: String,
    pub steps: Vec<GitStep>,
}

struct Run {
    ok: bool,
    code: Option<i32>,
    output: String,
    timed_out: bool,
}

/// Runs one program to completion or kills it after `timeout`.
fn run_process(
    program: &str,
    args: &[&str],
    dir: &Path,
    timeout: Duration,
) -> std::io::Result<Run> {
    let mut command = Command::new(program);
    command
        .args(args)
        .current_dir(dir)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GCM_INTERACTIVE", "never")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = command.spawn()?;
    let (sender, receiver) = mpsc::channel::<Vec<u8>>();
    for pipe in [
        child
            .stdout
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
        child
            .stderr
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
    ]
    .into_iter()
    .flatten()
    {
        let sender = sender.clone();
        std::thread::spawn(move || {
            let mut pipe = pipe;
            let mut bytes = Vec::new();
            let _ = pipe.read_to_end(&mut bytes);
            let _ = sender.send(bytes);
        });
    }
    drop(sender);

    let started = Instant::now();
    let (status, timed_out) = loop {
        if let Some(status) = child.try_wait()? {
            break (Some(status), false);
        }
        if started.elapsed() >= timeout {
            let _ = child.kill();
            let _ = child.wait();
            break (None, true);
        }
        std::thread::sleep(Duration::from_millis(20));
    };

    // A killed git may leave a helper holding the pipes open; don't wait on it.
    let mut text = String::new();
    while let Ok(bytes) = receiver.recv_timeout(Duration::from_secs(2)) {
        let chunk = String::from_utf8_lossy(&bytes);
        let chunk = chunk.trim();
        if !chunk.is_empty() {
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(chunk);
        }
    }
    Ok(Run {
        ok: status.is_some_and(|s| s.success()),
        code: status.and_then(|s| s.code()),
        output: text,
        timed_out,
    })
}

fn run_git(dir: &Path, args: &[&str], timeout: Duration) -> Result<Run> {
    run_process("git", args, dir, timeout).map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            "Git was not found. Install Git and sign in to it first.".to_string()
        } else {
            format!("Couldn't run git. {error}")
        }
    })
}

/// Removes `user:password@` from any URL in `text`, then caps the length.
pub fn redact(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("://") {
        let (head, tail) = rest.split_at(at + 3);
        out.push_str(head);
        let end = tail
            .find(|c: char| c.is_whitespace() || c == '/')
            .unwrap_or(tail.len());
        let authority = &tail[..end];
        match authority.rfind('@') {
            Some(index) => out.push_str(&authority[index + 1..]),
            None => out.push_str(authority),
        }
        rest = &tail[end..];
    }
    out.push_str(rest);
    if out.chars().count() > OUTPUT_LIMIT {
        let mut capped: String = out.chars().take(OUTPUT_LIMIT).collect();
        capped.push('…');
        return capped;
    }
    out
}

fn mentions_login_problem(output: &str) -> bool {
    let lower = output.to_lowercase();
    [
        "authentication failed",
        "could not read username",
        "could not read password",
        "terminal prompts disabled",
        "permission denied",
        "invalid credentials",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

fn mentions_rejected_push(output: &str) -> bool {
    let lower = output.to_lowercase();
    ["rejected", "non-fast-forward", "fetch first"]
        .iter()
        .any(|needle| lower.contains(needle))
}

fn failure_summary(action: &str, output: &str) -> String {
    if mentions_login_problem(output) {
        "Git isn't signed in. Sign in with Git Credential Manager, then try again.".to_string()
    } else {
        format!("{action} failed.")
    }
}

fn step(command: &str, run: &Run) -> GitStep {
    let mut output = redact(&run.output);
    if run.timed_out {
        if !output.is_empty() {
            output.push('\n');
        }
        output.push_str("Timed out and was stopped.");
    }
    GitStep {
        command: command.to_string(),
        ok: run.ok,
        output,
    }
}

fn git_path_exists(folder: &Path, name: &str) -> bool {
    let Ok(run) = run_git(folder, &["rev-parse", "--git-path", name], PROBE_TIMEOUT) else {
        return false;
    };
    if !run.ok {
        return false;
    }
    let path = Path::new(run.output.trim());
    let path = if path.is_absolute() {
        path.to_path_buf()
    } else {
        folder.join(path)
    };
    path.is_dir()
}

/// Cheap, local-only check of what the folder allows. Never fetches.
pub fn status(folder: &Path) -> GitStatus {
    let mut status = GitStatus::default();
    if !folder.is_dir() {
        status.reason = Some("The sync folder doesn't exist.".into());
        return status;
    }
    match run_git(folder, &["--version"], PROBE_TIMEOUT) {
        Ok(run) if run.ok => status.available = true,
        Ok(_) => {
            status.reason = Some("Git didn't respond.".into());
            return status;
        }
        Err(message) => {
            status.reason = Some(message);
            return status;
        }
    }
    let probe = |args: &[&str]| run_git(folder, args, PROBE_TIMEOUT).ok();
    status.is_repo = probe(&["rev-parse", "--is-inside-work-tree"])
        .is_some_and(|run| run.ok && run.output.trim() == "true");
    if !status.is_repo {
        status.reason = Some("This folder isn't a git repository.".into());
        return status;
    }
    status.has_origin = probe(&["remote", "get-url", "origin"]).is_some_and(|run| run.ok);
    status.branch = probe(&["symbolic-ref", "--short", "-q", "HEAD"])
        .filter(|run| run.ok)
        .map(|run| run.output.trim().to_string())
        .filter(|name| !name.is_empty());
    status.dirty = probe(&["status", "--porcelain"]).is_some_and(|run| !run.output.is_empty());
    if let Some(run) = probe(&["rev-list", "--left-right", "--count", "HEAD...@{u}"])
        && run.ok
    {
        let mut numbers = run.output.split_whitespace().map(|n| n.parse::<u32>());
        if let (Some(Ok(ahead)), Some(Ok(behind))) = (numbers.next(), numbers.next()) {
            status.ahead = ahead;
            status.behind = behind;
        }
    }
    status.rebasing =
        git_path_exists(folder, "rebase-merge") || git_path_exists(folder, "rebase-apply");
    status.reason = if !status.has_origin {
        Some("This repository has no origin remote.".into())
    } else if status.rebasing {
        Some("A rebase is in progress. Resolve it with git or abort it.".into())
    } else if status.branch.is_none() {
        Some("Check out a branch first. HEAD is detached.".into())
    } else {
        None
    };
    status
}

fn ready(folder: &Path) -> Result<GitStatus> {
    let status = status(folder);
    match &status.reason {
        Some(reason) => Err(reason.clone()),
        None => Ok(status),
    }
}

fn outcome(ok: bool, summary: impl Into<String>, steps: Vec<GitStep>) -> GitOutcome {
    GitOutcome {
        ok,
        summary: summary.into(),
        steps,
    }
}

/// `git pull --rebase`. Refuses when tracked files have uncommitted changes.
pub fn pull(folder: &Path, timeout: Duration) -> Result<GitOutcome> {
    ready(folder)?;
    let tracked = run_git(
        folder,
        &["status", "--porcelain", "--untracked-files=no"],
        PROBE_TIMEOUT,
    )?;
    if !tracked.output.is_empty() {
        return Err("This folder has uncommitted changes. Push first.".into());
    }
    let run = run_git(folder, &["pull", "--rebase"], timeout)?;
    let steps = vec![step("git pull --rebase", &run)];
    if run.ok {
        let summary = if run.output.contains("Already up to date") {
            "Already up to date."
        } else {
            "Pulled the latest saves."
        };
        return Ok(outcome(true, summary, steps));
    }
    let summary = if status(folder).rebasing {
        "Pull stopped on a conflict. Resolve it with git, or abort the rebase.".to_string()
    } else {
        failure_summary("Pull", &run.output)
    };
    Ok(outcome(false, summary, steps))
}

/// `git add -A` (never `*.part`), `git commit` if anything is staged, then
/// `git push -u origin HEAD`. Never forces.
pub fn push(folder: &Path, message: &str, timeout: Duration) -> Result<GitOutcome> {
    ready(folder)?;
    let mut steps = Vec::new();

    let add = run_git(
        folder,
        &["add", "-A", "--", ".", ":(exclude)*.part"],
        timeout,
    )?;
    steps.push(step("git add -A", &add));
    if !add.ok {
        return Ok(outcome(
            false,
            failure_summary("Staging", &add.output),
            steps,
        ));
    }

    let staged = run_git(folder, &["diff", "--cached", "--quiet"], PROBE_TIMEOUT)?;
    let has_changes = match staged.code {
        Some(0) => false,
        Some(1) => true,
        _ => {
            steps.push(step("git diff --cached", &staged));
            return Ok(outcome(false, "Couldn't check what is staged.", steps));
        }
    };
    if has_changes {
        let commit = run_git(folder, &["commit", "-m", message], timeout)?;
        steps.push(step("git commit", &commit));
        if !commit.ok {
            return Ok(outcome(
                false,
                failure_summary("Commit", &commit.output),
                steps,
            ));
        }
    }

    let push = run_git(folder, &["push", "-u", "origin", "HEAD"], timeout)?;
    steps.push(step("git push", &push));
    if push.ok {
        let summary = if has_changes {
            "Pushed your saves."
        } else {
            "Nothing new to push."
        };
        return Ok(outcome(true, summary, steps));
    }
    let summary = if mentions_rejected_push(&push.output) {
        "The remote has newer saves. Pull first.".to_string()
    } else {
        failure_summary("Push", &push.output)
    };
    Ok(outcome(false, summary, steps))
}

/// `git rebase --abort`, only while a rebase is in progress.
pub fn abort_rebase(folder: &Path, timeout: Duration) -> Result<GitOutcome> {
    let current = status(folder);
    if !current.available || !current.is_repo {
        return Err(current
            .reason
            .unwrap_or_else(|| "This folder isn't a git repository.".into()));
    }
    if !current.rebasing {
        return Err("No rebase is in progress.".into());
    }
    let run = run_git(folder, &["rebase", "--abort"], timeout)?;
    let steps = vec![step("git rebase --abort", &run)];
    if run.ok {
        Ok(outcome(true, "Rebase aborted.", steps))
    } else {
        Ok(outcome(false, "Couldn't abort the rebase.", steps))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use tempfile::{TempDir, tempdir};

    const T: Duration = Duration::from_secs(30);

    fn git_available() -> bool {
        Command::new("git")
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success())
    }

    /// Two-PC tests need git to talk to a local bare repository. On some
    /// locked-down Windows sessions git's helper shell can't start when git is
    /// spawned from Rust; skip rather than report a false failure.
    fn local_remotes_work() -> bool {
        if !git_available() {
            return false;
        }
        let dir = tempdir().unwrap();
        let ok = |args: &[&str], cwd: &Path| {
            Command::new("git")
                .args(args)
                .current_dir(cwd)
                .output()
                .is_ok_and(|o| o.status.success())
        };
        let works = ok(&["init", "--bare", "-b", "main", "r.git"], dir.path())
            && ok(&["clone", "r.git", "c"], dir.path());
        if !works {
            eprintln!("skipped: git can't use a local remote in this environment");
        }
        works
    }

    fn git(dir: &Path, args: &[&str]) -> String {
        let output = Command::new("git")
            .args(args)
            .current_dir(dir)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).trim().to_string()
    }

    /// A bare remote plus helper to clone "PCs" from it.
    struct Remote {
        dir: TempDir,
    }

    impl Remote {
        fn new() -> Remote {
            let dir = tempdir().unwrap();
            git(dir.path(), &["init", "--bare", "-b", "main", "remote.git"]);
            Remote { dir }
        }

        fn url(&self) -> PathBuf {
            self.dir.path().join("remote.git")
        }

        fn pc(&self, name: &str) -> PathBuf {
            let path = self.dir.path().join(name);
            git(
                self.dir.path(),
                &["clone", self.url().to_str().unwrap(), name],
            );
            git(&path, &["symbolic-ref", "HEAD", "refs/heads/main"]);
            git(&path, &["config", "user.name", "Test"]);
            git(&path, &["config", "user.email", "test@example.com"]);
            path
        }
    }

    #[test]
    fn redact_strips_credentials_and_caps_length() {
        assert_eq!(
            redact("remote: https://user:ghp_secret@github.com/a/b.git failed"),
            "remote: https://github.com/a/b.git failed"
        );
        assert_eq!(redact("https://token@host/x"), "https://host/x");
        assert_eq!(redact("no urls here"), "no urls here");
        assert_eq!(
            redact("see https://github.com/a/b ok"),
            "see https://github.com/a/b ok"
        );
        assert!(redact(&"x".repeat(10_000)).chars().count() <= OUTPUT_LIMIT + 1);
    }

    #[test]
    fn a_stalled_command_is_killed_at_the_timeout() {
        let dir = tempdir().unwrap();
        let started = Instant::now();
        #[cfg(windows)]
        let run = run_process(
            "ping",
            &["-n", "30", "127.0.0.1"],
            dir.path(),
            Duration::from_millis(300),
        );
        #[cfg(not(windows))]
        let run = run_process("sleep", &["30"], dir.path(), Duration::from_millis(300));
        let run = run.unwrap();
        assert!(run.timed_out);
        assert!(!run.ok);
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn status_explains_why_a_folder_is_not_usable() {
        if !git_available() {
            return;
        }
        let missing = tempdir().unwrap();
        let status_missing = status(&missing.path().join("nope"));
        assert!(!status_missing.available);
        assert!(status_missing.reason.is_some());

        let plain = tempdir().unwrap();
        let plain_status = status(plain.path());
        assert!(plain_status.available);
        assert!(!plain_status.is_repo);
        assert!(
            plain_status
                .reason
                .unwrap()
                .contains("isn't a git repository")
        );

        let no_origin = tempdir().unwrap();
        git(no_origin.path(), &["init", "-b", "main"]);
        let s = status(no_origin.path());
        assert!(s.is_repo && !s.has_origin);
        assert!(s.reason.unwrap().contains("no origin"));
    }

    #[test]
    fn pc_a_pushes_and_pc_b_pulls() {
        if !local_remotes_work() {
            return;
        }
        let remote = Remote::new();
        let a = remote.pc("a");
        let b = remote.pc("b");

        fs::create_dir_all(a.join("games/foo")).unwrap();
        fs::write(a.join("games/foo/1.zip"), b"zip").unwrap();
        fs::write(a.join("games/foo/1.json"), b"{}").unwrap();
        fs::write(a.join("games/foo/2.zip.part"), b"partial").unwrap();
        let pushed = push(&a, "G-Spot save sync from A", T).unwrap();
        assert!(pushed.ok, "{pushed:?}");
        assert_eq!(pushed.summary, "Pushed your saves.");
        let tracked = git(&a, &["ls-files"]);
        assert!(tracked.contains("games/foo/1.zip"));
        assert!(!tracked.contains(".part"));

        let again = push(&a, "G-Spot save sync from A", T).unwrap();
        assert!(again.ok);
        assert_eq!(again.summary, "Nothing new to push.");

        let pulled = pull(&b, T).unwrap();
        assert!(pulled.ok, "{pulled:?}");
        assert_eq!(fs::read(b.join("games/foo/1.zip")).unwrap(), b"zip");
        assert!(!b.join("games/foo/2.zip.part").exists());

        let current = pull(&b, T).unwrap();
        assert_eq!(current.summary, "Already up to date.");
    }

    #[test]
    fn a_rejected_push_says_to_pull_first_and_never_forces() {
        if !local_remotes_work() {
            return;
        }
        let remote = Remote::new();
        let a = remote.pc("a");
        let b = remote.pc("b");
        fs::write(a.join("one.txt"), b"1").unwrap();
        assert!(push(&a, "a1", T).unwrap().ok);
        assert!(pull(&b, T).unwrap().ok);

        fs::write(a.join("two.txt"), b"2").unwrap();
        assert!(push(&a, "a2", T).unwrap().ok);

        fs::write(b.join("three.txt"), b"3").unwrap();
        let rejected = push(&b, "b1", T).unwrap();
        assert!(!rejected.ok);
        assert_eq!(rejected.summary, "The remote has newer saves. Pull first.");

        assert!(pull(&b, T).unwrap().ok);
        assert!(push(&b, "b2", T).unwrap().ok);
        assert!(b.join("two.txt").exists());
        let head_remote = git(&remote.url(), &["rev-parse", "main"]);
        assert_eq!(head_remote, git(&b, &["rev-parse", "HEAD"]));
    }

    #[test]
    fn a_rebase_conflict_is_reported_and_can_be_aborted() {
        if !local_remotes_work() {
            return;
        }
        let remote = Remote::new();
        let a = remote.pc("a");
        let b = remote.pc("b");
        fs::write(a.join("shared.txt"), b"base").unwrap();
        assert!(push(&a, "base", T).unwrap().ok);
        assert!(pull(&b, T).unwrap().ok);

        fs::write(a.join("shared.txt"), b"from a").unwrap();
        assert!(push(&a, "a edit", T).unwrap().ok);
        fs::write(b.join("shared.txt"), b"from b").unwrap();
        assert!(!push(&b, "b edit", T).unwrap().ok);

        let conflict = pull(&b, T).unwrap();
        assert!(!conflict.ok);
        assert!(conflict.summary.contains("conflict"), "{conflict:?}");
        let s = status(&b);
        assert!(s.rebasing);
        assert!(push(&b, "x", T).is_err());
        assert!(pull(&b, T).is_err());

        let aborted = abort_rebase(&b, T).unwrap();
        assert!(aborted.ok, "{aborted:?}");
        assert!(!status(&b).rebasing);
        assert!(abort_rebase(&b, T).is_err());
    }

    #[test]
    fn pull_refuses_while_tracked_files_have_local_changes() {
        if !local_remotes_work() {
            return;
        }
        let remote = Remote::new();
        let a = remote.pc("a");
        fs::write(a.join("keep.txt"), b"1").unwrap();
        assert!(push(&a, "one", T).unwrap().ok);
        fs::remove_file(a.join("keep.txt")).unwrap();
        let error = pull(&a, T).unwrap_err();
        assert!(error.contains("Push first"));
    }
}
