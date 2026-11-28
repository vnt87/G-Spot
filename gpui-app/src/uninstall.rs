//! Uninstall and remove-from-shelf backend, ported from the Tauri build.
//!
//! Everything here is blocking and free of UI types. Plan resolution
//! (`plan`) and execution (`run`) touch the registry, filesystem and spawn
//! processes, so the UI should call them from a background thread. The state
//! helpers are pure functions over `&mut Vec<Game>` and `&mut State`
//! (unknown state keys such as `pending_epic_uninstalls` and
//! `manually_removed_game_ids` live in `State.extra` and are preserved).
//!
//! Typical uninstall flow (caller owns locking and persistence):
//! 1. `plan(&game)` -> show confirmation with `plan.detail`.
//! 2. `begin(&plan, &mut state.extra)` -> save state (Epic only records a pending marker).
//! 3. `run(&plan, &game, pending)`; on `RunError::Launch` call `rollback`.
//! 4. `complete(...)` on success -> removes the shelf entry (or reconciles Epic), save both files.
#![allow(dead_code)]

use crate::library::{Game, has_program_extension};
use crate::state::State;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{
    collections::{HashMap, HashSet},
    fmt, fs,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

const PENDING_KEY: &str = "pending_epic_uninstalls";
const REMOVED_KEY: &str = "manually_removed_game_ids";

/// How the old backend polled a Steam uninstall: 60 tries, 2 s apart.
const STEAM_POLL_TRIES: u32 = 60;
const STEAM_POLL_INTERVAL: Duration = Duration::from_secs(2);

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct UninstallPlan {
    pub game_id: String,
    pub title: String,
    /// "GOG", "Steam", "Epic Games", the registry publisher, or "Windows"
    /// (same strings the Tauri build sent to the UI).
    pub source: String,
    pub command: String,
    pub arguments: Vec<String>,
    pub quiet: bool,
    pub detail: String,
    pub install_location: Option<String>,
}

impl UninstallPlan {
    pub fn is_steam(&self) -> bool {
        self.source == "Steam"
    }
    pub fn is_epic(&self) -> bool {
        self.source == "Epic Games"
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EpicPendingUninstall {
    pub game_id: String,
    pub install_location: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EpicInstalledEntry {
    pub game_id: String,
    pub install_location: String,
    pub executable: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EpicManifestScan {
    Complete(Vec<EpicInstalledEntry>),
    Incomplete,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EpicReconciliation {
    pub removed_game_ids: Vec<String>,
    pub pending: Vec<EpicPendingUninstall>,
    pub reinstalled_game_ids: Vec<String>,
}

/// What a reconcile changed, so the caller knows which files to save.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Reconciled {
    pub library_changed: bool,
    pub state_changed: bool,
}

/// Returned by `begin` for Epic uninstalls: the marker written to state and
/// the record it replaced (restored if the uninstaller fails to launch).
#[derive(Debug, Clone)]
pub struct PendingGuard {
    pub pending: EpicPendingUninstall,
    previous: Option<EpicPendingUninstall>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunError {
    /// The uninstaller could not be started; call `rollback`.
    Launch(String),
    /// It ran but the game was not confirmed gone (user-facing message).
    Failed(String),
}

impl RunError {
    pub fn message(&self) -> &str {
        match self {
            RunError::Launch(m) | RunError::Failed(m) => m,
        }
    }
    pub fn launch_failed(&self) -> bool {
        matches!(self, RunError::Launch(_))
    }
}

impl fmt::Display for RunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message())
    }
}

impl From<RunError> for String {
    fn from(error: RunError) -> String {
        error.message().to_string()
    }
}

#[derive(Debug, Clone)]
struct UninstallEntry {
    display_name: String,
    uninstall_string: String,
    quiet_uninstall_string: String,
    install_location: String,
    publisher: String,
}

// ---------------------------------------------------------------------------
// Small shared helpers (private copies of what scan.rs keeps private)
// ---------------------------------------------------------------------------

fn normalized_link(value: &str) -> String {
    value.trim().replace('/', "\\").to_ascii_lowercase()
}

fn normalized_name(value: &str) -> String {
    value.trim().to_ascii_lowercase()
}

fn registry_string(key: &winreg::RegKey, names: &[&str]) -> Option<String> {
    names
        .iter()
        .find_map(|name| key.get_value::<String, _>(name).ok())
}

fn uuid_like_id() -> String {
    format!(
        "{:x}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    )
}

fn stable_scan_id(prefix: &str, value: &str) -> String {
    let suffix: String = value
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let suffix = suffix.trim_matches('-');
    let max_suffix = 64usize.saturating_sub(prefix.len() + 1);
    let suffix: String = suffix.chars().take(max_suffix).collect();
    if suffix.is_empty() {
        format!("{prefix}-{}", uuid_like_id())
    } else {
        format!("{prefix}-{suffix}")
    }
}

fn numeric_id<'a>(prefix: &str, game_id: &'a str) -> Option<&'a str> {
    let value = game_id.strip_prefix(prefix)?;
    (!value.is_empty() && value.chars().all(|c| c.is_ascii_digit())).then_some(value)
}

fn steam_app_id(exe: &str) -> Option<String> {
    let lower = exe.trim().to_ascii_lowercase();
    let rest = lower.strip_prefix("steam://rungameid/")?;
    let id: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    (!id.is_empty() && id.len() <= 10).then_some(id)
}

fn is_executable_file(path: &Path) -> bool {
    path.is_file() && has_program_extension(path)
}

fn steam_roots() -> Vec<PathBuf> {
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

    let mut roots = Vec::new();
    for (hive, key_path) in [
        (HKEY_CURRENT_USER, "Software\\Valve\\Steam"),
        (HKEY_LOCAL_MACHINE, "SOFTWARE\\WOW6432Node\\Valve\\Steam"),
        (HKEY_LOCAL_MACHINE, "SOFTWARE\\Valve\\Steam"),
    ] {
        if let Ok(key) = RegKey::predef(hive).open_subkey(key_path) {
            for value_name in ["SteamPath", "InstallPath"] {
                if let Ok(path) = key.get_value::<String, _>(value_name) {
                    roots.push(PathBuf::from(path));
                }
            }
        }
    }
    for variable in ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"] {
        if let Some(base) = std::env::var_os(variable) {
            let base = PathBuf::from(base);
            roots.push(if variable == "LOCALAPPDATA" {
                base.join("Programs").join("Steam")
            } else {
                base.join("Steam")
            });
        }
    }
    let mut seen = HashSet::new();
    roots.retain(|root| root.is_dir() && seen.insert(normalized_link(&root.to_string_lossy())));
    roots
}

fn clean_executable(raw: Option<&str>, install_location: Option<&str>) -> String {
    let Some(raw) = raw.map(str::trim).filter(|v| !v.is_empty()) else {
        return String::new();
    };
    let mut value = raw.trim_matches('"').trim().to_string();
    if let Some(end) = value.to_ascii_lowercase().find(".exe") {
        value.truncate(end + 4);
    }
    let path = PathBuf::from(&value);
    let path = if path.is_absolute() {
        path
    } else if let Some(root) = install_location {
        PathBuf::from(root).join(path)
    } else {
        return String::new();
    };
    if path.is_file()
        && path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
    {
        path.to_string_lossy().into_owned()
    } else {
        String::new()
    }
}

// ---------------------------------------------------------------------------
// GOG DLC parents (needed to remove DLC records with their parent game)
// ---------------------------------------------------------------------------

fn gog_dependency(source_id: &str, depends_on: Option<&str>) -> Option<(String, String)> {
    let parent = depends_on?.trim();
    if parent.is_empty()
        || parent == "0"
        || parent == source_id
        || !parent.chars().all(|c| c.is_ascii_digit())
    {
        return None;
    }
    Some((
        stable_scan_id("gog", source_id),
        stable_scan_id("gog", parent),
    ))
}

/// Installed GOG DLC id -> parent game id, from the GOG registry entries.
pub fn gog_dlc_parents() -> HashMap<String, String> {
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

    let mut parents = HashMap::new();
    for (hive, registry_path) in [
        (HKEY_LOCAL_MACHINE, "SOFTWARE\\WOW6432Node\\GOG.com\\Games"),
        (HKEY_LOCAL_MACHINE, "SOFTWARE\\GOG.com\\Games"),
        (HKEY_CURRENT_USER, "SOFTWARE\\GOG.com\\Games"),
    ] {
        let Ok(root) = RegKey::predef(hive).open_subkey(registry_path) else {
            continue;
        };
        for subkey_name in root.enum_keys().flatten() {
            let Ok(game) = root.open_subkey(&subkey_name) else {
                continue;
            };
            let source_id =
                registry_string(&game, &["gameID", "gameid", "id"]).unwrap_or(subkey_name);
            let depends_on = registry_string(&game, &["dependsOn", "dependson"]);
            if let Some((id, parent)) = gog_dependency(&source_id, depends_on.as_deref()) {
                parents.entry(id).or_insert(parent);
            }
        }
    }
    parents
}

// ---------------------------------------------------------------------------
// Epic manifest scan
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct EpicManifest {
    app_name: Option<String>,
    install_location: Option<String>,
    launch_executable: Option<String>,
    #[serde(rename = "bIsApplication")]
    is_application: Option<bool>,
}

pub fn epic_manifest_directory() -> Option<PathBuf> {
    let program_data = std::env::var_os("PROGRAMDATA")?;
    Some(
        PathBuf::from(program_data)
            .join("Epic")
            .join("EpicGamesLauncher")
            .join("Data")
            .join("Manifests"),
    )
}

/// Scans the live Epic manifest directory; `Incomplete` if it cannot be read.
pub fn scan_epic_manifests() -> EpicManifestScan {
    epic_manifest_directory()
        .map(|directory| scan_epic_manifest_directory(&directory))
        .unwrap_or(EpicManifestScan::Incomplete)
}

pub fn scan_epic_manifest_directory(directory: &Path) -> EpicManifestScan {
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(_) => return EpicManifestScan::Incomplete,
    };
    let mut installed = Vec::new();
    for entry in entries {
        let Ok(entry) = entry else {
            return EpicManifestScan::Incomplete;
        };
        let path = entry.path();
        if !path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("item"))
        {
            continue;
        }
        let Ok(text) = fs::read_to_string(path) else {
            return EpicManifestScan::Incomplete;
        };
        let Ok(manifest) = serde_json::from_str::<EpicManifest>(&text) else {
            return EpicManifestScan::Incomplete;
        };
        if manifest.is_application == Some(false) {
            continue;
        }
        let Some(app_name) = manifest
            .app_name
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
        else {
            return EpicManifestScan::Incomplete;
        };
        installed.push(EpicInstalledEntry {
            game_id: stable_scan_id("epic", app_name),
            install_location: manifest.install_location.clone().unwrap_or_default(),
            executable: clean_executable(
                manifest.launch_executable.as_deref(),
                manifest.install_location.as_deref(),
            ),
        });
    }
    EpicManifestScan::Complete(installed)
}

// ---------------------------------------------------------------------------
// Pure state helpers
// ---------------------------------------------------------------------------

fn normalized_install_location(value: &str) -> String {
    let normalized = normalized_link(value);
    if normalized.len() > 3 {
        normalized.trim_end_matches('\\').to_string()
    } else {
        normalized
    }
}

/// Pending Epic uninstalls stored in `State.extra`.
pub fn pending_epic_uninstalls(extra: &Map<String, Value>) -> Vec<EpicPendingUninstall> {
    extra
        .get(PENDING_KEY)
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| serde_json::from_value(item.clone()).ok())
                .collect()
        })
        .unwrap_or_default()
}

fn set_pending_epic_uninstalls(extra: &mut Map<String, Value>, pending: Vec<EpicPendingUninstall>) {
    if pending.is_empty() && !extra.contains_key(PENDING_KEY) {
        return;
    }
    let items = pending
        .into_iter()
        .filter_map(|p| serde_json::to_value(p).ok())
        .collect();
    extra.insert(PENDING_KEY.into(), Value::Array(items));
}

/// Ids the user removed by hand; launcher scans must not re-import them.
pub fn manually_removed_game_ids(extra: &Map<String, Value>) -> Vec<String> {
    extra
        .get(REMOVED_KEY)
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

pub fn suppress_manual_removal(extra: &mut Map<String, Value>, game_id: &str) {
    let mut ids = manually_removed_game_ids(extra);
    if !ids.iter().any(|id| id == game_id) {
        ids.push(game_id.to_string());
    }
    extra.insert(
        REMOVED_KEY.into(),
        Value::Array(ids.into_iter().map(Value::String).collect()),
    );
}

pub fn is_manual_removal_suppressed(game_ids: &[String], game_id: &str) -> bool {
    game_ids.iter().any(|id| id == game_id)
}

pub fn mark_epic_uninstall_pending(extra: &mut Map<String, Value>, pending: EpicPendingUninstall) {
    let mut all = pending_epic_uninstalls(extra);
    if let Some(existing) = all.iter_mut().find(|e| e.game_id == pending.game_id) {
        *existing = pending;
    } else {
        all.push(pending);
    }
    set_pending_epic_uninstalls(extra, all);
}

pub fn restore_epic_pending_after_failed_launch(
    extra: &mut Map<String, Value>,
    game_id: &str,
    previous: Option<EpicPendingUninstall>,
) {
    let mut all = pending_epic_uninstalls(extra);
    all.retain(|p| p.game_id != game_id);
    if let Some(previous) = previous {
        all.push(previous);
    }
    set_pending_epic_uninstalls(extra, all);
}

pub fn reconcile_epic_pending(
    pending: &[EpicPendingUninstall],
    scan: &EpicManifestScan,
) -> EpicReconciliation {
    let EpicManifestScan::Complete(installed) = scan else {
        return EpicReconciliation {
            removed_game_ids: Vec::new(),
            pending: pending.to_vec(),
            reinstalled_game_ids: Vec::new(),
        };
    };
    let mut result = EpicReconciliation {
        removed_game_ids: Vec::new(),
        pending: Vec::new(),
        reinstalled_game_ids: Vec::new(),
    };
    for pending_game in pending {
        match installed.iter().find(|e| e.game_id == pending_game.game_id) {
            None => result.removed_game_ids.push(pending_game.game_id.clone()),
            Some(entry) => {
                let pending_location = normalized_install_location(&pending_game.install_location);
                let installed_location = normalized_install_location(&entry.install_location);
                if !pending_location.is_empty()
                    && !installed_location.is_empty()
                    && pending_location != installed_location
                {
                    result
                        .reinstalled_game_ids
                        .push(pending_game.game_id.clone());
                } else {
                    result.pending.push(pending_game.clone());
                }
            }
        }
    }
    result
}

/// True only when a complete manifest scan shows the pending game is gone
/// (or reinstalled elsewhere is NOT counted: same id present => not removed).
pub fn epic_uninstall_confirmed_removed(
    pending: &EpicPendingUninstall,
    scan: &EpicManifestScan,
) -> bool {
    matches!(
        scan,
        EpicManifestScan::Complete(installed)
            if !installed.iter().any(|entry| entry.game_id == pending.game_id)
    )
}

pub fn apply_epic_reconciliation(
    games: &mut Vec<Game>,
    state: &mut State,
    reconciliation: EpicReconciliation,
) {
    games.retain(|game| !reconciliation.removed_game_ids.contains(&game.id));
    if state
        .last_id
        .as_ref()
        .is_some_and(|id| reconciliation.removed_game_ids.contains(id))
    {
        state.last_id = None;
    }
    set_pending_epic_uninstalls(&mut state.extra, reconciliation.pending);
}

/// Re-links a game whose Epic install moved. Returns true if any link changed.
pub fn update_reinstalled_epic_links(
    games: &mut [Game],
    reinstalled_game_ids: &[String],
    scan: &EpicManifestScan,
) -> bool {
    let EpicManifestScan::Complete(installed) = scan else {
        return false;
    };
    let mut changed = false;
    for game in games {
        if !reinstalled_game_ids.contains(&game.id) {
            continue;
        }
        if let Some(entry) = installed.iter().find(|e| e.game_id == game.id)
            && game.exe != entry.executable
        {
            game.exe = entry.executable.clone();
            changed = true;
        }
    }
    changed
}

/// Pure startup reconcile against an already-taken manifest scan.
pub fn reconcile_with_scan(
    games: &mut Vec<Game>,
    state: &mut State,
    scan: &EpicManifestScan,
) -> Reconciled {
    let pending = pending_epic_uninstalls(&state.extra);
    if pending.is_empty() {
        return Reconciled::default();
    }
    let result = reconcile_epic_pending(&pending, scan);
    let mut library_changed = !result.removed_game_ids.is_empty();
    library_changed |= update_reinstalled_epic_links(games, &result.reinstalled_game_ids, scan);
    let state_changed = result.pending != pending
        || state
            .last_id
            .as_ref()
            .is_some_and(|id| result.removed_game_ids.contains(id));
    apply_epic_reconciliation(games, state, result);
    Reconciled {
        library_changed,
        state_changed,
    }
}

/// Startup reconcile (`reconcile_pending_epic_uninstalls`): scans the live
/// Epic manifests, then drops/re-links pending uninstalls. The caller saves
/// the library and/or state according to the returned flags.
pub fn reconcile_pending_epic_uninstalls(games: &mut Vec<Game>, state: &mut State) -> Reconciled {
    if pending_epic_uninstalls(&state.extra).is_empty() {
        return Reconciled::default();
    }
    reconcile_with_scan(games, state, &scan_epic_manifests())
}

/// The game id followed by its (sorted) GOG DLC child ids.
pub fn game_and_dlc_removal_ids(
    game_id: &str,
    dlc_parents: &HashMap<String, String>,
) -> Vec<String> {
    let mut ids = vec![game_id.to_string()];
    ids.extend(
        dlc_parents
            .iter()
            .filter_map(|(child, parent)| (parent == game_id).then_some(child.clone())),
    );
    ids[1..].sort();
    ids
}

/// Removes the records; clears `last_id` and pending-Epic markers that refer
/// to them. Returns false if no game was removed.
pub fn remove_game_records(games: &mut Vec<Game>, state: &mut State, ids: &[String]) -> bool {
    let before = games.len();
    games.retain(|game| !ids.contains(&game.id));
    if games.len() == before {
        return false;
    }
    if state.last_id.as_ref().is_some_and(|id| ids.contains(id)) {
        state.last_id = None;
    }
    let mut pending = pending_epic_uninstalls(&state.extra);
    let pending_before = pending.len();
    pending.retain(|p| !ids.contains(&p.game_id));
    if pending.len() != pending_before {
        set_pending_epic_uninstalls(&mut state.extra, pending);
    }
    true
}

/// "Remove from G-Spot": never uninstalls. Records the manual removal so scans
/// do not re-import it, then drops the game and its hidden GOG DLC records.
/// `dlc_parents` is normally `gog_dlc_parents()`.
pub fn remove_game(
    games: &mut Vec<Game>,
    state: &mut State,
    game_id: &str,
    dlc_parents: &HashMap<String, String>,
) -> Result<(), String> {
    if !games.iter().any(|game| game.id == game_id) {
        return Err("That game is no longer on the shelf.".into());
    }
    suppress_manual_removal(&mut state.extra, game_id);
    let ids = game_and_dlc_removal_ids(game_id, dlc_parents);
    remove_game_records(games, state, &ids);
    Ok(())
}

// ---------------------------------------------------------------------------
// Plan resolution
// ---------------------------------------------------------------------------

fn split_uninstall_command(raw: &str) -> Option<(PathBuf, Vec<String>)> {
    let text = raw.trim();
    if text.is_empty() {
        return None;
    }
    let mut chars = text.chars().peekable();
    let mut program = String::new();
    if chars.peek() == Some(&'"') {
        chars.next();
        for c in chars.by_ref() {
            if c == '"' {
                break;
            }
            program.push(c);
        }
    } else {
        while let Some(c) = chars.peek() {
            if c.is_whitespace() {
                break;
            }
            program.push(*c);
            chars.next();
        }
    }
    let path = PathBuf::from(program.trim());
    if !has_program_extension(&path) {
        return None;
    }
    let mut arguments = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for c in chars {
        match c {
            '"' => quoted = !quoted,
            c if c.is_whitespace() && !quoted => {
                if !current.is_empty() {
                    arguments.push(std::mem::take(&mut current));
                }
            }
            c => current.push(c),
        }
    }
    if !current.is_empty() {
        arguments.push(current);
    }
    Some((path, arguments))
}

fn inno_quiet_arguments(mut arguments: Vec<String>) -> Vec<String> {
    let has_silent = arguments
        .iter()
        .any(|a| a.eq_ignore_ascii_case("/SILENT") || a.eq_ignore_ascii_case("/VERYSILENT"));
    if !has_silent {
        arguments.push("/VERYSILENT".into());
    }
    for flag in ["/SUPPRESSMSGBOXES", "/NORESTART"] {
        if !arguments.iter().any(|a| a.eq_ignore_ascii_case(flag)) {
            arguments.push(flag.into());
        }
    }
    arguments
}

fn is_inno_uninstaller(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .map(str::to_ascii_lowercase)
        .and_then(|name| name.strip_prefix("unins").map(str::to_string))
        .and_then(|name| name.strip_suffix(".exe").map(str::to_string))
        .is_some_and(|number| !number.is_empty() && number.chars().all(|c| c.is_ascii_digit()))
}

fn gog_plan_from_commands(
    game: &Game,
    quiet: Option<(PathBuf, Vec<String>)>,
    normal: Option<(PathBuf, Vec<String>)>,
) -> Option<UninstallPlan> {
    let (path, arguments, quiet) = if let Some((path, arguments)) = quiet {
        (path, arguments, true)
    } else if let Some((path, arguments)) = normal {
        if is_inno_uninstaller(&path) {
            (path, inno_quiet_arguments(arguments), true)
        } else {
            (path, arguments, false)
        }
    } else {
        return None;
    };
    Some(UninstallPlan {
        game_id: game.id.clone(),
        title: game.title.clone(),
        source: "GOG".into(),
        command: path.to_string_lossy().into_owned(),
        arguments,
        quiet,
        detail: if quiet {
            "Uses GOG's quiet uninstall command or documented Inno Setup flags. Game-defined prompts may still appear; G-Spot leaves the saved-games choice unchanged.".into()
        } else {
            "GOG's regular uninstaller may show prompts. G-Spot leaves the saved-games choice unchanged.".into()
        },
        install_location: None,
    })
}

/// Joins arguments into one ShellExecute parameter string, quoting any that
/// contain whitespace.
pub fn command_line(arguments: &[String]) -> String {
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

fn registry_uninstall_entries() -> Vec<UninstallEntry> {
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

    let mut entries = Vec::new();
    for (hive, registry_path) in [
        (
            HKEY_CURRENT_USER,
            "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
        ),
        (
            HKEY_LOCAL_MACHINE,
            "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
        ),
        (
            HKEY_LOCAL_MACHINE,
            "SOFTWARE\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
        ),
    ] {
        let Ok(root) = RegKey::predef(hive).open_subkey(registry_path) else {
            continue;
        };
        for name in root.enum_keys().flatten() {
            let Ok(key) = root.open_subkey(&name) else {
                continue;
            };
            if key
                .get_value::<u32, _>("SystemComponent")
                .unwrap_or_default()
                == 1
            {
                continue;
            }
            let Some(display_name) = registry_string(&key, &["DisplayName"]) else {
                continue;
            };
            let Some(uninstall_string) = registry_string(&key, &["UninstallString"]) else {
                continue;
            };
            entries.push(UninstallEntry {
                display_name,
                uninstall_string,
                quiet_uninstall_string: registry_string(&key, &["QuietUninstallString"])
                    .unwrap_or_default(),
                install_location: registry_string(&key, &["InstallLocation"]).unwrap_or_default(),
                publisher: registry_string(&key, &["Publisher"]).unwrap_or_default(),
            });
        }
    }
    entries
}

fn path_within(path: &Path, parent: &Path) -> bool {
    let path = normalized_link(&path.to_string_lossy());
    let parent = normalized_link(&parent.to_string_lossy());
    path == parent || path.starts_with(&format!("{parent}\\"))
}

fn uninstall_entry_score(game: &Game, entry: &UninstallEntry) -> u8 {
    let launcher = normalized_name(&entry.display_name);
    if [
        "steam",
        "gog galaxy",
        "epic games launcher",
        "microsoft visual c++",
    ]
    .iter()
    .any(|name| launcher == *name)
    {
        return 0;
    }
    let title_match = normalized_name(&entry.display_name) == normalized_name(&game.title);
    let Some((uninstaller, _)) = split_uninstall_command(&entry.uninstall_string) else {
        return 0;
    };
    let program = Path::new(game.exe.trim());
    let program_match = !game.exe.trim().is_empty()
        && program
            .parent()
            .is_some_and(|directory| path_within(&uninstaller, directory));
    let install_match = !entry.install_location.trim().is_empty()
        && !game.exe.trim().is_empty()
        && program.parent().is_some_and(|directory| {
            let install = Path::new(entry.install_location.trim());
            path_within(program, install)
                || (normalized_link(&directory.to_string_lossy())
                    == normalized_link(entry.install_location.trim())
                    && path_within(&uninstaller, install))
        });
    if title_match && (program_match || install_match) {
        3
    } else if program_match || install_match {
        2
    } else if title_match {
        1
    } else {
        0
    }
}

fn windows_uninstall_plan(game: &Game) -> Option<UninstallPlan> {
    let (entry, (path, arguments)) = registry_uninstall_entries()
        .into_iter()
        .filter_map(|entry| {
            split_uninstall_command(&entry.uninstall_string)
                .filter(|(path, _)| path.is_file())
                .map(|command| (entry, command))
        })
        .max_by_key(|(entry, _)| uninstall_entry_score(game, entry))
        .filter(|(entry, _)| uninstall_entry_score(game, entry) > 0)?;
    let quiet =
        split_uninstall_command(&entry.quiet_uninstall_string).filter(|(path, _)| path.is_file());
    let (path, arguments, quiet) = quiet
        .map(|(path, arguments)| (path, arguments, true))
        .unwrap_or((path, arguments, false));
    Some(UninstallPlan {
        game_id: game.id.clone(),
        title: game.title.clone(),
        source: if entry.publisher.trim().is_empty() {
            "Windows".into()
        } else {
            entry.publisher.clone()
        },
        command: path.to_string_lossy().into_owned(),
        arguments,
        quiet,
        detail: if quiet {
            "Runs without prompts using the program's quiet uninstall settings.".into()
        } else {
            "The program's own uninstaller will open. Follow its prompts.".into()
        },
        install_location: None,
    })
}

fn gog_uninstall_plan(game: &Game) -> Option<UninstallPlan> {
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

    let source_id = numeric_id("gog-", &game.id)?;
    for (hive, registry_path) in [
        (HKEY_LOCAL_MACHINE, "SOFTWARE\\GOG.com\\Games"),
        (HKEY_LOCAL_MACHINE, "SOFTWARE\\WOW6432Node\\GOG.com\\Games"),
        (HKEY_CURRENT_USER, "SOFTWARE\\GOG.com\\Games"),
    ] {
        let Ok(root) = RegKey::predef(hive).open_subkey(registry_path) else {
            continue;
        };
        let Ok(key) = root.open_subkey(source_id) else {
            continue;
        };
        let Some(command) =
            registry_string(&key, &["uninstallCommand", "uninstallcommand", "uninstall"])
        else {
            continue;
        };
        let quiet_command =
            registry_string(&key, &["quietUninstallString", "QuietUninstallString"]);
        let quiet = quiet_command
            .as_deref()
            .and_then(split_uninstall_command)
            .filter(|(path, _)| path.is_file());
        let normal = split_uninstall_command(&command).filter(|(path, _)| path.is_file());
        if let Some(plan) = gog_plan_from_commands(game, quiet, normal) {
            return Some(plan);
        }
    }
    None
}

fn steam_uninstall_plan(game: &Game) -> Option<UninstallPlan> {
    let app_id = numeric_id("steam-", &game.id)?;
    let steam = steam_roots()
        .iter()
        .map(|root| root.join("steam.exe"))
        .find(|path| path.is_file())?;
    Some(UninstallPlan {
        game_id: game.id.clone(),
        title: game.title.clone(),
        source: "Steam".into(),
        command: steam.to_string_lossy().into_owned(),
        arguments: vec![format!("steam://uninstall/{app_id}")],
        quiet: false,
        detail: "Steam will open its uninstall confirmation.".into(),
        install_location: None,
    })
}

fn epic_uninstall_plan(game: &Game) -> Option<UninstallPlan> {
    let manifests = epic_manifest_directory()?;
    let entries = fs::read_dir(manifests).ok()?;
    for entry in entries.flatten() {
        let Ok(text) = fs::read_to_string(entry.path()) else {
            continue;
        };
        let Ok(manifest) = serde_json::from_str::<EpicManifest>(&text) else {
            continue;
        };
        let Some(app_name) = manifest.app_name.as_deref() else {
            continue;
        };
        if stable_scan_id("epic", app_name) != game.id {
            continue;
        }
        let root = PathBuf::from(manifest.install_location.as_deref()?.trim());
        let uninstaller = root.join("Uninstaller").join("Uninstaller.exe");
        if is_executable_file(&uninstaller) {
            return Some(UninstallPlan {
                game_id: game.id.clone(),
                title: game.title.clone(),
                source: "Epic Games".into(),
                command: uninstaller.to_string_lossy().into_owned(),
                arguments: Vec::new(),
                quiet: false,
                detail: "Epic's uninstaller will open. Follow its prompts.".into(),
                install_location: Some(root.to_string_lossy().into_owned()),
            });
        }
    }
    None
}

/// Resolves a real uninstaller: GOG registry, Steam, Epic manifest, then a
/// matching Windows uninstall registry entry. Blocking.
pub fn plan(game: &Game) -> Result<UninstallPlan, String> {
    gog_uninstall_plan(game)
        .or_else(|| steam_uninstall_plan(game))
        .or_else(|| epic_uninstall_plan(game))
        .or_else(|| windows_uninstall_plan(game))
        .ok_or_else(|| {
            "No uninstaller was found for this game. Manually linked shortcuts cannot be uninstalled here."
                .into()
        })
}

// ---------------------------------------------------------------------------
// Execution
// ---------------------------------------------------------------------------

fn steam_library_installed(app_id: &str) -> bool {
    let manifest = format!("appmanifest_{app_id}.acf");
    steam_roots().iter().any(|root| {
        fs::read_dir(root.join("steamapps"))
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .any(|entry| entry.file_name().to_string_lossy() == manifest)
    })
}

/// True while the game's Steam manifest or linked executable still exists.
pub fn game_still_installed(game: &Game) -> bool {
    if let Some(app_id) = steam_app_id(&game.exe) {
        return steam_library_installed(&app_id);
    }
    let exe = game.exe.trim();
    if exe.is_empty() {
        return false;
    }
    is_executable_file(Path::new(exe))
}

fn shell_run(
    file: impl AsRef<std::ffi::OsStr>,
    parameters: Option<&str>,
    track: bool,
) -> Result<Option<isize>, String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::PCWSTR;

    let wide = |value: &std::ffi::OsStr| value.encode_wide().chain(Some(0)).collect::<Vec<u16>>();
    let file = wide(file.as_ref());
    let parameters = parameters.map(|value| wide(std::ffi::OsStr::new(value)));
    let verb = wide(std::ffi::OsStr::new("open"));

    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: if track { SEE_MASK_NOCLOSEPROCESS } else { 0 },
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: parameters
            .as_ref()
            .map(|value| PCWSTR(value.as_ptr()))
            .unwrap_or(PCWSTR::null()),
        lpDirectory: PCWSTR::null(),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };

    unsafe {
        ShellExecuteExW(&mut info).map_err(|error| format!("Couldn't start it. {error}"))?;
    }
    if !track {
        return Ok(None);
    }
    let raw = info.hProcess.0 as isize;
    if raw == 0 { Ok(None) } else { Ok(Some(raw)) }
}

fn wait_for_process_code(raw: isize) -> u32 {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject};

    unsafe {
        let handle = HANDLE(raw as *mut core::ffi::c_void);
        let _ = WaitForSingleObject(handle, INFINITE);
        let mut code = 0;
        let _ = GetExitCodeProcess(handle, &mut code);
        let _ = CloseHandle(handle);
        code
    }
}

/// Epic only: records the pending marker in `extra` (caller must save state)
/// before the uninstaller starts, so a crash mid-uninstall can be reconciled
/// on next launch. Returns `Ok(None)` for every other source.
pub fn begin(
    plan: &UninstallPlan,
    extra: &mut Map<String, Value>,
) -> Result<Option<PendingGuard>, String> {
    if !plan.is_epic() {
        return Ok(None);
    }
    let pending = EpicPendingUninstall {
        game_id: plan.game_id.clone(),
        install_location: plan
            .install_location
            .clone()
            .filter(|location| !location.trim().is_empty())
            .ok_or_else(|| "The Epic installation location could not be verified.".to_string())?,
    };
    let previous = pending_epic_uninstalls(extra)
        .into_iter()
        .find(|existing| existing.game_id == pending.game_id);
    mark_epic_uninstall_pending(extra, pending.clone());
    Ok(Some(PendingGuard { pending, previous }))
}

/// Undoes `begin` after `RunError::Launch` (caller must save state).
pub fn rollback(extra: &mut Map<String, Value>, guard: PendingGuard) {
    restore_epic_pending_after_failed_launch(extra, &guard.pending.game_id, guard.previous);
}

/// Starts the uninstaller. Non-Steam uninstallers return a process handle
/// that `wait_and_verify` waits on; Steam is fire-and-forget (`None`).
fn launch(plan: &UninstallPlan) -> Result<Option<isize>, RunError> {
    let parameters = command_line(&plan.arguments);
    shell_run(
        PathBuf::from(&plan.command),
        Some(&parameters),
        !plan.is_steam(),
    )
    .map_err(RunError::Launch)
}

fn wait_and_verify(
    plan: &UninstallPlan,
    game: &Game,
    handle: Option<isize>,
    is_epic: bool,
) -> Result<(), RunError> {
    let completed = if let Some(raw) = handle {
        wait_for_process_code(raw) == 0 && (is_epic || !game_still_installed(game))
    } else {
        // Steam confirms in its own UI; poll for the manifest to disappear.
        let mut gone = false;
        for _ in 0..STEAM_POLL_TRIES {
            if !game_still_installed(game) {
                gone = true;
                break;
            }
            thread::sleep(STEAM_POLL_INTERVAL);
        }
        gone || !game_still_installed(game)
    };
    if completed {
        return Ok(());
    }
    Err(RunError::Failed(if plan.quiet {
        "The game still appears installed, so it was kept on your shelf. The silent uninstall did not finish."
            .into()
    } else {
        "The game is still installed, so it was kept on your shelf. Confirm the uninstaller if it is still open."
            .into()
    }))
}

/// Launches the uninstaller, waits for it (polls for Steam) and checks the
/// game is really gone. Blocking: call from a background thread. For Epic,
/// `pending` (from `begin`) skips the executable-gone check, because Epic's
/// uninstaller is verified by the manifest scan in `complete` instead.
pub fn run(
    plan: &UninstallPlan,
    game: &Game,
    pending: Option<&PendingGuard>,
) -> Result<(), RunError> {
    let handle = launch(plan)?;
    wait_and_verify(plan, game, handle, pending.is_some())
}

/// Finishes a successful uninstall on the in-memory shelf. Returns the
/// user-facing message; the caller saves library and state.
///
/// * Epic: scans manifests, reconciles pending uninstalls (removing the game
///   if confirmed gone) and errors if Epic still reports the game.
/// * Everything else: removes the game and its hidden GOG DLC records.
pub fn complete(
    plan: &UninstallPlan,
    games: &mut Vec<Game>,
    state: &mut State,
    pending: Option<&PendingGuard>,
    dlc_parents: &HashMap<String, String>,
) -> Result<String, String> {
    let message = format!(
        "{} was uninstalled and removed from your shelf.",
        plan.title
    );
    if let Some(guard) = pending {
        let scan = scan_epic_manifests();
        let confirmed = epic_uninstall_confirmed_removed(&guard.pending, &scan);
        reconcile_with_scan(games, state, &scan);
        if !confirmed {
            return Err(
                "Epic still reports this game, or its install status could not be verified. It was kept on your shelf."
                    .into(),
            );
        }
        return Ok(message);
    }
    let ids = game_and_dlc_removal_ids(&plan.game_id, dlc_parents);
    if !remove_game_records(games, state, &ids) {
        return Err("That game is no longer on the shelf.".into());
    }
    Ok(message)
}

// ---------------------------------------------------------------------------
// Tests (ported from src-tauri/src/lib.rs)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn game(exe: &str) -> Game {
        Game {
            id: "ridge".into(),
            title: "Ridge".into(),
            developer: "Sample".into(),
            blurb: "A road.".into(),
            exe: exe.into(),
            accent: "#E25B45".into(),
            extra: Map::new(),
        }
    }

    fn game_with_id(id: &str, exe: &str) -> Game {
        let mut g = game(exe);
        g.id = id.into();
        g
    }

    fn pending_epic(game_id: &str, install_location: &str) -> EpicPendingUninstall {
        EpicPendingUninstall {
            game_id: game_id.into(),
            install_location: install_location.into(),
        }
    }

    fn installed_epic(game_id: &str, install_location: &str) -> EpicInstalledEntry {
        EpicInstalledEntry {
            game_id: game_id.into(),
            install_location: install_location.into(),
            executable: String::new(),
        }
    }

    fn ids(games: &[Game]) -> Vec<&str> {
        games.iter().map(|g| g.id.as_str()).collect()
    }

    #[test]
    fn epic_pending_defaults_for_old_state_files() {
        let state: State = serde_json::from_str(r#"{"theme":"night"}"#).unwrap();
        assert!(pending_epic_uninstalls(&state.extra).is_empty());
    }

    #[test]
    fn epic_pending_records_round_trip_with_install_location() {
        let mut state = State::default();
        mark_epic_uninstall_pending(
            &mut state.extra,
            pending_epic("epic-orbit", r"C:\Games\Orbit"),
        );

        let serialized = serde_json::to_string(&state).unwrap();
        assert!(serialized.contains("\"gameId\":\"epic-orbit\""));
        assert!(serialized.contains("installLocation"));
        let decoded: State = serde_json::from_str(&serialized).unwrap();
        assert_eq!(
            pending_epic_uninstalls(&decoded.extra),
            vec![pending_epic("epic-orbit", r"C:\Games\Orbit")]
        );
    }

    #[test]
    fn epic_pending_reconciliation_removes_only_confirmed_absence() {
        let pending = vec![
            pending_epic("epic-orbit", r"C:\Games\Orbit"),
            pending_epic("epic-ridge", r"D:\Games\Ridge"),
        ];
        let scan =
            EpicManifestScan::Complete(vec![installed_epic("epic-ridge", r"D:\Games\Ridge")]);

        let result = reconcile_epic_pending(&pending, &scan);

        assert_eq!(result.removed_game_ids, vec!["epic-orbit"]);
        assert!(result.reinstalled_game_ids.is_empty());
        assert_eq!(
            result.pending,
            vec![pending_epic("epic-ridge", r"D:\Games\Ridge")]
        );
    }

    #[test]
    fn epic_pending_reconciliation_keeps_same_install_location() {
        let pending = vec![pending_epic("epic-orbit", r"C:\Games\Orbit\")];
        let scan =
            EpicManifestScan::Complete(vec![installed_epic("epic-orbit", r"c:\games\orbit")]);

        let result = reconcile_epic_pending(&pending, &scan);

        assert!(result.removed_game_ids.is_empty());
        assert!(result.reinstalled_game_ids.is_empty());
        assert_eq!(result.pending, pending);
    }

    #[test]
    fn epic_pending_reconciliation_keeps_incomplete_scan() {
        let pending = vec![pending_epic("epic-orbit", r"C:\Games\Orbit")];

        let result = reconcile_epic_pending(&pending, &EpicManifestScan::Incomplete);

        assert!(result.removed_game_ids.is_empty());
        assert!(result.reinstalled_game_ids.is_empty());
        assert_eq!(result.pending, pending);
    }

    #[test]
    fn epic_pending_reconciliation_detects_reinstall_at_another_location() {
        let pending = vec![pending_epic("epic-orbit", r"C:\Games\Orbit")];
        let scan =
            EpicManifestScan::Complete(vec![installed_epic("epic-orbit", r"E:\Games\Orbit")]);

        let result = reconcile_epic_pending(&pending, &scan);

        assert!(result.removed_game_ids.is_empty());
        assert_eq!(result.reinstalled_game_ids, vec!["epic-orbit"]);
        assert!(result.pending.is_empty());
    }

    #[test]
    fn relocated_epic_reinstall_updates_the_saved_executable_link() {
        let mut games = vec![game_with_id("epic-orbit", r"C:\Old\Orbit.exe")];
        let mut installed = installed_epic("epic-orbit", r"D:\New\Orbit");
        installed.executable = r"D:\New\Orbit\Orbit.exe".into();
        let scan = EpicManifestScan::Complete(vec![installed]);

        let changed = update_reinstalled_epic_links(&mut games, &["epic-orbit".into()], &scan);

        assert!(changed);
        assert_eq!(games[0].exe, r"D:\New\Orbit\Orbit.exe");
    }

    #[test]
    fn reconcile_with_scan_relinks_reinstall_and_reports_changes() {
        let mut games = vec![game_with_id("epic-orbit", r"C:\Old\Orbit.exe")];
        let mut state = State::default();
        mark_epic_uninstall_pending(&mut state.extra, pending_epic("epic-orbit", r"C:\Old"));
        let mut installed = installed_epic("epic-orbit", r"D:\New");
        installed.executable = r"D:\New\Orbit.exe".into();

        let changed = reconcile_with_scan(
            &mut games,
            &mut state,
            &EpicManifestScan::Complete(vec![installed]),
        );

        assert_eq!(
            changed,
            Reconciled {
                library_changed: true,
                state_changed: true
            }
        );
        assert_eq!(games[0].exe, r"D:\New\Orbit.exe");
        assert!(pending_epic_uninstalls(&state.extra).is_empty());
    }

    #[test]
    fn reconcile_with_empty_pending_changes_nothing() {
        let mut games = vec![game_with_id("epic-orbit", "x.exe")];
        let mut state = State::default();
        let changed =
            reconcile_with_scan(&mut games, &mut state, &EpicManifestScan::Complete(vec![]));
        assert_eq!(changed, Reconciled::default());
        assert_eq!(games.len(), 1);
    }

    #[test]
    fn epic_uninstall_success_requires_a_complete_manifest_scan_confirming_absence() {
        let pending = pending_epic("epic-orbit", r"C:\Games\Orbit");

        assert!(epic_uninstall_confirmed_removed(
            &pending,
            &EpicManifestScan::Complete(Vec::new())
        ));
        assert!(!epic_uninstall_confirmed_removed(
            &pending,
            &EpicManifestScan::Incomplete
        ));
        assert!(!epic_uninstall_confirmed_removed(
            &pending,
            &EpicManifestScan::Complete(vec![installed_epic("epic-orbit", r"C:\Games\Orbit")])
        ));
        assert!(!epic_uninstall_confirmed_removed(
            &pending,
            &EpicManifestScan::Complete(vec![installed_epic("epic-orbit", r"D:\Games\Orbit")])
        ));
    }

    fn epic_manifest_test_directory() -> PathBuf {
        let directory = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!(
                "g-spot-epic-manifest-test-{}-{:?}",
                uuid_like_id(),
                thread::current().id()
            ));
        fs::create_dir_all(&directory).unwrap();
        directory
    }

    #[test]
    fn epic_manifest_scan_reads_game_ids_and_install_locations() {
        let directory = epic_manifest_test_directory();
        fs::write(
            directory.join("orbit.item"),
            r#"{"AppName":"Orbit","InstallLocation":"C:\\Games\\Orbit"}"#,
        )
        .unwrap();

        let scan = scan_epic_manifest_directory(&directory);

        let _ = fs::remove_dir_all(directory);
        assert_eq!(
            scan,
            EpicManifestScan::Complete(vec![installed_epic("epic-orbit", r"C:\Games\Orbit")])
        );
    }

    #[test]
    fn epic_manifest_scan_is_incomplete_when_a_manifest_cannot_be_parsed() {
        let directory = epic_manifest_test_directory();
        fs::write(directory.join("broken.item"), "{ not valid JSON").unwrap();

        let scan = scan_epic_manifest_directory(&directory);

        let _ = fs::remove_dir_all(directory);
        assert_eq!(scan, EpicManifestScan::Incomplete);
    }

    #[test]
    fn epic_manifest_scan_is_incomplete_when_the_directory_is_missing() {
        let directory = epic_manifest_test_directory().join("missing");
        let scan = scan_epic_manifest_directory(&directory);
        let _ = fs::remove_dir_all(directory.parent().unwrap());
        assert_eq!(scan, EpicManifestScan::Incomplete);
    }

    #[test]
    fn marking_epic_uninstall_pending_replaces_the_original_location() {
        let mut state = State::default();
        mark_epic_uninstall_pending(
            &mut state.extra,
            pending_epic("epic-orbit", r"C:\Games\Orbit"),
        );
        mark_epic_uninstall_pending(
            &mut state.extra,
            pending_epic("epic-orbit", r"D:\Games\Orbit"),
        );

        assert_eq!(
            pending_epic_uninstalls(&state.extra),
            vec![pending_epic("epic-orbit", r"D:\Games\Orbit")]
        );
    }

    #[test]
    fn failed_epic_retry_restores_the_preexisting_pending_record() {
        let original = pending_epic("epic-orbit", r"C:\Games\Orbit");
        let mut state = State::default();
        mark_epic_uninstall_pending(&mut state.extra, original.clone());
        let previous = pending_epic_uninstalls(&state.extra).first().cloned();
        mark_epic_uninstall_pending(
            &mut state.extra,
            pending_epic("epic-orbit", r"D:\Games\Orbit"),
        );

        restore_epic_pending_after_failed_launch(&mut state.extra, "epic-orbit", previous);

        assert_eq!(pending_epic_uninstalls(&state.extra), vec![original]);
    }

    #[test]
    fn begin_and_rollback_round_trip_for_epic_only() {
        let mut plan = UninstallPlan {
            game_id: "epic-orbit".into(),
            title: "Orbit".into(),
            source: "Epic Games".into(),
            command: "x".into(),
            arguments: vec![],
            quiet: false,
            detail: String::new(),
            install_location: Some(r"D:\Games\Orbit".into()),
        };
        let mut extra = Map::new();
        mark_epic_uninstall_pending(&mut extra, pending_epic("epic-orbit", r"C:\Games\Orbit"));

        let guard = begin(&plan, &mut extra).unwrap().unwrap();
        assert_eq!(
            pending_epic_uninstalls(&extra),
            vec![pending_epic("epic-orbit", r"D:\Games\Orbit")]
        );
        rollback(&mut extra, guard);
        assert_eq!(
            pending_epic_uninstalls(&extra),
            vec![pending_epic("epic-orbit", r"C:\Games\Orbit")]
        );

        plan.install_location = None;
        assert_eq!(
            begin(&plan, &mut extra).unwrap_err(),
            "The Epic installation location could not be verified."
        );
        plan.source = "GOG".into();
        assert!(begin(&plan, &mut extra).unwrap().is_none());
    }

    #[test]
    fn applying_epic_reconciliation_removes_only_confirmed_games_and_updates_state() {
        let mut games = vec![
            game_with_id("epic-orbit", r"C:\Games\Orbit\Orbit.exe"),
            game_with_id("epic-ridge", r"D:\Games\Ridge\Ridge.exe"),
        ];
        let mut state = State::default();
        state.last_id = Some("epic-orbit".into());
        mark_epic_uninstall_pending(
            &mut state.extra,
            pending_epic("epic-orbit", r"C:\Games\Orbit"),
        );
        mark_epic_uninstall_pending(
            &mut state.extra,
            pending_epic("epic-ridge", r"D:\Games\Ridge"),
        );
        let result = EpicReconciliation {
            removed_game_ids: vec!["epic-orbit".into()],
            pending: vec![pending_epic("epic-ridge", r"D:\Games\Ridge")],
            reinstalled_game_ids: Vec::new(),
        };

        apply_epic_reconciliation(&mut games, &mut state, result);

        assert_eq!(ids(&games), vec!["epic-ridge"]);
        assert_eq!(
            pending_epic_uninstalls(&state.extra),
            vec![pending_epic("epic-ridge", r"D:\Games\Ridge")]
        );
        assert_eq!(state.last_id, None);
    }

    #[test]
    fn manual_remove_ids_include_hidden_gog_dlc_children() {
        let dlc_parents = HashMap::from([
            ("gog-101".to_string(), "gog-100".to_string()),
            ("gog-102".to_string(), "gog-100".to_string()),
            ("gog-201".to_string(), "gog-200".to_string()),
        ]);

        assert_eq!(
            game_and_dlc_removal_ids("gog-100", &dlc_parents),
            vec!["gog-100", "gog-101", "gog-102"]
        );
    }

    #[test]
    fn manual_remove_records_clears_pending_and_last_selection_without_touching_other_games() {
        let mut games = vec![
            game_with_id("epic-orbit", r"C:\Games\Orbit\Orbit.exe"),
            game_with_id("epic-ridge", r"D:\Games\Ridge\Ridge.exe"),
        ];
        let mut state = State::default();
        state.last_id = Some("epic-orbit".into());
        mark_epic_uninstall_pending(
            &mut state.extra,
            pending_epic("epic-orbit", r"C:\Games\Orbit"),
        );

        let removed = remove_game_records(&mut games, &mut state, &["epic-orbit".into()]);

        assert!(removed);
        assert_eq!(ids(&games), vec!["epic-ridge"]);
        assert!(pending_epic_uninstalls(&state.extra).is_empty());
        assert_eq!(state.last_id, None);
    }

    #[test]
    fn manual_removal_suppresses_a_detected_game_from_future_launcher_scans() {
        let mut state = State::default();

        suppress_manual_removal(&mut state.extra, "epic-orbit");
        suppress_manual_removal(&mut state.extra, "epic-orbit");

        let removed = manually_removed_game_ids(&state.extra);
        assert_eq!(removed, vec!["epic-orbit"]);
        assert!(is_manual_removal_suppressed(&removed, "epic-orbit"));
        assert!(!is_manual_removal_suppressed(&removed, "steam-123"));
    }

    #[test]
    fn remove_game_suppresses_and_removes_dlc_but_errors_when_missing() {
        let mut games = vec![
            game_with_id("gog-100", "a.exe"),
            game_with_id("gog-101", "b.exe"),
            game_with_id("gog-200", "c.exe"),
        ];
        let mut state = State::default();
        state
            .extra
            .insert("language".into(), Value::String("vi".into()));
        let parents = HashMap::from([("gog-101".to_string(), "gog-100".to_string())]);

        remove_game(&mut games, &mut state, "gog-100", &parents).unwrap();

        assert_eq!(ids(&games), vec!["gog-200"]);
        assert_eq!(manually_removed_game_ids(&state.extra), vec!["gog-100"]);
        assert_eq!(state.extra["language"], "vi");
        assert_eq!(
            remove_game(&mut games, &mut state, "gog-100", &parents).unwrap_err(),
            "That game is no longer on the shelf."
        );
    }

    #[test]
    fn complete_removes_game_and_dlc_for_non_epic_uninstalls() {
        let plan = UninstallPlan {
            game_id: "gog-100".into(),
            title: "Orbit".into(),
            source: "GOG".into(),
            command: String::new(),
            arguments: vec![],
            quiet: true,
            detail: String::new(),
            install_location: None,
        };
        let mut games = vec![
            game_with_id("gog-100", "a.exe"),
            game_with_id("gog-101", "b.exe"),
            game_with_id("gog-200", "c.exe"),
        ];
        let mut state = State::default();
        let parents = HashMap::from([("gog-101".to_string(), "gog-100".to_string())]);

        let message = complete(&plan, &mut games, &mut state, None, &parents).unwrap();

        assert_eq!(
            message,
            "Orbit was uninstalled and removed from your shelf."
        );
        assert_eq!(ids(&games), vec!["gog-200"]);
        // A real uninstall is not a manual removal.
        assert!(manually_removed_game_ids(&state.extra).is_empty());
    }

    #[test]
    fn uninstall_commands_split_without_a_shell() {
        let (path, arguments) = split_uninstall_command(
            r#""C:\Games\Orbit\unins000.exe" /VERYSILENT /DIR="C:\Games\Orbit""#,
        )
        .unwrap();
        assert_eq!(path.file_name().unwrap(), "unins000.exe");
        assert_eq!(arguments, vec!["/VERYSILENT", "/DIR=C:\\Games\\Orbit"]);
        assert_eq!(
            command_line(&["steam://uninstall/620".to_string()]),
            "steam://uninstall/620"
        );
        assert_eq!(
            command_line(&["/DIR=C:\\Program Files\\Orbit".to_string()]),
            "\"/DIR=C:\\Program Files\\Orbit\""
        );
    }

    #[test]
    fn quiet_uninstall_arguments_do_not_duplicate_flags() {
        assert_eq!(
            inno_quiet_arguments(Vec::new()),
            vec!["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"]
        );
        assert_eq!(
            inno_quiet_arguments(vec!["/SILENT".into(), "/NORESTART".into()]),
            vec!["/SILENT", "/NORESTART", "/SUPPRESSMSGBOXES"]
        );
        assert_eq!(
            inno_quiet_arguments(vec!["/VERYSILENT".into(), "/suppressmsgboxes".into()]),
            vec!["/VERYSILENT", "/suppressmsgboxes", "/NORESTART"]
        );
    }

    #[test]
    fn gog_normal_uninstall_command_stays_interactive() {
        let game = game("C:\\Games\\Orbit\\Orbit.exe");
        let plan = gog_plan_from_commands(
            &game,
            None,
            Some((
                PathBuf::from(r"C:\Games\Orbit\remove.exe"),
                vec!["--remove".into()],
            )),
        )
        .unwrap();

        assert!(!plan.quiet);
        assert_eq!(plan.arguments, vec!["--remove"]);
    }

    #[test]
    fn gog_explicit_quiet_command_is_preferred_without_rewriting_arguments() {
        let game = game("C:\\Games\\Orbit\\Orbit.exe");
        let plan = gog_plan_from_commands(
            &game,
            Some((
                PathBuf::from(r"C:\Games\Orbit\custom-uninstaller.exe"),
                vec!["--quiet".into()],
            )),
            Some((PathBuf::from(r"C:\Games\Orbit\unins000.exe"), Vec::new())),
        )
        .unwrap();

        assert!(plan.quiet);
        assert_eq!(plan.command, r"C:\Games\Orbit\custom-uninstaller.exe");
        assert_eq!(plan.arguments, vec!["--quiet"]);
    }

    #[test]
    fn gog_inno_uninstaller_gets_only_supported_silent_arguments_once() {
        let game = game("C:\\Games\\Orbit\\Orbit.exe");
        let plan = gog_plan_from_commands(
            &game,
            None,
            Some((
                PathBuf::from(r"C:\Games\Orbit\unins000.exe"),
                vec!["/VERYSILENT".into(), "/suppressmsgboxes".into()],
            )),
        )
        .unwrap();

        assert!(plan.quiet);
        assert_eq!(
            plan.arguments,
            vec!["/VERYSILENT", "/suppressmsgboxes", "/NORESTART"]
        );
        assert!(!plan.arguments.iter().any(|argument| {
            argument.to_ascii_uppercase().contains("TASKS")
                || argument.to_ascii_uppercase().contains("SAVED")
                || argument.to_ascii_uppercase().contains("SAVEGAMES")
        }));
    }

    #[test]
    fn gog_inno_uninstaller_name_is_case_insensitive() {
        let game = game("C:\\Games\\Orbit\\Orbit.exe");
        let plan = gog_plan_from_commands(
            &game,
            None,
            Some((PathBuf::from(r"C:\Games\Orbit\Unins000.EXE"), Vec::new())),
        )
        .unwrap();

        assert!(plan.quiet);
        assert_eq!(
            plan.arguments,
            vec!["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"]
        );
    }

    #[test]
    fn uninstall_sources_are_read_from_stable_ids() {
        assert_eq!(numeric_id("gog-", "gog-1237807960"), Some("1237807960"));
        assert_eq!(numeric_id("steam-", "steam-620"), Some("620"));
        assert_eq!(numeric_id("steam-", "gog-620"), None);
        assert_eq!(numeric_id("gog-", "gog-abc"), None);
    }

    #[test]
    fn steam_app_ids_are_read_from_launch_links() {
        assert_eq!(
            steam_app_id("steam://rungameid/620").as_deref(),
            Some("620")
        );
        assert_eq!(
            steam_app_id("STEAM://RUNGAMEID/2358720").as_deref(),
            Some("2358720")
        );
        assert_eq!(
            steam_app_id("steam://rungameid/620?foo"),
            Some("620".into())
        );
        assert_eq!(steam_app_id("steam://store/620"), None);
        assert_eq!(steam_app_id("C:\\Games\\Ridge\\Ridge.exe"), None);
    }

    #[test]
    fn uninstall_entries_must_match_the_game() {
        let mut linked = game("C:\\Games\\Orbit\\Orbit.exe");
        linked.title = "Orbit".into();
        let matching = UninstallEntry {
            display_name: "Orbit".into(),
            uninstall_string: "\"C:\\Games\\Orbit\\unins000.exe\"".into(),
            quiet_uninstall_string: "\"C:\\Games\\Orbit\\unins000.exe\" /SILENT".into(),
            install_location: "C:\\Games\\Orbit".into(),
            publisher: "Orbit Studio".into(),
        };
        let unrelated = UninstallEntry {
            display_name: "Some Other Program".into(),
            uninstall_string: "\"C:\\Games\\Other\\unins000.exe\"".into(),
            quiet_uninstall_string: String::new(),
            install_location: "C:\\Games\\Other".into(),
            publisher: "Other Studio".into(),
        };
        let launcher = UninstallEntry {
            display_name: "Steam".into(),
            uninstall_string: "\"C:\\Program Files (x86)\\Steam\\uninstall.exe\"".into(),
            quiet_uninstall_string: String::new(),
            install_location: String::new(),
            publisher: "Valve Corporation".into(),
        };
        assert_eq!(uninstall_entry_score(&linked, &matching), 3);
        assert_eq!(uninstall_entry_score(&linked, &unrelated), 0);
        assert_eq!(uninstall_entry_score(&linked, &launcher), 0);
    }

    #[test]
    fn gog_dlc_needs_a_real_parent() {
        assert!(gog_dependency("1", Some("2")).is_some());
        assert!(gog_dependency("1", Some("1")).is_none());
        assert!(gog_dependency("1", Some("0")).is_none());
        assert!(gog_dependency("1", None).is_none());
    }
}
