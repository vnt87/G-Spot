//! Save sync, GPUI edition. The logic lives in the shared `gspot-savesync`
//! crate; this module adds the Windows glue (config and manifest files beside
//! the library, the manifest download, the launch hooks) and the shelf screens.
//!
//! The on-disk files (`savesync.json`, `savesync/manifest.json`, backups) are
//! the same ones the Tauri edition uses, so a PC can run either.

use crate::{Cmd, Screen, Shelf, i18n, i18n::Lang, library::Game, platform, theme::Palette};
use gpui::{AnyElement, Context, FontWeight, div, prelude::*, px, rgb};
use gspot_savesync::{
    Manifest, SyncConfig,
    config::GameSync,
    eligible,
    git::{self, GIT_TIMEOUT, GitStatus},
    sync::{
        Action, BackupInfo, Choice, ChoiceReason, Env, GameRef, LocalSummary, Outcome,
        RemoteSummary, find_manifest_game, list_backups, resolve, restore_backup, run, suggest_key,
    },
    transport::{FolderTransport, RemoteGame, Transport},
    unix_now,
};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

const MANIFEST_URL: &str =
    "https://raw.githubusercontent.com/mtkennerly/ludusavi-manifest/master/data/manifest.yaml";
const MAX_MANIFEST_BYTES: u64 = 120 * 1024 * 1024;
const MANIFEST_MAX_AGE_SECONDS: i64 = 7 * 24 * 60 * 60;
const USER_AGENT: &str = "G-Spot/0.1";
/// Settings rows owned by Save sync (shared numbering with the Tauri edition).
pub const ROW_ENABLED: usize = 13;
pub const ROW_FOLDER: usize = 14;
pub const ROW_DEVICE: usize = 15;
pub const ROW_CAP: usize = 16;
pub const ROW_MANIFEST: usize = 17;
pub const ROW_ENABLE_ALL: usize = 18;
pub const ROW_GIT: usize = 19;
/// Rows that only do something while Save sync is on; dimmed and skipped otherwise.
pub const DEPENDENT_ROWS: [usize; 4] = [ROW_CAP, ROW_MANIFEST, ROW_ENABLE_ALL, ROW_GIT];
/// Size limits the settings row cycles through, in megabytes.
pub const SIZE_CAPS_MB: [u64; 6] = [50, 100, 200, 500, 1000, 2048];

/// Serializes sync runs and config read-modify-write cycles.
static SYNC_LOCK: Mutex<()> = Mutex::new(());
/// Games whose process G-Spot is currently watching.
static RUNNING: Mutex<Option<HashSet<String>>> = Mutex::new(None);
static MANIFEST_CACHE: Mutex<Option<Arc<Manifest>>> = Mutex::new(None);

// ---------------------------------------------------------------- pure helpers

pub fn next_size_cap(current: u64) -> u64 {
    SIZE_CAPS_MB
        .iter()
        .copied()
        .find(|cap| *cap > current)
        .unwrap_or(SIZE_CAPS_MB[0])
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    let value = bytes as f64;
    if bytes < 1024 {
        format!("{bytes} B")
    } else if value < KB * KB {
        format!("{:.0} KB", value / KB)
    } else if value < 10.0 * KB * KB {
        format!("{:.1} MB", value / (KB * KB))
    } else {
        format!("{:.0} MB", value / (KB * KB))
    }
}

/// Minutes to add to UTC to get local time, from the current local clock.
pub fn offset_minutes(now_utc: i64, local_hour: u16, local_minute: u16) -> i64 {
    let utc_minute_of_day = now_utc.rem_euclid(86_400) / 60;
    let local = i64::from(local_hour) * 60 + i64::from(local_minute);
    let mut delta = local - utc_minute_of_day;
    while delta > 14 * 60 {
        delta -= 24 * 60;
    }
    while delta < -12 * 60 {
        delta += 24 * 60;
    }
    delta
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// "2026-11-29 14:05" for a UTC timestamp shifted by `offset_minutes`.
pub fn format_time(utc: i64, offset_minutes: i64) -> String {
    let local = utc + offset_minutes * 60;
    let (year, month, day) = civil_from_days(local.div_euclid(86_400));
    let minute_of_day = local.rem_euclid(86_400) / 60;
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}",
        minute_of_day / 60,
        minute_of_day % 60
    )
}

fn local_stamp(utc: Option<i64>) -> String {
    let Some(utc) = utc else {
        return "—".into();
    };
    let (hour, minute) = platform::local_time();
    format_time(utc, offset_minutes(unix_now(), hour, minute))
}

/// Expands `%NAME%` references in a registry path.
pub fn expand_env_vars(raw: &str, env: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    let mut expanded = String::new();
    let mut rest = raw;
    while let Some(start) = rest.find('%') {
        expanded.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let end = after.find('%')?;
        expanded.push_str(&env(&after[..end])?);
        rest = &after[end + 1..];
    }
    expanded.push_str(rest);
    Some(expanded)
}

pub fn git_commit_message(device_name: &str) -> String {
    format!("G-Spot save sync from {}", device_name.trim())
}

/// Each step's command and output, as shown under the git buttons.
pub fn git_steps_text(outcome: &git::GitOutcome) -> String {
    outcome
        .steps
        .iter()
        .map(|step| {
            format!("$ {}\n{}", step.command, step.output)
                .trim()
                .to_string()
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// The line under the git buttons: why git can't be used, or where it stands.
pub fn git_status_line(lang: Lang, has_folder: bool, status: Option<&GitStatus>) -> String {
    if !has_folder {
        return i18n::t(lang, "gitStatusNoFolder");
    }
    let Some(status) = status else {
        return i18n::t(lang, "gitStatusChecking");
    };
    let branch = status.branch.clone().unwrap_or_default();
    if let Some(reason) = &status.reason {
        i18n::tf(lang, "gitStatusUnavailable", &[("reason", reason.clone())])
    } else if status.ahead > 0 || status.behind > 0 {
        i18n::tf(
            lang,
            "gitStatusCounts",
            &[
                ("branch", branch),
                ("ahead", status.ahead.to_string()),
                ("behind", status.behind.to_string()),
            ],
        )
    } else {
        i18n::tf(lang, "gitStatusReady", &[("branch", branch)])
    }
}

pub fn manifest_is_stale(fetched_utc: Option<i64>, now: i64) -> bool {
    fetched_utc.is_none_or(|fetched| now - fetched > MANIFEST_MAX_AGE_SECONDS)
}

/// The i18n key for a stored per-game status, or `None` when there is no badge.
pub fn badge_key(status: &str) -> Option<&'static str> {
    Some(match status {
        "synced" => "saveSyncBadgeSynced",
        "conflict" => "saveSyncBadgeConflict",
        "needs-choice" => "saveSyncBadgeChoose",
        "offline" => "saveSyncBadgeOffline",
        "too-large" => "saveSyncBadgeTooLarge",
        "needs-location" => "saveSyncBadgeLocation",
        "unsupported" => "saveSyncBadgeUnsupported",
        _ => return None,
    })
}

/// A user-facing sentence for one sync result.
pub fn describe(lang: Lang, outcome: &Outcome, cap_mb: u64) -> String {
    let t = |key: &str| i18n::t(lang, key);
    match outcome {
        Outcome::UpToDate => t("saveSyncUpToDate"),
        Outcome::Pushed { conflict } => t(if *conflict {
            "saveSyncPushedConflict"
        } else {
            "saveSyncPushed"
        }),
        Outcome::Pulled { conflict, .. } => t(if *conflict {
            "saveSyncPulledConflict"
        } else {
            "saveSyncPulled"
        }),
        Outcome::Restored { .. } => t("saveSyncRestored"),
        Outcome::NeedsChoice { reason, .. } => t(match reason {
            ChoiceReason::Conflict => "saveSyncChoiceConflictTitle",
            ChoiceReason::FirstSync => "saveSyncChoiceFirstTitle",
        }),
        Outcome::Skipped { reason } if reason == "manual-only" => t("saveSyncManualOnly"),
        Outcome::Skipped { reason } => i18n::tf(
            lang,
            "saveSyncSkipped",
            &[("reason", i18n::localized_error(lang, reason))],
        ),
        Outcome::TooLarge { size, cap } => i18n::tf(
            lang,
            "saveSyncTooLarge",
            &[
                ("size", format_bytes(*size)),
                (
                    "cap",
                    format_bytes(if *cap > 0 { *cap } else { cap_mb * 1024 * 1024 }),
                ),
            ],
        ),
        Outcome::NeedsLocation => t("saveSyncNeedsLocation"),
        Outcome::Unsupported => t("saveSyncUnsupported"),
        Outcome::Unreachable { message } => i18n::tf(
            lang,
            "saveSyncUnreachable",
            &[("message", i18n::localized_error(lang, message))],
        ),
    }
}

// ----------------------------------------------------------- files and config

fn data_dir(library: &Path) -> PathBuf {
    library
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn config_path(library: &Path) -> PathBuf {
    data_dir(library).join("savesync.json")
}

fn manifest_path(library: &Path) -> PathBuf {
    data_dir(library).join("savesync").join("manifest.json")
}

fn device_name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_default()
}

pub fn load_config(library: &Path) -> Result<SyncConfig, String> {
    SyncConfig::load(&config_path(library), &device_name())
}

fn save_config(library: &Path, config: &SyncConfig) -> Result<(), String> {
    config.save(&config_path(library))
}

pub fn load_manifest(library: &Path) -> Option<Arc<Manifest>> {
    if let Ok(guard) = MANIFEST_CACHE.lock()
        && let Some(manifest) = guard.as_ref()
    {
        return Some(manifest.clone());
    }
    let text = fs::read_to_string(manifest_path(library)).ok()?;
    let manifest = Arc::new(Manifest::from_json(&text).ok()?);
    if let Ok(mut guard) = MANIFEST_CACHE.lock() {
        *guard = Some(manifest.clone());
    }
    Some(manifest)
}

/// The real Documents folder. OneDrive "known folder move" and manual
/// redirection put it somewhere other than `%USERPROFILE%\Documents`.
fn documents_folder() -> Option<PathBuf> {
    let key = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders")
        .ok()?;
    let raw: String = key.get_value("Personal").ok()?;
    let expanded = expand_env_vars(&raw, &|name| std::env::var(name).ok())?;
    let path = PathBuf::from(expanded);
    path.is_absolute().then_some(path)
}

fn env_roots() -> gspot_savesync::paths::Roots {
    let mut roots =
        gspot_savesync::paths::Roots::windows_from_env(&|name| std::env::var(name).ok());
    if let Some(documents) = documents_folder() {
        roots = roots.with("winDocuments", documents);
    }
    roots
}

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

fn transport_for(config: &SyncConfig) -> Result<FolderTransport, String> {
    match config.folder.as_deref().map(str::trim) {
        Some(folder) if !folder.is_empty() => Ok(FolderTransport::new(folder)),
        _ => Err("Choose a sync folder first.".into()),
    }
}

#[derive(Default)]
pub struct Patch {
    pub enabled: Option<bool>,
    pub folder: Option<String>,
    pub device_name: Option<String>,
    pub size_cap_mb: Option<u64>,
}

/// Applies settings changes with the same validation as the Tauri edition.
pub fn configure(library: &Path, patch: Patch) -> Result<SyncConfig, String> {
    let _guard = SYNC_LOCK
        .lock()
        .map_err(|_| "Save sync is busy.".to_string())?;
    let mut config = load_config(library)?;
    if let Some(folder) = &patch.folder {
        let folder = folder.trim();
        if folder.is_empty() {
            config.folder = None;
        } else {
            FolderTransport::new(folder).check(Duration::from_secs(5))?;
            config.folder = Some(folder.to_string());
        }
    }
    if let Some(name) = &patch.device_name {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 40 {
            return Err("The device name must be 1 to 40 characters.".into());
        }
        config.device_name = name.to_string();
    }
    if let Some(cap) = patch.size_cap_mb {
        if !(1..=2048).contains(&cap) {
            return Err("The size limit must be between 1 and 2048 MB.".into());
        }
        config.size_cap_mb = cap;
    }
    if let Some(enabled) = patch.enabled {
        if enabled {
            transport_for(&config)?.check(Duration::from_secs(5))?;
        }
        config.enabled = enabled;
    }
    save_config(library, &config)?;
    Ok(config)
}

/// Downloads the Ludusavi manifest (the only internet access Save Sync has).
/// Skipped when the cached copy is recent, unless `force`. Returns the game count.
pub fn refresh_manifest(library: &Path, force: bool) -> Result<usize, String> {
    let config = {
        let _guard = SYNC_LOCK
            .lock()
            .map_err(|_| "Save sync is busy.".to_string())?;
        load_config(library)?
    };
    if !config.enabled {
        return Err("Turn on Save sync first.".into());
    }
    let cached = load_manifest(library);
    if let Some(cached) = &cached
        && !force
        && !manifest_is_stale(config.manifest_fetched_utc, unix_now())
    {
        return Ok(cached.len());
    }

    let agent: ureq::Agent = ureq::Agent::config_builder()
        .user_agent(USER_AGENT)
        .timeout_global(Some(Duration::from_secs(120)))
        .https_only(true)
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::NativeTls)
                .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                .build(),
        )
        .max_redirects(0)
        .max_redirects_will_error(false)
        .http_status_as_error(false)
        .build()
        .into();
    let mut request = agent.get(MANIFEST_URL);
    if let (Some(etag), true) = (&config.manifest_etag, cached.is_some()) {
        request = request.header("If-None-Match", etag.as_str());
    }
    let mut response = request
        .call()
        .map_err(|e| format!("Couldn't reach the save-location list. {e}"))?;
    let status = response.status();

    let store = |etag: Option<String>| -> Result<(), String> {
        let _guard = SYNC_LOCK
            .lock()
            .map_err(|_| "Save sync is busy.".to_string())?;
        let mut config = load_config(library)?;
        if etag.is_some() {
            config.manifest_etag = etag;
        }
        config.manifest_fetched_utc = Some(unix_now());
        save_config(library, &config)
    };

    if status.as_u16() == 304
        && let Some(cached) = cached
    {
        store(None)?;
        return Ok(cached.len());
    }
    if !status.is_success() {
        return Err(format!(
            "The save-location list isn't available right now ({status})."
        ));
    }
    let new_etag = response
        .headers()
        .get("etag")
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    let bytes = response
        .body_mut()
        .with_config()
        .limit(MAX_MANIFEST_BYTES)
        .read_to_vec()
        .map_err(|_| {
            "The save-location list is larger than expected, so it was ignored.".to_string()
        })?;
    let text = String::from_utf8(bytes)
        .map_err(|_| "The save-location list isn't valid text.".to_string())?;
    let manifest = Manifest::from_yaml(&text)?;
    if manifest.is_empty() {
        return Err("The save-location list was empty, so it was ignored.".into());
    }
    let path = manifest_path(library);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, manifest.to_json()?).map_err(|e| e.to_string())?;
    fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
    let count = manifest.len();
    if let Ok(mut guard) = MANIFEST_CACHE.lock() {
        *guard = Some(Arc::new(manifest));
    }
    store(new_etag)?;
    Ok(count)
}

fn with_env<T>(
    library: &Path,
    game: &Game,
    work: impl FnOnce(&Env, &mut SyncConfig, &GameRef) -> Result<T, String>,
) -> Result<T, String> {
    let _guard = SYNC_LOCK
        .lock()
        .map_err(|_| "Save sync is busy.".to_string())?;
    let mut config = load_config(library)?;
    let transport = transport_for(&config)?;
    let manifest = load_manifest(library);
    let data = data_dir(library);
    let env = Env {
        data_dir: &data,
        transport: &transport,
        manifest: manifest.as_deref(),
        roots: env_roots(),
        now: unix_now(),
        game_running: is_running(&game.id),
    };
    let reference = GameRef {
        id: &game.id,
        title: &game.title,
        exe: &game.exe,
    };
    let result = work(&env, &mut config, &reference);
    // Statuses and baselines are saved even when the run failed part-way.
    save_config(library, &config)?;
    result
}

pub fn run_with(library: &Path, game: &Game, action: Action) -> Result<Outcome, String> {
    with_env(library, game, |env, config, reference| {
        run(env, config, reference, action)
    })
}

pub fn resolve_with(library: &Path, game: &Game, choice: Choice) -> Result<Outcome, String> {
    with_env(library, game, |env, config, reference| {
        resolve(env, config, reference, choice)
    })
}

pub fn restore_with(library: &Path, game: &Game, backup_id: &str) -> Result<Outcome, String> {
    with_env(library, game, |env, config, reference| {
        restore_backup(env, config, reference, backup_id)
    })
}

/// The sync name for a game, from its saved key or the manifest.
pub fn key_for(library: &Path, game: &Game) -> String {
    let config = load_config(library).unwrap_or_default();
    let manifest = load_manifest(library);
    suggest_key(
        manifest.as_deref(),
        &GameRef {
            id: &game.id,
            title: &game.title,
            exe: &game.exe,
        },
        config.game(&game.id).and_then(|entry| entry.key.as_deref()),
    )
}

pub fn backups_for(library: &Path, game: &Game) -> Vec<BackupInfo> {
    list_backups(&data_dir(library), &key_for(library, game))
}

pub fn remote_games(library: &Path) -> Result<Vec<RemoteGame>, String> {
    let config = load_config(library)?;
    let transport = transport_for(&config)?;
    transport.check(Duration::from_secs(5))?;
    transport.list_games()
}

pub fn manifest_matches(library: &Path, game: &Game) -> bool {
    let manifest = load_manifest(library);
    let key = load_config(library)
        .ok()
        .and_then(|config| config.game(&game.id).and_then(|entry| entry.key.clone()));
    manifest.as_deref().is_some_and(|manifest| {
        find_manifest_game(
            manifest,
            &GameRef {
                id: &game.id,
                title: &game.title,
                exe: &game.exe,
            },
            key.as_deref(),
        )
        .is_some()
    })
}

/// Turns sync on or off for one game. `manual_dir` of `Some` replaces the folder.
pub fn enable_game(
    library: &Path,
    game: &Game,
    enabled: bool,
    key: Option<String>,
    manual_dir: Option<String>,
) -> Result<SyncConfig, String> {
    if !eligible(&game.id, &game.exe) {
        return Err("The store already syncs this game's saves.".into());
    }
    let key = key
        .map(|key| key.trim().to_string())
        .filter(|key| !key.is_empty());
    if key.as_ref().is_some_and(|key| key.chars().count() > 80) {
        return Err("The sync name must be 80 characters or fewer.".into());
    }
    let manual = manual_dir
        .as_deref()
        .map(str::trim)
        .filter(|dir| !dir.is_empty());
    if let Some(dir) = manual
        && !Path::new(dir).is_dir()
    {
        return Err("That save folder doesn't exist.".into());
    }
    let _guard = SYNC_LOCK
        .lock()
        .map_err(|_| "Save sync is busy.".to_string())?;
    let mut config = load_config(library)?;
    let entry = config.game_mut(&game.id);
    entry.enabled = enabled;
    if key.is_some() {
        entry.key = key;
    }
    if manual_dir.is_some() {
        entry.manual_dir = manual.map(str::to_string);
    }
    if enabled {
        // A new key or folder starts a fresh history for this game.
        entry.baseline = None;
    }
    save_config(library, &config)?;
    Ok(config)
}

/// Turns sync on for every eligible game with a known save location.
pub fn enable_all(library: &Path, games: &[Game]) -> Result<SyncConfig, String> {
    let manifest = load_manifest(library);
    let _guard = SYNC_LOCK
        .lock()
        .map_err(|_| "Save sync is busy.".to_string())?;
    let mut config = load_config(library)?;
    for game in games {
        if !eligible(&game.id, &game.exe) {
            continue;
        }
        let matched = manifest.as_deref().is_some_and(|manifest| {
            find_manifest_game(
                manifest,
                &GameRef {
                    id: &game.id,
                    title: &game.title,
                    exe: &game.exe,
                },
                None,
            )
            .is_some()
        });
        let has_folder = config
            .game(&game.id)
            .and_then(|entry| entry.manual_dir.as_deref())
            .is_some_and(|dir| !dir.is_empty());
        if matched || has_folder {
            config.game_mut(&game.id).enabled = true;
        }
    }
    save_config(library, &config)?;
    Ok(config)
}

// ------------------------------------------------------------- launch hooks

/// True when this game syncs automatically around play sessions.
pub fn automatic_enabled(library: &Path, game: &Game) -> bool {
    if !eligible(&game.id, &game.exe) {
        return false;
    }
    load_config(library).is_ok_and(|config| {
        config.enabled
            && config.folder.is_some()
            && config.game(&game.id).is_some_and(|entry| entry.enabled)
    })
}

fn automatic_sync(library: &Path, game: &Game) -> Option<Outcome> {
    if !automatic_enabled(library, game) {
        return None;
    }
    Some(match run_with(library, game, Action::Sync) {
        Ok(outcome) => outcome,
        Err(message) => Outcome::Unreachable { message },
    })
}

/// Runs before a game starts: pull what the other PC saved. Never blocks the
/// launch on failure.
pub fn before_launch(library: &Path, game: &Game) -> Option<Outcome> {
    let outcome = automatic_sync(library, game);
    set_running(&game.id, true);
    outcome
}

/// Runs after the watched process exits: push this session's saves.
pub fn after_exit(library: &Path, game: &Game) -> Option<Outcome> {
    set_running(&game.id, false);
    automatic_sync(library, game)
}

/// Forgets that a game is running (the launch failed or could not be watched).
pub fn clear_running(id: &str) {
    set_running(id, false);
}

/// Retries pushes that failed earlier.
pub fn retry_pending(library: &Path) -> Vec<(Game, Outcome)> {
    let Ok(config) = load_config(library) else {
        return Vec::new();
    };
    if !config.enabled || config.pending_pushes.is_empty() {
        return Vec::new();
    }
    let games = crate::library::load(library).unwrap_or_default();
    config
        .pending_pushes
        .iter()
        .filter(|id| !is_running(id))
        .filter_map(|id| games.iter().find(|game| &game.id == id))
        .filter_map(|game| automatic_sync(library, game).map(|outcome| (game.clone(), outcome)))
        .collect()
}

// -------------------------------------------------------------------- screens

pub struct SyncState {
    pub config: SyncConfig,
    pub manifest_games: usize,
    /// A background retry or settings job is running.
    pub busy: bool,
    /// A pre-launch sync is running; ignore further launch requests.
    pub launching: bool,
    /// What git allows in the sync folder (ADR 0002); `None` until checked.
    pub git_status: Option<GitStatus>,
    pub git_busy: bool,
    /// Last git result: success, summary and the steps' output.
    pub git_result: Option<(bool, String, String)>,
}

impl SyncState {
    pub fn load(library: &Path) -> Self {
        Self {
            config: load_config(library).unwrap_or_default(),
            manifest_games: load_manifest(library).map_or(0, |manifest| manifest.len()),
            busy: false,
            launching: false,
            git_status: None,
            git_busy: false,
            git_result: None,
        }
    }

    pub fn entry(&self, id: &str) -> Option<&GameSync> {
        self.config.game(id)
    }

    /// Sync is on and a folder is chosen.
    pub fn ready(&self) -> bool {
        self.config.enabled && self.config.folder.is_some()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DialogView {
    Menu,
    Choice,
    Backups,
    Link,
}

pub struct ChoiceInfo {
    pub reason: ChoiceReason,
    pub local: LocalSummary,
    pub remote: RemoteSummary,
}

pub struct SyncDialog {
    pub game_id: String,
    pub view: DialogView,
    pub focus: usize,
    pub busy: bool,
    pub message: Option<String>,
    pub choice: Option<ChoiceInfo>,
    pub backups: Vec<BackupInfo>,
    pub remote: Vec<RemoteGame>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SyncButton {
    TurnOn,
    Link,
    SyncNow,
    Push,
    Pull,
    Restore,
    Locate,
    TurnOff,
    Close,
    Cancel,
    KeepLocal,
    UseRemote,
    Backup(usize),
    Remote(usize),
    Back,
}

impl SyncDialog {
    pub fn new(game_id: String) -> Self {
        Self {
            game_id,
            view: DialogView::Menu,
            focus: 0,
            busy: false,
            message: None,
            choice: None,
            backups: Vec::new(),
            remote: Vec::new(),
        }
    }
}

/// Which buttons the dialog shows, in order.
pub fn dialog_buttons(
    dialog: &SyncDialog,
    eligible_game: bool,
    ready: bool,
    game_enabled: bool,
) -> Vec<SyncButton> {
    match dialog.view {
        DialogView::Choice => vec![
            SyncButton::Cancel,
            SyncButton::KeepLocal,
            SyncButton::UseRemote,
        ],
        DialogView::Backups => (0..dialog.backups.len())
            .map(SyncButton::Backup)
            .chain([SyncButton::Back])
            .collect(),
        DialogView::Link => (0..dialog.remote.len())
            .map(SyncButton::Remote)
            .chain([SyncButton::Back])
            .collect(),
        DialogView::Menu if !eligible_game || !ready => vec![SyncButton::Close],
        DialogView::Menu if !game_enabled => {
            vec![SyncButton::TurnOn, SyncButton::Link, SyncButton::Close]
        }
        DialogView::Menu => vec![
            SyncButton::SyncNow,
            SyncButton::Push,
            SyncButton::Pull,
            SyncButton::Restore,
            SyncButton::Locate,
            SyncButton::Link,
            SyncButton::TurnOff,
            SyncButton::Close,
        ],
    }
}

impl Shelf {
    fn sync_game(&self, id: &str) -> Option<Game> {
        self.games.iter().find(|game| game.id == id).cloned()
    }

    pub fn sync_reload(&mut self) {
        let busy = self.sync.busy;
        let launching = self.sync.launching;
        let git_status = self.sync.git_status.take();
        let git_busy = self.sync.git_busy;
        let git_result = self.sync.git_result.take();
        self.sync = SyncState::load(&self.path);
        self.sync.busy = busy;
        self.sync.launching = launching;
        self.sync.git_status = git_status;
        self.sync.git_busy = git_busy;
        self.sync.git_result = git_result;
        self.settings.device_draft = self.sync.config.device_name.clone();
    }

    /// Runs `work` off the UI thread, then hands the result back to `done`.
    fn sync_job<T: Send + 'static>(
        &mut self,
        cx: &mut Context<Self>,
        work: impl FnOnce(PathBuf) -> T + Send + 'static,
        done: impl FnOnce(&mut Shelf, T, &mut Context<Shelf>) + 'static,
    ) {
        let path = self.path.clone();
        let task = cx.background_executor().spawn(async move { work(path) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| done(this, result, cx));
        })
        .detach();
    }

    fn toast_sync(&mut self, message: String, cx: &mut Context<Self>) {
        self.say(message);
        cx.notify();
    }

    // ---- settings rows ----

    pub fn sync_settings_change(&mut self, patch: Patch, cx: &mut Context<Self>) {
        if self.sync.busy {
            return;
        }
        self.sync.busy = true;
        let enabling = patch.enabled == Some(true);
        cx.notify();
        self.sync_job(
            cx,
            move |path| {
                let config = configure(&path, patch)?;
                // The save-location list is downloaded once, right after sync is turned on.
                let mut manifest_error = None;
                if enabling
                    && load_manifest(&path).is_none()
                    && let Err(error) = refresh_manifest(&path, false)
                {
                    manifest_error = Some(error);
                }
                Ok::<_, String>((config, manifest_error))
            },
            |this, result, cx| {
                this.sync.busy = false;
                this.sync_reload();
                match result {
                    Ok((_, Some(error))) => this.toast_sync(error, cx),
                    Ok(_) => {
                        let message = this.t("saveSyncSavedToast");
                        this.toast_sync(message, cx);
                    }
                    Err(error) => this.toast_sync(error, cx),
                }
            },
        );
    }

    pub fn sync_pick_folder(&mut self, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(self.t("saveSyncFolderTitle").into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = receiver.await
                && let Some(path) = paths.into_iter().next()
            {
                let folder = path.to_string_lossy().to_string();
                let _ = this.update(cx, |this, cx| {
                    this.sync_settings_change(
                        Patch {
                            folder: Some(folder),
                            ..Patch::default()
                        },
                        cx,
                    )
                });
            }
        })
        .detach();
    }

    pub fn sync_update_manifest(&mut self, cx: &mut Context<Self>) {
        if self.sync.busy {
            return;
        }
        self.sync.busy = true;
        cx.notify();
        self.sync_job(
            cx,
            |path| refresh_manifest(&path, true),
            |this, result, cx| {
                this.sync.busy = false;
                this.sync_reload();
                let message = match result {
                    Ok(_) => this.t("saveSyncManifestUpdated"),
                    Err(error) => error,
                };
                this.toast_sync(message, cx);
            },
        );
    }

    pub fn sync_enable_all(&mut self, cx: &mut Context<Self>) {
        if self.sync.busy {
            return;
        }
        self.sync.busy = true;
        cx.notify();
        let games = self.games.clone();
        self.sync_job(
            cx,
            move |path| enable_all(&path, &games).map(|_| ()),
            |this, result, cx| {
                this.sync.busy = false;
                this.sync_reload();
                let message = match result {
                    Ok(()) => this.t("saveSyncEnabledAllToast"),
                    Err(error) => error,
                };
                this.toast_sync(message, cx);
            },
        );
    }

    // ---- git sync (ADR 0002) ----

    /// True for a Save sync option that is inert because sync is off.
    pub fn sync_dimmed(&self, row: usize) -> bool {
        !self.sync.config.enabled && DEPENDENT_ROWS.contains(&row)
    }

    /// The rows up/down must step over right now.
    pub fn sync_skipped_rows(&self) -> &'static [usize] {
        if self.sync.config.enabled {
            &[]
        } else {
            &DEPENDENT_ROWS
        }
    }

    /// Pull, Push and (while a rebase is stuck) Abort rebase.
    pub fn git_buttons(&self) -> usize {
        2 + usize::from(self.sync.git_status.as_ref().is_some_and(|s| s.rebasing))
    }

    fn git_folder(&self) -> Option<PathBuf> {
        self.sync
            .config
            .folder
            .as_deref()
            .map(str::trim)
            .filter(|folder| !folder.is_empty())
            .map(PathBuf::from)
    }

    /// Local-only check of what git allows in the sync folder.
    pub fn git_refresh(&mut self, cx: &mut Context<Self>) {
        let Some(folder) = self.git_folder() else {
            self.sync.git_status = None;
            return;
        };
        self.sync_job(
            cx,
            move |_| git::status(&folder),
            |this, status, cx| {
                this.sync.git_status = Some(status);
                cx.notify();
            },
        );
    }

    /// Runs git button `button`: 0 pull, 1 push, 2 abort rebase.
    pub fn git_run(&mut self, button: usize, cx: &mut Context<Self>) {
        if self.sync.git_busy || !self.sync.config.enabled {
            return;
        }
        let Some(folder) = self.git_folder() else {
            let message = self.t("gitStatusNoFolder");
            self.toast_sync(message, cx);
            return;
        };
        let Some(status) = self.sync.git_status.clone() else {
            return;
        };
        let allowed = match button {
            0 | 1 => status.reason.is_none(),
            _ => status.rebasing,
        };
        if !allowed {
            return;
        }
        if self.running.is_some() {
            let message = self.t("gitGameRunning");
            self.toast_sync(message, cx);
            return;
        }
        let message = git_commit_message(&self.sync.config.device_name);
        self.sync.git_busy = true;
        self.sync.git_result = None;
        cx.notify();
        self.sync_job(
            cx,
            move |_| match button {
                0 => git::pull(&folder, GIT_TIMEOUT),
                1 => git::push(&folder, &message, GIT_TIMEOUT),
                _ => git::abort_rebase(&folder, GIT_TIMEOUT),
            },
            |this, result, cx| {
                this.sync.git_busy = false;
                this.sync.git_result = Some(match result {
                    Ok(outcome) => (
                        outcome.ok,
                        outcome.summary.clone(),
                        git_steps_text(&outcome),
                    ),
                    Err(error) => (false, error, String::new()),
                });
                this.git_refresh(cx);
                cx.notify();
            },
        );
    }

    /// Activates one of the Save sync settings rows (Enter / A / click).
    pub fn sync_activate_row(&mut self, row: usize, cx: &mut Context<Self>) {
        self.settings.row = row;
        if self.sync_dimmed(row) {
            cx.notify();
            return;
        }
        match row {
            ROW_ENABLED => {
                let enabled = !self.sync.config.enabled;
                self.sync_settings_change(
                    Patch {
                        enabled: Some(enabled),
                        ..Patch::default()
                    },
                    cx,
                );
            }
            ROW_FOLDER => self.sync_pick_folder(cx),
            ROW_DEVICE => {
                let name = self.settings.device_draft.trim().to_string();
                if !name.is_empty() && name != self.sync.config.device_name {
                    self.sync_settings_change(
                        Patch {
                            device_name: Some(name),
                            ..Patch::default()
                        },
                        cx,
                    );
                }
            }
            ROW_CAP => {
                let cap = next_size_cap(self.sync.config.size_cap_mb);
                self.sync_settings_change(
                    Patch {
                        size_cap_mb: Some(cap),
                        ..Patch::default()
                    },
                    cx,
                );
            }
            ROW_MANIFEST => self.sync_update_manifest(cx),
            ROW_ENABLE_ALL => self.sync_enable_all(cx),
            ROW_GIT => self.git_run(self.settings.git_control, cx),
            _ => {}
        }
        cx.notify();
    }

    // ---- automatic sync around play sessions ----

    /// Shows the result of an automatic sync. A decision that needs the player
    /// opens the dialog once the shelf is back; everything else is a toast.
    pub fn sync_report(
        &mut self,
        game: &Game,
        outcome: Outcome,
        interactive: bool,
        cx: &mut Context<Self>,
    ) {
        self.sync_reload();
        if matches!(outcome, Outcome::UpToDate) {
            return;
        }
        if interactive
            && matches!(outcome, Outcome::NeedsChoice { .. })
            && matches!(self.screen, Screen::Shelf)
            && self.running.is_none()
        {
            let mut dialog = SyncDialog::new(game.id.clone());
            self.sync_apply_to_dialog(&mut dialog, &outcome);
            self.set_screen(Screen::Sync(Box::new(dialog)), cx);
            return;
        }
        let message = i18n::tf(
            self.lang,
            "saveSyncToast",
            &[
                ("title", game.title.clone()),
                (
                    "message",
                    describe(self.lang, &outcome, self.sync.config.size_cap_mb),
                ),
            ],
        );
        self.toast_sync(message, cx);
    }

    /// A launch G-Spot cannot watch (a launcher handed off): no exit sync can
    /// run, so tell the player to sync by hand afterwards.
    pub fn sync_untracked(&mut self, game: &Game, cx: &mut Context<Self>) {
        clear_running(&game.id);
        if automatic_enabled(&self.path, game) {
            let message = i18n::tf(
                self.lang,
                "saveSyncToast",
                &[
                    ("title", game.title.clone()),
                    (
                        "message",
                        describe(
                            self.lang,
                            &Outcome::Skipped {
                                reason: "manual-only".into(),
                            },
                            self.sync.config.size_cap_mb,
                        ),
                    ),
                ],
            );
            self.toast_sync(message, cx);
        }
    }

    pub fn sync_after_exit(&mut self, game: Game, cx: &mut Context<Self>) {
        self.sync_job(
            cx,
            {
                let game = game.clone();
                move |path| after_exit(&path, &game)
            },
            move |this, outcome, cx| {
                if let Some(outcome) = outcome {
                    this.sync_report(&game, outcome, true, cx);
                }
            },
        );
    }

    /// Pushes that failed earlier are retried at startup and when the window returns.
    pub fn sync_retry_pending(&mut self, cx: &mut Context<Self>) {
        if self.sync.busy || self.running.is_some() || self.sync.config.pending_pushes.is_empty() {
            return;
        }
        self.sync.busy = true;
        self.sync_job(
            cx,
            |path| retry_pending(&path),
            |this, results, cx| {
                this.sync.busy = false;
                for (game, outcome) in results {
                    this.sync_report(&game, outcome, false, cx);
                }
                this.sync_reload();
                cx.notify();
            },
        );
    }

    // ---- per-game dialog ----

    pub fn open_sync(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.screen, Screen::Shelf) || self.running.is_some() {
            return;
        }
        let Some(game) = self.selected() else {
            return;
        };
        let id = game.id.clone();
        self.sync_reload();
        self.set_screen(Screen::Sync(Box::new(SyncDialog::new(id))), cx);
    }

    fn dialog_flags(&self, id: &str) -> (bool, bool, bool) {
        let game = self.games.iter().find(|game| game.id == id);
        let eligible_game = game.is_some_and(|game| eligible(&game.id, &game.exe));
        let enabled = self.sync.entry(id).is_some_and(|entry| entry.enabled);
        (eligible_game, self.sync.ready(), enabled)
    }

    pub fn sync_buttons(&self, dialog: &SyncDialog) -> Vec<SyncButton> {
        let (eligible_game, ready, enabled) = self.dialog_flags(&dialog.game_id);
        dialog_buttons(dialog, eligible_game, ready, enabled)
    }

    fn sync_dialog_mut(&mut self) -> Option<&mut SyncDialog> {
        match &mut self.screen {
            Screen::Sync(dialog) => Some(&mut **dialog),
            _ => None,
        }
    }

    fn sync_apply_to_dialog(&self, dialog: &mut SyncDialog, outcome: &Outcome) {
        dialog.busy = false;
        dialog.focus = 0;
        if let Outcome::NeedsChoice {
            reason,
            local,
            remote,
        } = outcome
        {
            dialog.choice = Some(ChoiceInfo {
                reason: *reason,
                local: local.clone(),
                remote: remote.clone(),
            });
            dialog.view = DialogView::Choice;
            dialog.message = None;
        } else {
            dialog.choice = None;
            dialog.view = DialogView::Menu;
            dialog.message = Some(describe(self.lang, outcome, self.sync.config.size_cap_mb));
        }
    }

    fn sync_finish(&mut self, result: Result<Outcome, String>, cx: &mut Context<Self>) {
        self.sync_reload();
        let outcome = result.unwrap_or_else(|message| Outcome::Unreachable { message });
        let message = describe(self.lang, &outcome, self.sync.config.size_cap_mb);
        let mut dialog = match std::mem::replace(&mut self.screen, Screen::Shelf) {
            Screen::Sync(dialog) => dialog,
            other => {
                self.screen = other;
                return;
            }
        };
        self.sync_apply_to_dialog(&mut dialog, &outcome);
        self.screen = Screen::Sync(dialog);
        if !matches!(outcome, Outcome::NeedsChoice { .. }) {
            self.say(message);
        }
        cx.notify();
    }

    /// Runs one engine call for the dialog's game in the background.
    fn sync_dialog_job(
        &mut self,
        cx: &mut Context<Self>,
        work: impl FnOnce(&Path, &Game) -> Result<Outcome, String> + Send + 'static,
    ) {
        let Some(id) = self.sync_dialog_mut().map(|dialog| dialog.game_id.clone()) else {
            return;
        };
        let Some(game) = self.sync_game(&id) else {
            return;
        };
        if let Some(dialog) = self.sync_dialog_mut() {
            dialog.busy = true;
        }
        cx.notify();
        self.sync_job(
            cx,
            move |path| work(&path, &game),
            |this, result, cx| this.sync_finish(result, cx),
        );
    }

    /// Enables or disables a game, optionally choosing a key or save folder.
    fn sync_enable_job(
        &mut self,
        cx: &mut Context<Self>,
        enabled: bool,
        key: Option<String>,
        manual_dir: Option<String>,
    ) {
        let Some(id) = self.sync_dialog_mut().map(|dialog| dialog.game_id.clone()) else {
            return;
        };
        let Some(game) = self.sync_game(&id) else {
            return;
        };
        if let Some(dialog) = self.sync_dialog_mut() {
            dialog.busy = true;
        }
        cx.notify();
        self.sync_job(
            cx,
            move |path| {
                let key = key.or_else(|| enabled.then(|| key_for(&path, &game)));
                enable_game(&path, &game, enabled, key, manual_dir).map(|_| ())
            },
            |this, result, cx| {
                this.sync_reload();
                if let Some(dialog) = this.sync_dialog_mut() {
                    dialog.busy = false;
                    dialog.view = DialogView::Menu;
                    dialog.focus = 0;
                    dialog.message = None;
                }
                if let Err(error) = result {
                    this.say(error);
                }
                cx.notify();
            },
        );
    }

    fn sync_prompt_folder(
        &mut self,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Shelf, String, &mut Context<Shelf>) + 'static,
    ) {
        let title = self
            .sync_dialog_mut()
            .map(|dialog| dialog.game_id.clone())
            .and_then(|id| self.sync_game(&id))
            .map(|game| game.title)
            .unwrap_or_default();
        let receiver = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(i18n::tf(self.lang, "saveSyncPickSaveFolder", &[("title", title)]).into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = receiver.await
                && let Some(path) = paths.into_iter().next()
            {
                let folder = path.to_string_lossy().to_string();
                let _ = this.update(cx, |this, cx| then(this, folder, cx));
            }
        })
        .detach();
    }

    fn sync_back(&mut self, cx: &mut Context<Self>) {
        let Some(dialog) = self.sync_dialog_mut() else {
            return;
        };
        if dialog.busy {
            return;
        }
        if dialog.view == DialogView::Menu {
            self.set_screen(Screen::Shelf, cx);
        } else {
            dialog.view = DialogView::Menu;
            dialog.choice = None;
            dialog.focus = 0;
            cx.notify();
        }
    }

    pub fn sync_press(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(dialog) = self.sync_dialog_mut() else {
            return;
        };
        if dialog.busy {
            return;
        }
        let buttons = match &self.screen {
            Screen::Sync(dialog) => self.sync_buttons(dialog),
            _ => return,
        };
        let Some(button) = buttons.get(index).cloned() else {
            return;
        };
        if let Some(dialog) = self.sync_dialog_mut() {
            dialog.focus = index;
        }
        match button {
            SyncButton::Close | SyncButton::Cancel | SyncButton::Back => self.sync_back(cx),
            SyncButton::SyncNow => {
                self.sync_dialog_job(cx, |path, game| run_with(path, game, Action::Sync))
            }
            SyncButton::Push => {
                self.sync_dialog_job(cx, |path, game| run_with(path, game, Action::Push))
            }
            SyncButton::Pull => {
                self.sync_dialog_job(cx, |path, game| run_with(path, game, Action::Pull))
            }
            SyncButton::KeepLocal => {
                self.sync_dialog_job(cx, |path, game| resolve_with(path, game, Choice::KeepLocal))
            }
            SyncButton::UseRemote => {
                self.sync_dialog_job(cx, |path, game| resolve_with(path, game, Choice::UseRemote))
            }
            SyncButton::TurnOff => self.sync_enable_job(cx, false, None, None),
            SyncButton::TurnOn => {
                let id = self.sync_dialog_mut().map(|dialog| dialog.game_id.clone());
                let game = id.and_then(|id| self.sync_game(&id));
                let known = game.as_ref().is_some_and(|game| {
                    manifest_matches(&self.path, game)
                        || self
                            .sync
                            .entry(&game.id)
                            .and_then(|entry| entry.manual_dir.as_deref())
                            .is_some_and(|dir| !dir.is_empty())
                });
                if known {
                    self.sync_enable_job(cx, true, None, None);
                } else {
                    // No known save location: ask for the folder first.
                    self.sync_prompt_folder(cx, |this, folder, cx| {
                        this.sync_enable_job(cx, true, None, Some(folder));
                    });
                }
            }
            SyncButton::Locate => self.sync_prompt_folder(cx, |this, folder, cx| {
                this.sync_enable_job(cx, true, None, Some(folder));
            }),
            SyncButton::Restore => {
                let Some(id) = self.sync_dialog_mut().map(|dialog| dialog.game_id.clone()) else {
                    return;
                };
                if let Some(game) = self.sync_game(&id) {
                    let backups = backups_for(&self.path, &game);
                    if let Some(dialog) = self.sync_dialog_mut() {
                        dialog.backups = backups;
                        dialog.view = DialogView::Backups;
                        dialog.focus = 0;
                    }
                    cx.notify();
                }
            }
            SyncButton::Backup(i) => {
                let id = match self.sync_dialog_mut() {
                    Some(dialog) => dialog.backups.get(i).map(|backup| backup.id.clone()),
                    None => None,
                };
                if let Some(id) = id {
                    self.sync_dialog_job(cx, move |path, game| restore_with(path, game, &id));
                }
            }
            SyncButton::Link => {
                if let Some(dialog) = self.sync_dialog_mut() {
                    dialog.busy = true;
                }
                cx.notify();
                self.sync_job(
                    cx,
                    |path| remote_games(&path),
                    |this, result, cx| {
                        let error = match &result {
                            Err(error) => Some(error.clone()),
                            Ok(_) => None,
                        };
                        if let Some(dialog) = this.sync_dialog_mut() {
                            dialog.busy = false;
                            if let Ok(games) = result {
                                dialog.remote = games;
                                dialog.view = DialogView::Link;
                                dialog.focus = 0;
                            }
                        }
                        if let Some(error) = error {
                            this.say(error);
                        }
                        cx.notify();
                    },
                );
            }
            SyncButton::Remote(i) => {
                let key = match self.sync_dialog_mut() {
                    Some(dialog) => dialog.remote.get(i).map(|item| item.key.clone()),
                    None => None,
                };
                if let Some(key) = key {
                    self.sync_enable_job(cx, true, Some(key), None);
                }
            }
        }
    }

    pub fn sync_cmd(&mut self, cmd: Cmd, cx: &mut Context<Self>) {
        let buttons = match &self.screen {
            Screen::Sync(dialog) => self.sync_buttons(dialog),
            _ => return,
        };
        let count = buttons.len().max(1);
        let Some(dialog) = self.sync_dialog_mut() else {
            return;
        };
        if dialog.busy && cmd != Cmd::Back {
            return;
        }
        match cmd {
            Cmd::Left | Cmd::Up => dialog.focus = (dialog.focus + count - 1) % count,
            Cmd::Right | Cmd::Down => dialog.focus = (dialog.focus + 1) % count,
            Cmd::Confirm | Cmd::Space => {
                let focus = dialog.focus;
                return self.sync_press(focus, cx);
            }
            Cmd::Back | Cmd::SaveSync => return self.sync_back(cx),
            _ => return,
        }
        cx.notify();
    }

    /// The badge text for a card, when sync is on for that game.
    pub fn sync_badge(&self, id: &str) -> Option<String> {
        if !self.sync.config.enabled {
            return None;
        }
        let entry = self.sync.entry(id).filter(|entry| entry.enabled)?;
        let key = badge_key(entry.last_status.as_deref()?)?;
        Some(self.t(key))
    }

    // ---- rendering ----

    fn sync_button_label(&self, dialog: &SyncDialog, button: &SyncButton) -> String {
        match button {
            SyncButton::TurnOn => self.t("saveSyncTurnOn"),
            SyncButton::Link => self.t("saveSyncLinkExisting"),
            SyncButton::SyncNow => self.t("saveSyncSyncNow"),
            SyncButton::Push => self.t("saveSyncPush"),
            SyncButton::Pull => self.t("saveSyncPull"),
            SyncButton::Restore => self.t("saveSyncRestoreBackup"),
            SyncButton::Locate => self.t("saveSyncLocate"),
            SyncButton::TurnOff => self.t("saveSyncTurnOff"),
            SyncButton::Close => self.t("saveSyncClose"),
            SyncButton::Cancel => self.t("saveSyncCancel"),
            SyncButton::KeepLocal => self.t("saveSyncKeepLocal"),
            SyncButton::UseRemote => i18n::tf(
                self.lang,
                "saveSyncUseRemote",
                &[(
                    "device",
                    dialog
                        .choice
                        .as_ref()
                        .map(|choice| choice.remote.device_name.clone())
                        .unwrap_or_default(),
                )],
            ),
            SyncButton::Back => self.t("saveSyncBack"),
            SyncButton::Backup(i) => dialog
                .backups
                .get(*i)
                .map(|backup| {
                    format!(
                        "{} · {}",
                        local_stamp(Some(backup.created_utc)),
                        format_bytes(backup.size)
                    )
                })
                .unwrap_or_default(),
            SyncButton::Remote(i) => dialog
                .remote
                .get(*i)
                .map(|item| format!("{} · {}", item.key, item.device_name))
                .unwrap_or_default(),
        }
    }

    fn sync_dialog_texts(&self, dialog: &SyncDialog, title: &str) -> (String, String) {
        let (eligible_game, ready, enabled) = self.dialog_flags(&dialog.game_id);
        match dialog.view {
            DialogView::Choice => {
                let heading = match dialog.choice.as_ref().map(|choice| choice.reason) {
                    Some(ChoiceReason::Conflict) => self.t("saveSyncChoiceConflictTitle"),
                    _ => self.t("saveSyncChoiceFirstTitle"),
                };
                let body = dialog
                    .choice
                    .as_ref()
                    .map(|choice| {
                        i18n::tf(
                            self.lang,
                            "saveSyncChoiceBody",
                            &[
                                ("localFiles", choice.local.files.to_string()),
                                ("localSize", format_bytes(choice.local.size)),
                                ("localTime", local_stamp(choice.local.newest_utc)),
                                ("device", choice.remote.device_name.clone()),
                                ("remoteFiles", choice.remote.files.to_string()),
                                ("remoteSize", format_bytes(choice.remote.size)),
                                ("remoteTime", local_stamp(Some(choice.remote.created_utc))),
                            ],
                        )
                    })
                    .unwrap_or_default();
                (heading, body)
            }
            DialogView::Backups => (
                self.t("saveSyncBackupHeading"),
                if dialog.backups.is_empty() {
                    self.t("saveSyncNoBackups")
                } else {
                    String::new()
                },
            ),
            DialogView::Link => (
                self.t("saveSyncLinkHeading"),
                if dialog.remote.is_empty() {
                    self.t("saveSyncLinkNone")
                } else {
                    String::new()
                },
            ),
            DialogView::Menu => {
                let intro = if !eligible_game {
                    i18n::tf(
                        self.lang,
                        "saveSyncNotEligible",
                        &[("title", title.to_string())],
                    )
                } else if !ready {
                    self.t("saveSyncNeedsSetup")
                } else if !enabled {
                    self.t("saveSyncGameOff")
                } else {
                    let key = self
                        .sync_game(&dialog.game_id)
                        .map(|game| key_for(&self.path, &game))
                        .unwrap_or_default();
                    i18n::tf(self.lang, "saveSyncKeyLabel", &[("key", key)])
                };
                (title.to_string(), intro)
            }
        }
    }

    pub fn sync_dialog(
        &self,
        dialog: &SyncDialog,
        pal: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let title = self
            .sync_game(&dialog.game_id)
            .map(|game| game.title)
            .unwrap_or_default();
        let buttons = self.sync_buttons(dialog);
        let (heading, intro) = self.sync_dialog_texts(dialog, &title);
        let n = buttons.len();
        // A window of rows around the focused one keeps long lists on screen.
        let window_size = 7usize;
        let start = dialog
            .focus
            .min(n.saturating_sub(1))
            .saturating_sub(window_size / 2)
            .min(n.saturating_sub(window_size));
        let rows: Vec<AnyElement> = (start..(start + window_size).min(n))
            .map(|i| {
                let label = self.sync_button_label(dialog, &buttons[i]);
                div()
                    .flex()
                    .child(
                        self.dialog_button(
                            pal,
                            format!("sync-button-{i}"),
                            label,
                            dialog.focus == i,
                            false,
                            dialog.busy,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| this.sync_press(i, cx))),
                    )
                    .into_any_element()
            })
            .collect();
        let status = if dialog.busy {
            Some(self.t("saveSyncBusy"))
        } else {
            dialog.message.clone()
        };
        let body = div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .w(px(820.0))
            .child(self.eyebrow_title(pal, self.t("saveSyncDialogTitle"), heading))
            .when(!intro.is_empty(), |d| {
                d.child(
                    div()
                        .text_size(px(22.0))
                        .text_color(rgb(pal.muted))
                        .child(intro),
                )
            })
            .when_some(status, |d, text| {
                d.child(
                    div()
                        .text_size(px(22.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(pal.signal))
                        .child(text),
                )
            })
            .child(div().flex().flex_col().gap(px(10.0)).children(rows))
            .child(self.hint_line(pal, self.confirm_hint()))
            .into_any_element();
        self.overlay(pal, body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn temp_dir(tag: &str) -> PathBuf {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "gspot-gpui-savesync-{}-{tag}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn game(id: &str) -> Game {
        Game {
            id: id.into(),
            title: "Test Game".into(),
            developer: String::new(),
            blurb: String::new(),
            exe: r"C:\Games\Test\test.exe".into(),
            accent: "#E25B45".into(),
            extra: Default::default(),
        }
    }

    #[test]
    fn size_cap_cycles_and_wraps() {
        assert_eq!(next_size_cap(50), 100);
        assert_eq!(next_size_cap(200), 500);
        assert_eq!(next_size_cap(2048), 50);
        assert_eq!(next_size_cap(150), 200);
    }

    #[test]
    fn bytes_read_naturally() {
        assert_eq!(format_bytes(12), "12 B");
        assert_eq!(format_bytes(2048), "2 KB");
        assert_eq!(format_bytes(3 * 1024 * 1024), "3.0 MB");
        assert_eq!(format_bytes(50 * 1024 * 1024), "50 MB");
    }

    #[test]
    fn times_format_in_local_time() {
        assert_eq!(format_time(0, 0), "1970-01-01 00:00");
        assert_eq!(format_time(86_400 * 365, 0), "1971-01-01 00:00");
        assert_eq!(format_time(0, 420), "1970-01-01 07:00");
        assert_eq!(format_time(0, -60), "1969-12-31 23:00");
        // 2024-02-29 12:34 UTC.
        assert_eq!(format_time(1_709_210_040, 0), "2024-02-29 12:34");
    }

    #[test]
    fn local_offset_comes_from_the_clock() {
        // 12:00 UTC while the local clock reads 19:00.
        assert_eq!(offset_minutes(12 * 3600, 19, 0), 420);
        // 23:30 UTC while the local clock reads 00:30 the next day.
        assert_eq!(offset_minutes(23 * 3600 + 1800, 0, 30), 60);
        assert_eq!(offset_minutes(3 * 3600, 22, 0), -300);
    }

    #[test]
    fn registry_paths_expand_variables() {
        let env = |name: &str| (name == "USERPROFILE").then(|| r"C:\Users\Nam".to_string());
        assert_eq!(
            expand_env_vars(r"%USERPROFILE%\OneDrive\Documents", &env).as_deref(),
            Some(r"C:\Users\Nam\OneDrive\Documents")
        );
        assert_eq!(
            expand_env_vars(r"D:\Docs", &env).as_deref(),
            Some(r"D:\Docs")
        );
        assert!(expand_env_vars("%MISSING%\\x", &env).is_none());
        assert!(expand_env_vars("%UNCLOSED", &env).is_none());
    }

    #[test]
    fn git_text_covers_every_state_in_both_languages() {
        let mut status = GitStatus {
            available: true,
            is_repo: true,
            has_origin: true,
            branch: Some("main".into()),
            ..GitStatus::default()
        };
        for lang in [Lang::En, Lang::Vi] {
            assert_eq!(
                git_status_line(lang, false, None),
                i18n::t(lang, "gitStatusNoFolder")
            );
            assert_eq!(
                git_status_line(lang, true, None),
                i18n::t(lang, "gitStatusChecking")
            );
            assert!(git_status_line(lang, true, Some(&status)).contains("main"));
            status.ahead = 2;
            status.behind = 3;
            let counts = git_status_line(lang, true, Some(&status));
            assert!(counts.contains('2') && counts.contains('3'));
            status.ahead = 0;
            status.behind = 0;
            status.reason = Some("no origin".into());
            assert!(git_status_line(lang, true, Some(&status)).contains("no origin"));
            status.reason = None;
            for key in [
                "gitSyncTitle",
                "gitSyncDescription",
                "gitPull",
                "gitPush",
                "gitAbort",
                "gitRunning",
                "gitGameRunning",
                "gitStatusSyncOff",
                "saveSyncTurnOnFirst",
            ] {
                assert_ne!(i18n::t(lang, key), key);
            }
        }
    }

    #[test]
    fn git_messages_and_steps_are_plain_text() {
        assert_eq!(
            git_commit_message(" Den PC "),
            "G-Spot save sync from Den PC"
        );
        let outcome = git::GitOutcome {
            ok: true,
            summary: "Pushed your saves.".into(),
            steps: vec![
                git::GitStep {
                    command: "git add -A".into(),
                    ok: true,
                    output: String::new(),
                },
                git::GitStep {
                    command: "git push".into(),
                    ok: true,
                    output: "done".into(),
                },
            ],
        };
        assert_eq!(git_steps_text(&outcome), "$ git add -A\n\n$ git push\ndone");
    }

    #[test]
    fn manifest_goes_stale_after_a_week() {
        assert!(manifest_is_stale(None, 1_000));
        assert!(!manifest_is_stale(Some(1_000), 1_000 + 3600));
        assert!(manifest_is_stale(Some(1_000), 1_000 + 8 * 24 * 3600));
    }

    #[test]
    fn badges_cover_every_stored_status() {
        for status in [
            "synced",
            "conflict",
            "needs-choice",
            "offline",
            "too-large",
            "needs-location",
            "unsupported",
        ] {
            let key = badge_key(status).unwrap();
            assert_ne!(i18n::t(Lang::En, key), key);
            assert_ne!(i18n::t(Lang::Vi, key), key);
        }
        assert!(badge_key("whatever").is_none());
    }

    #[test]
    fn every_outcome_has_text_in_both_languages() {
        let local = LocalSummary {
            size: 10,
            files: 1,
            newest_utc: Some(5),
        };
        let remote = RemoteSummary {
            device_name: "PC".into(),
            created_utc: 6,
            size: 11,
            files: 2,
        };
        let outcomes = [
            Outcome::UpToDate,
            Outcome::Pushed { conflict: true },
            Outcome::Pulled {
                conflict: false,
                backup: None,
            },
            Outcome::Restored { backup: None },
            Outcome::NeedsChoice {
                reason: ChoiceReason::FirstSync,
                local,
                remote,
            },
            Outcome::Skipped {
                reason: "manual-only".into(),
            },
            Outcome::Skipped {
                reason: "The game is running.".into(),
            },
            Outcome::TooLarge { size: 9, cap: 5 },
            Outcome::NeedsLocation,
            Outcome::Unsupported,
            Outcome::Unreachable {
                message: "offline".into(),
            },
        ];
        for outcome in &outcomes {
            for lang in [Lang::En, Lang::Vi] {
                assert!(!describe(lang, outcome, 200).is_empty());
            }
        }
    }

    #[test]
    fn dialog_buttons_follow_the_game_state() {
        let mut dialog = SyncDialog::new("custom-a".into());
        assert_eq!(
            dialog_buttons(&dialog, false, true, false),
            vec![SyncButton::Close]
        );
        assert_eq!(
            dialog_buttons(&dialog, true, false, false),
            vec![SyncButton::Close]
        );
        assert_eq!(
            dialog_buttons(&dialog, true, true, false),
            vec![SyncButton::TurnOn, SyncButton::Link, SyncButton::Close]
        );
        assert_eq!(dialog_buttons(&dialog, true, true, true).len(), 8);
        dialog.view = DialogView::Choice;
        // The safe choice comes first so it holds the default focus.
        assert_eq!(
            dialog_buttons(&dialog, true, true, true)[0],
            SyncButton::Cancel
        );
        dialog.view = DialogView::Backups;
        dialog.backups = vec![BackupInfo {
            id: "1".into(),
            created_utc: 1,
            size: 1,
        }];
        assert_eq!(
            dialog_buttons(&dialog, true, true, true),
            vec![SyncButton::Backup(0), SyncButton::Back]
        );
    }

    #[test]
    fn configure_validates_and_persists() {
        let data = temp_dir("config");
        let library = data.join("library.json");
        let folder = temp_dir("config-folder");

        assert!(
            configure(
                &library,
                Patch {
                    enabled: Some(true),
                    ..Patch::default()
                }
            )
            .is_err(),
            "enabling needs a folder"
        );
        assert!(
            configure(
                &library,
                Patch {
                    size_cap_mb: Some(0),
                    ..Patch::default()
                }
            )
            .is_err()
        );
        assert!(
            configure(
                &library,
                Patch {
                    device_name: Some("  ".into()),
                    ..Patch::default()
                }
            )
            .is_err()
        );
        let config = configure(
            &library,
            Patch {
                enabled: Some(true),
                folder: Some(folder.display().to_string()),
                device_name: Some("Couch PC".into()),
                size_cap_mb: Some(500),
            },
        )
        .unwrap();
        assert!(config.enabled && config.size_cap_mb == 500);
        let again = load_config(&library).unwrap();
        assert_eq!(again.device_name, "Couch PC");
        assert_eq!(again.device_id, config.device_id);
        assert!(data.join("savesync.json").is_file());
    }

    #[test]
    fn enabling_a_game_checks_eligibility_and_folders() {
        let data = temp_dir("enable");
        let library = data.join("library.json");
        let saves = temp_dir("enable-saves");

        assert!(enable_game(&library, &game("steam-440"), true, None, None).is_err());
        assert!(
            enable_game(
                &library,
                &game("custom-a"),
                true,
                None,
                Some(data.join("missing").display().to_string())
            )
            .is_err()
        );
        let config = enable_game(
            &library,
            &game("custom-a"),
            true,
            Some(" Test Game ".into()),
            Some(saves.display().to_string()),
        )
        .unwrap();
        let entry = config.game("custom-a").unwrap();
        assert!(entry.enabled && entry.baseline.is_none());
        assert_eq!(entry.key.as_deref(), Some("Test Game"));
        assert_eq!(entry.manual_dir.as_deref(), Some(saves.to_str().unwrap()));
        let config = enable_game(&library, &game("custom-a"), false, None, None).unwrap();
        assert!(!config.game("custom-a").unwrap().enabled);
    }

    #[test]
    fn two_gpui_instances_share_saves_through_the_folder() {
        let folder = temp_dir("share-folder");
        let mut devices = Vec::new();
        for (name, id) in [("A", "custom-a"), ("B", "custom-b")] {
            let data = temp_dir(&format!("share-{name}"));
            let library = data.join("library.json");
            let saves = temp_dir(&format!("share-saves-{name}"));
            configure(
                &library,
                Patch {
                    enabled: Some(true),
                    folder: Some(folder.display().to_string()),
                    device_name: Some(name.into()),
                    size_cap_mb: None,
                },
            )
            .unwrap();
            enable_game(
                &library,
                &game(id),
                true,
                Some("Test Game".into()),
                Some(saves.display().to_string()),
            )
            .unwrap();
            devices.push((library, saves, game(id)));
        }
        let (library_a, saves_a, game_a) = &devices[0];
        let (library_b, saves_b, game_b) = &devices[1];

        fs::write(saves_a.join("slot1.sav"), "level 3").unwrap();
        assert_eq!(
            run_with(library_a, game_a, Action::Sync).unwrap(),
            Outcome::Pushed { conflict: false }
        );
        assert!(matches!(
            run_with(library_b, game_b, Action::Sync).unwrap(),
            Outcome::Pulled { .. }
        ));
        assert_eq!(
            fs::read_to_string(saves_b.join("slot1.sav")).unwrap(),
            "level 3"
        );
        assert_eq!(
            run_with(library_b, game_b, Action::Sync).unwrap(),
            Outcome::UpToDate
        );
        // A game that is running is never synced.
        set_running("custom-b", true);
        assert!(matches!(
            run_with(library_b, game_b, Action::Sync).unwrap(),
            Outcome::Skipped { .. }
        ));
        set_running("custom-b", false);
        assert!(automatic_enabled(library_a, game_a));
        assert!(!automatic_enabled(library_a, &game("steam-440")));
        assert_eq!(
            load_config(library_b)
                .unwrap()
                .game("custom-b")
                .unwrap()
                .last_status
                .as_deref(),
            Some("synced")
        );
    }
}
