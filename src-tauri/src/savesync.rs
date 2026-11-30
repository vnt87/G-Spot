//! Tauri side of Savegame Sync: config/manifest storage, commands and the
//! launch hooks. The logic lives in the `gspot-savesync` crate.

use gspot_savesync::git::{self, GIT_TIMEOUT, GitOutcome, GitStatus};
use gspot_savesync::paths::Roots;
use gspot_savesync::sync::{
    Action, BackupInfo, Choice, Env, GameRef, Outcome, find_manifest_game, list_backups,
    restore_backup, resolve, run, suggest_key,
};
use gspot_savesync::transport::{FolderTransport, RemoteGame, Transport};
use gspot_savesync::{Manifest, SyncConfig, eligible, unix_now};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter};

const MANIFEST_URL: &str =
    "https://raw.githubusercontent.com/mtkennerly/ludusavi-manifest/master/data/manifest.yaml";
const MAX_MANIFEST_BYTES: u64 = 120 * 1024 * 1024;
const MANIFEST_MAX_AGE_SECONDS: i64 = 7 * 24 * 60 * 60;

/// Serializes sync runs and config read-modify-write cycles.
static SYNC_LOCK: Mutex<()> = Mutex::new(());
/// Games whose process G-Spot is currently watching.
static RUNNING: Mutex<Option<HashSet<String>>> = Mutex::new(None);
/// Serializes git actions. It is separate from `SYNC_LOCK` so a slow git
/// command can never delay the automatic sync around a game launch.
static GIT_LOCK: Mutex<()> = Mutex::new(());
static MANIFEST_CACHE: Mutex<Option<Arc<Manifest>>> = Mutex::new(None);

fn set_running(id: &str, running: bool) {
    if let Ok(mut guard) = RUNNING.lock() {
        let set = guard.get_or_insert_with(HashSet::new);
        if running {
            set.insert(id.to_string());
        } else {
            set.remove(id);
        }
    }
}

fn is_running(id: &str) -> bool {
    RUNNING
        .lock()
        .ok()
        .and_then(|guard| guard.as_ref().map(|set| set.contains(id)))
        .unwrap_or(false)
}

pub(crate) fn any_running() -> bool {
    RUNNING
        .lock()
        .ok()
        .and_then(|guard| guard.as_ref().map(|set| !set.is_empty()))
        .unwrap_or(false)
}

fn data_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let (library, _) = super::shelf_paths(app)?;
    library
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| "Couldn't find the data folder.".to_string())
}

fn config_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(data_dir(app)?.join("savesync.json"))
}

fn manifest_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(data_dir(app)?.join("savesync").join("manifest.json"))
}

fn device_name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_default()
}

fn load_config(app: &AppHandle) -> Result<SyncConfig, String> {
    SyncConfig::load(&config_path(app)?, &device_name())
}

fn save_config(app: &AppHandle, config: &SyncConfig) -> Result<(), String> {
    config.save(&config_path(app)?)
}

fn load_manifest(app: &AppHandle) -> Option<Arc<Manifest>> {
    if let Ok(guard) = MANIFEST_CACHE.lock() {
        if let Some(manifest) = guard.as_ref() {
            return Some(manifest.clone());
        }
    }
    let text = fs::read_to_string(manifest_path(app).ok()?).ok()?;
    let manifest = Arc::new(Manifest::from_json(&text).ok()?);
    if let Ok(mut guard) = MANIFEST_CACHE.lock() {
        *guard = Some(manifest.clone());
    }
    Some(manifest)
}

/// The real Documents folder. OneDrive "known folder move" and manual
/// redirection put it somewhere other than `%USERPROFILE%\Documents`.
#[cfg(windows)]
fn documents_folder() -> Option<PathBuf> {
    let key = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders")
        .ok()?;
    let raw: String = key.get_value("Personal").ok()?;
    let mut expanded = String::new();
    let mut rest = raw.as_str();
    while let Some(start) = rest.find('%') {
        expanded.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let end = after.find('%')?;
        expanded.push_str(&std::env::var(&after[..end]).ok()?);
        rest = &after[end + 1..];
    }
    expanded.push_str(rest);
    let path = PathBuf::from(expanded);
    path.is_absolute().then_some(path)
}

#[cfg(not(windows))]
fn documents_folder() -> Option<PathBuf> {
    None
}

fn env_roots() -> Roots {
    let mut roots = Roots::windows_from_env(&|name| std::env::var(name).ok());
    if let Some(documents) = documents_folder() {
        roots = roots.with("winDocuments", documents);
    }
    roots
}

fn library_games(app: &AppHandle) -> Result<Vec<super::Game>, String> {
    super::with_shelf(|| {
        let (library_path, _) = super::shelf_paths(app)?;
        Ok(super::read_library(&library_path)?.games)
    })
}

fn find_game(app: &AppHandle, id: &str) -> Result<super::Game, String> {
    library_games(app)?
        .into_iter()
        .find(|game| game.id == id)
        .ok_or_else(|| "That game is not on the shelf.".to_string())
}

fn transport_for(config: &SyncConfig) -> Result<FolderTransport, String> {
    match config.folder.as_deref().map(str::trim) {
        Some(folder) if !folder.is_empty() => Ok(FolderTransport::new(folder)),
        _ => Err("Choose a sync folder first.".into()),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveSyncGame {
    id: String,
    eligible: bool,
    enabled: bool,
    key: Option<String>,
    suggested_key: String,
    manual_dir: Option<String>,
    matched: bool,
    last_status: Option<String>,
    last_synced_utc: Option<i64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveSyncStatus {
    supported: bool,
    enabled: bool,
    folder: Option<String>,
    device_name: String,
    size_cap_mb: u64,
    manifest_games: usize,
    manifest_fetched_utc: Option<i64>,
    games: Vec<SaveSyncGame>,
}

fn build_status(app: &AppHandle) -> Result<SaveSyncStatus, String> {
    let config = load_config(app)?;
    let manifest = load_manifest(app);
    let games = library_games(app)?
        .into_iter()
        .map(|game| {
            let entry = config.game(&game.id);
            let reference = GameRef {
                id: &game.id,
                title: &game.title,
                exe: &game.exe,
            };
            let key = entry.and_then(|entry| entry.key.clone());
            let suggested = suggest_key(manifest.as_deref(), &reference, key.as_deref());
            let matched = manifest
                .as_deref()
                .and_then(|manifest| find_manifest_game(manifest, &reference, Some(&suggested)))
                .is_some();
            SaveSyncGame {
                eligible: eligible(&game.id, &game.exe),
                enabled: entry.is_some_and(|entry| entry.enabled),
                key,
                suggested_key: suggested,
                manual_dir: entry.and_then(|entry| entry.manual_dir.clone()),
                matched,
                last_status: entry.and_then(|entry| entry.last_status.clone()),
                last_synced_utc: entry.and_then(|entry| entry.last_synced_utc),
                id: game.id,
            }
        })
        .collect();
    Ok(SaveSyncStatus {
        supported: cfg!(windows),
        enabled: config.enabled,
        folder: config.folder.clone(),
        device_name: config.device_name.clone(),
        size_cap_mb: config.size_cap_mb,
        manifest_games: manifest.as_ref().map_or(0, |manifest| manifest.len()),
        manifest_fetched_utc: config.manifest_fetched_utc,
        games,
    })
}

#[tauri::command]
pub async fn savesync_status(app: AppHandle) -> Result<SaveSyncStatus, String> {
    blocking(move || {
        let _guard = SYNC_LOCK.lock().map_err(|_| "Save sync is busy.".to_string())?;
        build_status(&app)
    })
    .await
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|error| format!("Save sync stopped unexpectedly. {error}"))?
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveSyncSettings {
    enabled: bool,
    folder: Option<String>,
    device_name: String,
    size_cap_mb: u64,
}

#[tauri::command]
pub async fn savesync_configure(
    app: AppHandle,
    settings: SaveSyncSettings,
) -> Result<SaveSyncStatus, String> {
    blocking(move || {
        let _guard = SYNC_LOCK.lock().map_err(|_| "Save sync is busy.".to_string())?;
        let mut config = load_config(&app)?;
        if !cfg!(windows) && settings.enabled {
            return Err("Save sync is Windows-only for now.".into());
        }
        let folder = settings
            .folder
            .as_deref()
            .map(str::trim)
            .filter(|folder| !folder.is_empty())
            .map(str::to_string);
        if let Some(folder) = &folder {
            FolderTransport::new(folder.clone()).check(Duration::from_secs(5))?;
        }
        if settings.enabled && folder.is_none() {
            return Err("Choose a sync folder first.".into());
        }
        let name = settings.device_name.trim();
        if name.is_empty() || name.chars().count() > 40 {
            return Err("The device name must be 1 to 40 characters.".into());
        }
        if !(1..=2048).contains(&settings.size_cap_mb) {
            return Err("The size limit must be between 1 and 2048 MB.".into());
        }
        config.enabled = settings.enabled;
        config.folder = folder;
        config.device_name = name.to_string();
        config.size_cap_mb = settings.size_cap_mb;
        save_config(&app, &config)?;
        build_status(&app)
    })
    .await
}

fn manifest_is_stale(config: &SyncConfig) -> bool {
    config
        .manifest_fetched_utc
        .is_none_or(|fetched| unix_now() - fetched > MANIFEST_MAX_AGE_SECONDS)
}

/// Downloads the Ludusavi manifest (the only internet access Save Sync has).
/// It is skipped when the cached copy is recent, unless `force` is set.
#[tauri::command]
pub async fn savesync_refresh_manifest(
    app: AppHandle,
    force: bool,
) -> Result<SaveSyncStatus, String> {
    let (etag, enabled, stale, have_cache) = {
        let app = app.clone();
        blocking(move || {
            let _guard = SYNC_LOCK.lock().map_err(|_| "Save sync is busy.".to_string())?;
            let config = load_config(&app)?;
            Ok((
                config.manifest_etag.clone(),
                config.enabled,
                manifest_is_stale(&config),
                load_manifest(&app).is_some(),
            ))
        })
        .await?
    };
    if !enabled {
        return Err("Turn on Save sync first.".into());
    }
    if !force && !stale && have_cache {
        return blocking(move || build_status(&app)).await;
    }

    let client = reqwest::Client::builder()
        .user_agent(super::USER_AGENT)
        .timeout(Duration::from_secs(120))
        .https_only(true)
        .build()
        .map_err(|error| format!("Couldn't reach the save-location list. {error}"))?;
    let mut request = client.get(MANIFEST_URL);
    if let (Some(etag), true) = (&etag, have_cache) {
        request = request.header("If-None-Match", etag);
    }
    let response = request
        .send()
        .await
        .map_err(|error| format!("Couldn't reach the save-location list. {error}"))?;

    if response.status() == reqwest::StatusCode::NOT_MODIFIED {
        return blocking(move || {
            let _guard = SYNC_LOCK.lock().map_err(|_| "Save sync is busy.".to_string())?;
            let mut config = load_config(&app)?;
            config.manifest_fetched_utc = Some(unix_now());
            save_config(&app, &config)?;
            build_status(&app)
        })
        .await;
    }
    if !response.status().is_success() {
        return Err(format!(
            "The save-location list isn't available right now ({}).",
            response.status()
        ));
    }
    if response
        .content_length()
        .is_some_and(|length| length > MAX_MANIFEST_BYTES)
    {
        return Err("The save-location list is larger than expected, so it was ignored.".into());
    }
    let new_etag = response
        .headers()
        .get(reqwest::header::ETAG)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    let bytes = response
        .bytes()
        .await
        .map_err(|error| format!("Couldn't download the save-location list. {error}"))?;
    if bytes.len() as u64 > MAX_MANIFEST_BYTES {
        return Err("The save-location list is larger than expected, so it was ignored.".into());
    }

    blocking(move || {
        let text = String::from_utf8(bytes.to_vec())
            .map_err(|_| "The save-location list isn't valid text.".to_string())?;
        let manifest = Manifest::from_yaml(&text)?;
        if manifest.is_empty() {
            return Err("The save-location list was empty, so it was ignored.".into());
        }
        let path = manifest_path(&app)?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, manifest.to_json()?).map_err(|error| error.to_string())?;
        fs::rename(&tmp, &path).map_err(|error| error.to_string())?;
        if let Ok(mut guard) = MANIFEST_CACHE.lock() {
            *guard = Some(Arc::new(manifest));
        }
        let _guard = SYNC_LOCK.lock().map_err(|_| "Save sync is busy.".to_string())?;
        let mut config = load_config(&app)?;
        config.manifest_etag = new_etag;
        config.manifest_fetched_utc = Some(unix_now());
        save_config(&app, &config)?;
        build_status(&app)
    })
    .await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnableGame {
    game_id: String,
    enabled: bool,
    key: Option<String>,
    manual_dir: Option<String>,
}

#[tauri::command]
pub async fn savesync_enable_game(
    app: AppHandle,
    request: EnableGame,
) -> Result<SaveSyncStatus, String> {
    blocking(move || {
        let game = find_game(&app, &request.game_id)?;
        if !eligible(&game.id, &game.exe) {
            return Err("The store already syncs this game's saves.".into());
        }
        let _guard = SYNC_LOCK.lock().map_err(|_| "Save sync is busy.".to_string())?;
        let mut config = load_config(&app)?;
        let key = request
            .key
            .as_deref()
            .map(str::trim)
            .filter(|key| !key.is_empty())
            .map(str::to_string);
        if key.as_ref().is_some_and(|key| key.chars().count() > 80) {
            return Err("The sync name must be 80 characters or fewer.".into());
        }
        let manual = request
            .manual_dir
            .as_deref()
            .map(str::trim)
            .filter(|dir| !dir.is_empty())
            .map(str::to_string);
        if let Some(dir) = &manual {
            if !Path::new(dir).is_dir() {
                return Err("That save folder doesn't exist.".into());
            }
        }
        let entry = config.game_mut(&game.id);
        entry.enabled = request.enabled;
        if key.is_some() {
            entry.key = key;
        }
        if request.manual_dir.is_some() {
            entry.manual_dir = manual;
        }
        if request.enabled {
            // A new key or folder starts a fresh history for this game.
            entry.baseline = None;
        }
        save_config(&app, &config)?;
        build_status(&app)
    })
    .await
}

/// Turns sync on for every eligible game that has a known save location.
#[tauri::command]
pub async fn savesync_enable_all(app: AppHandle) -> Result<SaveSyncStatus, String> {
    blocking(move || {
        let games = library_games(&app)?;
        let manifest = load_manifest(&app);
        let _guard = SYNC_LOCK.lock().map_err(|_| "Save sync is busy.".to_string())?;
        let mut config = load_config(&app)?;
        for game in &games {
            if !eligible(&game.id, &game.exe) {
                continue;
            }
            let reference = GameRef {
                id: &game.id,
                title: &game.title,
                exe: &game.exe,
            };
            let matched = manifest
                .as_deref()
                .and_then(|manifest| find_manifest_game(manifest, &reference, None))
                .is_some();
            let has_folder = config
                .game(&game.id)
                .and_then(|entry| entry.manual_dir.as_deref())
                .is_some_and(|dir| !dir.is_empty());
            if matched || has_folder {
                config.game_mut(&game.id).enabled = true;
            }
        }
        save_config(&app, &config)?;
        build_status(&app)
    })
    .await
}

#[tauri::command]
pub async fn savesync_remote_games(app: AppHandle) -> Result<Vec<RemoteGame>, String> {
    blocking(move || {
        let config = load_config(&app)?;
        let transport = transport_for(&config)?;
        transport.check(Duration::from_secs(5))?;
        transport.list_games()
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveSyncResult {
    status: SaveSyncStatus,
    outcome: Outcome,
}

fn run_with<T>(
    app: &AppHandle,
    game_id: &str,
    work: impl FnOnce(&Env, &mut SyncConfig, &GameRef) -> Result<T, String>,
) -> Result<T, String> {
    let game = find_game(app, game_id)?;
    let _guard = SYNC_LOCK.lock().map_err(|_| "Save sync is busy.".to_string())?;
    let mut config = load_config(app)?;
    let transport = transport_for(&config)?;
    let manifest = load_manifest(app);
    let data = data_dir(app)?;
    let env = Env {
        data_dir: &data,
        transport: &transport,
        manifest: manifest.as_deref(),
        roots: env_roots(),
        now: unix_now(),
        game_running: is_running(game_id),
    };
    let reference = GameRef {
        id: &game.id,
        title: &game.title,
        exe: &game.exe,
    };
    let result = work(&env, &mut config, &reference);
    // Statuses and baselines are saved even when the run failed part-way.
    save_config(app, &config)?;
    result
}

#[tauri::command]
pub async fn savesync_run(
    app: AppHandle,
    game_id: String,
    action: Action,
) -> Result<SaveSyncResult, String> {
    blocking(move || {
        let outcome = run_with(&app, &game_id, |env, config, game| {
            run(env, config, game, action)
        })?;
        Ok(SaveSyncResult {
            status: status_unlocked(&app)?,
            outcome,
        })
    })
    .await
}

fn status_unlocked(app: &AppHandle) -> Result<SaveSyncStatus, String> {
    build_status(app)
}

#[tauri::command]
pub async fn savesync_resolve(
    app: AppHandle,
    game_id: String,
    choice: Choice,
) -> Result<SaveSyncResult, String> {
    blocking(move || {
        let outcome = run_with(&app, &game_id, |env, config, game| {
            resolve(env, config, game, choice)
        })?;
        Ok(SaveSyncResult {
            status: status_unlocked(&app)?,
            outcome,
        })
    })
    .await
}

#[tauri::command]
pub async fn savesync_backups(app: AppHandle, game_id: String) -> Result<Vec<BackupInfo>, String> {
    blocking(move || {
        let game = find_game(&app, &game_id)?;
        let config = load_config(&app)?;
        let manifest = load_manifest(&app);
        let key = suggest_key(
            manifest.as_deref(),
            &GameRef {
                id: &game.id,
                title: &game.title,
                exe: &game.exe,
            },
            config.game(&game.id).and_then(|entry| entry.key.as_deref()),
        );
        Ok(list_backups(&data_dir(&app)?, &key))
    })
    .await
}

#[tauri::command]
pub async fn savesync_restore(
    app: AppHandle,
    game_id: String,
    backup_id: String,
) -> Result<SaveSyncResult, String> {
    blocking(move || {
        let outcome = run_with(&app, &game_id, |env, config, game| {
            restore_backup(env, config, game, &backup_id)
        })?;
        Ok(SaveSyncResult {
            status: status_unlocked(&app)?,
            outcome,
        })
    })
    .await
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct SaveSyncEvent {
    game_id: String,
    title: String,
    phase: &'static str,
    outcome: Outcome,
}

fn emit_result(app: &AppHandle, game: &super::Game, phase: &'static str, outcome: Outcome) {
    // Quiet results aren't worth a toast.
    if matches!(outcome, Outcome::UpToDate) {
        return;
    }
    let _ = app.emit(
        "save-sync-result",
        SaveSyncEvent {
            game_id: game.id.clone(),
            title: game.title.clone(),
            phase,
            outcome,
        },
    );
}

fn automatic_enabled(app: &AppHandle, game: &super::Game) -> bool {
    if !cfg!(windows) || !eligible(&game.id, &game.exe) {
        return false;
    }
    load_config(app).is_ok_and(|config| {
        config.enabled
            && config.folder.is_some()
            && config.game(&game.id).is_some_and(|entry| entry.enabled)
    })
}

fn automatic_sync(app: &AppHandle, game: &super::Game, phase: &'static str) {
    if !automatic_enabled(app, game) {
        return;
    }
    let result = run_with(app, &game.id, |env, config, reference| {
        run(env, config, reference, Action::Sync)
    });
    match result {
        Ok(outcome) => emit_result(app, game, phase, outcome),
        Err(message) => emit_result(app, game, phase, Outcome::Unreachable { message }),
    }
}

/// Runs before a game starts: pull what the other PC saved. It never blocks
/// the launch on failure.
pub(super) fn before_launch(app: &AppHandle, game: &super::Game) {
    automatic_sync(app, game, "before");
    set_running(&game.id, true);
}

/// Runs after the watched process exits: push what this session saved.
pub(super) fn after_exit(app: &AppHandle, game: &super::Game) {
    set_running(&game.id, false);
    automatic_sync(app, game, "after");
}

/// The launch could not be watched (a launcher handed off), so no exit sync
/// can run. The player syncs by hand afterwards.
pub(super) fn launch_untracked(app: &AppHandle, game: &super::Game) {
    set_running(&game.id, false);
    if automatic_enabled(app, game) {
        emit_result(
            app,
            game,
            "after",
            Outcome::Skipped {
                reason: "manual-only".into(),
            },
        );
    }
}

/// Retries pushes that failed earlier. Called when G-Spot starts or regains focus.
#[tauri::command]
pub async fn savesync_retry_pending(app: AppHandle) -> Result<(), String> {
    blocking(move || {
        let pending = {
            let _guard = SYNC_LOCK.lock().map_err(|_| "Save sync is busy.".to_string())?;
            load_config(&app)?.pending_pushes
        };
        if pending.is_empty() {
            return Ok(());
        }
        let games = library_games(&app)?;
        for id in pending {
            if let Some(game) = games.iter().find(|game| game.id == id) {
                if !is_running(&id) {
                    automatic_sync(&app, game, "retry");
                }
            }
        }
        Ok(())
    })
    .await
}

fn git_folder(app: &AppHandle) -> Result<(PathBuf, String), String> {
    let config = {
        let _guard = SYNC_LOCK.lock().map_err(|_| "Save sync is busy.".to_string())?;
        load_config(app)?
    };
    let folder = config
        .folder
        .as_deref()
        .map(str::trim)
        .filter(|folder| !folder.is_empty())
        .ok_or_else(|| "Choose a sync folder first.".to_string())?;
    Ok((PathBuf::from(folder), config.device_name))
}

fn git_commit_message(device_name: &str) -> String {
    format!("G-Spot save sync from {}", device_name.trim())
}

/// Runs one git action: not while a game is being watched (its saves may be
/// mid-write) and never two at once.
fn with_git<T>(
    app: &AppHandle,
    work: impl FnOnce(&Path, &str) -> Result<T, String>,
) -> Result<T, String> {
    if any_running() {
        return Err("Close the running game before using git.".into());
    }
    let (folder, device_name) = git_folder(app)?;
    let _guard = GIT_LOCK
        .try_lock()
        .map_err(|_| "A git action is already running.".to_string())?;
    work(&folder, &device_name)
}

/// What git allows in the sync folder. Local only; it never fetches.
#[tauri::command]
pub async fn savesync_git_status(app: AppHandle) -> Result<GitStatus, String> {
    blocking(move || {
        let (folder, _) = git_folder(&app)?;
        Ok(git::status(&folder))
    })
    .await
}

#[tauri::command]
pub async fn savesync_git_pull(app: AppHandle) -> Result<GitOutcome, String> {
    blocking(move || with_git(&app, |folder, _| git::pull(folder, GIT_TIMEOUT))).await
}

#[tauri::command]
pub async fn savesync_git_push(app: AppHandle) -> Result<GitOutcome, String> {
    blocking(move || {
        with_git(&app, |folder, device| {
            git::push(folder, &git_commit_message(device), GIT_TIMEOUT)
        })
    })
    .await
}

#[tauri::command]
pub async fn savesync_git_abort_rebase(app: AppHandle) -> Result<GitOutcome, String> {
    blocking(move || with_git(&app, |folder, _| git::abort_rebase(folder, GIT_TIMEOUT))).await
}

#[cfg(test)]
mod git_tests {
    use super::*;

    #[test]
    fn the_commit_message_names_the_device() {
        assert_eq!(
            git_commit_message(" Den PC "),
            "G-Spot save sync from Den PC"
        );
    }

    #[test]
    fn a_watched_game_blocks_git() {
        assert!(!any_running());
        set_running("custom-git-test", true);
        assert!(any_running());
        set_running("custom-git-test", false);
        assert!(!any_running());
    }
}
