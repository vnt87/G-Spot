//! Downloads: Tauri commands and the background loop over the shared
//! `gspot-downloads` crate.
//!
//! The crate owns the job model, the queue file, the aria2 protocol and the
//! heuristics; this module owns the process (spawn `aria2c`, poll it over
//! HTTP), the filesystem (staging, install, exe scanning), the shelf
//! registration and the `downloads://state` events. Windows only, like
//! Discovery — `SUPPORTED` gates the polling loop, and every command still
//! compiles on the other platforms so the handler list stays whole.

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
use serde::Serialize;
use std::collections::HashMap;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter};

use super::{Game, SCAN_ACCENTS, read_library, shelf_paths, with_shelf, write_json};

/// Event carrying the whole queue to the frontend on every change.
pub const EVENT: &str = "downloads://state";
/// Whether this build can download and install repacks.
pub const SUPPORTED: bool = cfg!(windows);
/// Seconds between poll ticks.
const POLL_SECONDS: u64 = 2;
/// How deep the exe scan walks below a folder, and how many exes it keeps.
const EXE_SCAN_DEPTH: usize = 4;
const EXE_SCAN_LIMIT: usize = 200;

// ---------------------------------------------------------------------------
// Runtime state
// ---------------------------------------------------------------------------

/// The aria2 child, its port, the game-id -> gid map and the RPC id counter.
/// Every field is touched under `RUNTIME` for the length of one short
/// operation; no lock is ever held across an `.await`.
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
/// operations, never across an `.await` and never together with `SHELF_LOCK`
/// in the opposite order.
static DOWNLOADS_LOCK: Mutex<()> = Mutex::new(());

/// The last emitted view, so an unchanged queue is not re-broadcast every
/// tick.
static LAST_EMIT: Mutex<Option<DownloadsStatus>> = Mutex::new(None);

fn with_downloads<T>(work: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    let _guard = DOWNLOADS_LOCK
        .lock()
        .map_err(|_| "The download queue is busy.".to_string())?;
    work()
}

// ---------------------------------------------------------------------------
// Views
// ---------------------------------------------------------------------------

/// One job as the frontend sees it. `state` is the crate's camelCase key,
/// which doubles as the i18n key both editions look up.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadJobView {
    game_id: String,
    title: String,
    state: &'static str,
    /// 0.0–1.0; 0 while the total is unknown.
    progress: f64,
    downloaded_bytes: u64,
    total_bytes: u64,
    speed_bytes: u64,
    error: Option<String>,
    install_dir: String,
    staging_dir: String,
    installed_exe: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadsStatus {
    jobs: Vec<DownloadJobView>,
}

/// One executable in an installed game's folder, for the re-pick path.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExeChoice {
    name: String,
    path: String,
    size: u64,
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

fn view(downloads: &Downloads) -> DownloadsStatus {
    DownloadsStatus {
        jobs: downloads.jobs.iter().map(view_job).collect(),
    }
}

// ---------------------------------------------------------------------------
// Paths
// ---------------------------------------------------------------------------

/// The app's data folder and the `downloads.json` inside it. `downloads.json`
/// lives beside `library.json` (the savesync precedent), so it survives the
/// Tauri `state.json` fixed-field rewrite.
struct Context {
    downloads_path: PathBuf,
    data_dir: String,
}

fn context(app: &AppHandle) -> Result<Context, String> {
    let (library_path, _) = shelf_paths(app)?;
    let parent = library_path
        .parent()
        .ok_or("Couldn't locate the data folder.")?;
    Ok(Context {
        downloads_path: parent.join("downloads.json"),
        data_dir: parent.to_string_lossy().into_owned(),
    })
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
// aria2 process + RPC
// ---------------------------------------------------------------------------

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

async fn rpc(
    client: &reqwest::Client,
    port: u16,
    body: serde_json::Value,
) -> Option<serde_json::Value> {
    let response = client.post(rpc_url(port)).json(&body).send().await.ok()?;
    response.json::<serde_json::Value>().await.ok()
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
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: aria2c is a console tool; keep its console hidden.
        command.creation_flags(0x0800_0000);
    }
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

/// Kills the tracked daemon. Called from the `RunEvent::Exit` hook.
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
#[cfg(windows)]
fn free_bytes(path: &str) -> Option<u64> {
    use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    use windows::core::HSTRING;
    let dir = HSTRING::from(path);
    let mut free: u64 = 0;
    // SAFETY: `dir` outlives the call; the out-pointers are valid.
    unsafe { GetDiskFreeSpaceExW(&dir, Some(&mut free), None, None).ok()? };
    Some(free)
}

#[cfg(not(windows))]
fn free_bytes(_path: &str) -> Option<u64> {
    None
}

// ---------------------------------------------------------------------------
// Emitting
// ---------------------------------------------------------------------------

fn emit_status(app: &AppHandle, status: &DownloadsStatus) {
    let Ok(mut last) = LAST_EMIT.lock() else {
        return;
    };
    if last.as_ref() == Some(status) {
        return;
    }
    *last = Some(status.clone());
    let _ = app.emit(EVENT, status);
}

fn emit_current(app: &AppHandle, downloads_path: &Path) {
    if let Ok(downloads) = Downloads::load(downloads_path) {
        emit_status(app, &view(&downloads));
    }
}

// ---------------------------------------------------------------------------
// The poll loop
// ---------------------------------------------------------------------------

/// Spawns the dedicated polling thread. Mirrors the update module's launch
/// check: a std thread block_on a small tokio runtime, so the install wait can
/// block a thread of its own rather than a shared worker.
pub fn start_polling(app: &AppHandle) {
    if !SUPPORTED {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
        else {
            return;
        };
        runtime.block_on(poll_loop(app));
    });
}

async fn poll_loop(app: AppHandle) {
    let Ok(client) = super::http_client() else {
        return;
    };
    let mut interval = tokio::time::interval(Duration::from_secs(POLL_SECONDS));
    loop {
        interval.tick().await;
        let Ok(ctx) = context(&app) else {
            continue;
        };

        // An install left mid-flight by a previous run finishes here.
        finalize_stale_installs(&app, &ctx);

        let Some(port) = ensure_daemon(&ctx.data_dir) else {
            continue;
        };

        let (actions, orphans) = {
            let Ok(downloads) = Downloads::load(&ctx.downloads_path) else {
                continue;
            };
            let gids = snapshot_gids();
            plan_actions(&downloads, &gids)
        };
        if actions.is_empty() && orphans.is_empty() {
            continue;
        }

        let results = execute_actions(&client, port, &actions, &orphans).await;
        let (completed, unpauses, status) = apply_results(&ctx, results);

        // A resume that raced the poll: aria2 was still paused, so unpause it.
        for game_id in &unpauses {
            if let Some(gid) = runtime_gid(game_id) {
                let _ = rpc(&client, port, aria2::unpause(next_rpc_id(), &gid)).await;
            }
        }

        if completed.is_empty() {
            emit_status(&app, &status);
        }
        for job in completed {
            install_job(&app, &ctx, job);
        }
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

async fn execute_actions(
    client: &reqwest::Client,
    port: u16,
    actions: &[JobAction],
    orphans: &[OrphanAction],
) -> Vec<JobResult> {
    let mut results = Vec::with_capacity(actions.len());

    for orphan in orphans {
        let _ = rpc(
            client,
            port,
            aria2::force_remove(next_rpc_id(), &orphan.gid),
        )
        .await;
        drop_gid(&orphan.game_id);
    }

    for action in actions {
        let result = match &action.kind {
            ActionKind::AddUri {
                magnet,
                dir,
                pause_after,
            } => {
                let response = rpc(client, port, aria2::add_uri(next_rpc_id(), magnet, dir)).await;
                let gid = response.as_ref().and_then(parse_gid);
                if *pause_after && let Some(gid) = &gid {
                    let _ = rpc(client, port, aria2::pause(next_rpc_id(), gid)).await;
                }
                JobResult::Added {
                    game_id: action.game_id.clone(),
                    gid,
                }
            }
            ActionKind::Pause { gid } => {
                let _ = rpc(client, port, aria2::pause(next_rpc_id(), gid)).await;
                continue;
            }
            ActionKind::Poll { gid } => {
                let response = rpc(client, port, aria2::tell_status(next_rpc_id(), gid)).await;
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

/// Applies the RPC results to a fresh read of the queue, saves when a job's
/// state changed, and returns the jobs ready to install plus the games whose
/// resume raced the poll. Progress-only changes are emitted but not saved.
fn apply_results(
    ctx: &Context,
    results: Vec<JobResult>,
) -> (Vec<Job>, Vec<String>, DownloadsStatus) {
    let Ok(mut downloads) = Downloads::load(&ctx.downloads_path) else {
        return (Vec::new(), Vec::new(), DownloadsStatus { jobs: Vec::new() });
    };
    let mut dirty = false;
    let mut completed = Vec::new();
    let mut unpauses = Vec::new();

    for result in results {
        let game_id = match &result {
            JobResult::Added { game_id, .. } => game_id.clone(),
            JobResult::Polled { game_id, .. } => game_id.clone(),
        };
        let now = unix_now();
        let mut remove_job = false;
        let mut completed_job: Option<Job> = None;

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
                    // aria2 no longer knows this gid; drop it so the next tick
                    // re-adds the magnet and resumes from the control files.
                    drop_gid(&game_id);
                    continue;
                };
                if let Some(job) = downloads.job_mut(&game_id) {
                    let before_state = job.state;
                    let before_total = job.total_bytes;
                    let before_progress = (job.downloaded_bytes, job.speed_bytes);
                    let moved = apply_status(job, &status, now);
                    let progress_moved = (job.downloaded_bytes, job.speed_bytes) != before_progress;

                    if status.status == "removed" {
                        remove_job = true;
                        dirty = true;
                    } else if status.status == "complete" {
                        completed_job = Some(job.clone());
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
                            let free = free_bytes(&ctx.data_dir).unwrap_or(u64::MAX);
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

        // Outside the `job_mut` borrow: a removed job leaves the queue (its
        // staging files stay) and a complete job heads for the installer.
        if remove_job {
            downloads.remove(&game_id);
            drop_gid(&game_id);
        }
        if let Some(job) = completed_job {
            completed.push(job);
        }
    }

    if dirty {
        let _ = downloads.save(&ctx.downloads_path);
    }
    (completed, unpauses, view(&downloads))
}

// ---------------------------------------------------------------------------
// Install + shelf registration
// ---------------------------------------------------------------------------

/// Runs one finished download's installer and registers the game. Blocks the
/// polling thread for the install's length (a dedicated thread, so that is
/// free). The job is re-read before every mutation so a cancel mid-install
/// wins.
fn install_job(app: &AppHandle, ctx: &Context, job: Job) {
    let now = unix_now();

    // Mark Installing, unless the job moved on while the tick was planning.
    let job = {
        let step = with_downloads(|| {
            let mut downloads = Downloads::load(&ctx.downloads_path)?;
            let Some(job) = downloads.job_mut(&job.game_id) else {
                return Ok(None);
            };
            if !job.mark_installing(now) {
                let _ = job.set_state(JobState::Downloading, now);
                if !job.mark_installing(now) {
                    return Ok(None);
                }
            }
            let installed = job.clone();
            downloads.save(&ctx.downloads_path)?;
            Ok(Some(installed))
        });
        match step {
            Ok(Some(job)) => job,
            _ => return,
        }
    };
    emit_current(app, &ctx.downloads_path);

    let fail = |message: &str| {
        set_job_error(app, ctx, &job.game_id, message);
    };

    // The repack's installer lives in the staging folder.
    let Some(installer) = pick_installer(&exe_candidates(&job.staging_dir)) else {
        fail("The repack has no installer to run.");
        return;
    };

    // Second disk-space check: the repack stays while the game extracts.
    let free = free_bytes(&ctx.data_dir).unwrap_or(u64::MAX);
    if !has_room(free, install_space_needed(job.total_bytes)) {
        fail("Not enough disk space to install this game.");
        return;
    }

    let (program, arguments) = install_command(&installer, &job.install_dir);
    let tracking = match super::platform::shell_execute(
        Path::new(&program),
        Some(&parameters_line(&arguments)),
        None,
        true,
    ) {
        Ok(tracking) => tracking,
        Err(_) => {
            fail("The installer wouldn't start.");
            return;
        }
    };
    let _ = super::platform::wait_for_exit(tracking);

    // The heuristic picks the game's exe; the user can re-pick it later.
    let exe = pick_exe(&exe_candidates(&job.install_dir), &job.title);
    let installed = with_downloads(|| {
        let mut downloads = Downloads::load(&ctx.downloads_path)?;
        let Some(job) = downloads.job_mut(&job.game_id) else {
            return Ok(false);
        };
        match &exe {
            Some(exe) => {
                if !job.mark_installed(exe.clone(), now) {
                    return Ok(false);
                }
            }
            None => {
                job.mark_error(
                    "The installer finished but the game's executable wasn't found.",
                    now,
                );
            }
        }
        downloads.save(&ctx.downloads_path)?;
        Ok(exe.is_some())
    })
    .unwrap_or(false);

    if let Some(exe) = exe.filter(|_| installed) {
        register_installed(app, &job.game_id, &job.title, &exe);
    }
    emit_current(app, &ctx.downloads_path);
}

fn set_job_error(app: &AppHandle, ctx: &Context, game_id: &str, message: &str) {
    let now = unix_now();
    let changed = with_downloads(|| {
        let mut downloads = Downloads::load(&ctx.downloads_path)?;
        let Some(job) = downloads.job_mut(game_id) else {
            return Ok(false);
        };
        let moved = job.mark_error(message, now);
        if moved {
            downloads.save(&ctx.downloads_path)?;
        }
        Ok(moved)
    })
    .unwrap_or(false);
    if changed {
        emit_current(app, &ctx.downloads_path);
    }
}

/// Finishes installs a previous run left mid-flight: the heuristic decides, so
/// a half-finished install resolves to Installed or Error instead of hanging.
fn finalize_stale_installs(app: &AppHandle, ctx: &Context) {
    let now = unix_now();
    let mut registered: Vec<(String, String, String)> = Vec::new();
    let changed = with_downloads(|| {
        let mut downloads = Downloads::load(&ctx.downloads_path)?;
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
            downloads.save(&ctx.downloads_path)?;
        }
        Ok(changed)
    })
    .unwrap_or(false);

    for (game_id, title, exe) in registered {
        register_installed(app, &game_id, &title, &exe);
    }
    if changed {
        emit_current(app, &ctx.downloads_path);
    }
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

/// Puts an installed game on the shelf: updates the exe of a game with the
/// same id, or adds a new entry with the catalog's details and the next scan
/// accent.
fn register_installed(app: &AppHandle, game_id: &str, title: &str, exe: &str) {
    let Ok((library_path, _)) = shelf_paths(app) else {
        return;
    };
    let _ = with_shelf(|| {
        let mut library = read_library(&library_path)?;
        if let Some(game) = library.games.iter_mut().find(|game| game.id == game_id) {
            game.exe = exe.to_string();
        } else {
            let (developer, blurb) = catalog_info(game_id);
            let accent = SCAN_ACCENTS[library.games.len() % SCAN_ACCENTS.len()];
            library.games.push(Game {
                id: game_id.to_string(),
                title: title.to_string(),
                developer,
                blurb,
                exe: exe.to_string(),
                accent: accent.to_string(),
                artwork: None,
                artwork_credit: None,
            });
        }
        write_json(&library_path, &library)
    });
}

// ---------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------

/// The whole queue, for the Downloads screen and the header badge.
#[tauri::command]
pub fn downloads_status(app: AppHandle) -> Result<DownloadsStatus, String> {
    let ctx = context(&app)?;
    with_downloads(|| Ok(view(&Downloads::load(&ctx.downloads_path)?)))
}

/// Queues a Discovery game's magnet. The id is the catalog's `gog-` id, used
/// as-is on the shelf. Fails when the game has no repack or is already queued.
#[tauri::command]
pub fn downloads_start(app: AppHandle, game_id: String) -> Result<DownloadsStatus, String> {
    if !super::valid_game_id(&game_id) {
        return Err("That game id is not valid.".into());
    }
    let catalog = gspot_discovery::bundled_catalog();
    let game = catalog
        .games
        .iter()
        .find(|game| game.id == game_id)
        .ok_or("This game isn't in the catalog.")?;
    let magnet = gspot_discovery::download_magnet(catalog, &game_id)
        .ok_or("This game has no repack to download.")?;
    let title = game.title.clone();

    let (library_path, _) = shelf_paths(&app)?;
    let drive = drive_of(&library_path);
    let ctx = context(&app)?;

    with_downloads(|| {
        let mut downloads = Downloads::load(&ctx.downloads_path)?;
        if downloads.job(&game_id).is_some() {
            return Err("This game is already in your downloads.".into());
        }
        let job = Job::plan(&game_id, &title, magnet, &ctx.data_dir, &drive, unix_now());
        downloads.upsert(job);
        downloads.save(&ctx.downloads_path)?;
        Ok(view(&downloads))
    })
}

#[tauri::command]
pub async fn downloads_pause(app: AppHandle, game_id: String) -> Result<DownloadsStatus, String> {
    let ctx = context(&app)?;
    let gid = runtime_gid(&game_id);
    let status = with_downloads(|| {
        let mut downloads = Downloads::load(&ctx.downloads_path)?;
        let Some(job) = downloads.job_mut(&game_id) else {
            return Err("That download is no longer in the queue.".into());
        };
        let now = unix_now();
        if job.state != JobState::Paused && !job.set_state(JobState::Paused, now) {
            return Err("Couldn't pause that download.".into());
        }
        downloads.save(&ctx.downloads_path)?;
        Ok(view(&downloads))
    })?;
    if let (Some(port), Some(gid)) = (runtime_port(), gid)
        && let Ok(client) = super::http_client()
    {
        let _ = rpc(&client, port, aria2::pause(next_rpc_id(), &gid)).await;
    }
    emit_status(&app, &status);
    Ok(status)
}

#[tauri::command]
pub async fn downloads_resume(app: AppHandle, game_id: String) -> Result<DownloadsStatus, String> {
    let ctx = context(&app)?;
    let gid = runtime_gid(&game_id);
    let status = with_downloads(|| {
        let mut downloads = Downloads::load(&ctx.downloads_path)?;
        let Some(job) = downloads.job_mut(&game_id) else {
            return Err("That download is no longer in the queue.".into());
        };
        let now = unix_now();
        if job.state != JobState::Paused {
            return Err("That download isn't paused.".into());
        }
        // With a live gid, resume in place; without one, re-queue for a fresh
        // add (the control files let aria2 continue where it left off).
        let resumed = if gid.is_some() {
            job.set_state(JobState::FetchingMetadata, now)
        } else {
            job.set_state(JobState::Queued, now)
        };
        if !resumed {
            return Err("Couldn't resume that download.".into());
        }
        downloads.save(&ctx.downloads_path)?;
        Ok(view(&downloads))
    })?;
    if let (Some(port), Some(gid)) = (runtime_port(), gid)
        && let Ok(client) = super::http_client()
    {
        let _ = rpc(&client, port, aria2::unpause(next_rpc_id(), &gid)).await;
    }
    emit_status(&app, &status);
    Ok(status)
}

/// Drops the job from the queue and aria2; the staging files stay.
#[tauri::command]
pub async fn downloads_cancel(app: AppHandle, game_id: String) -> Result<DownloadsStatus, String> {
    let ctx = context(&app)?;
    let gid = runtime_gid(&game_id);
    let status = with_downloads(|| {
        let mut downloads = Downloads::load(&ctx.downloads_path)?;
        if downloads.remove(&game_id).is_none() {
            return Err("That download is no longer in the queue.".into());
        }
        downloads.save(&ctx.downloads_path)?;
        Ok(view(&downloads))
    })?;
    drop_gid(&game_id);
    if let (Some(port), Some(gid)) = (runtime_port(), gid)
        && let Ok(client) = super::http_client()
    {
        let _ = rpc(&client, port, aria2::force_remove(next_rpc_id(), &gid)).await;
    }
    emit_status(&app, &status);
    Ok(status)
}

/// Returns a failed or stalled job to the queue. Progress is kept: aria2
/// resumes from its control files.
#[tauri::command]
pub async fn downloads_retry(app: AppHandle, game_id: String) -> Result<DownloadsStatus, String> {
    let ctx = context(&app)?;
    let gid = runtime_gid(&game_id);
    let status = with_downloads(|| {
        let mut downloads = Downloads::load(&ctx.downloads_path)?;
        let Some(job) = downloads.job_mut(&game_id) else {
            return Err("That download is no longer in the queue.".into());
        };
        let now = unix_now();
        if !job.retry(now) {
            return Err("Couldn't retry that download.".into());
        }
        downloads.save(&ctx.downloads_path)?;
        Ok(view(&downloads))
    })?;
    drop_gid(&game_id);
    if let (Some(port), Some(gid)) = (runtime_port(), gid)
        && let Ok(client) = super::http_client()
    {
        let _ = rpc(&client, port, aria2::force_remove(next_rpc_id(), &gid)).await;
    }
    emit_status(&app, &status);
    Ok(status)
}

/// Opens the install folder for an installed game, else the staging folder.
#[tauri::command]
pub fn downloads_open_folder(app: AppHandle, game_id: String) -> Result<(), String> {
    let ctx = context(&app)?;
    let dir = with_downloads(|| {
        let downloads = Downloads::load(&ctx.downloads_path)?;
        let job = downloads
            .job(&game_id)
            .ok_or("That download is no longer in the queue.")?;
        Ok(if job.state.is_done() {
            job.install_dir.clone()
        } else {
            job.staging_dir.clone()
        })
    })?;
    super::platform::shell_execute(Path::new(&dir), None, None, false).map(|_| ())
}

/// Deletes the repack files from staging. Refused while a download or install
/// is still using them. A paused job's aria2 entry goes too: without the
/// control files a later resume starts the download over.
#[tauri::command]
pub async fn downloads_remove_files(app: AppHandle, game_id: String) -> Result<(), String> {
    let ctx = context(&app)?;
    let staging = with_downloads(|| {
        let downloads = Downloads::load(&ctx.downloads_path)?;
        let job = downloads
            .job(&game_id)
            .ok_or("That download is no longer in the queue.")?;
        match job.state {
            JobState::FetchingMetadata | JobState::Downloading | JobState::Installing => {
                Err("That download is still in progress.".into())
            }
            _ => Ok(job.staging_dir.clone()),
        }
    })?;
    let path = Path::new(&staging);
    if path.exists() {
        fs::remove_dir_all(path)
            .map_err(|error| format!("Couldn't delete the repack files. {error}"))?;
    }
    let gid = runtime_gid(&game_id);
    drop_gid(&game_id);
    if let (Some(port), Some(gid)) = (runtime_port(), gid)
        && let Ok(client) = super::http_client()
    {
        let _ = rpc(&client, port, aria2::force_remove(next_rpc_id(), &gid)).await;
    }
    Ok(())
}

/// The exes in an installed game's folder, best guess first, for re-picking.
#[tauri::command]
pub fn downloads_exe_choices(app: AppHandle, game_id: String) -> Result<Vec<ExeChoice>, String> {
    let ctx = context(&app)?;
    let (install_dir, title) = with_downloads(|| {
        let downloads = Downloads::load(&ctx.downloads_path)?;
        let job = downloads
            .job(&game_id)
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

/// Points an installed game at a different exe and updates the shelf entry.
#[tauri::command]
pub fn downloads_repick_exe(
    app: AppHandle,
    game_id: String,
    exe: String,
) -> Result<DownloadsStatus, String> {
    if !Path::new(&exe).is_file() {
        return Err("That executable doesn't exist.".into());
    }
    let ctx = context(&app)?;
    let (title, status) = with_downloads(|| {
        let mut downloads = Downloads::load(&ctx.downloads_path)?;
        let Some(job) = downloads.job_mut(&game_id) else {
            return Err("That download is no longer in the queue.".into());
        };
        let title = job.title.clone();
        job.installed_exe = Some(exe.clone());
        downloads.save(&ctx.downloads_path)?;
        Ok((title, view(&downloads)))
    })?;
    register_installed(&app, &game_id, &title, &exe);
    emit_status(&app, &status);
    Ok(status)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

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
        let status = view(&downloads);
        assert_eq!(status.jobs.len(), 1);
        assert_eq!(status.jobs[0].state, "downloading");
        assert!((status.jobs[0].progress - 0.25).abs() < 1e-9);
    }
}
