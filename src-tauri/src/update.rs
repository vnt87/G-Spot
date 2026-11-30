//! In-app updates from GitHub Releases. Nothing is fetched unless the user
//! checks from Settings or opts into checking on launch. Packages are verified
//! with the updater key, which is separate from OS code signing. Design:
//! docs/superpowers/plans/2026-11-30-auto-update.md.

use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::{read_state_file, shelf_paths, with_shelf, write_json};

pub const EVENT: &str = "update://state";
const LAUNCH_CHECK_DELAY: Duration = Duration::from_secs(3);

/// Why this build will not update itself. The frontend maps each code to text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum UnsupportedReason {
    DebugBuild,
    NotConfigured,
    PackageManaged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FailureReason {
    Check,
    Download,
    Blocked,
    Install,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum UpdatePhase {
    Unsupported {
        reason: UnsupportedReason,
    },
    Idle,
    Checking,
    UpToDate,
    Available {
        version: String,
        notes: Option<String>,
    },
    Downloading {
        percent: Option<u8>,
    },
    Installing,
    Failed {
        reason: FailureReason,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStatus {
    pub phase: UpdatePhase,
    pub current_version: String,
    pub check_on_launch: bool,
}

/// Managed app state: the current phase, the verified-but-not-installed update,
/// and the running download so it can be cancelled.
pub struct UpdateController {
    unsupported: Option<UnsupportedReason>,
    phase: Mutex<UpdatePhase>,
    pending: Mutex<Option<Update>>,
    download: Mutex<Option<tauri::async_runtime::JoinHandle<()>>>,
    active_launches: AtomicUsize,
}

impl UpdateController {
    pub fn new(app: &AppHandle) -> Self {
        let pubkey = configured_pubkey(app);
        let exe = std::env::current_exe().unwrap_or_default();
        let appimage = std::env::var_os("APPIMAGE").is_some();
        Self {
            unsupported: unsupported_reason(cfg!(debug_assertions), &pubkey, &exe, appimage),
            phase: Mutex::new(UpdatePhase::Idle),
            pending: Mutex::new(None),
            download: Mutex::new(None),
            active_launches: AtomicUsize::new(0),
        }
    }

    /// Called when a tracked program starts. Installing is refused while any run.
    pub fn launch_started(&self) {
        self.active_launches.fetch_add(1, Ordering::SeqCst);
    }

    pub fn launch_ended(&self) {
        self.active_launches.fetch_sub(1, Ordering::SeqCst);
    }

    fn status(&self, app: &AppHandle) -> UpdateStatus {
        let phase = match self.unsupported {
            Some(reason) => UpdatePhase::Unsupported { reason },
            None => lock(&self.phase).clone(),
        };
        UpdateStatus {
            phase,
            current_version: app.package_info().version.to_string(),
            check_on_launch: check_on_launch(app),
        }
    }
}

/// Why this build cannot update itself, checked in order: debug builds never
/// reach the network, an unconfigured key disables updates, and installs the
/// package manager owns are notify-only.
pub fn unsupported_reason(
    debug_build: bool,
    pubkey: &str,
    exe: &Path,
    appimage: bool,
) -> Option<UnsupportedReason> {
    if debug_build {
        return Some(UnsupportedReason::DebugBuild);
    }
    if pubkey.trim().is_empty() {
        return Some(UnsupportedReason::NotConfigured);
    }
    if !self_updatable_location(exe, appimage) {
        return Some(UnsupportedReason::PackageManaged);
    }
    None
}

/// Linux updates only the AppImage. Windows per-machine installs (under
/// Program Files) need UAC, so they are notify-only.
fn self_updatable_location(exe: &Path, appimage: bool) -> bool {
    if cfg!(target_os = "linux") {
        return appimage;
    }
    !is_machine_install_path(&exe.to_string_lossy())
}

/// Matches Windows and POSIX spellings of the Program Files folder.
pub fn is_machine_install_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.contains("\\program files") || lower.contains("/program files")
}

/// Installing closes the launcher, so it waits for every watched program.
pub fn install_blocked(active_launches: usize, save_sync_running: bool) -> bool {
    active_launches > 0 || save_sync_running
}

fn configured_pubkey(app: &AppHandle) -> String {
    app.config()
        .plugins
        .0
        .get("updater")
        .and_then(|value| value.get("pubkey"))
        .and_then(|value| value.as_str())
        .unwrap_or_default()
        .to_string()
}

fn check_on_launch(app: &AppHandle) -> bool {
    shelf_paths(app)
        .map(|(_, state_path)| read_state_file(&state_path).update_check_on_launch)
        .unwrap_or(false)
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn set_phase(app: &AppHandle, phase: UpdatePhase) {
    let controller = app.state::<UpdateController>();
    *lock(&controller.phase) = phase;
    let status = controller.status(app);
    let _ = app.emit(EVENT, status);
}

/// Asks the update endpoint whether a newer release exists.
pub async fn run_check(app: AppHandle) -> UpdateStatus {
    let controller = app.state::<UpdateController>();
    if controller.unsupported.is_some() {
        return controller.status(&app);
    }
    set_phase(&app, UpdatePhase::Checking);

    let result = match app.updater() {
        Ok(updater) => updater.check().await.map_err(|_| ()),
        Err(_) => Err(()),
    };
    let phase = match result {
        Ok(Some(update)) => {
            let phase = UpdatePhase::Available {
                version: update.version.clone(),
                notes: update.body.clone(),
            };
            *lock(&controller.pending) = Some(update);
            phase
        }
        Ok(None) => {
            *lock(&controller.pending) = None;
            UpdatePhase::UpToDate
        }
        Err(()) => {
            *lock(&controller.pending) = None;
            UpdatePhase::Failed {
                reason: FailureReason::Check,
            }
        }
    };
    set_phase(&app, phase);
    app.state::<UpdateController>().status(&app)
}

/// Starts the download in the background; progress arrives as events.
/// Errors are stable codes the frontend maps to text.
fn start_install(app: &AppHandle) -> Result<(), String> {
    let controller = app.state::<UpdateController>();
    if controller.unsupported.is_some() {
        return Err("update:unsupported".into());
    }
    if !matches!(*lock(&controller.phase), UpdatePhase::Available { .. }) {
        return Err("update:none".into());
    }
    if install_blocked(
        controller.active_launches.load(Ordering::SeqCst),
        savesync_running(),
    ) {
        return Err("update:game-running".into());
    }
    let update = lock(&controller.pending)
        .clone()
        .ok_or_else(|| "update:none".to_string())?;

    // Enter Downloading before spawning, so a second press cannot start a second install.
    set_phase(app, UpdatePhase::Downloading { percent: None });
    let task = tauri::async_runtime::spawn(download_and_install(app.clone(), update));
    *lock(&controller.download) = Some(task);
    Ok(())
}

fn savesync_running() -> bool {
    crate::savesync::any_running()
}

/// Cancels only while downloading. After the download, the installer is committed.
fn cancel_download(app: &AppHandle) -> Result<(), String> {
    let controller = app.state::<UpdateController>();
    if !matches!(*lock(&controller.phase), UpdatePhase::Downloading { .. }) {
        return Ok(());
    }
    if let Some(task) = lock(&controller.download).take() {
        task.abort();
    }
    let update = lock(&controller.pending).clone();
    let phase = match update {
        Some(update) => UpdatePhase::Available {
            version: update.version,
            notes: update.body,
        },
        None => UpdatePhase::Idle,
    };
    set_phase(app, phase);
    Ok(())
}

async fn download_and_install(app: AppHandle, update: Update) {
    set_phase(&app, UpdatePhase::Downloading { percent: None });

    let mut received: u64 = 0;
    let mut shown: Option<u8> = None;
    let bytes = update
        .download(
            |chunk, total| {
                received += chunk as u64;
                let percent = total
                    .filter(|total| *total > 0)
                    .map(|total| ((received * 100) / total).min(100) as u8);
                if percent != shown {
                    shown = percent;
                    set_phase(&app, UpdatePhase::Downloading { percent });
                }
            },
            || {},
        )
        .await;
    let bytes = match bytes {
        Ok(bytes) => bytes,
        Err(_) => {
            set_phase(
                &app,
                UpdatePhase::Failed {
                    reason: FailureReason::Download,
                },
            );
            return;
        }
    };

    // Re-check the gate: a game may have started during the download.
    let controller = app.state::<UpdateController>();
    if install_blocked(
        controller.active_launches.load(Ordering::SeqCst),
        savesync_running(),
    ) {
        set_phase(
            &app,
            UpdatePhase::Failed {
                reason: FailureReason::Blocked,
            },
        );
        return;
    }

    // Hold the shelf lock through the install so no save is mid-write when the app exits.
    let _shelf = crate::SHELF_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    set_phase(&app, UpdatePhase::Installing);
    match update.install(&bytes) {
        // Windows: the installer is running and this call has already exited the app.
        Ok(()) => {
            if !cfg!(windows) {
                app.restart();
            }
        }
        Err(_) => set_phase(
            &app,
            UpdatePhase::Failed {
                reason: FailureReason::Install,
            },
        ),
    }
}

/// Checks once, shortly after launch, when the user has opted in. A failed
/// startup check stays silent; it returns to Idle instead of showing an error.
pub fn schedule_launch_check(app: &AppHandle) {
    let controller = app.state::<UpdateController>();
    if controller.unsupported.is_some() || !check_on_launch(app) {
        return;
    }
    let app = app.clone();
    thread::spawn(move || {
        thread::sleep(LAUNCH_CHECK_DELAY);
        let status = tauri::async_runtime::block_on(run_check(app.clone()));
        if matches!(status.phase, UpdatePhase::Failed { .. }) {
            set_phase(&app, UpdatePhase::Idle);
        }
    });
}

#[tauri::command]
pub fn update_status(app: AppHandle) -> UpdateStatus {
    app.state::<UpdateController>().status(&app)
}

#[tauri::command]
pub async fn update_check(app: AppHandle) -> UpdateStatus {
    run_check(app).await
}

#[tauri::command]
pub fn update_install(app: AppHandle) -> Result<(), String> {
    start_install(&app)
}

#[tauri::command]
pub fn update_cancel(app: AppHandle) -> Result<(), String> {
    cancel_download(&app)
}

#[tauri::command]
pub fn set_update_check_on_launch(app: AppHandle, enabled: bool) -> Result<(), String> {
    with_shelf(|| {
        let (_, state_path) = shelf_paths(&app)?;
        let mut state = read_state_file(&state_path);
        state.update_check_on_launch = enabled;
        write_json(&state_path, &state)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::path::PathBuf;

    const KEY: &str = "RWQexamplekey";

    #[test]
    fn debug_builds_never_offer_updates() {
        let exe = PathBuf::from("/opt/g-spot/g-spot");
        assert_eq!(
            unsupported_reason(true, KEY, &exe, true),
            Some(UnsupportedReason::DebugBuild)
        );
    }

    #[test]
    fn an_empty_public_key_disables_updates() {
        let exe = PathBuf::from("/opt/g-spot/g-spot");
        assert_eq!(
            unsupported_reason(false, "  ", &exe, true),
            Some(UnsupportedReason::NotConfigured)
        );
    }

    #[test]
    fn configured_release_builds_can_update_from_their_location() {
        let exe = PathBuf::from("/home/user/Applications/G-Spot.AppImage");
        assert_eq!(unsupported_reason(false, KEY, &exe, true), None);
    }

    #[test]
    fn linux_packages_are_notify_only() {
        if !cfg!(target_os = "linux") {
            return;
        }
        let exe = PathBuf::from("/usr/bin/g-spot");
        assert_eq!(
            unsupported_reason(false, KEY, &exe, false),
            Some(UnsupportedReason::PackageManaged)
        );
    }

    #[test]
    fn machine_installs_are_recognised_in_both_spellings() {
        assert!(is_machine_install_path(
            r"C:\Program Files\G-Spot\g-spot.exe"
        ));
        assert!(is_machine_install_path(
            r"C:\Program Files (x86)\G-Spot\g-spot.exe"
        ));
        assert!(is_machine_install_path("/Program Files/g-spot"));
        assert!(!is_machine_install_path(
            r"C:\Users\Sam\AppData\Local\G-Spot\g-spot.exe"
        ));
    }

    #[test]
    fn installs_wait_for_every_watched_program() {
        assert!(install_blocked(1, false));
        assert!(install_blocked(0, true));
        assert!(!install_blocked(0, false));
    }

    #[test]
    fn phases_serialize_with_a_kind_tag() {
        assert_eq!(
            serde_json::to_value(UpdatePhase::Available {
                version: "0.1.1".into(),
                notes: None,
            })
            .unwrap(),
            json!({ "kind": "available", "version": "0.1.1", "notes": null })
        );
        assert_eq!(
            serde_json::to_value(UpdatePhase::Failed {
                reason: FailureReason::Download,
            })
            .unwrap(),
            json!({ "kind": "failed", "reason": "download" })
        );
        assert_eq!(
            serde_json::to_value(UpdatePhase::UpToDate).unwrap(),
            json!({ "kind": "upToDate" })
        );
    }

    #[test]
    fn bundled_updater_config_parses() {
        let tauri: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let config = tauri["plugins"]["updater"].clone();
        let parsed: tauri_plugin_updater::Config =
            serde_json::from_value(config).expect("plugins.updater must match the plugin schema");
        assert!(!parsed.endpoints.is_empty());
        assert!(parsed.endpoints.iter().all(|url| url.scheme() == "https"));
    }
}
