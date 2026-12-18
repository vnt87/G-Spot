//! aria2, the bundled downloader. This module owns everything about talking to
//! it: the command line that starts the daemon, the port probe, the JSON-RPC
//! requests, and how a polled status maps onto a [`Job`]. The host owns the
//! process (spawn it, kill it on exit) and the HTTP (reqwest / ureq); there is
//! no network here.

use crate::job::{Job, JobState};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// The first port the daemon probe tries.
pub const PORT_START: u16 = 6800;
/// How many ports to try before giving up.
pub const PORT_RANGE: u16 = 20;
/// Downloads running at once. Repacks are large, so one at a time.
pub const MAX_CONCURRENT_DOWNLOADS: u32 = 1;
/// Seconds of zero progress before a job counts as stalled.
pub const STALL_SECONDS: i64 = 120;

/// The aria2c command line that starts the RPC daemon. `default_dir` is the
/// fallback download folder (each job also passes its own `dir`). There is no
/// `--daemon`: the mingw build's daemon mode is broken, so the host tracks the
/// child and kills it on exit.
pub fn daemon_args(port: u16, default_dir: &str) -> Vec<String> {
    vec![
        "--enable-rpc".to_string(),
        format!("--rpc-listen-port={port}"),
        "--rpc-listen-all=false".to_string(),
        format!("--dir={default_dir}"),
        format!("--max-concurrent-downloads={MAX_CONCURRENT_DOWNLOADS}"),
        "--continue=true".to_string(),
        "--allow-overwrite=true".to_string(),
        "--auto-file-renaming=false".to_string(),
        "--file-allocation=none".to_string(),
        "--seed-time=0".to_string(),
    ]
}

/// Finds a free port starting at `start`, trying at most `count` of them.
/// `is_free` is injected so tests don't bind a real socket.
pub fn probe_port(start: u16, count: u16, is_free: impl Fn(u16) -> bool) -> Option<u16> {
    for offset in 0..count {
        let Some(port) = start.checked_add(offset) else {
            break;
        };
        if is_free(port) {
            return Some(port);
        }
    }
    None
}

/// The sidecar's file name. Downloads is Windows-only in both editions, so
/// this is a plain `.exe`.
const SIDECAR_NAME: &str = "aria2c.exe";

/// Resolves the bundled downloader: the copy beside the running executable
/// first — both build scripts place one there for deployed builds — then the
/// repo copy. `exe` and `repo_fallback` are injected so tests do not depend
/// on the deployment layout.
pub fn resolve_sidecar(exe: Option<&Path>, repo_fallback: Option<&Path>) -> Option<PathBuf> {
    if let Some(dir) = exe.and_then(Path::parent) {
        let candidate = dir.join(SIDECAR_NAME);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    repo_fallback
        .filter(|path| path.is_file())
        .map(Path::to_path_buf)
}

/// Where the bundled `aria2c.exe` lives, or `None` when neither the deployed
/// copy beside the executable nor the repo copy exists.
pub fn sidecar_path() -> Option<PathBuf> {
    resolve_sidecar(
        std::env::current_exe().ok().as_deref(),
        repo_sidecar().as_deref(),
    )
}

/// The repo copy of the sidecar, baked in at compile time from this crate's
/// manifest directory. Only debug builds fall back to it: a deployed release
/// exe carries its own copy beside it.
#[cfg(debug_assertions)]
fn repo_sidecar() -> Option<PathBuf> {
    let candidate = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../sidecar/aria2c.exe");
    candidate.is_file().then_some(candidate)
}

#[cfg(not(debug_assertions))]
fn repo_sidecar() -> Option<PathBuf> {
    None
}

/// The keys asked for in a `tellStatus` call.
const STATUS_KEYS: [&str; 7] = [
    "gid",
    "status",
    "totalLength",
    "completedLength",
    "downloadSpeed",
    "errorCode",
    "errorMessage",
];

fn body(id: u64, method: &str, params: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
}

/// `aria2.addUri`: queue the magnet into `dir`. The host sends the body and
/// reads the GID back from the response with [`parse_gid`].
pub fn add_uri(id: u64, magnet: &str, dir: &str) -> Value {
    body(id, "aria2.addUri", json!([[magnet], { "dir": dir }]))
}

/// `aria2.tellStatus`: poll one download's progress.
pub fn tell_status(id: u64, gid: &str) -> Value {
    body(id, "aria2.tellStatus", json!([gid, STATUS_KEYS]))
}

/// `aria2.pause`: hold a download without losing its place.
pub fn pause(id: u64, gid: &str) -> Value {
    body(id, "aria2.pause", json!([gid]))
}

/// `aria2.unpause`: resume a paused download.
pub fn unpause(id: u64, gid: &str) -> Value {
    body(id, "aria2.unpause", json!([gid]))
}

/// `aria2.remove`: stop a download gracefully.
pub fn remove(id: u64, gid: &str) -> Value {
    body(id, "aria2.remove", json!([gid]))
}

/// `aria2.forceRemove`: drop a download without finishing its current piece.
pub fn force_remove(id: u64, gid: &str) -> Value {
    body(id, "aria2.forceRemove", json!([gid]))
}

/// `aria2.shutdown`: stop the daemon once its downloads finish.
pub fn shutdown(id: u64) -> Value {
    body(id, "aria2.shutdown", json!([]))
}

/// Extracts the GID from an `addUri` response.
pub fn parse_gid(value: &Value) -> Option<String> {
    value.get("result")?.as_str().map(str::to_string)
}

/// aria2 encodes large numbers as strings, so accept both forms.
fn json_u64(value: &Value, key: &str) -> u64 {
    match value.get(key) {
        Some(Value::Number(number)) => number.as_u64().unwrap_or(0),
        Some(Value::String(text)) => text.parse().unwrap_or(0),
        _ => 0,
    }
}

/// A parsed `aria2.tellStatus` result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteStatus {
    /// aria2's own status: active, waiting, paused, complete, removed, error.
    pub status: String,
    pub total_length: u64,
    pub completed_length: u64,
    pub download_speed: u64,
    pub error_code: Option<String>,
    pub error_message: Option<String>,
}

/// Parses a tellStatus response, or `None` when it carries no result.
pub fn parse_status(value: &Value) -> Option<RemoteStatus> {
    let result = value.get("result")?;
    let text = |key: &str| result.get(key).and_then(Value::as_str).map(str::to_string);
    Some(RemoteStatus {
        status: result.get("status").and_then(Value::as_str)?.to_string(),
        total_length: json_u64(result, "totalLength"),
        completed_length: json_u64(result, "completedLength"),
        download_speed: json_u64(result, "downloadSpeed"),
        error_code: text("errorCode"),
        error_message: text("errorMessage"),
    })
}

/// Applies a polled remote status to a job: refreshes its live progress and
/// moves the state machine. `now` is unix seconds. Returns whether the *state*
/// changed, which is what the host persists — progress itself stays live.
///
/// A job that is already installing or installed is left alone: its download
/// phase is over. A "complete" status leaves the job in `Downloading` with
/// every byte arrived, and the host promotes it to `Installing` after its own
/// disk-space check; a "removed" status is the host's cue to drop the job.
pub fn apply_status(job: &mut Job, status: &RemoteStatus, now: i64) -> bool {
    if matches!(job.state, JobState::Installing | JobState::Installed) {
        return false;
    }

    if status.completed_length > job.downloaded_bytes {
        job.downloaded_bytes = status.completed_length;
        job.last_progress_at = now;
    }
    if status.total_length > 0 {
        job.total_bytes = status.total_length;
    }
    job.speed_bytes = status.download_speed;

    let next = match status.status.as_str() {
        "active" => {
            let stalled = status.download_speed == 0
                && now.saturating_sub(job.last_progress_at) >= STALL_SECONDS;
            if stalled {
                JobState::Stalled
            } else if job.total_bytes == 0 {
                JobState::FetchingMetadata
            } else {
                JobState::Downloading
            }
        }
        "waiting" => JobState::Queued,
        "paused" => JobState::Paused,
        "error" => JobState::Error,
        "complete" | "removed" => return false,
        _ => return false,
    };

    if next == job.state {
        return false;
    }
    if !job.set_state(next, now) {
        return false;
    }
    job.error = if next == JobState::Error {
        Some(
            status
                .error_message
                .clone()
                .filter(|message| !message.trim().is_empty())
                .unwrap_or_else(|| "The download failed.".to_string()),
        )
    } else {
        None
    };
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn job() -> Job {
        Job::plan("gog-1", "T", "m", r"C:\data", "C", 0)
    }

    fn status(status: &str) -> RemoteStatus {
        RemoteStatus {
            status: status.to_string(),
            total_length: 0,
            completed_length: 0,
            download_speed: 0,
            error_code: None,
            error_message: None,
        }
    }

    #[test]
    fn daemon_args_start_an_rpc_daemon() {
        let args = daemon_args(6800, r"C:\data\downloads");
        assert!(args.contains(&"--enable-rpc".to_string()));
        assert!(args.contains(&"--rpc-listen-port=6800".to_string()));
        assert!(args.contains(&"--rpc-listen-all=false".to_string()));
        assert!(args.contains(&r"--dir=C:\data\downloads".to_string()));
        assert!(
            args.iter()
                .any(|arg| arg.starts_with("--max-concurrent-downloads="))
        );
        // No --daemon: the mingw build's daemon mode is broken.
        assert!(!args.iter().any(|arg| arg == "--daemon"));
    }

    #[test]
    fn probe_port_finds_the_first_free_one() {
        let taken = [6800u16, 6801, 6802];
        assert_eq!(
            probe_port(6800, 20, |port| !taken.contains(&port)),
            Some(6803)
        );
        assert_eq!(probe_port(6900, 20, |_| true), Some(6900));
        assert_eq!(probe_port(6800, 3, |_| false), None);
    }

    #[test]
    fn probe_port_does_not_overflow() {
        assert_eq!(probe_port(u16::MAX - 1, 10, |_| true), Some(u16::MAX - 1));
    }

    #[test]
    fn rpc_requests_are_json_rpc_2() {
        let request = add_uri(7, "magnet:?xt=x", r"C:\data\downloads\gog-1");
        assert_eq!(request["jsonrpc"], "2.0");
        assert_eq!(request["id"], 7);
        assert_eq!(request["method"], "aria2.addUri");
        assert_eq!(request["params"][0][0], "magnet:?xt=x");
        assert_eq!(request["params"][1]["dir"], r"C:\data\downloads\gog-1");

        let poll = tell_status(8, "gid-1");
        assert_eq!(poll["method"], "aria2.tellStatus");
        assert_eq!(poll["params"][0], "gid-1");
    }

    #[test]
    fn parse_gid_reads_the_result() {
        assert_eq!(
            parse_gid(&json!({ "result": "abc" })).as_deref(),
            Some("abc")
        );
        assert_eq!(parse_gid(&json!({ "error": {} })), None);
    }

    #[test]
    fn parse_status_accepts_strings_and_numbers() {
        let response = json!({
            "result": {
                "status": "active",
                "totalLength": "1000",
                "completedLength": "250",
                "downloadSpeed": "99",
                "errorCode": "1",
                "errorMessage": "boom"
            }
        });
        let parsed = parse_status(&response).unwrap();
        assert_eq!(parsed.status, "active");
        assert_eq!(parsed.total_length, 1000);
        assert_eq!(parsed.completed_length, 250);
        assert_eq!(parsed.download_speed, 99);
        assert_eq!(parsed.error_message.as_deref(), Some("boom"));

        let numeric = json!({
            "result": { "status": "complete", "totalLength": 5, "completedLength": 5, "downloadSpeed": 0 }
        });
        assert_eq!(parse_status(&numeric).unwrap().total_length, 5);
        assert_eq!(parse_status(&json!({ "error": {} })), None);
    }

    #[test]
    fn active_with_a_total_downloads() {
        let mut job = job();
        job.set_state(JobState::FetchingMetadata, 1);
        let mut status = status("active");
        status.total_length = 1000;
        status.completed_length = 400;
        status.download_speed = 50;
        assert!(apply_status(&mut job, &status, 10));
        assert_eq!(job.state, JobState::Downloading);
        assert_eq!(job.downloaded_bytes, 400);
        assert_eq!(job.total_bytes, 1000);
        assert_eq!(job.speed_bytes, 50);
    }

    #[test]
    fn active_without_a_total_fetches_metadata() {
        let mut job = job();
        let status = status("active");
        assert!(apply_status(&mut job, &status, 10));
        assert_eq!(job.state, JobState::FetchingMetadata);
    }

    #[test]
    fn a_dead_magnet_stalls() {
        let mut job = job();
        job.set_state(JobState::FetchingMetadata, 0);
        job.last_progress_at = 0;
        let status = status("active"); // speed 0, no progress
        assert!(apply_status(&mut job, &status, STALL_SECONDS));
        assert_eq!(job.state, JobState::Stalled);
    }

    #[test]
    fn progress_within_the_window_does_not_stall() {
        let mut job = job();
        job.set_state(JobState::Downloading, 0);
        let mut status = status("active");
        status.total_length = 100;
        status.download_speed = 0; // briefly idle
        assert!(!apply_status(&mut job, &status, STALL_SECONDS - 1));
        assert_eq!(job.state, JobState::Downloading);
    }

    #[test]
    fn paused_and_error_map_directly() {
        let mut job = job();
        job.set_state(JobState::Downloading, 1);
        assert!(apply_status(&mut job, &status("paused"), 2));
        assert_eq!(job.state, JobState::Paused);

        let mut failed = status("error");
        failed.error_message = Some("Disk full".into());
        assert!(apply_status(&mut job, &failed, 3));
        assert_eq!(job.state, JobState::Error);
        assert_eq!(job.error.as_deref(), Some("Disk full"));
    }

    #[test]
    fn complete_leaves_the_job_for_the_host() {
        let mut job = job();
        job.set_state(JobState::Downloading, 1);
        let mut status = status("complete");
        status.total_length = 500;
        status.completed_length = 500;
        assert!(!apply_status(&mut job, &status, 2));
        assert_eq!(job.state, JobState::Downloading);
        assert!(job.is_complete());
    }

    #[test]
    fn installing_jobs_ignore_status() {
        let mut job = job();
        job.set_state(JobState::Downloading, 1);
        job.set_state(JobState::Installing, 2);
        let mut status = status("active");
        status.total_length = 100;
        status.completed_length = 100;
        status.download_speed = 10;
        assert!(!apply_status(&mut job, &status, 3));
        assert_eq!(job.state, JobState::Installing);
        assert_eq!(job.downloaded_bytes, 0);
    }

    #[test]
    fn sidecar_prefers_the_copy_beside_the_exe() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("g-spot.exe");
        std::fs::write(&exe, b"x").unwrap();
        let beside = dir.path().join(SIDECAR_NAME);
        std::fs::write(&beside, b"sidecar").unwrap();
        let repo = dir.path().join("repo").join(SIDECAR_NAME);
        std::fs::create_dir(repo.parent().unwrap()).unwrap();
        std::fs::write(&repo, b"repo copy").unwrap();
        assert_eq!(resolve_sidecar(Some(&exe), Some(&repo)), Some(beside));
    }

    #[test]
    fn sidecar_falls_back_to_the_repo_copy() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("g-spot.exe");
        std::fs::write(&exe, b"x").unwrap();
        let repo = dir.path().join(SIDECAR_NAME);
        std::fs::write(&repo, b"repo copy").unwrap();
        assert_eq!(resolve_sidecar(Some(&exe), Some(&repo)), Some(repo));
    }

    #[test]
    fn sidecar_is_none_when_no_copy_exists() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("g-spot.exe");
        std::fs::write(&exe, b"x").unwrap();
        let missing = dir.path().join("gone.exe");
        assert_eq!(resolve_sidecar(Some(&exe), Some(&missing)), None);
        assert_eq!(resolve_sidecar(None, None), None);
    }
}
