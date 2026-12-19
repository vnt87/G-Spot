//! The Downloads screen: FitGirl repacks the launcher queues, downloads with
//! the bundled aria2 sidecar, installs silently, and registers on the shelf.
//!
//! Mirrors the Tauri edition's `src-tauri/src/downloads.rs`: same runtime
//! (poll round + per-job install on the background executor), same queue file
//! (`downloads.json` beside `library.json`), same error strings, same tests.
//! GPUI specifics: no Tokio. The poll loop is a detached `cx.spawn` task that
//! waits on `background_executor` timers and delivers through `this.update`;
//! commands apply their status directly and fire the aria2 RPC detached.

use crate::{Cmd, Screen, Shelf, library, theme::Palette, ui::with_alpha};
use gpui::{
    AnyElement, Context, FontWeight, ScrollHandle, SharedString, Window, div, prelude::*, px, rgb,
};
use gspot_downloads::{
    ExeCandidate, apply_status,
    aria2::{self, MAX_CONCURRENT_DOWNLOADS, PORT_RANGE, PORT_START},
    download_space_needed, has_room,
    heuristics::{exe_matches_title, is_uninstaller},
    install_command, install_space_needed,
    job::{Job, JobState},
    parse_gid, parse_status, pick_exe, pick_installer,
    queue::Downloads,
    unix_now,
};
use serde_json::Value;
use std::{
    collections::HashMap,
    fs,
    path::{Component, Path, PathBuf},
    sync::{LazyLock, Mutex},
    time::Duration,
};

/// Seconds between poll ticks.
const POLL_SECONDS: u64 = 2;
/// How deep the exe scan walks below a folder, and how many exes it keeps.
const EXE_SCAN_DEPTH: usize = 4;
const EXE_SCAN_LIMIT: usize = 200;
/// Width of a card's progress track.
const BAR_WIDTH: f32 = 720.0;

// ---------------------------------------------------------------------------
// Paths
// ---------------------------------------------------------------------------

/// The app's data folder and the `downloads.json` inside it.
#[derive(Clone)]
pub struct DownloadsPaths {
    pub downloads_path: PathBuf,
    pub data_dir: String,
}

impl DownloadsPaths {
    /// The data folder beside the library file.
    pub fn from_library(library_path: &Path) -> Result<Self, String> {
        let parent = library_path
            .parent()
            .ok_or("Couldn't locate the data folder.")?;
        Ok(Self {
            downloads_path: parent.join("downloads.json"),
            data_dir: parent.to_string_lossy().into_owned(),
        })
    }
}

/// The drive letter holding the library (normally "C"), for `<drive>:\Games`.
fn drive_of(library_path: &Path) -> String {
    library_path
        .components()
        .next()
        .and_then(|component| match component {
            Component::Prefix(prefix) => {
                let text = prefix.as_os_str().to_string_lossy().to_string();
                let letter = text.trim_end_matches([':', '\\', '/']);
                (!letter.is_empty()).then(|| letter.to_string())
            }
            _ => None,
        })
        .unwrap_or_else(|| "C".to_string())
}

// ---------------------------------------------------------------------------
// Views
// ---------------------------------------------------------------------------

/// Everything the Downloads screen renders for one job. `state` is the crate's
/// camelCase key, which doubles as the i18n key both editions look up.
#[derive(Clone, Debug, PartialEq)]
pub struct DownloadJobView {
    pub game_id: String,
    pub title: String,
    pub state: &'static str,
    /// 0.0–1.0; 0 while the total is unknown.
    pub progress: f64,
    pub downloaded_bytes: u64,
    /// 0 until aria2 resolves the metadata.
    pub total_bytes: u64,
    pub speed_bytes: u64,
    pub error: Option<String>,
    pub install_dir: String,
    pub staging_dir: String,
    pub installed_exe: Option<String>,
}

fn view_job(job: &Job) -> DownloadJobView {
    DownloadJobView {
        game_id: job.game_id.clone(),
        title: job.title.clone(),
        state: job.state.key(),
        progress: job.progress_ratio(),
        downloaded_bytes: job.downloaded_bytes,
        total_bytes: job.total_bytes,
        speed_bytes: job.speed_bytes,
        error: job.error.clone(),
        install_dir: job.install_dir.clone(),
        staging_dir: job.staging_dir.clone(),
        installed_exe: job.installed_exe.clone(),
    }
}

fn view(downloads: &Downloads) -> Vec<DownloadJobView> {
    downloads.jobs.iter().map(view_job).collect()
}

/// The queue as the screen sees it; an unreadable file reads as empty.
pub fn load_view(downloads_path: &Path) -> Vec<DownloadJobView> {
    with_downloads(|| Ok(view(&Downloads::load(downloads_path)?))).unwrap_or_default()
}

/// One executable in an installed game's folder, for the re-pick path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExeChoice {
    pub name: String,
    pub path: String,
    pub size: u64,
}

/// The open inline re-pick section on one installed job. `choices` is `None`
/// while the install folder is still being scanned.
#[derive(Clone)]
pub struct Repick {
    pub game_id: String,
    pub current: Option<String>,
    pub choices: Option<Vec<ExeChoice>>,
}

/// Scroll state for the card list.
pub fn new_scroll() -> ScrollHandle {
    ScrollHandle::new()
}

// ---------------------------------------------------------------------------
// Controls
// ---------------------------------------------------------------------------

/// One per-job control button on the Downloads screen. The order of the
/// variants is the navigation order inside a card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Pause,
    Resume,
    Cancel,
    Retry,
    /// Fallback for a stuck or dead magnet: the FitGirl search page.
    SearchFitgirl,
    RemoveFiles,
    OpenFolder,
    Repick,
    /// The re-pick section is open for the focused job: one per executable
    /// choice, in list order.
    RepickChoice(usize),
}

/// The controls one job shows, in the order the Tauri edition lists them.
pub fn job_controls(job: &DownloadJobView) -> Vec<Control> {
    let mut controls = Vec::with_capacity(4);
    match job.state {
        "downloading" | "fetchingMetadata" => controls.push(Control::Pause),
        "paused" | "stalled" | "queued" => controls.push(Control::Resume),
        _ => {}
    }
    if job.state != "installed" {
        controls.push(Control::Cancel);
    }
    if job.state == "error" {
        controls.push(Control::Retry);
    }
    if matches!(job.state, "stalled" | "error") {
        controls.push(Control::SearchFitgirl);
    }
    if matches!(job.state, "installed" | "error" | "paused" | "stalled") {
        controls.push(Control::RemoveFiles);
    }
    controls.push(Control::OpenFolder);
    if job.state == "installed" {
        controls.push(Control::Repick);
    }
    controls
}

impl Control {
    /// The button label in the current language. A re-pick choice shows the
    /// executable's name from `choices`.
    pub fn label(self, t: &dyn Fn(&str) -> String, choices: Option<&[ExeChoice]>) -> String {
        match self {
            Control::Pause => t("downloadPause"),
            Control::Resume => t("downloadResume"),
            Control::Cancel => t("downloadCancel"),
            Control::Retry => t("downloadRetry"),
            Control::SearchFitgirl => t("downloadSearchFitgirl"),
            Control::RemoveFiles => t("downloadRemoveFiles"),
            Control::OpenFolder => t("downloadOpenFolder"),
            Control::Repick => t("downloadRepick"),
            Control::RepickChoice(index) => choices
                .and_then(|choices| choices.get(index))
                .map(|choice| choice.name.clone())
                .unwrap_or_else(|| t("downloadRepick")),
        }
    }
}

/// `1.5 GB` style sizes, matching `DownloadsScreen.tsx`'s `formatBytes`.
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    if bytes == 0 {
        return "0 B".into();
    }
    let index = ((bytes as f64).ln() / 1024f64.ln()).floor() as usize;
    let index = index.min(UNITS.len() - 1);
    let value = bytes as f64 / 1024f64.powi(index as i32);
    if index == 0 {
        format!("{:.0} {}", value, UNITS[index])
    } else {
        format!("{:.1} {}", value, UNITS[index])
    }
}

/// The state label key for a job, e.g. `downloadStateDownloading`.
pub fn state_key(state: &str) -> String {
    format!("downloadState{}", capitalize(state))
}

fn capitalize(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

// ---------------------------------------------------------------------------
// Runtime state
// ---------------------------------------------------------------------------

/// The aria2 child, its port, the game-id -> gid map and the RPC id counter.
/// Every field is touched under `RUNTIME` for the length of one short
/// operation; no lock is ever held across a blocking call.
struct RuntimeState {
    daemon: Option<std::process::Child>,
    port: Option<u16>,
    gids: HashMap<String, String>,
    next_rpc_id: u64,
}

static RUNTIME: LazyLock<Mutex<RuntimeState>> = LazyLock::new(|| {
    Mutex::new(RuntimeState {
        daemon: None,
        port: None,
        gids: HashMap::new(),
        next_rpc_id: 0,
    })
});

/// Serializes every read-modify-write of `downloads.json`, so the poll loop
/// and the commands never clobber each other. Held only for the short file
/// operations.
static DOWNLOADS_LOCK: Mutex<()> = Mutex::new(());

fn with_downloads<T>(work: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    let _guard = DOWNLOADS_LOCK
        .lock()
        .map_err(|_| "The download queue is busy.".to_string())?;
    work()
}

fn next_rpc_id() -> u64 {
    RUNTIME
        .lock()
        .map(|mut runtime| {
            runtime.next_rpc_id = runtime.next_rpc_id.wrapping_add(1);
            runtime.next_rpc_id
        })
        .unwrap_or(1)
}

fn store_gid(game_id: &str, gid: String) {
    if let Ok(mut runtime) = RUNTIME.lock() {
        runtime.gids.insert(game_id.to_string(), gid);
    }
}

fn drop_gid(game_id: &str) {
    if let Ok(mut runtime) = RUNTIME.lock() {
        runtime.gids.remove(game_id);
    }
}

fn snapshot_gids() -> HashMap<String, String> {
    RUNTIME
        .lock()
        .map(|runtime| runtime.gids.clone())
        .unwrap_or_default()
}

fn runtime_gid(game_id: &str) -> Option<String> {
    RUNTIME
        .lock()
        .ok()
        .and_then(|runtime| runtime.gids.get(game_id).cloned())
}

fn runtime_port() -> Option<u16> {
    RUNTIME.lock().ok().and_then(|runtime| runtime.port)
}

/// True when something accepts a connection on `port` within 300 ms.
fn port_busy(port: u16) -> bool {
    use std::net::{SocketAddr, TcpStream};
    let addr: SocketAddr = ([127, 0, 0, 1], port).into();
    TcpStream::connect_timeout(&addr, Duration::from_millis(300)).is_ok()
}

/// The RPC endpoint aria2 serves (verified: `/jsonrpc`, not `/rpc`).
fn rpc_url(port: u16) -> String {
    format!("http://127.0.0.1:{port}/jsonrpc")
}

static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(5)))
        .http_status_as_error(false)
        .build()
        .into()
});

/// Sends one JSON-RPC call to the sidecar and returns the full envelope
/// (callers parse `result` out of it). Blocking: run on the background executor.
fn rpc(port: u16, body: Value) -> Option<Value> {
    let url = rpc_url(port);
    let mut response = AGENT.post(url.as_str()).send_json(body).ok()?;
    response.body_mut().read_json::<Value>().ok()
}

/// Runs RPC calls detached, off the UI thread. Does nothing when the daemon
/// isn't running.
fn fire_rpc(cx: &mut Context<Shelf>, bodies: Vec<Value>) {
    let Some(port) = runtime_port() else { return };
    cx.background_executor()
        .spawn(async move {
            for body in bodies {
                let _ = rpc(port, body);
            }
        })
        .detach();
}

/// Starts the daemon if it is not already running, returning its port. The
/// mingw build's `--daemon` is broken, so the child is tracked and killed on
/// exit; a dead child is reaped and replaced.
fn ensure_daemon(data_dir: &str) -> Option<u16> {
    let sidecar = gspot_downloads::sidecar_path()?;
    let mut runtime = RUNTIME.lock().ok()?;

    // Fast path: a live child on a known port.
    if let Some(child) = runtime.daemon.as_mut()
        && let (Ok(None), Some(port)) = (child.try_wait(), runtime.port)
    {
        return Some(port);
    }

    // Reap a dead child and pick a fresh port.
    if let Some(mut child) = runtime.daemon.take() {
        let _ = child.kill();
        let _ = child.wait();
    }
    runtime.port = None;
    let port = gspot_downloads::probe_port(PORT_START, PORT_RANGE, |port| !port_busy(port))?;

    let default_dir = format!("{data_dir}\\downloads");
    let mut command = std::process::Command::new(&sidecar);
    command.args(aria2::daemon_args(port, &default_dir));
    use std::os::windows::process::CommandExt;
    // CREATE_NO_WINDOW: aria2c is a console tool; keep its console hidden.
    command.creation_flags(0x0800_0000);
    let mut child = command.spawn().ok()?;

    // Give the daemon a moment to bind, then confirm.
    for _ in 0..16 {
        if port_busy(port) {
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    if !port_busy(port) {
        let _ = child.kill();
        return None;
    }

    runtime.daemon = Some(child);
    runtime.port = Some(port);
    Some(port)
}

/// Kills the tracked daemon. Called from the app's quit hook.
pub fn shutdown_daemon() {
    if let Ok(mut runtime) = RUNTIME.lock() {
        if let Some(mut child) = runtime.daemon.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        runtime.port = None;
        runtime.gids.clear();
    }
}

// ---------------------------------------------------------------------------
// Filesystem helpers
// ---------------------------------------------------------------------------

fn file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// Quotes each argument that contains whitespace, the way the shell expects.
fn parameters_line(arguments: &[String]) -> String {
    arguments
        .iter()
        .map(|argument| {
            if argument.chars().any(char::is_whitespace) {
                format!("\"{argument}\"")
            } else {
                argument.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn collect_exes(root: &Path, dir: &Path, depth: usize, out: &mut Vec<ExeCandidate>) {
    if depth > EXE_SCAN_DEPTH || out.len() >= EXE_SCAN_LIMIT {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_exes(root, &path, depth + 1, out);
        } else if path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"))
            && let Ok(meta) = entry.metadata()
        {
            out.push(ExeCandidate {
                path: path.to_string_lossy().into_owned(),
                size: meta.len(),
                direct: path.parent() == Some(root),
            });
        }
    }
}

/// Every `.exe` under `dir`, shallowly and capped, so the heuristics can pick.
fn exe_candidates(dir: &str) -> Vec<ExeCandidate> {
    let root = Path::new(dir);
    let mut out = Vec::new();
    collect_exes(root, root, 0, &mut out);
    out
}

/// Free bytes on the volume holding `path`, or `None` when it can't be read.
fn free_bytes(path: &str) -> Option<u64> {
    use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    use windows::core::HSTRING;
    let dir = HSTRING::from(path);
    let mut free: u64 = 0;
    // SAFETY: `dir` outlives the call; the out-pointers are valid.
    unsafe { GetDiskFreeSpaceExW(&dir, Some(&mut free), None, None).ok()? };
    Some(free)
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(Some(0)).collect()
}

/// `ShellExecuteExW` with a process handle (0 when none was returned).
fn shell_execute(
    file: &str,
    parameters: Option<&str>,
    directory: Option<&str>,
    show: bool,
) -> Result<isize, String> {
    use windows::Win32::UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::PCWSTR;

    let verb = wide("open");
    let file = wide(file);
    let parameters = parameters.map(wide);
    let directory = directory.map(wide);

    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: parameters
            .as_ref()
            .map_or(PCWSTR::null(), |p| PCWSTR(p.as_ptr())),
        lpDirectory: directory
            .as_ref()
            .map_or(PCWSTR::null(), |d| PCWSTR(d.as_ptr())),
        nShow: if show { SW_SHOWNORMAL.0 } else { 0 },
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut info) }.map_err(|error| format!("Couldn't start it. {error}"))?;
    Ok(info.hProcess.0 as isize)
}

/// Closes a handle `shell_execute` returned, when there is one.
fn close_process(raw: isize) {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    if raw != 0 {
        // SAFETY: the handle came from `ShellExecuteExW` and is closed once.
        unsafe {
            let _ = CloseHandle(HANDLE(raw as *mut core::ffi::c_void));
        }
    }
}

/// Waits for a process handle to exit, then closes it. Blocking: used on the
/// background executor.
fn wait_for_process(raw: isize) {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::Threading::{INFINITE, WaitForSingleObject};
    if raw == 0 {
        return;
    }
    // SAFETY: the handle came from `ShellExecuteExW` and is closed once.
    unsafe {
        let handle = HANDLE(raw as *mut core::ffi::c_void);
        let _ = WaitForSingleObject(handle, INFINITE);
        let _ = CloseHandle(handle);
    }
}

// ---------------------------------------------------------------------------
// Planning, executing, applying
// ---------------------------------------------------------------------------

enum ActionKind {
    /// Hand the magnet to aria2; `pause_after` resumes a paused job.
    AddUri {
        magnet: String,
        dir: String,
        pause_after: bool,
    },
    /// Hold a paused job (idempotent).
    Pause { gid: String },
    /// Poll one download's progress.
    Poll { gid: String },
}

struct JobAction {
    game_id: String,
    kind: ActionKind,
}

/// A gid whose job is gone: drop it from aria2.
struct OrphanAction {
    game_id: String,
    gid: String,
}

enum JobResult {
    Added {
        game_id: String,
        gid: Option<String>,
    },
    Polled {
        game_id: String,
        status: Option<aria2::RemoteStatus>,
    },
}

/// Decides what aria2 does this tick from the queue and the live gids. At most
/// `MAX_CONCURRENT_DOWNLOADS` queued jobs are dispatched; active jobs are
/// polled or re-added; paused jobs are held or re-added-then-paused.
fn plan_actions(
    downloads: &Downloads,
    gids: &HashMap<String, String>,
) -> (Vec<JobAction>, Vec<OrphanAction>) {
    let mut actions = Vec::new();
    let mut orphans = Vec::new();
    let max = MAX_CONCURRENT_DOWNLOADS as usize;
    let mut slots = max.saturating_sub(downloads.active_count());

    for job in &downloads.jobs {
        let kind = match job.state {
            JobState::Queued => {
                if slots == 0 {
                    continue;
                }
                slots -= 1;
                ActionKind::AddUri {
                    magnet: job.magnet.clone(),
                    dir: job.staging_dir.clone(),
                    pause_after: false,
                }
            }
            JobState::FetchingMetadata | JobState::Downloading | JobState::Stalled => {
                match gids.get(&job.game_id) {
                    Some(gid) => ActionKind::Poll { gid: gid.clone() },
                    None => ActionKind::AddUri {
                        magnet: job.magnet.clone(),
                        dir: job.staging_dir.clone(),
                        pause_after: false,
                    },
                }
            }
            JobState::Paused => match gids.get(&job.game_id) {
                Some(gid) => ActionKind::Pause { gid: gid.clone() },
                None => ActionKind::AddUri {
                    magnet: job.magnet.clone(),
                    dir: job.staging_dir.clone(),
                    pause_after: true,
                },
            },
            JobState::Installing | JobState::Installed | JobState::Error => continue,
        };
        actions.push(JobAction {
            game_id: job.game_id.clone(),
            kind,
        });
    }

    for (game_id, gid) in gids {
        if downloads.job(game_id).is_none() {
            orphans.push(OrphanAction {
                game_id: game_id.clone(),
                gid: gid.clone(),
            });
        }
    }
    (actions, orphans)
}

fn execute_actions(port: u16, actions: &[JobAction], orphans: &[OrphanAction]) -> Vec<JobResult> {
    let mut results = Vec::with_capacity(actions.len());

    for orphan in orphans {
        let _ = rpc(port, aria2::force_remove(next_rpc_id(), &orphan.gid));
        drop_gid(&orphan.game_id);
    }

    for action in actions {
        let result = match &action.kind {
            ActionKind::AddUri {
                magnet,
                dir,
                pause_after,
            } => {
                let response = rpc(port, aria2::add_uri(next_rpc_id(), magnet, dir));
                let gid = response.as_ref().and_then(parse_gid);
                if *pause_after && let Some(gid) = &gid {
                    let _ = rpc(port, aria2::pause(next_rpc_id(), gid));
                }
                JobResult::Added {
                    game_id: action.game_id.clone(),
                    gid,
                }
            }
            ActionKind::Pause { gid } => {
                let _ = rpc(port, aria2::pause(next_rpc_id(), gid));
                continue;
            }
            ActionKind::Poll { gid } => {
                let response = rpc(port, aria2::tell_status(next_rpc_id(), gid));
                let status = response.as_ref().and_then(parse_status);
                JobResult::Polled {
                    game_id: action.game_id.clone(),
                    status,
                }
            }
        };
        results.push(result);
    }
    results
}

/// What applying one round of RPC results produced.
struct Applied {
    /// Jobs whose download finished and are now marked Installing.
    completed: Vec<Job>,
    /// Games whose resume raced the poll: aria2 was still paused.
    unpauses: Vec<String>,
    /// Whether the queue changed (and was saved).
    dirty: bool,
}

/// Applies the RPC results to a fresh read of the queue, saves when something
/// changed, and marks finished downloads Installing (phase A of the install).
fn apply_results(paths: &DownloadsPaths, results: Vec<JobResult>) -> Applied {
    let applied = with_downloads(|| {
        let mut downloads = Downloads::load(&paths.downloads_path)?;
        let mut dirty = false;
        let mut finished: Vec<String> = Vec::new();
        let mut unpauses = Vec::new();

        for result in results {
            let game_id = match &result {
                JobResult::Added { game_id, .. } => game_id.clone(),
                JobResult::Polled { game_id, .. } => game_id.clone(),
            };
            let now = unix_now();
            let mut remove_job = false;

            match result {
                JobResult::Added { gid, .. } => {
                    if let Some(gid) = gid {
                        store_gid(&game_id, gid);
                        if let Some(job) = downloads.job_mut(&game_id)
                            && job.total_bytes == 0
                            && job.set_state(JobState::FetchingMetadata, now)
                        {
                            dirty = true;
                        }
                    }
                }
                JobResult::Polled { status, .. } => {
                    let Some(status) = status else {
                        // aria2 no longer knows this gid; drop it so the next
                        // tick re-adds the magnet and resumes from the control
                        // files.
                        drop_gid(&game_id);
                        continue;
                    };
                    if let Some(job) = downloads.job_mut(&game_id) {
                        let before_state = job.state;
                        let before_total = job.total_bytes;
                        let before_progress = (job.downloaded_bytes, job.speed_bytes);
                        let moved = apply_status(job, &status, now);
                        let progress_moved =
                            (job.downloaded_bytes, job.speed_bytes) != before_progress;

                        if status.status == "removed" {
                            remove_job = true;
                            dirty = true;
                        } else if status.status == "complete" {
                            finished.push(game_id.clone());
                        } else {
                            // A resume that raced the poll: the job was active,
                            // aria2 was still paused. Restore and unpause it.
                            if status.status == "paused"
                                && matches!(
                                    before_state,
                                    JobState::FetchingMetadata
                                        | JobState::Downloading
                                        | JobState::Stalled
                                )
                                && job.state == JobState::Paused
                            {
                                let _ = job.set_state(before_state, now);
                                unpauses.push(game_id.clone());
                            }
                            // The first moment the total is known: check the
                            // download fits before spending the bytes.
                            if before_total == 0 && job.total_bytes > 0 {
                                let free = free_bytes(&paths.data_dir).unwrap_or(u64::MAX);
                                if !has_room(free, download_space_needed(job.total_bytes)) {
                                    job.mark_error("Not enough disk space for this download.", now);
                                    dirty = true;
                                }
                            }
                            if moved || progress_moved {
                                dirty = true;
                            }
                        }
                    }
                }
            }

            // Outside the `job_mut` borrow: a removed job leaves the queue
            // (its staging files stay).
            if remove_job {
                downloads.remove(&game_id);
                drop_gid(&game_id);
            }
        }

        // Phase A of the install: mark each finished download Installing,
        // unless the job moved on while the tick was running.
        let mut completed = Vec::new();
        let now = unix_now();
        for game_id in finished {
            let Some(job) = downloads.job_mut(&game_id) else {
                continue;
            };
            if !job.mark_installing(now) {
                let _ = job.set_state(JobState::Downloading, now);
                if !job.mark_installing(now) {
                    continue;
                }
            }
            completed.push(job.clone());
            dirty = true;
        }

        if dirty {
            downloads.save(&paths.downloads_path)?;
        }
        Ok(Applied {
            completed,
            unpauses,
            dirty,
        })
    });
    applied.unwrap_or(Applied {
        completed: Vec::new(),
        unpauses: Vec::new(),
        dirty: false,
    })
}

// ---------------------------------------------------------------------------
// Install + shelf registration
// ---------------------------------------------------------------------------

/// What one install produced: whether the queue changed, and the game to put
/// on the shelf (id, title, exe) when the install succeeded.
#[derive(Default)]
pub struct InstallReport {
    pub changed: bool,
    pub registered: Option<(String, String, String)>,
}

/// Runs one finished download's installer. Blocking: runs on the background
/// executor. The job is re-read before every mutation so a cancel mid-install
/// wins.
fn install_job(paths: &DownloadsPaths, job: Job) -> InstallReport {
    let fail = |message: &str| InstallReport {
        changed: set_job_error(paths, &job.game_id, message),
        registered: None,
    };

    // The repack's installer lives in the staging folder.
    let Some(installer) = pick_installer(&exe_candidates(&job.staging_dir)) else {
        return fail("The repack has no installer to run.");
    };

    // Second disk-space check: the repack stays while the game extracts.
    let free = free_bytes(&paths.data_dir).unwrap_or(u64::MAX);
    if !has_room(free, install_space_needed(job.total_bytes)) {
        return fail("Not enough disk space to install this game.");
    }

    let (program, arguments) = install_command(&installer, &job.install_dir);
    let tracking = match shell_execute(&program, Some(&parameters_line(&arguments)), None, true) {
        Ok(tracking) => tracking,
        Err(_) => return fail("The installer wouldn't start."),
    };
    wait_for_process(tracking);

    // The heuristic picks the game's exe; the user can re-pick it later.
    let exe = pick_exe(&exe_candidates(&job.install_dir), &job.title);
    let now = unix_now();
    let installed = with_downloads(|| {
        let mut downloads = Downloads::load(&paths.downloads_path)?;
        let Some(current) = downloads.job_mut(&job.game_id) else {
            return Ok(false);
        };
        match &exe {
            Some(exe) => {
                if !current.mark_installed(exe.clone(), now) {
                    return Ok(false);
                }
            }
            None => {
                current.mark_error(
                    "The installer finished but the game's executable wasn't found.",
                    now,
                );
            }
        }
        downloads.save(&paths.downloads_path)?;
        Ok(exe.is_some())
    })
    .unwrap_or(false);

    InstallReport {
        changed: true,
        registered: exe
            .filter(|_| installed)
            .map(|exe| (job.game_id.clone(), job.title.clone(), exe)),
    }
}

fn set_job_error(paths: &DownloadsPaths, game_id: &str, message: &str) -> bool {
    let now = unix_now();
    with_downloads(|| {
        let mut downloads = Downloads::load(&paths.downloads_path)?;
        let Some(job) = downloads.job_mut(game_id) else {
            return Ok(false);
        };
        let moved = job.mark_error(message, now);
        if moved {
            downloads.save(&paths.downloads_path)?;
        }
        Ok(moved)
    })
    .unwrap_or(false)
}

/// Finishes installs a previous run left mid-flight: the heuristic decides, so
/// a half-finished install resolves to Installed or Error instead of hanging.
/// Returns whether the queue changed and the games to register.
fn finalize_stale_installs(paths: &DownloadsPaths) -> (bool, Vec<(String, String, String)>) {
    let now = unix_now();
    let mut registered: Vec<(String, String, String)> = Vec::new();
    let changed = with_downloads(|| {
        let mut downloads = Downloads::load(&paths.downloads_path)?;
        let mut changed = false;
        for job in downloads.jobs.iter_mut() {
            if job.state != JobState::Installing {
                continue;
            }
            let game_id = job.game_id.clone();
            let title = job.title.clone();
            let install_dir = job.install_dir.clone();
            if let Some(exe) = pick_exe(&exe_candidates(&install_dir), &title) {
                job.mark_installed(exe.clone(), now);
                registered.push((game_id, title, exe));
            } else {
                job.mark_error(
                    "The install did not finish. Open the game's folder or retry it.",
                    now,
                );
            }
            changed = true;
        }
        if changed {
            downloads.save(&paths.downloads_path)?;
        }
        Ok(changed)
    })
    .unwrap_or(false);
    (changed, registered)
}

/// Developer and blurb for a catalog game, for the shelf entry.
fn catalog_info(id: &str) -> (String, String) {
    let catalog = gspot_discovery::bundled_catalog();
    let game = catalog.games.iter().find(|game| game.id == id);
    (
        game.map(|game| game.developer.clone()).unwrap_or_default(),
        game.map(|game| game.blurb.clone()).unwrap_or_default(),
    )
}

// ---------------------------------------------------------------------------
// The poll loop
// ---------------------------------------------------------------------------

/// The result of one poll round: whether the queue changed, which downloads
/// finished (now Installing), and which stale installs were finalized
/// (game id, title, picked exe).
#[derive(Default)]
pub struct PollReport {
    pub changed: bool,
    pub completed: Vec<Job>,
    pub registered: Vec<(String, String, String)>,
}

/// One blocking round: finalize stale installs, make sure aria2 runs, plan,
/// talk to it, apply. Runs on the background executor.
fn poll_round(paths: &DownloadsPaths) -> PollReport {
    let mut report = PollReport::default();

    // An install left mid-flight by a previous run finishes here.
    let (stale_changed, registered) = finalize_stale_installs(paths);
    report.changed |= stale_changed;
    report.registered = registered;

    let Some(port) = ensure_daemon(&paths.data_dir) else {
        return report;
    };

    let (actions, orphans) = {
        let Ok(downloads) = Downloads::load(&paths.downloads_path) else {
            return report;
        };
        plan_actions(&downloads, &snapshot_gids())
    };
    if actions.is_empty() && orphans.is_empty() {
        return report;
    }

    let results = execute_actions(port, &actions, &orphans);
    let applied = apply_results(paths, results);

    // A resume that raced the poll: aria2 was still paused, so unpause it.
    for game_id in &applied.unpauses {
        if let Some(gid) = runtime_gid(game_id) {
            let _ = rpc(port, aria2::unpause(next_rpc_id(), &gid));
        }
    }

    report.changed |= applied.dirty;
    report.completed = applied.completed;
    report
}

/// Spawns the persistent polling loop: the first round runs at once, then one
/// per `POLL_SECONDS`. It is a detached task, not a second tick loop, and ends
/// when the Shelf entity is gone.
pub fn start_polling(cx: &mut Context<Shelf>, paths: DownloadsPaths) {
    cx.spawn(async move |this, cx| {
        loop {
            let round = paths.clone();
            let report = cx
                .background_executor()
                .spawn(async move { poll_round(&round) })
                .await;
            let delivered = this.update(cx, |this, cx| this.apply_poll_report(report, &paths, cx));
            if delivered.is_err() {
                break;
            }
            cx.background_executor()
                .timer(Duration::from_secs(POLL_SECONDS))
                .await;
        }
    })
    .detach();
}

// ---------------------------------------------------------------------------
// Shelf: delivery, commands, navigation
// ---------------------------------------------------------------------------

impl Shelf {
    fn downloads_paths(&self) -> Result<DownloadsPaths, String> {
        DownloadsPaths::from_library(&self.path)
    }

    /// Replaces the queue view, keeping focus, the re-pick section and the
    /// control focus valid, and repaints only when something changed.
    pub fn set_download_jobs(&mut self, jobs: Vec<DownloadJobView>, cx: &mut Context<Self>) {
        if jobs == self.download_jobs {
            return;
        }
        self.download_jobs = jobs;
        self.download_focus = self
            .download_focus
            .min(self.download_jobs.len().saturating_sub(1));
        if let Some(repick) = &self.repick
            && !self
                .download_jobs
                .iter()
                .any(|job| job.game_id == repick.game_id && job.state == "installed")
        {
            self.repick = None;
        }
        self.clamp_download_action();
        cx.notify();
    }

    fn refresh_downloads(&mut self, paths: &DownloadsPaths, cx: &mut Context<Self>) {
        self.set_download_jobs(load_view(&paths.downloads_path), cx);
    }

    fn clamp_download_action(&mut self) {
        let len = self.focused_controls().len() as isize;
        if self.download_action >= len {
            self.download_action = len - 1;
        }
    }

    /// The controls of one card: its buttons, then (while the re-pick section
    /// is open and scanned) one per executable choice.
    fn card_controls(&self, job: &DownloadJobView) -> Vec<Control> {
        let mut controls = job_controls(job);
        if let Some(repick) = &self.repick
            && repick.game_id == job.game_id
            && let Some(choices) = &repick.choices
        {
            controls.extend((0..choices.len()).map(Control::RepickChoice));
        }
        controls
    }

    fn focused_controls(&self) -> Vec<Control> {
        self.download_jobs
            .get(self.download_focus)
            .map(|job| self.card_controls(job))
            .unwrap_or_default()
    }

    /// Delivers one poll round on the main thread: registers installed games,
    /// refreshes the queue view and starts the installers.
    fn apply_poll_report(
        &mut self,
        report: PollReport,
        paths: &DownloadsPaths,
        cx: &mut Context<Self>,
    ) {
        for (game_id, title, exe) in &report.registered {
            self.register_installed(game_id, title, exe, cx);
        }
        if report.changed || !report.completed.is_empty() {
            self.refresh_downloads(paths, cx);
        }
        for job in report.completed {
            let work_paths = paths.clone();
            let task = cx
                .background_executor()
                .spawn(async move { install_job(&work_paths, job) });
            let paths = paths.clone();
            cx.spawn(async move |this, cx| {
                let report = task.await;
                let _ = this.update(cx, |this, cx| this.apply_install_report(report, &paths, cx));
            })
            .detach();
        }
    }

    fn apply_install_report(
        &mut self,
        report: InstallReport,
        paths: &DownloadsPaths,
        cx: &mut Context<Self>,
    ) {
        if let Some((game_id, title, exe)) = &report.registered {
            self.register_installed(game_id, title, exe, cx);
        }
        if report.changed {
            self.refresh_downloads(paths, cx);
        }
    }

    /// Puts an installed game on the shelf: updates the exe of a game with the
    /// same id, or adds a new entry with the catalog's details and the next
    /// accent. Runs on the main thread, like all library mutation.
    pub fn register_installed(
        &mut self,
        game_id: &str,
        title: &str,
        exe: &str,
        cx: &mut Context<Self>,
    ) {
        let Ok(mut all) = library::load(&self.path) else {
            return;
        };
        let mut added = false;
        if let Some(game) = all.iter_mut().find(|game| game.id == game_id) {
            game.exe = exe.to_string();
        } else {
            let (developer, blurb) = catalog_info(game_id);
            let accent = library::ACCENTS[all.len() % library::ACCENTS.len()];
            all.push(library::Game {
                id: game_id.to_string(),
                title: title.chars().take(80).collect(),
                developer: developer.chars().take(80).collect(),
                blurb: blurb.chars().take(180).collect(),
                exe: exe.to_string(),
                accent: accent.to_string(),
                extra: Default::default(),
            });
            added = true;
        }
        if library::save(&self.path, &all).is_err() {
            return;
        }
        self.games = all
            .into_iter()
            .filter(|game| !self.hidden.contains(&game.id))
            .collect();
        self.index = self.index.min(self.games.len());
        if added {
            self.queue_art(vec![game_id.to_string()], cx);
        }
        cx.notify();
    }

    // ---- commands ----

    /// Queues a Discovery game's magnet. Fails when the game has no repack or
    /// is already queued.
    pub fn downloads_start(&mut self, game_id: &str, cx: &mut Context<Self>) -> Result<(), String> {
        if !library::is_valid_id(game_id) {
            return Err("That game id is not valid.".into());
        }
        let catalog = gspot_discovery::bundled_catalog();
        let game = catalog
            .games
            .iter()
            .find(|game| game.id == game_id)
            .ok_or("This game isn't in the catalog.")?;
        let magnet = gspot_discovery::download_magnet(catalog, game_id)
            .ok_or("This game has no repack to download.")?;
        let title = game.title.clone();
        let paths = self.downloads_paths()?;
        let drive = drive_of(&self.path);

        let jobs = with_downloads(|| {
            let mut downloads = Downloads::load(&paths.downloads_path)?;
            if downloads.job(game_id).is_some() {
                return Err("This game is already in your downloads.".into());
            }
            let job = Job::plan(game_id, &title, magnet, &paths.data_dir, &drive, unix_now());
            downloads.upsert(job);
            downloads.save(&paths.downloads_path)?;
            Ok(view(&downloads))
        })?;
        self.set_download_jobs(jobs, cx);
        Ok(())
    }

    /// Changes one job under the queue lock and returns the new view.
    fn update_job(
        &self,
        game_id: &str,
        change: impl FnOnce(&mut Job, i64) -> Result<(), String>,
    ) -> Result<Vec<DownloadJobView>, String> {
        let paths = self.downloads_paths()?;
        with_downloads(|| {
            let mut downloads = Downloads::load(&paths.downloads_path)?;
            let Some(job) = downloads.job_mut(game_id) else {
                return Err("That download is no longer in the queue.".into());
            };
            change(job, unix_now())?;
            downloads.save(&paths.downloads_path)?;
            Ok(view(&downloads))
        })
    }

    /// Shows a command's view, or its error as a toast, then runs `after`.
    fn finish_command(
        &mut self,
        result: Result<Vec<DownloadJobView>, String>,
        cx: &mut Context<Self>,
        after: impl FnOnce(&mut Context<Self>),
    ) {
        match result {
            Ok(jobs) => {
                self.set_download_jobs(jobs, cx);
                after(cx);
            }
            Err(error) => {
                self.say(error);
                cx.notify();
            }
        }
    }

    pub fn downloads_pause(&mut self, game_id: &str, cx: &mut Context<Self>) {
        let gid = runtime_gid(game_id);
        let result = self.update_job(game_id, |job, now| {
            if job.state != JobState::Paused && !job.set_state(JobState::Paused, now) {
                return Err("Couldn't pause that download.".into());
            }
            Ok(())
        });
        self.finish_command(result, cx, |cx| {
            if let Some(gid) = gid {
                fire_rpc(cx, vec![aria2::pause(next_rpc_id(), &gid)]);
            }
        });
    }

    pub fn downloads_resume(&mut self, game_id: &str, cx: &mut Context<Self>) {
        let gid = runtime_gid(game_id);
        let live = gid.is_some();
        let result = self.update_job(game_id, |job, now| {
            if job.state != JobState::Paused {
                return Err("That download isn't paused.".into());
            }
            // With a live gid, resume in place; without one, re-queue for a
            // fresh add (the control files let aria2 continue where it left off).
            let resumed = if live {
                job.set_state(JobState::FetchingMetadata, now)
            } else {
                job.set_state(JobState::Queued, now)
            };
            if !resumed {
                return Err("Couldn't resume that download.".into());
            }
            Ok(())
        });
        self.finish_command(result, cx, |cx| {
            if let Some(gid) = gid {
                fire_rpc(cx, vec![aria2::unpause(next_rpc_id(), &gid)]);
            }
        });
    }

    /// Drops the job from the queue and aria2; the staging files stay.
    pub fn downloads_cancel(&mut self, game_id: &str, cx: &mut Context<Self>) {
        let gid = runtime_gid(game_id);
        let result = self.paths_view_remove(game_id);
        let id = game_id.to_string();
        self.finish_command(result, cx, move |cx| {
            drop_gid(&id);
            if let Some(gid) = gid {
                fire_rpc(cx, vec![aria2::force_remove(next_rpc_id(), &gid)]);
            }
        });
    }

    fn paths_view_remove(&self, game_id: &str) -> Result<Vec<DownloadJobView>, String> {
        let paths = self.downloads_paths()?;
        with_downloads(|| {
            let mut downloads = Downloads::load(&paths.downloads_path)?;
            if downloads.remove(game_id).is_none() {
                return Err("That download is no longer in the queue.".into());
            }
            downloads.save(&paths.downloads_path)?;
            Ok(view(&downloads))
        })
    }

    /// Returns a failed or stalled job to the queue. Progress is kept: aria2
    /// resumes from its control files.
    pub fn downloads_retry(&mut self, game_id: &str, cx: &mut Context<Self>) {
        let gid = runtime_gid(game_id);
        let result = self.update_job(game_id, |job, now| {
            if !job.retry(now) {
                return Err("Couldn't retry that download.".into());
            }
            Ok(())
        });
        let id = game_id.to_string();
        self.finish_command(result, cx, move |cx| {
            drop_gid(&id);
            if let Some(gid) = gid {
                fire_rpc(cx, vec![aria2::force_remove(next_rpc_id(), &gid)]);
            }
        });
    }

    /// Opens the install folder for an installed game, else the staging folder.
    pub fn downloads_open_folder(&mut self, game_id: &str, cx: &mut Context<Self>) {
        let result = self.downloads_paths().and_then(|paths| {
            let dir = with_downloads(|| {
                let downloads = Downloads::load(&paths.downloads_path)?;
                let job = downloads
                    .job(game_id)
                    .ok_or("That download is no longer in the queue.")?;
                Ok(if job.state.is_done() {
                    job.install_dir.clone()
                } else {
                    job.staging_dir.clone()
                })
            })?;
            shell_execute(&dir, None, None, true).map(close_process)
        });
        if let Err(error) = result {
            self.say(error);
            cx.notify();
        }
    }

    /// Deletes the repack files from staging. Refused while a download or
    /// install is still using them. A paused job's aria2 entry goes too:
    /// without the control files a later resume starts the download over.
    pub fn downloads_remove_files(&mut self, game_id: &str, cx: &mut Context<Self>) {
        let staging = self.downloads_paths().and_then(|paths| {
            with_downloads(|| {
                let downloads = Downloads::load(&paths.downloads_path)?;
                let job = downloads
                    .job(game_id)
                    .ok_or("That download is no longer in the queue.")?;
                match job.state {
                    JobState::FetchingMetadata | JobState::Downloading | JobState::Installing => {
                        Err("That download is still in progress.".into())
                    }
                    _ => Ok(job.staging_dir.clone()),
                }
            })
        });
        let staging = match staging {
            Ok(staging) => staging,
            Err(error) => {
                self.say(error);
                cx.notify();
                return;
            }
        };
        let id = game_id.to_string();
        let task = cx.background_executor().spawn(async move {
            let path = Path::new(&staging);
            if path.exists() {
                fs::remove_dir_all(path)
                    .map_err(|error| format!("Couldn't delete the repack files. {error}"))?;
            }
            let gid = runtime_gid(&id);
            drop_gid(&id);
            if let (Some(port), Some(gid)) = (runtime_port(), gid) {
                let _ = rpc(port, aria2::force_remove(next_rpc_id(), &gid));
            }
            Ok::<(), String>(())
        });
        cx.spawn(async move |this, cx| {
            if let Err(error) = task.await {
                let _ = this.update(cx, |this, cx| {
                    this.say(error);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// Opens or closes the inline exe re-pick for one installed job. Opening
    /// scans the install folder in the background.
    pub fn toggle_repick(&mut self, game_id: &str, cx: &mut Context<Self>) {
        if self
            .repick
            .as_ref()
            .is_some_and(|repick| repick.game_id == game_id)
        {
            self.repick = None;
            self.clamp_download_action();
            cx.notify();
            return;
        }
        let current = self
            .download_jobs
            .iter()
            .find(|job| job.game_id == game_id)
            .and_then(|job| job.installed_exe.clone());
        self.repick = Some(Repick {
            game_id: game_id.to_string(),
            current,
            choices: None,
        });
        cx.notify();

        let paths = match self.downloads_paths() {
            Ok(paths) => paths,
            Err(error) => {
                self.repick = None;
                self.say(error);
                return;
            }
        };
        let id = game_id.to_string();
        let task = cx
            .background_executor()
            .spawn(async move { exe_choices(&paths, &id) });
        let id = game_id.to_string();
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                let open = this
                    .repick
                    .as_ref()
                    .is_some_and(|repick| repick.game_id == id);
                match result {
                    Ok(choices) if open => {
                        if let Some(repick) = this.repick.as_mut() {
                            repick.choices = Some(choices);
                        }
                    }
                    Ok(_) => {}
                    Err(error) => {
                        this.say(error);
                        if open {
                            this.repick = None;
                            this.clamp_download_action();
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Points an installed game at a different exe and updates the shelf entry.
    pub fn downloads_repick_exe(&mut self, game_id: &str, exe: &str, cx: &mut Context<Self>) {
        if !Path::new(exe).is_file() {
            self.say("That executable doesn't exist.");
            cx.notify();
            return;
        }
        let exe_owned = exe.to_string();
        let title = self
            .download_jobs
            .iter()
            .find(|job| job.game_id == game_id)
            .map(|job| job.title.clone())
            .unwrap_or_default();
        let result = self.update_job(game_id, |job, _| {
            job.installed_exe = Some(exe_owned);
            Ok(())
        });
        match result {
            Ok(jobs) => {
                self.register_installed(game_id, &title, exe, cx);
                self.repick = None;
                self.set_download_jobs(jobs, cx);
                self.clamp_download_action();
                cx.notify();
            }
            Err(error) => {
                self.say(error);
                cx.notify();
            }
        }
    }

    // ---- navigation ----

    /// Opens the Downloads screen with the first card focused.
    pub fn open_downloads(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.screen, Screen::Shelf | Screen::Settings) || self.running.is_some() {
            return;
        }
        self.download_focus = 0;
        self.download_action = -1;
        self.repick = None;
        if let Ok(paths) = self.downloads_paths() {
            self.download_jobs = load_view(&paths.downloads_path);
        }
        self.screen = Screen::Downloads;
        cx.notify();
    }

    pub fn close_downloads(&mut self, cx: &mut Context<Self>) {
        self.repick = None;
        self.set_screen(Screen::Shelf, cx);
    }

    /// The "d" key and the header button: open, or close again.
    pub fn toggle_downloads(&mut self, cx: &mut Context<Self>) {
        match self.screen {
            Screen::Downloads => self.close_downloads(cx),
            Screen::Shelf => self.open_downloads(cx),
            _ => {}
        }
    }

    pub fn downloads_cmd(&mut self, cmd: Cmd, _window: &mut Window, cx: &mut Context<Self>) {
        match cmd {
            Cmd::Back | Cmd::Settings | Cmd::Download => self.close_downloads(cx),
            Cmd::Up => self.move_downloads_card(-1, cx),
            Cmd::Down => self.move_downloads_card(1, cx),
            Cmd::Left => self.move_downloads_control(-1, cx),
            Cmd::Right => self.move_downloads_control(1, cx),
            Cmd::Confirm | Cmd::Space => self.activate_downloads(cx),
            Cmd::Info => self.open_controller(cx),
            _ => {}
        }
    }

    /// Up/down step between cards, wrapping at both ends. Focus returns to the
    /// card itself.
    fn move_downloads_card(&mut self, delta: isize, cx: &mut Context<Self>) {
        let count = self.download_jobs.len() as isize;
        if count == 0 {
            return;
        }
        self.download_focus = (self.download_focus as isize + delta).rem_euclid(count) as usize;
        self.download_action = -1;
        self.download_scroll.scroll_to_item(self.download_focus);
        cx.notify();
    }

    /// Left/right step between the focused card's controls, wrapping.
    fn move_downloads_control(&mut self, delta: isize, cx: &mut Context<Self>) {
        let len = self.focused_controls().len() as isize;
        if len == 0 {
            return;
        }
        let index = self.download_action.max(0);
        self.download_action = (index + delta).rem_euclid(len);
        cx.notify();
    }

    /// A / Enter presses the focused control; on the bare card it presses the
    /// card's first control.
    fn activate_downloads(&mut self, cx: &mut Context<Self>) {
        let controls = self.focused_controls();
        let index = if self.download_action >= 0 {
            self.download_action as usize
        } else {
            0
        };
        self.press_control(self.download_focus, index, controls.len(), cx);
    }

    /// Focuses control `index` of card `card` and presses it.
    pub fn press_control(
        &mut self,
        card: usize,
        index: usize,
        _len: usize,
        cx: &mut Context<Self>,
    ) {
        let Some(job) = self.download_jobs.get(card) else {
            return;
        };
        let game_id = job.game_id.clone();
        let Some(control) = self.card_controls(job).get(index).copied() else {
            return;
        };
        self.download_focus = card;
        self.download_action = index as isize;
        match control {
            Control::Pause => self.downloads_pause(&game_id, cx),
            Control::Resume => self.downloads_resume(&game_id, cx),
            Control::Cancel => self.downloads_cancel(&game_id, cx),
            Control::Retry => self.downloads_retry(&game_id, cx),
            Control::SearchFitgirl => {
                let result = crate::discovery::open_target_url(
                    &game_id,
                    gspot_discovery::OpenTarget::FitGirl,
                )
                .and_then(|url| crate::discovery::open_in_browser(&url));
                if let Err(error) = result {
                    self.say(error);
                }
            }
            Control::RemoveFiles => self.downloads_remove_files(&game_id, cx),
            Control::OpenFolder => self.downloads_open_folder(&game_id, cx),
            Control::Repick => self.toggle_repick(&game_id, cx),
            Control::RepickChoice(choice) => {
                let exe = self
                    .repick
                    .as_ref()
                    .and_then(|repick| repick.choices.as_ref())
                    .and_then(|choices| choices.get(choice))
                    .map(|choice| choice.path.clone());
                if let Some(exe) = exe {
                    self.downloads_repick_exe(&game_id, &exe, cx);
                }
            }
        }
        cx.notify();
    }

    // ---- rendering ----

    pub fn render_downloads(&self, pal: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let header = div()
            .flex()
            .justify_between()
            .items_start()
            .gap(px(24.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_size(px(56.0))
                            .font_weight(FontWeight::BLACK)
                            .child(self.t("downloads")),
                    )
                    .child(
                        div()
                            .max_w(px(900.0))
                            .text_size(px(21.0))
                            .text_color(rgb(pal.muted))
                            .child(self.t("downloadsIntro")),
                    ),
            )
            .child(
                div().flex().w(px(220.0)).child(
                    self.dialog_button(
                        pal,
                        "downloads-close".into(),
                        self.t("back"),
                        false,
                        false,
                        false,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.close_downloads(cx))),
                ),
            );

        let list: AnyElement = if self.download_jobs.is_empty() {
            div()
                .text_size(px(23.0))
                .text_color(rgb(pal.muted))
                .child(self.t("downloadsEmpty"))
                .into_any_element()
        } else {
            let cards: Vec<AnyElement> = self
                .download_jobs
                .iter()
                .enumerate()
                .map(|(index, job)| self.download_card(pal, index, job, cx))
                .collect();
            div()
                .id("downloads-list")
                .flex()
                .flex_col()
                .gap(px(14.0))
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(&self.download_scroll)
                .children(cards)
                .into_any_element()
        };

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap(px(18.0))
            .px(px(64.0))
            .pt(px(24.0))
            .child(header)
            .child(list)
            .into_any_element()
    }

    fn download_button(
        &self,
        pal: &Palette,
        id: String,
        focused: bool,
        on: bool,
    ) -> gpui::Stateful<gpui::Div> {
        div()
            .id(SharedString::from(id))
            .flex()
            .items_center()
            .px(px(22.0))
            .py(px(10.0))
            .rounded(px(12.0))
            .border_2()
            .border_color(rgb(if focused || on {
                pal.signal
            } else {
                pal.panel_edge
            }))
            .bg(if on {
                with_alpha(rgb(pal.signal).into(), 0.10)
            } else {
                rgb(pal.bg.1).into()
            })
            .text_size(px(21.0))
            .font_weight(FontWeight::BOLD)
            .cursor_pointer()
    }

    fn download_card(
        &self,
        pal: &Palette,
        index: usize,
        job: &DownloadJobView,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let focused = index == self.download_focus;
        let controls = self.card_controls(job);
        let base = job_controls(job).len();
        let repick = self
            .repick
            .as_ref()
            .filter(|repick| repick.game_id == job.game_id);
        let choices = repick.and_then(|repick| repick.choices.as_deref());
        let t = |key: &str| self.t(key);

        let chip_color = match job.state {
            "downloading" | "installing" => pal.signal,
            "installed" => 0x8ED79B,
            "error" => 0xE8887A,
            _ => pal.muted,
        };
        let chip = div()
            .px(px(14.0))
            .py(px(4.0))
            .rounded(px(999.0))
            .border_1()
            .border_color(rgb(chip_color))
            .text_color(rgb(chip_color))
            .text_size(px(15.0))
            .font_weight(FontWeight::BOLD)
            .child(self.t(&state_key(job.state)).to_uppercase());

        let shows_bar = matches!(
            job.state,
            "downloading" | "fetchingMetadata" | "stalled" | "installing"
        );
        let progress = shows_bar.then(|| {
            let mut detail = if job.total_bytes > 0 {
                self.tf(
                    "downloadBytesOf",
                    &[
                        ("done", format_bytes(job.downloaded_bytes)),
                        ("total", format_bytes(job.total_bytes)),
                    ],
                )
            } else {
                self.t("downloadUnknownSize")
            };
            if job.speed_bytes > 0 {
                detail.push_str(" · ");
                detail.push_str(
                    &self.tf("downloadSpeed", &[("speed", format_bytes(job.speed_bytes))]),
                );
            }
            let fill = BAR_WIDTH * job.progress.clamp(0.0, 1.0) as f32;
            div()
                .relative()
                .w(px(BAR_WIDTH))
                .h(px(34.0))
                .overflow_hidden()
                .rounded(px(999.0))
                .border_1()
                .border_color(rgb(pal.panel_edge))
                .bg(with_alpha(rgb(0x000000).into(), 0.35))
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .h_full()
                        .w(px(fill))
                        .rounded(px(999.0))
                        .bg(rgb(pal.signal)),
                )
                .child(
                    div()
                        .relative()
                        .h_full()
                        .flex()
                        .items_center()
                        .px(px(16.0))
                        .text_size(px(16.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(pal.text))
                        .child(detail),
                )
        });

        let buttons: Vec<AnyElement> = controls[..base]
            .iter()
            .enumerate()
            .map(|(n, control)| {
                let is_focus = focused && self.download_action == n as isize;
                let open = *control == Control::Repick && repick.is_some();
                self.download_button(pal, format!("download-{index}-{n}"), is_focus, open)
                    .child(control.label(&t, choices))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.press_control(index, n, 0, cx);
                    }))
                    .into_any_element()
            })
            .collect();

        let repick_section = repick.map(|repick| {
            let body: Vec<AnyElement> = match &repick.choices {
                None => vec![self.repick_note(pal, "downloadRepickLoading")],
                Some(list) if list.is_empty() => vec![self.repick_note(pal, "downloadRepickNone")],
                Some(list) => list
                    .iter()
                    .enumerate()
                    .map(|(c, choice)| {
                        let n = base + c;
                        let is_focus = focused && self.download_action == n as isize;
                        let current = repick.current.as_deref() == Some(choice.path.as_str());
                        self.download_button(
                            pal,
                            format!("download-{index}-{n}"),
                            is_focus,
                            current,
                        )
                        .w_full()
                        .child(choice.name.clone())
                        .when(current, |d| {
                            d.child(
                                div()
                                    .ml(px(10.0))
                                    .text_color(rgb(pal.muted))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(format!("({})", self.t("downloadCurrentFile"))),
                            )
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.press_control(index, n, 0, cx);
                        }))
                        .into_any_element()
                    })
                    .collect(),
            };
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .pt(px(10.0))
                .border_t_1()
                .border_color(rgb(pal.panel_edge))
                .children(body)
        });

        div()
            .id(SharedString::from(format!("download-card-{index}")))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .p(px(20.0))
            .rounded(px(16.0))
            .border_2()
            .border_color(rgb(if focused { pal.signal } else { pal.panel_edge }))
            .bg(if focused {
                with_alpha(rgb(pal.signal).into(), 0.07)
            } else {
                with_alpha(rgb(pal.text).into(), 0.03)
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                this.download_focus = index;
                this.download_action = -1;
                cx.notify();
            }))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .gap(px(16.0))
                    .child(
                        div()
                            .text_size(px(30.0))
                            .font_weight(FontWeight::BOLD)
                            .child(job.title.clone()),
                    )
                    .child(chip),
            )
            .when_some(progress, |d, bar| d.child(bar))
            .when_some(job.error.clone(), |d, error| {
                d.child(
                    div()
                        .text_size(px(18.0))
                        .text_color(rgb(0xE8887A))
                        .child(error),
                )
            })
            .child(div().flex().flex_wrap().gap(px(10.0)).children(buttons))
            .when_some(repick_section, |d, section| d.child(section))
            .into_any_element()
    }

    fn repick_note(&self, pal: &Palette, key: &str) -> AnyElement {
        div()
            .text_size(px(17.0))
            .text_color(rgb(pal.muted))
            .child(self.t(key))
            .into_any_element()
    }
}

/// The exes in an installed game's folder, best guess first, for re-picking.
/// Blocking: runs on the background executor.
fn exe_choices(paths: &DownloadsPaths, game_id: &str) -> Result<Vec<ExeChoice>, String> {
    let (install_dir, title) = with_downloads(|| {
        let downloads = Downloads::load(&paths.downloads_path)?;
        let job = downloads
            .job(game_id)
            .ok_or("That download is no longer in the queue.")?;
        Ok((job.install_dir.clone(), job.title.clone()))
    })?;
    let mut candidates = exe_candidates(&install_dir);
    candidates.retain(|candidate| !is_uninstaller(&candidate.path) && candidate.size > 0);
    candidates.sort_by(|a, b| {
        let a_match = exe_matches_title(file_name(&a.path), &title);
        let b_match = exe_matches_title(file_name(&b.path), &title);
        b_match
            .cmp(&a_match)
            .then(b.direct.cmp(&a.direct))
            .then(b.size.cmp(&a.size))
    });
    Ok(candidates
        .into_iter()
        .map(|candidate| ExeChoice {
            name: file_name(&candidate.path).to_string(),
            path: candidate.path,
            size: candidate.size,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drive_of_extracts_the_drive_letter() {
        assert_eq!(drive_of(Path::new(r"C:\Github\data\library.json")), "C");
        assert_eq!(drive_of(Path::new(r"C:\data\library.json")), "C");
        // A UNC or relative path falls back to C.
        assert_eq!(drive_of(Path::new("data/library.json")), "C");
    }

    #[test]
    fn parameters_line_quotes_spaced_arguments() {
        let arguments = vec![
            "/VERYSILENT".to_string(),
            "/DIR=C:\\Games\\Hollow Knight".to_string(),
        ];
        assert_eq!(
            parameters_line(&arguments),
            "/VERYSILENT \"/DIR=C:\\Games\\Hollow Knight\""
        );
    }

    #[test]
    fn file_name_takes_the_basename() {
        assert_eq!(file_name(r"C:\Games\Foo\game.exe"), "game.exe");
        assert_eq!(file_name("game.exe"), "game.exe");
        assert_eq!(file_name(r"C:\Games\Foo"), "Foo");
    }

    #[test]
    fn plan_dispatches_one_at_a_time() {
        let mut downloads = Downloads::new();
        downloads.upsert(Job::plan("a", "A", "m", r"C:\d", "C", 0));
        downloads.upsert(Job::plan("b", "B", "m", r"C:\d", "C", 0));
        let gids = HashMap::new();
        let (actions, orphans) = plan_actions(&downloads, &gids);
        assert_eq!(actions.len(), 1);
        assert_eq!(orphans.len(), 0);
        assert_eq!(actions[0].game_id, "a");
        assert!(matches!(actions[0].kind, ActionKind::AddUri { .. }));
    }

    #[test]
    fn plan_polls_an_active_job_with_a_gid() {
        let mut downloads = Downloads::new();
        let mut active = Job::plan("a", "A", "m", r"C:\d", "C", 0);
        active.set_state(JobState::Downloading, 1);
        downloads.upsert(active);
        let gids = HashMap::from([("a".to_string(), "gid-1".to_string())]);
        let (actions, orphans) = plan_actions(&downloads, &gids);
        assert_eq!(actions.len(), 1);
        assert_eq!(orphans.len(), 0);
        assert!(matches!(actions[0].kind, ActionKind::Poll { .. }));
    }

    #[test]
    fn plan_readds_an_active_job_without_a_gid() {
        let mut downloads = Downloads::new();
        let mut active = Job::plan("a", "A", "m", r"C:\d", "C", 0);
        active.set_state(JobState::Downloading, 1);
        downloads.upsert(active);
        let (actions, orphans) = plan_actions(&downloads, &HashMap::new());
        assert_eq!(actions.len(), 1);
        assert_eq!(orphans.len(), 0);
        assert!(matches!(
            actions[0].kind,
            ActionKind::AddUri {
                pause_after: false,
                ..
            }
        ));
    }

    #[test]
    fn plan_readds_a_paused_job_with_a_pause() {
        let mut downloads = Downloads::new();
        let mut paused = Job::plan("a", "A", "m", r"C:\d", "C", 0);
        paused.set_state(JobState::Paused, 1);
        downloads.upsert(paused);
        let (actions, _) = plan_actions(&downloads, &HashMap::new());
        assert_eq!(actions.len(), 1);
        assert!(matches!(
            actions[0].kind,
            ActionKind::AddUri {
                pause_after: true,
                ..
            }
        ));
    }

    #[test]
    fn plan_holds_a_paused_job_with_a_gid() {
        let mut downloads = Downloads::new();
        let mut paused = Job::plan("a", "A", "m", r"C:\d", "C", 0);
        paused.set_state(JobState::Paused, 1);
        downloads.upsert(paused);
        let gids = HashMap::from([("a".to_string(), "gid-1".to_string())]);
        let (actions, _) = plan_actions(&downloads, &gids);
        assert_eq!(actions.len(), 1);
        assert!(matches!(actions[0].kind, ActionKind::Pause { .. }));
    }

    #[test]
    fn plan_detects_orphaned_gids() {
        let downloads = Downloads::new();
        let gids = HashMap::from([("a".to_string(), "gid-1".to_string())]);
        let (actions, orphans) = plan_actions(&downloads, &gids);
        assert_eq!(actions.len(), 0);
        assert_eq!(orphans.len(), 1);
        assert_eq!(orphans[0].game_id, "a");
    }

    #[test]
    fn views_carry_the_camel_case_state_key() {
        let mut downloads = Downloads::new();
        let mut job = Job::plan("gog-1", "T", "m", r"C:\d", "C", 0);
        job.set_state(JobState::Downloading, 1);
        job.total_bytes = 100;
        job.downloaded_bytes = 25;
        downloads.upsert(job);
        let jobs = view(&downloads);
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].state, "downloading");
        assert!((jobs[0].progress - 0.25).abs() < 1e-9);
    }

    #[test]
    fn format_bytes_matches_the_react_formatter() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1536), "1.5 KB");
        assert_eq!(format_bytes(1024 * 1024 * 1024), "1.0 GB");
    }

    #[test]
    fn state_keys_are_i18n_keys() {
        assert_eq!(
            state_key("fetchingMetadata"),
            "downloadStateFetchingMetadata"
        );
        assert_eq!(state_key("error"), "downloadStateError");
    }

    #[test]
    fn controls_follow_the_job_state() {
        let mut job = view_job(&Job::plan("a", "A", "m", r"C:\d", "C", 0));
        job.state = "downloading";
        assert_eq!(
            job_controls(&job),
            vec![Control::Pause, Control::Cancel, Control::OpenFolder]
        );
        job.state = "installed";
        assert_eq!(
            job_controls(&job),
            vec![Control::RemoveFiles, Control::OpenFolder, Control::Repick]
        );
        job.state = "error";
        assert_eq!(
            job_controls(&job),
            vec![
                Control::Cancel,
                Control::Retry,
                Control::SearchFitgirl,
                Control::RemoveFiles,
                Control::OpenFolder
            ]
        );
        job.state = "stalled";
        assert_eq!(
            job_controls(&job),
            vec![
                Control::Resume,
                Control::Cancel,
                Control::SearchFitgirl,
                Control::RemoveFiles,
                Control::OpenFolder
            ]
        );
    }

    #[test]
    fn a_repick_choice_label_is_the_exe_name() {
        let choices = vec![ExeChoice {
            name: "game.exe".into(),
            path: r"C:\Games\G\game.exe".into(),
            size: 5,
        }];
        let t = |key: &str| key.to_string();
        assert_eq!(
            Control::RepickChoice(0).label(&t, Some(&choices)),
            "game.exe"
        );
        assert_eq!(
            Control::RepickChoice(3).label(&t, Some(&choices)),
            "downloadRepick"
        );
        assert_eq!(Control::Pause.label(&t, None), "downloadPause");
    }
}
