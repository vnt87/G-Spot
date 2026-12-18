use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow, WindowEvent};
#[cfg(windows)]
use windows::Win32::System::Power::{EXECUTION_STATE, SetThreadExecutionState};

mod browse;
mod discovery;
mod downloads;
mod home_button;
mod platform;
mod savesync;
mod padmouse;
mod tray;
mod update;

static SHELF_LOCK: Mutex<()> = Mutex::new(());
static ART_REVISIONS: Mutex<Option<HashMap<String, u64>>> = Mutex::new(None);

const LIBRARY_VERSION: u32 = 2;
const ART_WIDTH: u32 = 600;
const ART_HEIGHT: u32 = 900;
const MAX_ART_BYTES: usize = 12 * 1024 * 1024;
const USER_AGENT: &str = "G-Spot/0.1";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Game {
    id: String,
    title: String,
    developer: String,
    blurb: String,
    exe: String,
    accent: String,
    #[serde(default)]
    artwork: Option<String>,
    #[serde(default)]
    artwork_credit: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct LibraryFile {
    version: u32,
    games: Vec<Game>,
}

#[derive(Debug, Serialize, Deserialize)]
struct StateFile {
    #[serde(default)]
    last_id: Option<String>,
    #[serde(default = "default_theme")]
    theme: String,
    #[serde(default)]
    steamgriddb_key: Option<String>,
    #[serde(default)]
    hide_cover_labels: bool,
    #[serde(default)]
    keep_display_awake: bool,
    #[serde(default)]
    always_animate: bool,
    #[serde(default = "default_controller_scheme")]
    controller_scheme: String,
    #[serde(default = "default_language")]
    language: String,
    #[serde(default)]
    pending_epic_uninstalls: Vec<EpicPendingUninstall>,
    #[serde(default)]
    manually_removed_game_ids: Vec<String>,
    #[serde(default)]
    ignored_programs: Vec<IgnoredProgram>,
    /// Whether G-spot takes over the Home button (see `home_button`).
    #[serde(default)]
    home_takeover: bool,
    /// Xbox Game Bar's Home-button value before the takeover: `-1` when the
    /// value was absent, otherwise the DWORD. Shared with the GPUI edition.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    gamebar_home_original: Option<i64>,
    /// Check GitHub Releases for a newer G-Spot shortly after launch (opt-in).
    #[serde(default)]
    update_check_on_launch: bool,
    /// While the launcher is minimized, the controller drives the mouse and
    /// Alt+Tab (see `padmouse`). Off by default.
    #[serde(default)]
    pad_mouse: bool,
    /// Discovery's first-time setup was completed. Shared with the GPUI edition.
    #[serde(default)]
    discovery_setup_done: bool,
    /// Genres Discovery is narrowed to; empty means all. Shared with GPUI.
    #[serde(default)]
    discovery_genres: Vec<String>,
    /// Discovery lists only games whose store shows controller support. On
    /// unless turned off; a missing key means on. Shared with GPUI.
    #[serde(default = "discovery_controller_only_default")]
    discovery_controller_only: bool,
}

fn discovery_controller_only_default() -> bool {
    true
}

/// A program the user hid from the custom-games scan. Shared with the GPUI
/// edition through `state.json`, so the field names must not change.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
struct IgnoredProgram {
    id: String,
    title: String,
    exe: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct EpicPendingUninstall {
    game_id: String,
    install_location: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct EpicInstalledEntry {
    game_id: String,
    install_location: String,
    executable: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum EpicManifestScan {
    Complete(Vec<EpicInstalledEntry>),
    Incomplete,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct EpicReconciliation {
    removed_game_ids: Vec<String>,
    pending: Vec<EpicPendingUninstall>,
    reinstalled_game_ids: Vec<String>,
}

struct KeepDisplayAwakePreference(AtomicBool);

#[cfg(any(windows, test))]
fn execution_state_flags(keep_display_awake: bool) -> u32 {
    const ES_CONTINUOUS: u32 = 0x8000_0000;
    const ES_DISPLAY_REQUIRED: u32 = 0x0000_0002;

    ES_CONTINUOUS
        | if keep_display_awake {
            ES_DISPLAY_REQUIRED
        } else {
            0
        }
}

fn set_display_execution_state(keep_display_awake: bool) {
    #[cfg(windows)]
    {
        let flags = EXECUTION_STATE(execution_state_flags(keep_display_awake));
        unsafe {
            let _ = SetThreadExecutionState(flags);
        }
    }

    #[cfg(not(windows))]
    let _ = keep_display_awake;
}

fn should_request_display(
    preference_enabled: bool,
    window_visible: bool,
    window_minimized: bool,
) -> bool {
    preference_enabled && window_visible && !window_minimized
}

fn sync_display_execution_state(window: &WebviewWindow, preference_enabled: bool) {
    let window_visible = window.is_visible().unwrap_or(false);
    let window_minimized = window.is_minimized().unwrap_or(true);
    set_display_execution_state(should_request_display(
        preference_enabled,
        window_visible,
        window_minimized,
    ));
}

fn sync_display_execution_state_from_app(app: &AppHandle, window: &WebviewWindow) {
    let preference_enabled = app
        .try_state::<KeepDisplayAwakePreference>()
        .map(|preference| preference.0.load(Ordering::Relaxed))
        .unwrap_or(false);
    sync_display_execution_state(window, preference_enabled);
}

fn default_theme() -> String {
    "night".into()
}

fn default_language() -> String {
    "en".into()
}

fn default_controller_scheme() -> String {
    "playstation".into()
}

fn canonical_controller_scheme(value: &str) -> String {
    if valid_controller_scheme(value) {
        value.into()
    } else {
        default_controller_scheme()
    }
}

fn valid_controller_scheme(value: &str) -> bool {
    matches!(value, "playstation" | "xbox" | "nintendo")
}

impl Default for StateFile {
    fn default() -> Self {
        Self {
            last_id: None,
            theme: default_theme(),
            steamgriddb_key: None,
            hide_cover_labels: false,
            keep_display_awake: false,
            always_animate: false,
            controller_scheme: default_controller_scheme(),
            language: default_language(),
            pending_epic_uninstalls: Vec::new(),
            manually_removed_game_ids: Vec::new(),
            ignored_programs: Vec::new(),
            home_takeover: false,
            gamebar_home_original: None,
            update_check_on_launch: false,
            pad_mouse: false,
            discovery_setup_done: false,
            discovery_genres: Vec::new(),
            discovery_controller_only: true,
        }
    }
}

fn normalized_install_location(value: &str) -> String {
    let normalized = normalized_link(value);
    if normalized.len() > 3 {
        normalized.trim_end_matches('\\').to_string()
    } else {
        normalized
    }
}

fn reconcile_epic_pending(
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
        let installed_game = installed
            .iter()
            .find(|entry| entry.game_id == pending_game.game_id);
        match installed_game {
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

fn epic_uninstall_confirmed_removed(
    pending: &EpicPendingUninstall,
    scan: &EpicManifestScan,
) -> bool {
    matches!(
        scan,
        EpicManifestScan::Complete(installed)
            if !installed.iter().any(|entry| entry.game_id == pending.game_id)
    )
}

fn suppress_manual_removal(state: &mut StateFile, game_id: &str) {
    if !state
        .manually_removed_game_ids
        .iter()
        .any(|id| id == game_id)
    {
        state.manually_removed_game_ids.push(game_id.to_string());
    }
}

fn is_manual_removal_suppressed(game_ids: &[String], game_id: &str) -> bool {
    game_ids.iter().any(|id| id == game_id)
}

fn mark_epic_uninstall_pending(state: &mut StateFile, pending: EpicPendingUninstall) {
    if let Some(existing) = state
        .pending_epic_uninstalls
        .iter_mut()
        .find(|existing| existing.game_id == pending.game_id)
    {
        *existing = pending;
    } else {
        state.pending_epic_uninstalls.push(pending);
    }
}

fn restore_epic_pending_after_failed_launch(
    state: &mut StateFile,
    game_id: &str,
    previous: Option<EpicPendingUninstall>,
) {
    state
        .pending_epic_uninstalls
        .retain(|pending| pending.game_id != game_id);
    if let Some(previous) = previous {
        state.pending_epic_uninstalls.push(previous);
    }
}

fn apply_epic_reconciliation(
    library: &mut LibraryFile,
    state: &mut StateFile,
    reconciliation: EpicReconciliation,
) {
    library
        .games
        .retain(|game| !reconciliation.removed_game_ids.contains(&game.id));
    if state
        .last_id
        .as_ref()
        .is_some_and(|id| reconciliation.removed_game_ids.contains(id))
    {
        state.last_id = None;
    }
    state.pending_epic_uninstalls = reconciliation.pending;
}

fn update_reinstalled_epic_links(
    library: &mut LibraryFile,
    reinstalled_game_ids: &[String],
    scan: &EpicManifestScan,
) -> bool {
    let EpicManifestScan::Complete(installed) = scan else {
        return false;
    };
    let mut changed = false;
    for game in &mut library.games {
        if !reinstalled_game_ids.contains(&game.id) {
            continue;
        }
        if let Some(entry) = installed.iter().find(|entry| entry.game_id == game.id) {
            if game.exe != entry.executable {
                game.exe = entry.executable.clone();
                changed = true;
            }
        }
    }
    changed
}

fn game_and_dlc_removal_ids(game_id: &str, dlc_parents: &HashMap<String, String>) -> Vec<String> {
    let mut ids = vec![game_id.to_string()];
    ids.extend(
        dlc_parents
            .iter()
            .filter_map(|(child, parent)| (parent == game_id).then_some(child.clone())),
    );
    ids[1..].sort();
    ids
}

fn remove_game_records(library: &mut LibraryFile, state: &mut StateFile, ids: &[String]) -> bool {
    let before = library.games.len();
    library.games.retain(|game| !ids.contains(&game.id));
    if library.games.len() == before {
        return false;
    }
    if state.last_id.as_ref().is_some_and(|id| ids.contains(id)) {
        state.last_id = None;
    }
    state
        .pending_epic_uninstalls
        .retain(|pending| !ids.contains(&pending.game_id));
    true
}

fn canonical_theme(value: &str) -> String {
    match value {
        "skeu" | "famicom" => value.into(),
        _ => "night".into(),
    }
}

fn canonical_language(value: &str) -> String {
    if value == "vi" {
        "vi".into()
    } else {
        "en".into()
    }
}

fn battery_percentage(remaining: Option<u64>, full: Option<u64>) -> Option<u8> {
    let (Some(remaining), Some(full)) = (remaining, full) else {
        return None;
    };
    if full == 0 {
        return None;
    }
    let full = u128::from(full);
    let remaining = u128::from(remaining.min(full as u64));
    Some(((remaining * 100 + full / 2) / full) as u8)
}

fn preferred_controller_display_name(system_name: &str, device_name: Option<&str>) -> String {
    if let Some(device_name) = device_name {
        let device_name = device_name.trim();
        let unwrapped = device_name
            .strip_prefix("Controller (")
            .or_else(|| device_name.strip_prefix("controller ("))
            .unwrap_or(device_name);
        let unwrapped = unwrapped.strip_suffix(')').unwrap_or(unwrapped).trim();
        if !unwrapped.is_empty() {
            return unwrapped.to_string();
        }
    }

    system_name.trim().to_string()
}

#[cfg(windows)]
fn device_property(
    device_info_set: &windows::Win32::Devices::DeviceAndDriverInstallation::HDEVINFO,
    device_info: &windows::Win32::Devices::DeviceAndDriverInstallation::SP_DEVINFO_DATA,
    key: &windows::Win32::Foundation::DEVPROPKEY,
) -> Option<(windows::Win32::Devices::Properties::DEVPROPTYPE, Vec<u8>)> {
    use windows::Win32::Devices::DeviceAndDriverInstallation::SetupDiGetDevicePropertyW;

    let mut property_type = windows::Win32::Devices::Properties::DEVPROPTYPE::default();
    let mut buffer = vec![0_u8; 4096];
    let mut required_size = 0;
    unsafe {
        SetupDiGetDevicePropertyW(
            *device_info_set,
            device_info,
            key,
            &mut property_type,
            Some(&mut buffer),
            Some(&mut required_size),
            0,
        )
        .ok()?;
    }
    buffer.truncate(required_size as usize);
    Some((property_type, buffer))
}

#[cfg(windows)]
fn decode_device_property_strings(bytes: &[u8]) -> Vec<String> {
    let wide = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect::<Vec<_>>();
    wide.split(|unit| *unit == 0)
        .filter(|part| !part.is_empty())
        .map(String::from_utf16_lossy)
        .collect()
}

#[cfg(windows)]
fn device_reported_controller_name(vendor_id: u16, product_id: u16) -> Option<String> {
    use windows::Win32::Devices::DeviceAndDriverInstallation::{
        DIGCF_ALLCLASSES, DIGCF_PRESENT, SP_DEVINFO_DATA, SetupDiDestroyDeviceInfoList,
        SetupDiEnumDeviceInfo, SetupDiGetClassDevsW,
    };
    use windows::Win32::Devices::Properties::{
        DEVPKEY_Device_BusReportedDeviceDesc, DEVPKEY_Device_HardwareIds, DEVPROP_TYPE_STRING,
        DEVPROP_TYPE_STRING_LIST,
    };
    use windows::core::PCWSTR;

    let device_info_set = unsafe {
        SetupDiGetClassDevsW(None, PCWSTR::null(), None, DIGCF_ALLCLASSES | DIGCF_PRESENT)
    }
    .ok()?;

    let result = (|| {
        let expected_id = format!("USB\\VID_{vendor_id:04X}&PID_{product_id:04X}");
        let mut resolved_name: Option<String> = None;
        let mut index = 0;

        loop {
            let mut device_info = SP_DEVINFO_DATA {
                cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32,
                ..Default::default()
            };
            if unsafe { SetupDiEnumDeviceInfo(device_info_set, index, &mut device_info) }.is_err() {
                break;
            }
            index += 1;

            let Some((hardware_type, hardware_bytes)) =
                device_property(&device_info_set, &device_info, &DEVPKEY_Device_HardwareIds)
            else {
                continue;
            };
            if hardware_type != DEVPROP_TYPE_STRING_LIST
                || !decode_device_property_strings(&hardware_bytes)
                    .iter()
                    .any(|id| {
                        id.get(..expected_id.len())
                            .is_some_and(|prefix| prefix.eq_ignore_ascii_case(&expected_id))
                    })
            {
                continue;
            }

            let Some((name_type, name_bytes)) = device_property(
                &device_info_set,
                &device_info,
                &DEVPKEY_Device_BusReportedDeviceDesc,
            ) else {
                continue;
            };
            if name_type != DEVPROP_TYPE_STRING {
                continue;
            }
            let Some(name) = decode_device_property_strings(&name_bytes)
                .into_iter()
                .next()
            else {
                continue;
            };
            let name = preferred_controller_display_name("", Some(&name));
            match &resolved_name {
                Some(existing) if existing != &name => return None,
                Some(_) => {}
                None => resolved_name = Some(name),
            }
        }

        resolved_name
    })();

    let _ = unsafe { SetupDiDestroyDeviceInfoList(device_info_set) };
    result
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct NativeControllerDetails {
    display_name: String,
    vendor_id: u16,
    product_id: u16,
    is_wireless: Option<bool>,
    battery_percent: Option<u8>,
    charging: Option<bool>,
}

#[cfg(windows)]
#[tauri::command]
fn controller_system_details() -> Result<Vec<NativeControllerDetails>, String> {
    use windows::Devices::Power::BatteryReport;
    use windows::Gaming::Input::RawGameController;
    use windows::System::Power::BatteryStatus;

    fn read_battery(report: BatteryReport) -> (Option<u8>, Option<bool>) {
        let remaining = report
            .RemainingCapacityInMilliwattHours()
            .ok()
            .and_then(|value| value.Value().ok())
            .and_then(|value| u64::try_from(value).ok());
        let full = report
            .FullChargeCapacityInMilliwattHours()
            .ok()
            .and_then(|value| value.Value().ok())
            .and_then(|value| u64::try_from(value).ok());
        let charging = report
            .Status()
            .ok()
            .map(|status| status == BatteryStatus::Charging);
        (battery_percentage(remaining, full), charging)
    }

    let Ok(controllers) = RawGameController::RawGameControllers() else {
        return Ok(Vec::new());
    };
    let Ok(count) = controllers.Size() else {
        return Ok(Vec::new());
    };

    let mut details = Vec::with_capacity(count as usize);
    for index in 0..count {
        let Ok(controller) = controllers.GetAt(index) else {
            continue;
        };
        let system_name = controller
            .DisplayName()
            .map(|name| name.to_string())
            .unwrap_or_default();
        let vendor_id = controller.HardwareVendorId().unwrap_or_default();
        let product_id = controller.HardwareProductId().unwrap_or_default();
        let display_name = preferred_controller_display_name(
            &system_name,
            device_reported_controller_name(vendor_id, product_id).as_deref(),
        );
        let battery = controller
            .TryGetBatteryReport()
            .ok()
            .map(read_battery)
            .unwrap_or((None, None));
        details.push(NativeControllerDetails {
            display_name,
            vendor_id,
            product_id,
            is_wireless: controller.IsWireless().ok(),
            battery_percent: battery.0,
            charging: battery.1,
        });
    }

    Ok(details)
}

#[cfg(not(windows))]
#[tauri::command]
fn controller_system_details() -> Result<Vec<NativeControllerDetails>, String> {
    Ok(Vec::new())
}

const SCAN_ACCENTS: [&str; 6] = [
    "#E25B45", "#2F8F86", "#E0A045", "#7B86E6", "#D4532C", "#C6B49A",
];

#[derive(Debug)]
enum VdfToken {
    Text(String),
    Open,
    Close,
}

fn tokenize_vdf(text: &str) -> Vec<VdfToken> {
    let chars: Vec<char> = text.chars().collect();
    let mut tokens = Vec::new();
    let mut index = 0;

    while index < chars.len() {
        match chars[index] {
            char if char.is_whitespace() => index += 1,
            '/' if chars.get(index + 1) == Some(&'/') => {
                index += 2;
                while index < chars.len() && chars[index] != '\n' {
                    index += 1;
                }
            }
            '{' => {
                tokens.push(VdfToken::Open);
                index += 1;
            }
            '}' => {
                tokens.push(VdfToken::Close);
                index += 1;
            }
            '"' => {
                index += 1;
                let mut value = String::new();
                while index < chars.len() {
                    match chars[index] {
                        '"' => {
                            index += 1;
                            break;
                        }
                        '\\' if index + 1 < chars.len() => {
                            index += 1;
                            value.push(chars[index]);
                            index += 1;
                        }
                        char => {
                            value.push(char);
                            index += 1;
                        }
                    }
                }
                tokens.push(VdfToken::Text(value));
            }
            _ => {
                index += 1;
            }
        }
    }

    tokens
}

fn vdf_values(text: &str, wanted: &str) -> Vec<String> {
    let tokens = tokenize_vdf(text);
    tokens
        .windows(2)
        .filter_map(|pair| match pair {
            [VdfToken::Text(key), VdfToken::Text(value)] if key.eq_ignore_ascii_case(wanted) => {
                Some(value.clone())
            }
            _ => None,
        })
        .collect()
}

#[cfg(any(windows, test))]
fn stable_scan_id(prefix: &str, value: &str) -> String {
    let suffix: String = value
        .chars()
        .map(|char| {
            if char.is_ascii_alphanumeric() {
                char.to_ascii_lowercase()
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

#[cfg(any(windows, test))]
fn uuid_like_id() -> String {
    // Only used when a manifest does not provide a usable source identifier.
    format!(
        "{:x}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    )
}

fn normalized_link(value: &str) -> String {
    let value = value.trim();
    if cfg!(windows) {
        value.replace('/', "\\").to_ascii_lowercase()
    } else {
        value.to_string()
    }
}

fn scan_candidate(
    found: &mut Vec<ScannedGame>,
    existing_ids: &HashSet<String>,
    existing_links: &HashSet<String>,
    id: String,
    title: String,
    exe: String,
) {
    if !valid_game_id(&id) || existing_ids.contains(&id) {
        return;
    }
    if !exe.is_empty() && existing_links.contains(&normalized_link(&exe)) {
        return;
    }
    if found.iter().any(|game| game.id == id) {
        return;
    }
    let accent = SCAN_ACCENTS[found.len() % SCAN_ACCENTS.len()];
    found.push(ScannedGame {
        id,
        title: title.trim().chars().take(80).collect(),
        developer: String::new(),
        blurb: String::new(),
        exe,
        accent: accent.into(),
    });
}

#[cfg(windows)]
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

#[cfg(windows)]
fn scan_steam(
    existing_ids: &HashSet<String>,
    existing_links: &HashSet<String>,
    found: &mut Vec<ScannedGame>,
) {
    let mut libraries = Vec::new();
    for root in steam_roots() {
        libraries.push(root.clone());
        let folders = root.join("steamapps").join("libraryfolders.vdf");
        if let Ok(text) = fs::read_to_string(folders) {
            libraries.extend(vdf_values(&text, "path").into_iter().map(PathBuf::from));
        }
    }

    let mut seen_libraries = HashSet::new();
    libraries.retain(|path| {
        path.is_dir() && seen_libraries.insert(normalized_link(&path.to_string_lossy()))
    });
    for library in libraries {
        let steamapps = library.join("steamapps");
        let Ok(entries) = fs::read_dir(&steamapps) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(filename) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            let Some(app_id) = filename
                .strip_prefix("appmanifest_")
                .and_then(|name| name.strip_suffix(".acf"))
                .filter(|id| !id.is_empty() && id.chars().all(|char| char.is_ascii_digit()))
            else {
                continue;
            };
            let Ok(text) = fs::read_to_string(&path) else {
                continue;
            };
            let app_type = vdf_values(&text, "type")
                .into_iter()
                .next()
                .unwrap_or_default();
            if ["tool", "config", "video", "music"]
                .iter()
                .any(|excluded| app_type.eq_ignore_ascii_case(excluded))
            {
                continue;
            }
            let Some(title) = vdf_values(&text, "name").into_iter().next() else {
                continue;
            };
            if title.trim().is_empty() {
                continue;
            }
            let id = format!("steam-{app_id}");
            scan_candidate(
                found,
                existing_ids,
                existing_links,
                id,
                title,
                format!("steam://rungameid/{app_id}"),
            );
        }
    }
}

#[cfg(windows)]
fn clean_executable(raw: Option<&str>, install_location: Option<&str>) -> String {
    let Some(raw) = raw.map(str::trim).filter(|value| !value.is_empty()) else {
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
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"))
    {
        path.to_string_lossy().into_owned()
    } else {
        String::new()
    }
}

#[cfg(windows)]
#[derive(Debug, Deserialize)]
#[cfg(windows)]
struct EpicV2Installation {
    #[serde(rename = "installationId")]
    installation_id: Option<String>,
    dir: Option<String>,
    #[serde(rename = "launchExecutable")]
    launch_executable: Option<String>,
    namespace: Option<String>,
    #[serde(rename = "itemId")]
    item_id: Option<String>,
}

#[cfg(windows)]
fn epic_v2_installations(text: &str) -> Vec<EpicV2Installation> {
    let mut order = Vec::new();
    let mut by_id = HashMap::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) else {
            continue;
        };
        let Some(id) = value
            .get("installationId")
            .and_then(serde_json::Value::as_str)
        else {
            continue;
        };
        let id = id.trim();
        if id.is_empty() {
            continue;
        }
        let is_dlc = value
            .get("tags")
            .and_then(serde_json::Value::as_array)
            .is_some_and(|tags| {
                tags.iter()
                    .filter_map(serde_json::Value::as_str)
                    .any(|tag| {
                        let tag = tag.trim().to_ascii_lowercase();
                        tag == "dlc" || tag == "addon" || tag == "add-ons"
                    })
            });
        if is_dlc {
            continue;
        }
        let Ok(installation) = serde_json::from_str::<EpicV2Installation>(trimmed) else {
            continue;
        };
        if installation
            .dir
            .as_deref()
            .unwrap_or_default()
            .trim()
            .is_empty()
            || installation
                .launch_executable
                .as_deref()
                .unwrap_or_default()
                .trim()
                .is_empty()
        {
            continue;
        }
        if !by_id.contains_key(id) {
            order.push(id.to_string());
        }
        by_id.insert(id.to_string(), installation);
    }
    order
        .into_iter()
        .filter_map(|id| by_id.remove(&id))
        .collect()
}

#[cfg(windows)]
fn epic_v2_titles(text: &str) -> HashMap<String, String> {
    let mut titles = HashMap::new();
    let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
        return titles;
    };
    let Some(items) = value.get("items").and_then(serde_json::Value::as_array) else {
        return titles;
    };
    for item in items {
        let Some(app) = item.get("appId") else {
            continue;
        };
        let Some(namespace) = app.get("namespaceId").and_then(serde_json::Value::as_str) else {
            continue;
        };
        let Some(item_id) = app.get("itemId").and_then(serde_json::Value::as_str) else {
            continue;
        };
        let Some(title) = item.get("title").and_then(serde_json::Value::as_str) else {
            continue;
        };
        if title.trim().is_empty() {
            continue;
        }
        titles.insert(format!("{namespace}|{item_id}"), title.trim().to_string());
    }
    titles
}

#[cfg(windows)]
fn title_from_executable(exe: &str) -> String {
    humanize_name(
        Path::new(exe)
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("Game"),
    )
}

#[cfg(windows)]
fn epic_v2_data_root() -> Option<PathBuf> {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;

    if let Ok(key) =
        RegKey::predef(HKEY_CURRENT_USER).open_subkey("SOFTWARE\\Epic Games\\EpicGamesLauncher")
    {
        if let Ok(path) = key.get_value::<String, _>("AppDataPath") {
            let root = PathBuf::from(path.trim());
            if root.is_dir() {
                return Some(root);
            }
        }
    }

    let fallback = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .map(|base| base.join("com.epicgames.eglv2"))?;
    fallback.is_dir().then_some(fallback)
}

#[cfg(windows)]
fn scan_epic_v2(
    existing_ids: &HashSet<String>,
    existing_links: &HashSet<String>,
    found: &mut Vec<ScannedGame>,
) {
    let Some(root) = epic_v2_data_root() else {
        return;
    };
    let Ok(text) = fs::read_to_string(root.join("installations.jsonl")) else {
        return;
    };

    let mut titles = HashMap::new();
    if let Ok(accounts) = fs::read_dir(root.join("cache").join("prod").join("account")) {
        for account in accounts.flatten() {
            let Ok(cache) = fs::read_to_string(account.path().join("library-cache.json")) else {
                continue;
            };
            titles.extend(epic_v2_titles(&cache));
        }
    }

    for installation in epic_v2_installations(&text) {
        let Some(id) = installation
            .installation_id
            .as_deref()
            .map(str::trim)
            .filter(|id| !id.is_empty())
        else {
            continue;
        };
        let Some(dir) = installation.dir.as_deref() else {
            continue;
        };
        let exe = clean_executable(installation.launch_executable.as_deref(), Some(dir));
        if exe.is_empty() {
            continue;
        }
        let key = format!(
            "{}|{}",
            installation.namespace.as_deref().unwrap_or_default(),
            installation.item_id.as_deref().unwrap_or_default()
        );
        let title = titles
            .get(&key)
            .cloned()
            .unwrap_or_else(|| title_from_executable(&exe));
        scan_candidate(
            found,
            existing_ids,
            existing_links,
            stable_scan_id("epic", id),
            title,
            exe,
        );
    }
}

#[cfg(windows)]
fn scan_epic(
    existing_ids: &HashSet<String>,
    existing_links: &HashSet<String>,
    found: &mut Vec<ScannedGame>,
) {
    let Some(manifests) = epic_manifest_directory() else {
        return;
    };
    let Ok(entries) = fs::read_dir(manifests) else {
        return;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if !path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("item"))
        {
            continue;
        }
        let Ok(text) = fs::read_to_string(path) else {
            continue;
        };
        let Ok(manifest) = serde_json::from_str::<EpicManifest>(&text) else {
            continue;
        };
        if manifest.is_application == Some(false) {
            continue;
        }
        let Some(app_name) = manifest
            .app_name
            .as_deref()
            .filter(|name| !name.trim().is_empty())
        else {
            continue;
        };
        let Some(title) = manifest
            .display_name
            .as_deref()
            .filter(|name| !name.trim().is_empty())
        else {
            continue;
        };
        let exe = clean_executable(
            manifest.launch_executable.as_deref(),
            manifest.install_location.as_deref(),
        );
        scan_candidate(
            found,
            existing_ids,
            existing_links,
            stable_scan_id("epic", app_name),
            title.to_string(),
            exe,
        );
    }
}

#[cfg(windows)]
fn registry_string(key: &winreg::RegKey, names: &[&str]) -> Option<String> {
    names
        .iter()
        .find_map(|name| key.get_value::<String, _>(name).ok())
}

#[cfg(any(windows, test))]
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

#[cfg(windows)]
fn gog_dlc_parents() -> HashMap<String, String> {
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

#[cfg(not(windows))]
fn gog_dlc_parents() -> HashMap<String, String> {
    HashMap::new()
}

#[cfg(windows)]
fn scan_gog(
    existing_ids: &HashSet<String>,
    existing_links: &HashSet<String>,
    found: &mut Vec<ScannedGame>,
) {
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

    let locations = [
        (HKEY_LOCAL_MACHINE, "SOFTWARE\\WOW6432Node\\GOG.com\\Games"),
        (HKEY_LOCAL_MACHINE, "SOFTWARE\\GOG.com\\Games"),
        (HKEY_CURRENT_USER, "SOFTWARE\\GOG.com\\Games"),
    ];
    for (hive, registry_path) in locations {
        let Ok(root) = RegKey::predef(hive).open_subkey(registry_path) else {
            continue;
        };
        for subkey_name in root.enum_keys().flatten() {
            let Ok(game) = root.open_subkey(&subkey_name) else {
                continue;
            };
            let Some(install_location) = registry_string(&game, &["path", "PATH"]) else {
                continue;
            };
            let Some(title) = registry_string(&game, &["gameName", "gamename", "name"])
                .filter(|title| !title.trim().is_empty())
            else {
                continue;
            };
            let source_id =
                registry_string(&game, &["gameID", "gameid", "id"]).unwrap_or(subkey_name);
            let depends_on = registry_string(&game, &["dependsOn", "dependson"]);
            if gog_dependency(&source_id, depends_on.as_deref()).is_some() {
                continue;
            }
            let exe = clean_executable(
                registry_string(&game, &["exe", "EXE"]).as_deref(),
                Some(&install_location),
            );
            scan_candidate(
                found,
                existing_ids,
                existing_links,
                stable_scan_id("gog", &source_id),
                title,
                exe,
            );
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GameView {
    id: String,
    source: GameSource,
    title: String,
    developer: String,
    blurb: String,
    exe: String,
    accent: String,
    artwork_path: Option<String>,
    artwork_credit: Option<String>,
    ready: bool,
    dlc_count: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
enum GameSource {
    Steam,
    Epic,
    Gog,
    Custom,
}

fn game_source(game: &Game) -> GameSource {
    if game.id.starts_with("steam-") {
        GameSource::Steam
    } else if game.id.starts_with("epic-") {
        GameSource::Epic
    } else if game.id.starts_with("gog-") {
        GameSource::Gog
    } else {
        GameSource::Custom
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ShelfView {
    games: Vec<GameView>,
    last_id: Option<String>,
    theme: String,
    hide_cover_labels: bool,
    keep_display_awake: bool,
    always_animate: bool,
    pad_mouse: bool,
    controller_scheme: String,
    language: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ScannedGame {
    id: String,
    title: String,
    developer: String,
    blurb: String,
    exe: String,
    accent: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PlatformInfo {
    os: &'static str,
    target_types: Vec<&'static str>,
    keep_display_awake: bool,
    pad_mouse: bool,
    discovery: bool,
    downloads: bool,
}

#[cfg(windows)]
#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct EpicManifest {
    app_name: Option<String>,
    display_name: Option<String>,
    install_location: Option<String>,
    launch_executable: Option<String>,
    #[serde(rename = "bIsApplication")]
    is_application: Option<bool>,
}

fn epic_manifest_directory() -> Option<PathBuf> {
    let program_data = std::env::var_os("PROGRAMDATA")?;
    Some(
        PathBuf::from(program_data)
            .join("Epic")
            .join("EpicGamesLauncher")
            .join("Data")
            .join("Manifests"),
    )
}

fn scan_epic_manifest_directory(directory: &Path) -> EpicManifestScan {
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
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("item"))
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

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ArtCandidate {
    id: String,
    source: String,
    thumb_url: String,
    full_url: String,
    width: u32,
    height: u32,
    author: Option<String>,
    style: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ArtSearch {
    candidates: Vec<ArtCandidate>,
    steam_app_id: Option<String>,
    key_configured: bool,
    note: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct UninstallPlan {
    game_id: String,
    title: String,
    source: String,
    command: String,
    arguments: Vec<String>,
    quiet: bool,
    detail: String,
    #[serde(skip)]
    install_location: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct UninstallOutcome {
    shelf: ShelfView,
    message: String,
}

#[derive(Clone, Serialize)]
struct GameLaunchEvent {
    tracked: bool,
}

#[derive(Debug, Clone)]
#[cfg(windows)]
struct UninstallEntry {
    display_name: String,
    uninstall_string: String,
    quiet_uninstall_string: String,
    install_location: String,
    publisher: String,
}

#[derive(Deserialize)]
struct SgdbEnvelope<T> {
    #[serde(default)]
    success: bool,
    data: Option<T>,
    #[serde(default)]
    errors: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct SgdbGame {
    id: u64,
    #[serde(default)]
    name: String,
}

#[derive(Debug, Deserialize)]
struct SgdbAuthor {
    #[serde(default)]
    name: String,
}

#[derive(Debug, Deserialize)]
struct SgdbGrid {
    id: u64,
    url: String,
    #[serde(default)]
    thumb: String,
    #[serde(default)]
    width: u32,
    #[serde(default)]
    height: u32,
    #[serde(default)]
    style: Option<String>,
    #[serde(default)]
    author: Option<SgdbAuthor>,
}

fn shelf_paths(app: &AppHandle) -> Result<(PathBuf, PathBuf), String> {
    let library = if cfg!(debug_assertions) {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data/library.json")
    } else {
        let dir = app
            .path()
            .app_data_dir()
            .map_err(|error| error.to_string())?;
        fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
        dir.join("library.json")
    };
    let state = library.with_file_name("state.json");
    Ok((library, state))
}

fn artwork_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let (library_path, _) = shelf_paths(app)?;
    let dir = library_path.with_file_name("artwork");
    fs::create_dir_all(&dir)
        .map_err(|error| format!("Couldn't open the artwork folder. {error}"))?;
    Ok(dir)
}

fn with_shelf<T>(work: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    let _guard = SHELF_LOCK
        .lock()
        .map_err(|_| "The shelf is busy.".to_string())?;
    work()
}

fn read_library(path: &Path) -> Result<LibraryFile, String> {
    if !path.exists() {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        fs::write(path, include_str!("../../data/seed-library.json"))
            .map_err(|error| error.to_string())?;
    }
    let text = fs::read_to_string(path)
        .map_err(|error| format!("Couldn't read {}. {error}", path.display()))?;
    let library: LibraryFile = serde_json::from_str(&text)
        .map_err(|error| format!("Couldn't read {}. {error}", path.display()))?;
    if library.version > LIBRARY_VERSION {
        return Err("This shelf was made by a newer G-Spot.".into());
    }
    Ok(library)
}

fn read_state_file(path: &Path) -> StateFile {
    let Ok(text) = fs::read_to_string(path) else {
        return StateFile::default();
    };
    let mut state: StateFile = serde_json::from_str(&text).unwrap_or_default();
    state.theme = canonical_theme(&state.theme);
    state.language = canonical_language(&state.language);
    state
}

fn write_json(path: &Path, value: &impl Serialize) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let json = serde_json::to_string_pretty(value).map_err(|error| error.to_string())?;
    fs::write(path, json + "\n").map_err(|error| error.to_string())
}

fn is_steam_url(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    lower.starts_with("steam://")
        && value.len() > "steam://".len()
        && value.chars().all(|char| {
            char.is_ascii_alphanumeric() || matches!(char, ':' | '/' | '_' | '-' | '%' | '.')
        })
}

fn steam_app_id(exe: &str) -> Option<String> {
    let lower = exe.trim().to_ascii_lowercase();
    let rest = lower.strip_prefix("steam://rungameid/")?;
    let id: String = rest
        .chars()
        .take_while(|char| char.is_ascii_digit())
        .collect();
    (!id.is_empty() && id.len() <= 10).then_some(id)
}

#[cfg(any(windows, target_os = "linux", test))]
fn numeric_id<'a>(prefix: &str, game_id: &'a str) -> Option<&'a str> {
    let value = game_id.strip_prefix(prefix)?;
    (!value.is_empty() && value.chars().all(|char| char.is_ascii_digit())).then_some(value)
}

#[cfg(windows)]
fn normalized_name(value: &str) -> String {
    value.trim().to_ascii_lowercase()
}

#[cfg(windows)]
fn is_executable_file(path: &Path) -> bool {
    path.is_file() && is_program_extension(path)
}

// Uninstall registry strings always describe a Windows program, so the
// extension check must not follow the host platform's target rules.
#[cfg(any(windows, test))]
fn has_windows_program_extension(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(std::ffi::OsStr::to_str)
            .map(str::to_ascii_lowercase)
            .as_deref(),
        Some("exe" | "lnk")
    )
}

#[cfg(any(windows, test))]
fn split_uninstall_command(raw: &str) -> Option<(PathBuf, Vec<String>)> {
    let text = raw.trim();
    if text.is_empty() {
        return None;
    }
    let mut chars = text.chars().peekable();
    let mut program = String::new();
    if chars.peek() == Some(&'"') {
        chars.next();
        for char in chars.by_ref() {
            if char == '"' {
                break;
            }
            program.push(char);
        }
    } else {
        while let Some(char) = chars.peek() {
            if char.is_whitespace() {
                break;
            }
            program.push(*char);
            chars.next();
        }
    }
    let path = PathBuf::from(program.trim());
    if !has_windows_program_extension(&path) {
        return None;
    }

    let mut arguments = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for char in chars {
        match char {
            '"' => quoted = !quoted,
            char if char.is_whitespace() && !quoted => {
                if !current.is_empty() {
                    arguments.push(std::mem::take(&mut current));
                }
            }
            char => current.push(char),
        }
    }
    if !current.is_empty() {
        arguments.push(current);
    }
    Some((path, arguments))
}

#[cfg(any(windows, test))]
fn inno_quiet_arguments(mut arguments: Vec<String>) -> Vec<String> {
    let has_silent = arguments.iter().any(|argument| {
        argument.eq_ignore_ascii_case("/SILENT") || argument.eq_ignore_ascii_case("/VERYSILENT")
    });
    if !has_silent {
        arguments.push("/VERYSILENT".into());
    }
    for flag in ["/SUPPRESSMSGBOXES", "/NORESTART"] {
        if !arguments
            .iter()
            .any(|argument| argument.eq_ignore_ascii_case(flag))
        {
            arguments.push(flag.into());
        }
    }
    arguments
}

#[cfg(windows)]
fn is_inno_uninstaller(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .map(str::to_ascii_lowercase)
        .and_then(|name| name.strip_prefix("unins").map(str::to_string))
        .and_then(|name| name.strip_suffix(".exe").map(str::to_string))
        .is_some_and(|number| {
            !number.is_empty() && number.chars().all(|char| char.is_ascii_digit())
        })
}

#[cfg(windows)]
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

#[cfg(any(windows, test))]
fn command_line(arguments: &[String]) -> String {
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

#[cfg(windows)]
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
            let system_component = key
                .get_value::<u32, _>("SystemComponent")
                .unwrap_or_default();
            if system_component == 1 {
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

#[cfg(windows)]
fn path_within(path: &Path, parent: &Path) -> bool {
    let path = normalized_link(&path.to_string_lossy());
    let parent = normalized_link(&parent.to_string_lossy());
    path == parent || path.starts_with(&format!("{parent}\\"))
}

#[cfg(windows)]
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

#[cfg(windows)]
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

#[cfg(windows)]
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

#[cfg(windows)]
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

#[cfg(windows)]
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

#[cfg(windows)]
fn windows_uninstall_plan_for(game: &Game) -> Result<UninstallPlan, String> {
    gog_uninstall_plan(game)
        .or_else(|| steam_uninstall_plan(game))
        .or_else(|| epic_uninstall_plan(game))
        .or_else(|| windows_uninstall_plan(game))
        .ok_or_else(|| {
            "No uninstaller was found for this game. Manually linked shortcuts cannot be uninstalled here."
                .into()
        })
}

#[cfg(windows)]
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

#[cfg(windows)]
fn windows_game_still_installed(game: &Game) -> bool {
    if let Some(app_id) = steam_app_id(&game.exe) {
        return steam_library_installed(&app_id);
    }
    let exe = game.exe.trim();
    if exe.is_empty() {
        return false;
    }
    is_executable_file(Path::new(exe))
}

fn remove_games_from_library(app: &AppHandle, ids: &[String]) -> Result<ShelfView, String> {
    with_shelf(|| {
        let (library_path, state_path) = shelf_paths(app)?;
        let mut library = read_library(&library_path)?;
        let mut state = read_state_file(&state_path);
        if !remove_game_records(&mut library, &mut state, ids) {
            return Err("That game is no longer on the shelf.".into());
        }
        write_json(
            &library_path,
            &LibraryFile {
                version: LIBRARY_VERSION,
                games: library.games.clone(),
            },
        )?;
        write_json(&state_path, &state)?;
        prune_artwork(app, &library.games);
        view_for(app)
    })
}

fn program_ready(exe: &str) -> bool {
    let exe = exe.trim();
    !exe.is_empty() && platform::is_ready_target(exe)
}

fn is_program_extension(path: &Path) -> bool {
    platform::is_supported_target(&path.to_string_lossy())
}

fn validate_game(game: &Game) -> Result<(), String> {
    if !valid_game_id(&game.id) {
        return Err("A game id is not valid.".into());
    }
    let title = game.title.trim();
    if title.is_empty() || title.chars().count() > 80 {
        return Err("Give the game a title, up to 80 characters.".into());
    }
    if game.developer.chars().count() > 80 {
        return Err("The studio name is too long.".into());
    }
    if game.blurb.chars().count() > 180 {
        return Err("The description is too long.".into());
    }
    if !is_accent(&game.accent) {
        return Err("A shelf color needs to be a hex color like #E25B45.".into());
    }
    if let Some(name) = &game.artwork
        && !valid_artwork_name(&game.id, name)
    {
        return Err("That artwork does not belong to this game.".into());
    }
    let exe = game.exe.trim();
    if exe.is_empty() || is_steam_url(exe) {
        return Ok(());
    }
    let path = Path::new(exe);
    if !is_program_extension(path) {
        return Err("Link a program supported on this platform or use a safe Steam link.".into());
    }
    Ok(())
}

fn valid_artwork_name(id: &str, name: &str) -> bool {
    valid_game_id(id) && name == format!("{id}.jpg")
}

fn valid_game_id(id: &str) -> bool {
    !id.is_empty()
        && id.chars().count() <= 64
        && id
            .chars()
            .all(|char| char.is_ascii_alphanumeric() || char == '-')
}

fn is_accent(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 7 && bytes[0] == b'#' && bytes[1..].iter().all(|byte| byte.is_ascii_hexdigit())
}

fn normalize(mut game: Game) -> Game {
    game.id = game.id.trim().to_string();
    game.title = game.title.trim().to_string();
    game.developer = game.developer.trim().to_string();
    game.blurb = game.blurb.trim().to_string();
    game.exe = game.exe.trim().to_string();
    game.accent = game.accent.trim().to_ascii_uppercase();
    game
}

fn validate_library(games: &[Game]) -> Result<(), String> {
    let mut seen = Vec::new();
    for game in games {
        validate_game(game)?;
        if seen.iter().any(|id| id == &game.id) {
            return Err("Two games share the same id.".into());
        }
        seen.push(game.id.clone());
    }
    Ok(())
}

fn artwork_path_for(app: &AppHandle, game: &Game) -> Option<PathBuf> {
    let name = game.artwork.as_ref()?;
    if !valid_artwork_name(&game.id, name) {
        return None;
    }
    let path = artwork_dir(app).ok()?.join(name);
    path.is_file().then_some(path)
}

fn reconcile_pending_epic_uninstalls(app: &AppHandle) -> Result<(), String> {
    let (library_path, state_path) = shelf_paths(app)?;
    let mut library = read_library(&library_path)?;
    let mut state = read_state_file(&state_path);
    if state.pending_epic_uninstalls.is_empty() {
        return Ok(());
    }
    let scan = epic_manifest_directory()
        .map(|directory| scan_epic_manifest_directory(&directory))
        .unwrap_or(EpicManifestScan::Incomplete);
    let result = reconcile_epic_pending(&state.pending_epic_uninstalls, &scan);
    let mut library_changed = !result.removed_game_ids.is_empty();
    library_changed |=
        update_reinstalled_epic_links(&mut library, &result.reinstalled_game_ids, &scan);
    let state_changed = result.pending != state.pending_epic_uninstalls
        || state
            .last_id
            .as_ref()
            .is_some_and(|id| result.removed_game_ids.contains(id));
    apply_epic_reconciliation(&mut library, &mut state, result);
    if library_changed {
        write_json(
            &library_path,
            &LibraryFile {
                version: LIBRARY_VERSION,
                games: library.games.clone(),
            },
        )?;
    }
    if state_changed {
        write_json(&state_path, &state)?;
    }
    if library_changed {
        prune_artwork(app, &library.games);
    }
    Ok(())
}

fn view_for(app: &AppHandle) -> Result<ShelfView, String> {
    let (library_path, state_path) = shelf_paths(app)?;
    let library = read_library(&library_path)?;
    let dlc_parents = gog_dlc_parents();
    let mut dlc_counts: HashMap<&str, usize> = HashMap::new();
    for parent in dlc_parents.values() {
        *dlc_counts.entry(parent.as_str()).or_default() += 1;
    }
    let state = read_state_file(&state_path);
    let last_id = state.last_id.filter(|id| {
        !dlc_parents.contains_key(id) && library.games.iter().any(|game| &game.id == id)
    });
    let games = library
        .games
        .into_iter()
        .filter(|game| !dlc_parents.contains_key(&game.id))
        .map(|game| {
            let ready = program_ready(&game.exe);
            let source = game_source(&game);
            let dlc_count = dlc_counts.get(game.id.as_str()).copied().unwrap_or(0);
            let artwork_path =
                artwork_path_for(app, &game).map(|path| path.to_string_lossy().into_owned());
            GameView {
                id: game.id,
                source,
                title: game.title,
                developer: game.developer,
                blurb: game.blurb,
                exe: game.exe,
                accent: game.accent,
                artwork_path,
                artwork_credit: game.artwork_credit,
                ready,
                dlc_count,
            }
        })
        .collect();
    Ok(ShelfView {
        games,
        last_id,
        theme: state.theme,
        hide_cover_labels: state.hide_cover_labels,
        keep_display_awake: state.keep_display_awake,
        always_animate: state.always_animate,
        pad_mouse: state.pad_mouse,
        controller_scheme: canonical_controller_scheme(&state.controller_scheme),
        language: state.language,
    })
}

fn remember(app: &AppHandle, id: &str) -> Result<(), String> {
    let (library_path, state_path) = shelf_paths(app)?;
    let library = read_library(&library_path)?;
    if !library.games.iter().any(|game| game.id == id) {
        return Err("That game is not on the shelf.".into());
    }
    let mut state = read_state_file(&state_path);
    state.last_id = Some(id.to_string());
    write_json(&state_path, &state)
}

fn prune_artwork(app: &AppHandle, games: &[Game]) {
    let Ok(dir) = artwork_dir(app) else {
        return;
    };
    let keep: Vec<&str> = games
        .iter()
        .filter_map(|game| game.artwork.as_deref())
        .collect();
    let Ok(entries) = fs::read_dir(&dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if name.ends_with(".jpg") && !keep.contains(&name) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

#[tauri::command]
fn set_theme(app: AppHandle, theme: String) -> Result<(), String> {
    if theme != "night" && theme != "skeu" && theme != "famicom" {
        return Err("That theme is not on this device.".into());
    }
    with_shelf(|| {
        let (_, state_path) = shelf_paths(&app)?;
        let mut state = read_state_file(&state_path);
        state.theme = theme;
        write_json(&state_path, &state)
    })
}

#[tauri::command]
fn set_hide_cover_labels(app: AppHandle, hide: bool) -> Result<(), String> {
    with_shelf(|| {
        let (_, state_path) = shelf_paths(&app)?;
        let mut state = read_state_file(&state_path);
        state.hide_cover_labels = hide;
        write_json(&state_path, &state)
    })
}

#[tauri::command]
fn set_keep_display_awake(app: AppHandle, keep: bool) -> Result<(), String> {
    with_shelf(|| {
        let (_, state_path) = shelf_paths(&app)?;
        let mut state = read_state_file(&state_path);
        state.keep_display_awake = keep;
        write_json(&state_path, &state)
    })?;

    if let Some(preference) = app.try_state::<KeepDisplayAwakePreference>() {
        preference.0.store(keep, Ordering::Relaxed);
    }
    if let Some(window) = app.get_webview_window("main") {
        let window_for_main_thread = window.clone();
        let _ = app.run_on_main_thread(move || {
            sync_display_execution_state(&window_for_main_thread, keep);
        });
    }
    Ok(())
}

#[tauri::command]
fn set_always_animate(app: AppHandle, always_animate: bool) -> Result<(), String> {
    with_shelf(|| {
        let (_, state_path) = shelf_paths(&app)?;
        let mut state = read_state_file(&state_path);
        state.always_animate = always_animate;
        write_json(&state_path, &state)
    })
}

#[tauri::command]
fn set_pad_mouse(app: AppHandle, enabled: bool) -> Result<(), String> {
    with_shelf(|| {
        let (_, state_path) = shelf_paths(&app)?;
        let mut state = read_state_file(&state_path);
        state.pad_mouse = enabled;
        write_json(&state_path, &state)
    })?;
    padmouse::set_enabled(&app, enabled);
    Ok(())
}

#[tauri::command]
fn set_controller_scheme(app: AppHandle, scheme: String) -> Result<(), String> {
    if !valid_controller_scheme(&scheme) {
        return Err("That controller label scheme is not supported.".into());
    }
    with_shelf(|| {
        let (_, state_path) = shelf_paths(&app)?;
        let mut state = read_state_file(&state_path);
        state.controller_scheme = scheme;
        write_json(&state_path, &state)
    })
}

#[tauri::command]
fn set_language(app: AppHandle, language: String) -> Result<(), String> {
    if language != "en" && language != "vi" {
        return Err("That language is not supported.".into());
    }
    with_shelf(|| {
        let (_, state_path) = shelf_paths(&app)?;
        let mut state = read_state_file(&state_path);
        state.language = language.clone();
        write_json(&state_path, &state)
    })?;
    padmouse::set_vietnamese(&app, language == "vi");
    Ok(())
}

#[tauri::command]
fn load_shelf(app: AppHandle) -> Result<ShelfView, String> {
    with_shelf(|| {
        reconcile_pending_epic_uninstalls(&app)?;
        view_for(&app)
    })
}

#[tauri::command]
fn save_shelf(app: AppHandle, games: Vec<Game>) -> Result<ShelfView, String> {
    with_shelf(|| {
        let (library_path, state_path) = shelf_paths(&app)?;
        let previous = read_library(&library_path)?;
        let dlc_parents = gog_dlc_parents();
        let hidden_dlc: Vec<Game> = previous
            .games
            .iter()
            .filter(|game| dlc_parents.contains_key(&game.id))
            .cloned()
            .collect();
        let previous_art: HashMap<String, (Option<String>, Option<String>)> = previous
            .games
            .into_iter()
            .map(|game| (game.id, (game.artwork, game.artwork_credit)))
            .collect();

        let mut games: Vec<Game> = games.into_iter().map(normalize).collect();
        for dlc in hidden_dlc {
            if !games.iter().any(|game| game.id == dlc.id) {
                games.push(dlc);
            }
        }
        for game in &mut games {
            if let Some((artwork, credit)) = previous_art.get(&game.id) {
                if game.artwork.is_none() {
                    game.artwork = artwork.clone();
                }
                if game.artwork_credit.is_none() {
                    game.artwork_credit = credit.clone();
                }
            }
        }

        validate_library(&games)?;
        let mut state = read_state_file(&state_path);
        let saved_ids: HashSet<String> = games.iter().map(|game| game.id.clone()).collect();
        state
            .manually_removed_game_ids
            .retain(|id| !saved_ids.contains(id));
        write_json(
            &library_path,
            &LibraryFile {
                version: LIBRARY_VERSION,
                games: games.clone(),
            },
        )?;
        write_json(&state_path, &state)?;
        prune_artwork(&app, &games);
        view_for(&app)
    })
}

#[cfg(windows)]
fn scan_all_installed(
    existing_ids: &HashSet<String>,
    existing_links: &HashSet<String>,
    found: &mut Vec<ScannedGame>,
) {
    scan_steam(existing_ids, existing_links, found);
    scan_epic(existing_ids, existing_links, found);
    scan_epic_v2(existing_ids, existing_links, found);
    scan_gog(existing_ids, existing_links, found);
}

fn custom_game_id(path: &Path) -> String {
    let normalized = normalized_link(&path.to_string_lossy());
    let hash = normalized
        .bytes()
        .fold(0xcbf29ce484222325u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
        });
    format!("custom-{hash:016x}")
}

/// Lowercases a name and drops everything but letters and digits, so
/// `Unins000`, `vc_redist.x64` and `QuickSFV` compare predictably.
fn squashed_name(name: &str) -> String {
    name.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// Installers, uninstallers, redistributables, crash handlers and small
/// utilities that live beside games but are never the game itself.
fn is_utility_program(stem: &str) -> bool {
    const EXACT: &[&str] = &[
        "quicksfv",
        "updater",
        "autoupdate",
        "update",
        "7z",
        "7za",
        "7zfm",
        "winrar",
        "readme",
        "license",
        "eula",
        "website",
        "support",
        "easyanticheat",
        "dotnet",
        "dxdiag",
        "werfault",
        "cleanup",
        "crashpadhandler",
    ];
    const PREFIXES: &[&str] = &[
        "unins",
        "setup",
        "install",
        "dxsetup",
        "directx",
        "dotnetfx",
        "oalinst",
        "physx",
        "vcredist",
        "vcruntime",
    ];
    const CONTAINS: &[&str] = &[
        "uninstall",
        "websetup",
        "redist",
        "crashreport",
        "crashhandler",
        "crashsender",
        "bugreport",
        "notificationhelper",
    ];
    let name = squashed_name(stem);
    EXACT.contains(&name.as_str())
        || PREFIXES.iter().any(|prefix| name.starts_with(prefix))
        || CONTAINS.iter().any(|part| name.contains(part))
}

/// Folders that only hold prerequisites or installer payloads.
fn is_utility_directory(name: &str) -> bool {
    matches!(
        squashed_name(name).as_str(),
        "commonredist"
            | "redist"
            | "redistributable"
            | "redistributables"
            | "directx"
            | "vcredist"
            | "dotnetfx"
            | "installer"
            | "installers"
            | "prerequisites"
    )
}

/// Turns a folder or file name into a readable title:
/// `awesomeGameFirstVol` / `awesome_game-first-vol` become "Awesome Game First
/// Vol". Names that already contain spaces are only tidied, not re-cased.
fn humanize_name(raw: &str) -> String {
    let raw = raw.trim();
    if raw.contains(char::is_whitespace) {
        return raw.split_whitespace().collect::<Vec<_>>().join(" ");
    }
    let chars: Vec<char> = raw.chars().collect();
    let mut spaced = String::with_capacity(raw.len() + 8);
    for (index, &c) in chars.iter().enumerate() {
        let prev = index.checked_sub(1).map(|i| chars[i]);
        let next = chars.get(index + 1).copied();
        match c {
            '_' | '-' => {
                spaced.push(' ');
                continue;
            }
            '.' if !(prev.is_some_and(|p| p.is_ascii_digit())
                && next.is_some_and(|n| n.is_ascii_digit())) =>
            {
                spaced.push(' ');
                continue;
            }
            _ => {}
        }
        if let Some(p) = prev {
            let boundary = (p.is_lowercase() && c.is_uppercase())
                || (p.is_uppercase() && c.is_uppercase() && next.is_some_and(char::is_lowercase))
                || (p.is_alphabetic() && c.is_ascii_digit())
                || (p.is_ascii_digit() && c.is_uppercase());
            if boundary {
                spaced.push(' ');
            }
        }
        spaced.push(c);
    }
    let title = spaced
        .split_whitespace()
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) if first.is_lowercase() => {
                    first.to_uppercase().collect::<String>() + chars.as_str()
                }
                _ => word.to_string(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
    if title.is_empty() {
        raw.to_string()
    } else {
        title
    }
}

/// `games_root` is true for the folder that directly holds game folders (for
/// example `D:\Games`). When a game folder under it yields exactly one program,
/// that program is titled after the folder rather than the executable.
fn scan_custom_directory(
    directory: &Path,
    games_root: bool,
    existing_ids: &HashSet<String>,
    existing_links: &HashSet<String>,
    found: &mut Vec<ScannedGame>,
) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            let name = path.file_name().and_then(|name| name.to_str());
            if name.is_some_and(is_utility_directory) {
                continue;
            }
            let before = found.len();
            scan_custom_directory(&path, false, existing_ids, existing_links, found);
            if games_root && found.len() == before + 1 {
                if let Some(name) = name {
                    let title = humanize_name(name);
                    if !title.is_empty() {
                        found[before].title = title.chars().take(80).collect();
                    }
                }
            }
            continue;
        }
        if !is_executable_file(&path) {
            continue;
        }
        let exe = path.to_string_lossy().into_owned();
        let Some(title) = path.file_stem().and_then(|name| name.to_str()) else {
            continue;
        };
        if is_utility_program(title) {
            continue;
        }
        scan_candidate(
            found,
            existing_ids,
            existing_links,
            custom_game_id(&path),
            humanize_name(title),
            exe,
        );
    }
}

fn discover_custom_games_in_roots(
    drive_roots: &[PathBuf],
    existing_ids: &HashSet<String>,
    existing_links: &HashSet<String>,
) -> Vec<ScannedGame> {
    let mut found = Vec::new();
    for root in drive_roots {
        scan_custom_directory(
            &root.join("Games"),
            true,
            existing_ids,
            existing_links,
            &mut found,
        );
    }
    found
}

#[cfg(windows)]
fn windows_drive_roots() -> Vec<PathBuf> {
    use windows::Win32::Storage::FileSystem::GetLogicalDrives;

    let drives = unsafe { GetLogicalDrives() };
    (0..26)
        .filter(|index| drives & (1 << index) != 0)
        .map(|index| PathBuf::from(format!("{}:\\", char::from(b'A' + index as u8))))
        .collect()
}

#[cfg(not(windows))]
fn windows_drive_roots() -> Vec<PathBuf> {
    Vec::new()
}

#[tauri::command]
async fn scan_custom_games(app: AppHandle) -> Result<Vec<ScannedGame>, String> {
    let (existing_ids, existing_links, manually_removed_game_ids) = with_shelf(|| {
        let (library_path, state_path) = shelf_paths(&app)?;
        let library = read_library(&library_path)?;
        let state = read_state_file(&state_path);
        let existing_ids: HashSet<String> =
            library.games.iter().map(|game| game.id.clone()).collect();
        let existing_links: HashSet<String> = library
            .games
            .iter()
            .filter(|game| !game.exe.trim().is_empty())
            .map(|game| normalized_link(&game.exe))
            .collect();
        let mut suppressed = state.manually_removed_game_ids;
        suppressed.extend(state.ignored_programs.into_iter().map(|program| program.id));
        Ok((existing_ids, existing_links, suppressed))
    })?;
    tauri::async_runtime::spawn_blocking(move || {
        let mut found =
            discover_custom_games_in_roots(&windows_drive_roots(), &existing_ids, &existing_links);
        found.retain(|game| !is_manual_removal_suppressed(&manually_removed_game_ids, &game.id));
        found
    })
    .await
    .map_err(|_| "The custom game scan could not complete.".to_string())
}

#[tauri::command]
async fn scan_installed_games(app: AppHandle) -> Result<Vec<ScannedGame>, String> {
    let (existing_ids, existing_links, manually_removed_game_ids) = with_shelf(|| {
        reconcile_pending_epic_uninstalls(&app)?;
        let (library_path, state_path) = shelf_paths(&app)?;
        let library = read_library(&library_path)?;
        let state = read_state_file(&state_path);
        let existing_ids: HashSet<String> =
            library.games.iter().map(|game| game.id.clone()).collect();
        let existing_links: HashSet<String> = library
            .games
            .iter()
            .filter(|game| !game.exe.trim().is_empty())
            .map(|game| normalized_link(&game.exe))
            .collect();
        Ok((
            existing_ids,
            existing_links,
            state.manually_removed_game_ids,
        ))
    })?;
    tauri::async_runtime::spawn_blocking(move || {
        let mut found = platform::scan_installed_games(&existing_ids, &existing_links);
        found.retain(|game| !is_manual_removal_suppressed(&manually_removed_game_ids, &game.id));
        found
    })
    .await
    .map_err(|_| "The launcher scan could not complete.".to_string())
}

/// Custom-scan ids are `custom-` plus a hex hash; anything else is rejected so
/// this command cannot be used to hide launcher games by guessing their ids.
fn is_custom_scan_id(id: &str) -> bool {
    id.len() <= 64
        && id
            .strip_prefix("custom-")
            .is_some_and(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_hexdigit()))
}

#[tauri::command]
fn ignore_custom_games(app: AppHandle, programs: Vec<IgnoredProgram>) -> Result<(), String> {
    if programs.iter().any(|program| !is_custom_scan_id(&program.id)) {
        return Err("Those programs can't be ignored.".to_string());
    }
    with_shelf(|| {
        let (_, state_path) = shelf_paths(&app)?;
        let mut state = read_state_file(&state_path);
        for program in programs {
            if !state.ignored_programs.iter().any(|known| known.id == program.id) {
                state.ignored_programs.push(program);
            }
        }
        write_json(&state_path, &state)
    })
}

#[tauri::command]
fn list_ignored_programs(app: AppHandle) -> Result<Vec<IgnoredProgram>, String> {
    with_shelf(|| {
        let (_, state_path) = shelf_paths(&app)?;
        Ok(read_state_file(&state_path).ignored_programs)
    })
}

/// Removes one program from the ignored list so the scan can offer it again.
#[tauri::command]
fn restore_ignored_program(app: AppHandle, id: String) -> Result<Vec<IgnoredProgram>, String> {
    with_shelf(|| {
        let (_, state_path) = shelf_paths(&app)?;
        let mut state = read_state_file(&state_path);
        state.ignored_programs.retain(|program| program.id != id);
        write_json(&state_path, &state)?;
        Ok(state.ignored_programs)
    })
}

#[tauri::command]
fn platform_info() -> PlatformInfo {
    #[cfg(windows)]
    {
        PlatformInfo {
            os: "windows",
            target_types: vec!["exe", "lnk"],
            keep_display_awake: true,
            pad_mouse: padmouse::SUPPORTED,
            discovery: discovery::SUPPORTED,
            downloads: downloads::SUPPORTED,
        }
    }
    #[cfg(target_os = "linux")]
    {
        PlatformInfo {
            os: "linux",
            target_types: vec!["executable", "desktop"],
            keep_display_awake: false,
            pad_mouse: padmouse::SUPPORTED,
            discovery: discovery::SUPPORTED,
            downloads: downloads::SUPPORTED,
        }
    }
    #[cfg(target_os = "macos")]
    {
        PlatformInfo {
            os: "macos",
            target_types: vec!["app"],
            keep_display_awake: false,
            pad_mouse: padmouse::SUPPORTED,
            discovery: discovery::SUPPORTED,
            downloads: downloads::SUPPORTED,
        }
    }
}

#[tauri::command]
fn remember_game(app: AppHandle, id: String) -> Result<(), String> {
    with_shelf(|| remember(&app, &id))
}

#[tauri::command]
fn steamgriddb_status(app: AppHandle) -> Result<bool, String> {
    with_shelf(|| {
        let (_, state_path) = shelf_paths(&app)?;
        Ok(read_state_file(&state_path).steamgriddb_key.is_some())
    })
}

#[tauri::command]
fn set_steamgriddb_key(app: AppHandle, key: Option<String>) -> Result<bool, String> {
    with_shelf(|| {
        let (_, state_path) = shelf_paths(&app)?;
        let mut state = read_state_file(&state_path);
        state.steamgriddb_key = match key {
            None => None,
            Some(raw) => {
                let trimmed = raw.trim();
                if trimmed.is_empty() {
                    None
                } else {
                    let looks_valid = (8..=128).contains(&trimmed.len())
                        && trimmed
                            .chars()
                            .all(|char| char.is_ascii_alphanumeric() || char == '-' || char == '_');
                    if !looks_valid {
                        return Err("That API key doesn't look right. Copy it from SteamGridDB preferences.".into());
                    }
                    Some(trimmed.to_string())
                }
            }
        };
        let configured = state.steamgriddb_key.is_some();
        write_json(&state_path, &state)?;
        Ok(configured)
    })
}

#[tauri::command]
fn artwork_image(app: AppHandle, id: String) -> Result<Option<String>, String> {
    with_shelf(|| {
        let (library_path, _) = shelf_paths(&app)?;
        let library = read_library(&library_path)?;
        let Some(game) = library.games.iter().find(|game| game.id == id) else {
            return Ok(None);
        };
        let Some(name) = game.artwork.as_ref() else {
            return Ok(None);
        };
        if !valid_artwork_name(&game.id, name) {
            return Ok(None);
        }
        let path = artwork_dir(&app)?.join(name);
        let Ok(bytes) = fs::read(path) else {
            return Ok(None);
        };
        if bytes.len() > MAX_ART_BYTES {
            return Ok(None);
        }
        Ok(Some(format!(
            "data:image/jpeg;base64,{}",
            BASE64.encode(bytes)
        )))
    })
}

fn http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 5 || !allowed_art_url(attempt.url()) {
                attempt.stop()
            } else {
                attempt.follow()
            }
        }))
        .build()
        .map_err(|error| format!("Couldn't reach the artwork service. {error}"))
}

fn allowed_art_url(url: &reqwest::Url) -> bool {
    if url.scheme() != "https" || url.username() != "" || url.password().is_some() {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    let host = host.to_ascii_lowercase();
    let allowed = |suffix: &str| host == suffix.trim_start_matches('.') || host.ends_with(suffix);
    allowed(".steamgriddb.com") || allowed(".steamstatic.com") || allowed(".gog-statics.com")
}

fn encode_segment(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            encoded.push(byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

async fn sgdb_get<T: DeserializeOwned>(
    client: &reqwest::Client,
    key: &str,
    path: &str,
) -> Result<SgdbEnvelope<T>, String> {
    let response = client
        .get(format!("https://www.steamgriddb.com/api/v2{path}"))
        .bearer_auth(key)
        .send()
        .await
        .map_err(|error| format!("Couldn't reach SteamGridDB. {error}"))?;

    match response.status() {
        status if status.is_success() => {
            let envelope = response
                .json::<SgdbEnvelope<T>>()
                .await
                .map_err(|_| "SteamGridDB sent an answer G-Spot couldn't read.".to_string())?;
            if !envelope.success {
                let detail = envelope
                    .errors
                    .first()
                    .map(String::as_str)
                    .unwrap_or("no result");
                return Err(format!(
                    "SteamGridDB could not complete the request: {detail}."
                ));
            }
            Ok(envelope)
        }
        reqwest::StatusCode::UNAUTHORIZED => {
            Err("SteamGridDB rejected that API key. Check it in Settings.".into())
        }
        reqwest::StatusCode::TOO_MANY_REQUESTS => {
            Err("SteamGridDB is rate limiting. Try again in a minute.".into())
        }
        status => Err(format!("SteamGridDB returned {status}.")),
    }
}

async fn sgdb_resolve_game(
    client: &reqwest::Client,
    key: &str,
    title: &str,
    app_id: Option<&str>,
) -> Result<Option<SgdbGame>, String> {
    if let Some(app_id) = app_id {
        let path = format!("/games/steam/{app_id}");
        match sgdb_get::<SgdbGame>(client, key, &path).await {
            Ok(envelope) => {
                if let Some(game) = envelope.data {
                    return Ok(Some(game));
                }
            }
            Err(error)
                if error.starts_with("SteamGridDB rejected") || error.contains("rate limiting") =>
            {
                return Err(error);
            }
            Err(_) => {}
        }
    }

    let path = format!("/search/autocomplete/{}", encode_segment(title.trim()));
    let envelope = sgdb_get::<Vec<SgdbGame>>(client, key, &path).await?;
    let games = envelope.data.unwrap_or_default();
    let exact = games
        .iter()
        .find(|game| game.name.eq_ignore_ascii_case(title.trim()));
    Ok(exact.or(games.first()).cloned())
}

async fn steam_candidates(client: &reqwest::Client, app_id: &str) -> Vec<ArtCandidate> {
    let mut candidates = Vec::new();
    for (suffix, label) in [
        ("library_600x900_2x.jpg", "Steam portrait 2x"),
        ("library_600x900.jpg", "Steam portrait"),
    ] {
        let url = format!("https://cdn.akamai.steamstatic.com/steam/apps/{app_id}/{suffix}");
        let Ok(response) = client
            .head(&url)
            .timeout(Duration::from_secs(8))
            .send()
            .await
        else {
            continue;
        };
        if !response.status().is_success() {
            continue;
        }
        let width = if suffix.contains("2x") { 600 } else { 300 };
        let height = if suffix.contains("2x") { 900 } else { 450 };
        candidates.push(ArtCandidate {
            id: format!("steam-{width}"),
            source: "steam".into(),
            thumb_url: url.clone(),
            full_url: url,
            width,
            height,
            author: None,
            style: Some(label.into()),
        });
    }
    candidates
}

#[tauri::command]
async fn search_artwork(app: AppHandle, game_id: String) -> Result<ArtSearch, String> {
    let (title, exe, key) = with_shelf(|| {
        let (library_path, state_path) = shelf_paths(&app)?;
        let library = read_library(&library_path)?;
        let game = library
            .games
            .into_iter()
            .find(|game| game.id == game_id)
            .ok_or_else(|| "That game is not on the shelf.".to_string())?;
        let state = read_state_file(&state_path);
        Ok((game.title, game.exe, state.steamgriddb_key))
    })?;

    let client = http_client()?;
    let app_id = steam_app_id(&exe);
    let mut candidates = match app_id.as_deref() {
        Some(app_id) => steam_candidates(&client, app_id).await,
        None => Vec::new(),
    };
    let mut note = None;

    if let Some(key) = key.as_deref() {
        if let Some(game) = sgdb_resolve_game(&client, key, &title, app_id.as_deref()).await? {
            let path = format!(
                "/grids/game/{}?dimensions=600x900&types=static&mimes=image/png,image/jpeg,image/webp&nsfw=false&humor=false&epilepsy=false",
                game.id
            );
            let envelope = sgdb_get::<Vec<SgdbGrid>>(&client, key, &path).await?;
            let grids = envelope.data.unwrap_or_default();
            for grid in grids.into_iter().take(12) {
                let Ok(full_url) = reqwest::Url::parse(&grid.url) else {
                    continue;
                };
                if !allowed_art_url(&full_url) {
                    continue;
                }
                let thumb = if grid.thumb.is_empty() {
                    grid.url.clone()
                } else {
                    grid.thumb
                };
                if !reqwest::Url::parse(&thumb).is_ok_and(|url| allowed_art_url(&url)) {
                    continue;
                }
                candidates.push(ArtCandidate {
                    id: format!("sgdb-{}", grid.id),
                    source: "steamgriddb".into(),
                    thumb_url: thumb,
                    full_url: grid.url,
                    width: grid.width,
                    height: grid.height,
                    author: grid
                        .author
                        .map(|author| author.name)
                        .filter(|name| !name.trim().is_empty()),
                    style: grid.style,
                });
            }
            if candidates.is_empty() {
                note = Some("No portrait cover art found yet. Try adding a SteamGridDB key or another title.".into());
            }
        } else if candidates.is_empty() {
            note = Some(
                "No SteamGridDB match for that title. Check the game's name and try again.".into(),
            );
        }
    } else if candidates.is_empty() {
        note = Some("Add a SteamGridDB API key in Settings to search for cover art.".into());
    }

    Ok(ArtSearch {
        candidates,
        steam_app_id: app_id,
        key_configured: key.is_some(),
        note,
    })
}

fn cover_jpeg(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| "That link did not return a readable image.".to_string())?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(12_000);
    limits.max_image_height = Some(16_000);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let image = reader
        .decode()
        .map_err(|_| "That image is invalid or exceeds G-Spot's image limits.".to_string())?;
    let cover = image
        .resize_to_fill(ART_WIDTH, ART_HEIGHT, image::imageops::FilterType::Lanczos3)
        .to_rgb8();
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(cover)
        .write_to(&mut out, image::ImageFormat::Jpeg)
        .map_err(|_| "That image could not be prepared.".to_string())?;
    Ok(out.into_inner())
}

fn normalize_credit(credit: Option<String>) -> Option<String> {
    credit
        .map(|value| {
            value
                .trim()
                .chars()
                .filter(|char| !char.is_control())
                .take(120)
                .collect()
        })
        .filter(|value: &String| !value.is_empty())
}

fn artwork_revision(game_id: &str, advance: bool) -> Result<u64, String> {
    let mut revisions = ART_REVISIONS
        .lock()
        .map_err(|_| "The shelf is busy.".to_string())?;
    let revision = revisions
        .get_or_insert_with(HashMap::new)
        .entry(game_id.to_string())
        .or_default();
    if advance {
        *revision = revision.wrapping_add(1);
    }
    Ok(*revision)
}

fn automatic_artwork_allowed(has_artwork: bool, expected_revision: u64, revision: u64) -> bool {
    !has_artwork && expected_revision == revision
}

#[tauri::command]
async fn apply_artwork(
    app: AppHandle,
    game_id: String,
    url: String,
    credit: Option<String>,
) -> Result<ShelfView, String> {
    with_shelf(|| artwork_revision(&game_id, true))?;
    apply_artwork_inner(app, game_id, url, credit, None).await
}

async fn apply_artwork_inner(
    app: AppHandle,
    game_id: String,
    url: String,
    credit: Option<String>,
    expected_revision: Option<u64>,
) -> Result<ShelfView, String> {
    let parsed =
        reqwest::Url::parse(&url).map_err(|_| "That artwork link is not valid.".to_string())?;
    if !allowed_art_url(&parsed) {
        return Err("That artwork link is not from a supported source.".into());
    }

    let client = http_client()?;
    let mut response = client
        .get(parsed)
        .send()
        .await
        .map_err(|error| format!("Couldn't download that artwork. {error}"))?;
    if !allowed_art_url(response.url()) {
        return Err("That artwork link redirected to an unsupported source.".into());
    }
    if !response.status().is_success() {
        return Err(format!(
            "Couldn't download that artwork ({}).",
            response.status()
        ));
    }
    if let Some(length) = response.content_length()
        && length > MAX_ART_BYTES as u64
    {
        return Err("That artwork file is too large.".into());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|error| format!("Couldn't download that artwork. {error}"))?
    {
        if bytes.len() + chunk.len() > MAX_ART_BYTES {
            return Err("That artwork file is too large.".into());
        }
        bytes.extend_from_slice(&chunk);
    }

    let jpeg = tauri::async_runtime::spawn_blocking(move || cover_jpeg(&bytes))
        .await
        .map_err(|_| "That image could not be prepared.".to_string())??;
    let credit = normalize_credit(credit);

    with_shelf(|| {
        let (library_path, _) = shelf_paths(&app)?;
        let mut library = read_library(&library_path)?;
        let game = library
            .games
            .iter_mut()
            .find(|game| game.id == game_id)
            .ok_or_else(|| "That game is not on the shelf.".to_string())?;
        if !valid_game_id(&game.id) {
            return Err("That game's id is not valid for artwork storage.".into());
        }
        if let Some(expected) = expected_revision
            && !automatic_artwork_allowed(
                game.artwork.is_some(),
                expected,
                artwork_revision(&game_id, false)?,
            )
        {
            return view_for(&app);
        }

        let dir = artwork_dir(&app)?;
        let name = format!("{}.jpg", game.id);
        let target = dir.join(&name);
        let temporary = dir.join(format!("{}.jpg.tmp", game.id));
        fs::write(&temporary, &jpeg)
            .map_err(|error| format!("Couldn't save that artwork. {error}"))?;
        if target.exists() {
            let _ = fs::remove_file(&target);
        }
        fs::rename(&temporary, &target)
            .map_err(|error| format!("Couldn't save that artwork. {error}"))?;

        game.artwork = Some(name);
        game.artwork_credit = credit;
        write_json(
            &library_path,
            &LibraryFile {
                version: LIBRARY_VERSION,
                games: library.games.clone(),
            },
        )?;
        view_for(&app)
    })
}

#[tauri::command]
async fn auto_artwork(app: AppHandle, game_id: String) -> Result<Option<ShelfView>, String> {
    let revision = with_shelf(|| {
        let (library_path, state_path) = shelf_paths(&app)?;
        if read_state_file(&state_path).steamgriddb_key.is_none() {
            return Ok(None);
        }
        let library = read_library(&library_path)?;
        let game = library
            .games
            .iter()
            .find(|game| game.id == game_id)
            .ok_or_else(|| "That game is not on the shelf.".to_string())?;
        if game.artwork.is_some() {
            return Ok(None);
        }
        Ok(Some(artwork_revision(&game_id, false)?))
    })?;
    let Some(revision) = revision else {
        return Ok(None);
    };
    let search = search_artwork(app.clone(), game_id.clone()).await?;
    let Some(candidate) = search
        .candidates
        .into_iter()
        .find(|candidate| candidate.source == "steamgriddb")
    else {
        return Ok(None);
    };
    let credit = candidate
        .author
        .map(|author| format!("Art by {author} · SteamGridDB"))
        .or_else(|| Some("SteamGridDB".to_string()));
    let shelf =
        apply_artwork_inner(app, game_id, candidate.full_url, credit, Some(revision)).await?;
    Ok(Some(shelf))
}

#[tauri::command]
fn clear_artwork(app: AppHandle, game_id: String) -> Result<ShelfView, String> {
    with_shelf(|| {
        artwork_revision(&game_id, true)?;
        let (library_path, _) = shelf_paths(&app)?;
        let mut library = read_library(&library_path)?;
        let game = library
            .games
            .iter_mut()
            .find(|game| game.id == game_id)
            .ok_or_else(|| "That game is not on the shelf.".to_string())?;
        if !valid_game_id(&game.id) {
            return Err("That game's id is not valid for artwork storage.".into());
        }

        if let Some(name) = game.artwork.take()
            && valid_artwork_name(&game.id, &name)
        {
            let _ = fs::remove_file(artwork_dir(&app)?.join(name));
        }
        game.artwork_credit = None;
        write_json(
            &library_path,
            &LibraryFile {
                version: LIBRARY_VERSION,
                games: library.games.clone(),
            },
        )?;
        view_for(&app)
    })
}

// `async` here only moves the command off the main thread: the pre-launch
// save sync can wait on a network share.
#[tauri::command(async)]
fn launch_game(app: AppHandle, id: String) -> Result<(), String> {
    let game = with_shelf(|| {
        let (library_path, _) = shelf_paths(&app)?;
        let library = read_library(&library_path)?;
        library
            .games
            .into_iter()
            .find(|game| game.id == id)
            .ok_or_else(|| "That game is not on the shelf.".to_string())
    })?;

    let exe = game.exe.trim();
    if exe.is_empty() {
        return Err("Link a program first.".into());
    }

    // Pull the other PC's saves first. This never blocks the launch on failure.
    savesync::before_launch(&app, &game);
    let tracked = match platform::start_program(exe) {
        Ok(tracked) => tracked,
        Err(error) => {
            savesync::launch_untracked(&app, &game);
            return Err(error);
        }
    };
    let _ = app.emit(
        "game-launched",
        GameLaunchEvent {
            tracked: tracked.is_tracked(),
        },
    );
    let _ = with_shelf(|| remember(&app, &id));

    let window = app.get_webview_window("main");
    let was_fullscreen = window
        .as_ref()
        .and_then(|window| window.is_fullscreen().ok())
        .unwrap_or(true);
    // A tracked game keeps the pad for itself; only a handoff leaves the cursor mode on.
    padmouse::set_game_running(&app, tracked.is_tracked());
    if let Some(window) = &window {
        let _ = window.minimize();
    }
    padmouse::refresh(&app);

    if matches!(tracked, platform::LaunchTracking::Detached) {
        savesync::launch_untracked(&app, &game);
        return Ok(());
    }

    if let Some(controller) = app.try_state::<update::UpdateController>() {
        controller.launch_started();
    }
    thread::spawn(move || {
        let _ = platform::wait_for_exit(tracked);
        if let Some(controller) = app.try_state::<update::UpdateController>() {
            controller.launch_ended();
        }
        // Push this session's saves before the window comes back.
        savesync::after_exit(&app, &game);
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.unminimize();
            let _ = window.show();
            if was_fullscreen {
                let _ = window.set_fullscreen(true);
            }
            let _ = window.set_focus();
        }
        padmouse::set_game_running(&app, false);
        let _ = app.emit("game-exited", ());
    });

    Ok(())
}

#[tauri::command]
fn uninstall_plan(app: AppHandle, game_id: String) -> Result<UninstallPlan, String> {
    with_shelf(|| {
        let (library_path, _) = shelf_paths(&app)?;
        let library = read_library(&library_path)?;
        let game = library
            .games
            .iter()
            .find(|game| game.id == game_id)
            .ok_or_else(|| "That game is not on the shelf.".to_string())?;
        platform::uninstall_plan_for(game)
    })
}

#[tauri::command]
fn remove_game(app: AppHandle, game_id: String) -> Result<ShelfView, String> {
    with_shelf(|| {
        let (library_path, state_path) = shelf_paths(&app)?;
        let mut library = read_library(&library_path)?;
        if !library.games.iter().any(|game| game.id == game_id) {
            return Err("That game is no longer on the shelf.".into());
        }
        let mut state = read_state_file(&state_path);
        suppress_manual_removal(&mut state, &game_id);
        let ids = game_and_dlc_removal_ids(&game_id, &gog_dlc_parents());
        remove_game_records(&mut library, &mut state, &ids);
        write_json(
            &library_path,
            &LibraryFile {
                version: LIBRARY_VERSION,
                games: library.games.clone(),
            },
        )?;
        write_json(&state_path, &state)?;
        prune_artwork(&app, &library.games);
        view_for(&app)
    })
}

fn persist_epic_pending_uninstall(
    app: &AppHandle,
    pending: EpicPendingUninstall,
) -> Result<Option<EpicPendingUninstall>, String> {
    with_shelf(|| {
        let (_, state_path) = shelf_paths(app)?;
        let mut state = read_state_file(&state_path);
        let previous = state
            .pending_epic_uninstalls
            .iter()
            .find(|existing| existing.game_id == pending.game_id)
            .cloned();
        mark_epic_uninstall_pending(&mut state, pending);
        write_json(&state_path, &state)?;
        Ok(previous)
    })
}

fn restore_epic_pending_uninstall(
    app: &AppHandle,
    game_id: &str,
    previous: Option<EpicPendingUninstall>,
) -> Result<(), String> {
    with_shelf(|| {
        let (_, state_path) = shelf_paths(app)?;
        let mut state = read_state_file(&state_path);
        restore_epic_pending_after_failed_launch(&mut state, game_id, previous);
        write_json(&state_path, &state)
    })
}

#[tauri::command]
async fn uninstall_game(app: AppHandle, game_id: String) -> Result<UninstallOutcome, String> {
    let (plan, game, dlc_children) = with_shelf(|| {
        let (library_path, _) = shelf_paths(&app)?;
        let library = read_library(&library_path)?;
        let game = library
            .games
            .iter()
            .find(|game| game.id == game_id)
            .cloned()
            .ok_or_else(|| "That game is not on the shelf.".to_string())?;
        let dlc_children = platform::gog_dlc_children(&game_id);
        Ok((platform::uninstall_plan_for(&game)?, game, dlc_children))
    })?;

    let track = plan.source != "Steam";
    let pending_epic = if plan.source == "Epic Games" {
        Some(EpicPendingUninstall {
            game_id: game_id.clone(),
            install_location: plan
                .install_location
                .clone()
                .filter(|location| !location.trim().is_empty())
                .ok_or_else(|| {
                    "The Epic installation location could not be verified.".to_string()
                })?,
        })
    } else {
        None
    };
    let previous_pending_epic = match pending_epic.clone() {
        Some(pending) => Some(persist_epic_pending_uninstall(&app, pending)?),
        None => None,
    };
    let tracked = match platform::start_uninstaller(&plan, track) {
        Ok(tracked) => tracked,
        Err(error) => {
            if let Some(previous) = previous_pending_epic {
                let _ = restore_epic_pending_uninstall(&app, &game_id, previous);
            }
            return Err(error);
        }
    };

    let game_for_check = game.clone();
    let is_epic_uninstall = pending_epic.is_some();
    let completed = tauri::async_runtime::spawn_blocking(move || {
        if let Some(tracked) = tracked {
            let success = platform::wait_for_exit(tracked) == Some(0);
            if !success {
                return false;
            }
        } else {
            // Steam uninstall is confirmed in Steam UI; poll briefly for removal.
            for _ in 0..60 {
                if !platform::game_still_installed(&game_for_check) {
                    return true;
                }
                thread::sleep(Duration::from_secs(2));
            }
            return !platform::game_still_installed(&game_for_check);
        }
        is_epic_uninstall || !platform::game_still_installed(&game_for_check)
    })
    .await
    .map_err(|_| "The uninstaller could not be monitored.".to_string())?;

    if !completed {
        return Err(if plan.quiet {
            "The game still appears installed, so it was kept on your shelf. The silent uninstall did not finish."
                .into()
        } else {
            "The game is still installed, so it was kept on your shelf. Confirm the uninstaller if it is still open."
                .into()
        });
    }

    if let Some(pending) = pending_epic.as_ref() {
        let scan = epic_manifest_directory()
            .map(|directory| scan_epic_manifest_directory(&directory))
            .unwrap_or(EpicManifestScan::Incomplete);
        let confirmed_removed = epic_uninstall_confirmed_removed(pending, &scan);
        reconcile_pending_epic_uninstalls(&app)?;
        if !confirmed_removed {
            return Err(
                "Epic still reports this game, or its install status could not be verified. It was kept on your shelf."
                    .into(),
            );
        }
        let shelf = with_shelf(|| view_for(&app))?;
        return Ok(UninstallOutcome {
            shelf,
            message: format!(
                "{} was uninstalled and removed from your shelf.",
                plan.title
            ),
        });
    }

    let mut ids = vec![game_id.clone()];
    ids.extend(dlc_children);
    let shelf = remove_games_from_library(&app, &ids)?;
    Ok(UninstallOutcome {
        shelf,
        message: format!(
            "{} was uninstalled and removed from your shelf.",
            plan.title
        ),
    })
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let (_, state_path) = shelf_paths(app.handle()).map_err(std::io::Error::other)?;
            let keep_display_awake = read_state_file(&state_path).keep_display_awake;
            app.manage(KeepDisplayAwakePreference(AtomicBool::new(
                keep_display_awake,
            )));
            if let Some(window) = app.get_webview_window("main") {
                sync_display_execution_state(&window, keep_display_awake);
            }
            let startup_state = read_state_file(&state_path);
            let vietnamese = startup_state.language == "vi";
            app.manage(padmouse::PadMouseController::new(
                startup_state.pad_mouse,
                vietnamese,
            ));
            tray::setup(app.handle(), vietnamese)?;
            app.manage(update::UpdateController::new(app.handle()));
            update::schedule_launch_check(app.handle());
            downloads::start_polling(app.handle());
            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::Resized(_) | WindowEvent::Focused(_) => {
                let app = window.app_handle();
                if let Some(webview_window) = app.get_webview_window(window.label()) {
                    sync_display_execution_state_from_app(app, &webview_window);
                }
                padmouse::refresh(app);
            }
            WindowEvent::Destroyed => set_display_execution_state(false),
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            load_shelf,
            save_shelf,
            scan_installed_games,
            scan_custom_games,
            ignore_custom_games,
            list_ignored_programs,
            restore_ignored_program,
            platform_info,
            remember_game,
            launch_game,
            controller_system_details,
            uninstall_plan,
            uninstall_game,
            remove_game,
            set_theme,
            set_hide_cover_labels,
            set_keep_display_awake,
            update::update_status,
            update::update_check,
            update::update_install,
            update::update_cancel,
            update::set_update_check_on_launch,
            tray::minimize_to_tray,
            home_button::home_button_status,
            home_button::set_home_takeover,
            set_always_animate,
            set_pad_mouse,
            set_controller_scheme,
            set_language,
            steamgriddb_status,
            set_steamgriddb_key,
            search_artwork,
            apply_artwork,
            auto_artwork,
            clear_artwork,
            artwork_image,
            discovery::discovery_state,
            discovery::discovery_complete_setup,
            discovery::discovery_artwork,
            discovery::discovery_open_link,
            downloads::downloads_status,
            downloads::downloads_start,
            downloads::downloads_pause,
            downloads::downloads_resume,
            downloads::downloads_cancel,
            downloads::downloads_retry,
            downloads::downloads_open_folder,
            downloads::downloads_remove_files,
            downloads::downloads_exe_choices,
            downloads::downloads_repick_exe,
            savesync::savesync_status,
            savesync::savesync_configure,
            savesync::savesync_refresh_manifest,
            savesync::savesync_enable_game,
            savesync::savesync_enable_all,
            savesync::savesync_remote_games,
            savesync::savesync_run,
            savesync::savesync_resolve,
            savesync::savesync_backups,
            savesync::savesync_restore,
            savesync::savesync_retry_pending,
            savesync::savesync_git_status,
            savesync::savesync_git_pull,
            savesync::savesync_git_push,
            savesync::savesync_git_abort_rebase,
            browse::browse_places,
            browse::browse_directory
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application");
    // The aria2 child is tracked, not detached (the mingw build's --daemon is
    // broken), so the app kills it on the way out.
    app.run(|_, event| {
        if let tauri::RunEvent::Exit = event {
            downloads::shutdown_daemon();
        }
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn automatic_artwork_never_replaces_a_manual_change() {
        assert!(super::automatic_artwork_allowed(false, 0, 0));
        assert!(!super::automatic_artwork_allowed(true, 0, 0));
        assert!(!super::automatic_artwork_allowed(false, 0, 1));
    }
    #[test]
    fn gog_dlc_requires_an_explicit_distinct_parent() {
        assert_eq!(
            super::gog_dependency("1114691340", Some("1237807960")),
            Some(("gog-1114691340".into(), "gog-1237807960".into()))
        );
        assert_eq!(super::gog_dependency("123", None), None);
        assert_eq!(super::gog_dependency("123", Some("0")), None);
        assert_eq!(super::gog_dependency("123", Some("123")), None);
        assert_eq!(super::gog_dependency("123", Some("invalid")), None);
    }
    #[test]
    fn custom_scan_skips_utilities_but_keeps_games() {
        for name in [
            "QuickSFV",
            "dxwebsetup",
            "unins000",
            "Uninstall",
            "vc_redist.x64",
            "VC_redist.x86",
            "setup",
            "UnityCrashHandler64",
            "CrashReportClient",
            "DXSETUP",
            "oalinst",
        ] {
            assert!(super::is_utility_program(name), "{name} should be skipped");
        }
        for name in ["Dispatch", "Hades", "Dead Cells", "Celeste", "UpdaterQuest"] {
            assert!(!super::is_utility_program(name), "{name} should be kept");
        }
        assert!(super::is_utility_directory("_CommonRedist"));
        assert!(super::is_utility_directory("Redist"));
        assert!(!super::is_utility_directory("Dead Cells"));
    }
    #[test]
    fn ignored_programs_survive_a_state_round_trip() {
        let json = r#"{"ignored_programs":[{"id":"custom-00ff","title":"unins000","exe":"C:\\Games\\X\\unins000.exe"}]}"#;
        let state: super::StateFile = serde_json::from_str(json).unwrap();
        assert_eq!(state.ignored_programs.len(), 1);
        assert_eq!(state.ignored_programs[0].title, "unins000");
        let back = serde_json::to_string(&state).unwrap();
        assert!(back.contains("\"ignored_programs\""));
        assert!(super::StateFile::default().ignored_programs.is_empty());
    }
    #[test]
    fn only_custom_scan_ids_can_be_ignored() {
        assert!(super::is_custom_scan_id("custom-00ff12ab34cd56ef"));
        assert!(!super::is_custom_scan_id("custom-"));
        assert!(!super::is_custom_scan_id("custom-xyz"));
        assert!(!super::is_custom_scan_id("gog-123"));
        assert!(!super::is_custom_scan_id("steam-1"));
        assert!(!super::is_custom_scan_id(""));
    }
    #[test]
    fn production_seed_starts_empty() {
        let seed: super::LibraryFile =
            serde_json::from_str(include_str!("../../data/seed-library.json")).unwrap();
        assert_eq!(seed.version, super::LIBRARY_VERSION);
        assert!(seed.games.is_empty());
    }
    use super::*;

    fn game(exe: &str) -> Game {
        Game {
            id: "ridge".into(),
            title: "Ridge".into(),
            developer: "Sample".into(),
            blurb: "A road.".into(),
            exe: exe.into(),
            accent: "#E25B45".into(),
            artwork: None,
            artwork_credit: None,
        }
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

    #[test]
    fn epic_pending_defaults_for_old_state_files() {
        let state: StateFile = serde_json::from_str(r#"{"theme":"night"}"#).unwrap();
        assert!(state.pending_epic_uninstalls.is_empty());
    }

    #[test]
    fn epic_pending_records_round_trip_with_install_location() {
        let mut state = StateFile::default();
        state.pending_epic_uninstalls = vec![pending_epic("epic-orbit", r"C:\Games\Orbit")];

        let serialized = serde_json::to_string(&state).unwrap();
        let decoded: StateFile = serde_json::from_str(&serialized).unwrap();
        assert_eq!(
            decoded.pending_epic_uninstalls,
            state.pending_epic_uninstalls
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
        let mut game = game(r"C:\Old\Orbit.exe");
        game.id = "epic-orbit".into();
        let mut library = LibraryFile {
            version: LIBRARY_VERSION,
            games: vec![game],
        };
        let mut installed = installed_epic("epic-orbit", r"D:\New\Orbit");
        installed.executable = r"D:\New\Orbit\Orbit.exe".into();
        let scan = EpicManifestScan::Complete(vec![installed]);

        let changed = update_reinstalled_epic_links(&mut library, &["epic-orbit".into()], &scan);

        assert!(changed);
        assert_eq!(library.games[0].exe, r"D:\New\Orbit\Orbit.exe");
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
        let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../.superpowers/sdd/2026-11-26-epic-uninstall-recovery/fixtures")
            .join(format!("g-spot-epic-manifest-test-{}", uuid_like_id()));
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

        assert_eq!(scan, EpicManifestScan::Incomplete);
    }

    #[test]
    fn marking_epic_uninstall_pending_replaces_the_original_location() {
        let mut state = StateFile::default();
        mark_epic_uninstall_pending(&mut state, pending_epic("epic-orbit", r"C:\Games\Orbit"));
        mark_epic_uninstall_pending(&mut state, pending_epic("epic-orbit", r"D:\Games\Orbit"));

        assert_eq!(
            state.pending_epic_uninstalls,
            vec![pending_epic("epic-orbit", r"D:\Games\Orbit")]
        );
    }

    #[test]
    fn failed_epic_retry_restores_the_preexisting_pending_record() {
        let original = pending_epic("epic-orbit", r"C:\Games\Orbit");
        let mut state = StateFile::default();
        mark_epic_uninstall_pending(&mut state, original.clone());
        let previous = state.pending_epic_uninstalls.first().cloned();
        mark_epic_uninstall_pending(&mut state, pending_epic("epic-orbit", r"D:\Games\Orbit"));

        restore_epic_pending_after_failed_launch(&mut state, "epic-orbit", previous);

        assert_eq!(state.pending_epic_uninstalls, vec![original]);
    }

    #[test]
    fn applying_epic_reconciliation_removes_only_confirmed_games_and_updates_state() {
        let mut library = LibraryFile {
            version: LIBRARY_VERSION,
            games: vec![
                {
                    let mut orbit = game(r"C:\Games\Orbit\Orbit.exe");
                    orbit.id = "epic-orbit".into();
                    orbit
                },
                {
                    let mut other = game(r"D:\Games\Ridge\Ridge.exe");
                    other.id = "epic-ridge".into();
                    other
                },
            ],
        };
        let mut state = StateFile::default();
        state.last_id = Some("epic-orbit".into());
        state.pending_epic_uninstalls = vec![
            pending_epic("epic-orbit", r"C:\Games\Orbit"),
            pending_epic("epic-ridge", r"D:\Games\Ridge"),
        ];
        let result = EpicReconciliation {
            removed_game_ids: vec!["epic-orbit".into()],
            pending: vec![pending_epic("epic-ridge", r"D:\Games\Ridge")],
            reinstalled_game_ids: Vec::new(),
        };

        apply_epic_reconciliation(&mut library, &mut state, result);

        assert_eq!(
            library
                .games
                .iter()
                .map(|game| game.id.as_str())
                .collect::<Vec<_>>(),
            vec!["epic-ridge"]
        );
        assert_eq!(
            state.pending_epic_uninstalls,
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
        let mut library = LibraryFile {
            version: LIBRARY_VERSION,
            games: vec![
                {
                    let mut orbit = game(r"C:\Games\Orbit\Orbit.exe");
                    orbit.id = "epic-orbit".into();
                    orbit
                },
                {
                    let mut other = game(r"D:\Games\Ridge\Ridge.exe");
                    other.id = "epic-ridge".into();
                    other
                },
            ],
        };
        let mut state = StateFile::default();
        state.last_id = Some("epic-orbit".into());
        state.pending_epic_uninstalls = vec![pending_epic("epic-orbit", r"C:\Games\Orbit")];

        let removed = remove_game_records(&mut library, &mut state, &["epic-orbit".into()]);

        assert!(removed);
        assert_eq!(
            library
                .games
                .iter()
                .map(|game| game.id.as_str())
                .collect::<Vec<_>>(),
            vec!["epic-ridge"]
        );
        assert!(state.pending_epic_uninstalls.is_empty());
        assert_eq!(state.last_id, None);
    }

    #[test]
    fn manual_removal_suppresses_a_detected_game_from_future_launcher_scans() {
        let mut state = StateFile::default();

        suppress_manual_removal(&mut state, "epic-orbit");

        assert!(is_manual_removal_suppressed(
            &state.manually_removed_game_ids,
            "epic-orbit"
        ));
        assert!(!is_manual_removal_suppressed(
            &state.manually_removed_game_ids,
            "steam-123"
        ));
    }

    #[test]
    fn game_source_uses_launcher_id_prefixes_and_custom_fallback() {
        let mut game = game("C:\\Games\\Custom\\Custom.exe");

        game.id = "steam-620".into();
        assert_eq!(game_source(&game), GameSource::Steam);
        game.id = "epic-celeste".into();
        assert_eq!(game_source(&game), GameSource::Epic);
        game.id = "gog-12345".into();
        assert_eq!(game_source(&game), GameSource::Gog);
        game.id = "custom-game".into();
        assert_eq!(game_source(&game), GameSource::Custom);
    }

    #[test]
    fn steam_urls_are_limited_to_a_safe_set() {
        assert!(is_steam_url("steam://rungameid/400"));
        assert!(!is_steam_url("steam://"));
        assert!(!is_steam_url("steam://run/1 & calc"));
        assert!(!is_steam_url("https://example.com"));
    }

    #[cfg(windows)]
    #[test]
    fn windows_platform_accepts_existing_target_types_only() {
        assert!(super::platform::is_supported_target(
            r"C:\Games\Ridge\Ridge.exe"
        ));
        assert!(super::platform::is_supported_target(
            r"C:\Games\Ridge\Ridge.lnk"
        ));
        assert!(super::platform::is_supported_target(
            "steam://rungameid/400"
        ));
        assert!(!super::platform::is_supported_target("https://example.com"));
        assert!(!super::platform::is_supported_target(
            r"C:\Games\Ridge\Ridge.bat"
        ));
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
    fn uninstall_commands_split_without_a_shell() {
        let (path, arguments) = split_uninstall_command(
            r#""C:\Games\Orbit\unins000.exe" /VERYSILENT /DIR="C:\Games\Orbit""#,
        )
        .unwrap();
        assert_eq!(path.to_string_lossy(), "C:\\Games\\Orbit\\unins000.exe");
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

    #[cfg(windows)]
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

    #[cfg(windows)]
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

    #[cfg(windows)]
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

    #[cfg(windows)]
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

    #[cfg(windows)]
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
    fn artwork_urls_are_limited_to_supported_sources() {
        assert!(allowed_art_url(
            &reqwest::Url::parse("https://cdn2.steamgriddb.com/grid/abc.png").unwrap()
        ));
        assert!(allowed_art_url(
            &reqwest::Url::parse(
                "https://cdn.akamai.steamstatic.com/steam/apps/620/library_600x900_2x.jpg"
            )
            .unwrap()
        ));
        assert!(!allowed_art_url(
            &reqwest::Url::parse("http://cdn2.steamgriddb.com/grid/abc.png").unwrap()
        ));
        assert!(!allowed_art_url(
            &reqwest::Url::parse("https://example.com/cover.png").unwrap()
        ));
        assert!(!allowed_art_url(
            &reqwest::Url::parse("https://steamgriddb.com.evil.test/cover.png").unwrap()
        ));
    }

    #[test]
    fn artwork_names_must_match_the_game() {
        assert!(valid_artwork_name("ridge", "ridge.jpg"));
        assert!(!valid_artwork_name("ridge", "other.jpg"));
        assert!(!valid_artwork_name("ridge", "../ridge.jpg"));
        assert!(!valid_artwork_name("../ridge", "../ridge.jpg"));
        assert!(!valid_game_id("../ridge"));
        assert!(!valid_game_id(""));
    }

    #[test]
    fn steamgriddb_search_results_parse() {
        let payload = r#"{
            "success": true,
            "data": [
                { "id": 2611, "name": "Portal 2", "types": ["steam"], "verified": true },
                { "id": 2, "name": "Portal 2 Sixense", "types": ["steam"], "verified": false }
            ]
        }"#;
        let envelope: SgdbEnvelope<Vec<SgdbGame>> = serde_json::from_str(payload).unwrap();
        assert!(envelope.success);
        let games = envelope.data.unwrap();
        assert_eq!(games.len(), 2);
        assert_eq!(games[0].id, 2611);
        assert_eq!(games[0].name, "Portal 2");
    }

    #[test]
    fn steamgriddb_grids_parse() {
        let payload = r#"{
            "success": true,
            "data": [
                {
                    "id": 42,
                    "url": "https://cdn2.steamgriddb.com/grid/abc.png",
                    "thumb": "https://cdn2.steamgriddb.com/thumb/abc.png",
                    "width": 600,
                    "height": 900,
                    "style": "alternate",
                    "author": { "name": "artist", "steam64": "1" }
                }
            ]
        }"#;
        let envelope: SgdbEnvelope<Vec<SgdbGrid>> = serde_json::from_str(payload).unwrap();
        let grids = envelope.data.unwrap();
        assert_eq!(grids[0].id, 42);
        assert_eq!(grids[0].width, 600);
        assert_eq!(
            grids[0].author.as_ref().map(|author| author.name.as_str()),
            Some("artist")
        );
    }

    #[test]
    fn steam_library_vdf_paths_and_unicode_titles_parse() {
        let folders = r#"
            "libraryfolders"
            {
                "0" { "path" "C:\\Program Files (x86)\\Steam" }
                "1" { "path" "D:\\Juegos" }
            }
        "#;
        assert_eq!(
            vdf_values(folders, "path"),
            vec![
                "C:\\Program Files (x86)\\Steam".to_string(),
                "D:\\Juegos".to_string()
            ]
        );
        let manifest = r#""AppState" { "name" "Café: 東京" "appid" "123" }"#;
        assert_eq!(vdf_values(manifest, "name").first().unwrap(), "Café: 東京");
        assert_eq!(vdf_values(manifest, "appid").first().unwrap(), "123");
    }

    #[test]
    fn launcher_scan_ids_are_stable_and_safe() {
        assert_eq!(stable_scan_id("steam", "620"), "steam-620");
        assert_eq!(stable_scan_id("epic", "My.Game 2"), "epic-my-game-2");
        assert!(valid_game_id(&stable_scan_id("gog", "123456")));
    }

    #[test]
    fn launcher_scan_skips_known_ids_and_program_paths() {
        let existing_ids = HashSet::from(["steam-620".to_string()]);
        let existing_links = HashSet::from([normalized_link("C:\\Games\\Orbit\\Orbit.exe")]);
        let mut found = Vec::new();

        scan_candidate(
            &mut found,
            &existing_ids,
            &existing_links,
            "steam-620".into(),
            "Portal 2".into(),
            "steam://rungameid/620".into(),
        );
        scan_candidate(
            &mut found,
            &existing_ids,
            &existing_links,
            "epic-orbit".into(),
            "Orbit".into(),
            "C:\\Games\\Orbit\\Orbit.exe".into(),
        );
        scan_candidate(
            &mut found,
            &existing_ids,
            &existing_links,
            "epic-new".into(),
            "New Game".into(),
            String::new(),
        );

        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, "epic-new");
    }

    fn custom_games_test_directory() -> PathBuf {
        let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../.superpowers/sdd/2026-11-27-custom-games-scan/fixtures")
            .join(format!("g-spot-custom-games-test-{}", uuid_like_id()));
        fs::create_dir_all(&directory).unwrap();
        directory
    }

    #[test]
    fn custom_game_scan_finds_nested_executables_and_shortcuts_only() {
        let drive = custom_games_test_directory();
        let games = drive.join("Games");
        let nested = games.join("Orbit").join("Binaries");
        fs::create_dir_all(&nested).unwrap();
        fs::write(nested.join("Orbit.exe"), b"").unwrap();
        fs::write(games.join("Orbit.lnk"), b"").unwrap();
        fs::write(games.join("readme.txt"), b"").unwrap();
        fs::write(games.join("setup.msi"), b"").unwrap();

        let found = discover_custom_games_in_roots(
            std::slice::from_ref(&drive),
            &HashSet::new(),
            &HashSet::new(),
        );

        assert_eq!(found.len(), 2);
        assert!(found.iter().any(|game| game.title == "Orbit"));
        assert!(found.iter().any(|game| game.exe.ends_with("Orbit.lnk")));
        fs::remove_dir_all(drive).unwrap();
    }

    #[test]
    fn custom_game_scan_ids_are_stable_and_valid() {
        let drive = custom_games_test_directory();
        let game = drive.join("Games").join("Orbit");
        fs::create_dir_all(&game).unwrap();
        let executable = game.join("Orbit.exe");
        fs::write(&executable, b"").unwrap();

        let first = discover_custom_games_in_roots(
            std::slice::from_ref(&drive),
            &HashSet::new(),
            &HashSet::new(),
        );
        let second = discover_custom_games_in_roots(
            std::slice::from_ref(&drive),
            &HashSet::new(),
            &HashSet::new(),
        );

        assert_eq!(first[0].id, second[0].id);
        assert!(valid_game_id(&first[0].id));
        fs::remove_dir_all(drive).unwrap();
    }

    #[test]
    fn custom_game_scan_skips_known_paths_and_duplicate_executables() {
        let drive = custom_games_test_directory();
        let games = drive.join("Games");
        let duplicate = games.join("Orbit");
        fs::create_dir_all(&duplicate).unwrap();
        let executable = duplicate.join("Orbit.exe");
        fs::write(&executable, b"").unwrap();
        fs::create_dir_all(games.join("Orbit-copy")).unwrap();
        fs::write(games.join("Orbit-copy").join("Orbit.exe"), b"").unwrap();
        let known_links = HashSet::from([normalized_link(&executable.to_string_lossy())]);

        let found = discover_custom_games_in_roots(
            std::slice::from_ref(&drive),
            &HashSet::new(),
            &known_links,
        );

        assert_eq!(found.len(), 1);
        assert!(found[0].exe.ends_with("Orbit.exe"));
        assert_ne!(
            normalized_link(&found[0].exe),
            normalized_link(&executable.to_string_lossy())
        );
        fs::remove_dir_all(drive).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn epic_manifest_fields_are_read() {
        let payload = r#"{
            "AppName": "OrbitGame",
            "DisplayName": "Orbit Game",
            "InstallLocation": "C:\\Games\\Orbit",
            "LaunchExecutable": "Binaries\\Win64\\Orbit.exe",
            "bIsApplication": true
        }"#;
        let manifest: EpicManifest = serde_json::from_str(payload).unwrap();
        assert_eq!(manifest.app_name.as_deref(), Some("OrbitGame"));
        assert_eq!(manifest.display_name.as_deref(), Some("Orbit Game"));
        assert_eq!(manifest.is_application, Some(true));
    }

    #[cfg(windows)]
    #[test]
    fn epic_v2_installations_keeps_latest_record_per_id() {
        let text = concat!(
            r#"{"installationId":"AAA","dir":"C:\\Games\\One","launchExecutable":"old.exe","namespace":"ns","itemId":"a"}"#,
            "\n",
            r#"{"installationId":"AAA","dir":"C:\\Games\\One","launchExecutable":"new.exe","namespace":"ns","itemId":"a"}"#,
            "\n",
        );
        let found = epic_v2_installations(text);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].launch_executable.as_deref(), Some("new.exe"));
    }

    #[cfg(windows)]
    #[test]
    fn epic_v2_installations_skips_dlc_and_missing_exe() {
        let text = concat!(
            r#"{"installationId":"DLC","dir":"C:\\Games\\One","launchExecutable":"dlc.exe","namespace":"ns","itemId":"x","tags":["dlc"]}"#,
            "\n",
            r#"{"installationId":"NOEXE","dir":"C:\\Games\\Two","launchExecutable":"","namespace":"ns","itemId":"y"}"#,
            "\n",
        );
        assert!(epic_v2_installations(text).is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn epic_v2_titles_match_namespace_and_item_id() {
        let text = r#"{"items":[{"appId":{"namespaceId":"ns","itemId":"a"},"title":"Real Title"},{"appId":{"namespaceId":"other","itemId":"a"},"title":"Wrong Title"}]}"#;
        let titles = epic_v2_titles(text);
        assert_eq!(titles.get("ns|a").map(String::as_str), Some("Real Title"));
        assert_eq!(
            titles.get("other|a").map(String::as_str),
            Some("Wrong Title")
        );
    }

    #[cfg(windows)]
    #[test]
    fn title_from_executable_falls_back() {
        assert_eq!(
            title_from_executable(r"C:\Games\BadNorth\BadNorth.exe"),
            "Bad North"
        );
    }

    #[test]
    fn humanize_name_splits_and_capitalizes() {
        assert_eq!(humanize_name("awesomeGameFirstVol"), "Awesome Game First Vol");
        assert_eq!(humanize_name("awesome_game-first.vol"), "Awesome Game First Vol");
        assert_eq!(humanize_name("XCOM2"), "XCOM 2");
        assert_eq!(humanize_name("ParserXMLReader"), "Parser XML Reader");
        assert_eq!(humanize_name("Half-Life 2"), "Half-Life 2");
        assert_eq!(humanize_name("Game v1.2"), "Game v1.2");
        assert_eq!(humanize_name("Orbit"), "Orbit");
    }

    #[test]
    fn custom_game_scan_titles_a_single_program_after_its_folder() {
        let drive = custom_games_test_directory();
        let games = drive.join("Games");
        let single = games.join("awesomeGameFirstVol").join("bin");
        let multi = games.join("twoPrograms");
        fs::create_dir_all(&single).unwrap();
        fs::create_dir_all(&multi).unwrap();
        fs::write(single.join("run.exe"), b"").unwrap();
        fs::write(multi.join("alphaLauncher.exe"), b"").unwrap();
        fs::write(multi.join("betaEditor.exe"), b"").unwrap();

        let found = discover_custom_games_in_roots(
            std::slice::from_ref(&drive),
            &HashSet::new(),
            &HashSet::new(),
        );

        let titles: HashSet<&str> = found.iter().map(|game| game.title.as_str()).collect();
        assert_eq!(
            titles,
            HashSet::from(["Awesome Game First Vol", "Alpha Launcher", "Beta Editor"])
        );
        fs::remove_dir_all(drive).unwrap();
    }

    #[test]
    fn covers_are_normalized_to_portrait_jpeg() {
        let source = image::RgbImage::from_fn(1200, 1200, |x, y| {
            image::Rgb([(x % 255) as u8, (y % 255) as u8, 120])
        });
        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(source)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let jpeg = cover_jpeg(&png.into_inner()).unwrap();
        assert_eq!(&jpeg[..2], &[0xFF, 0xD8]);
        let decoded = image::load_from_memory(&jpeg).unwrap();
        assert_eq!(decoded.width(), ART_WIDTH);
        assert_eq!(decoded.height(), ART_HEIGHT);
    }

    #[test]
    fn version_one_libraries_load_without_artwork() {
        let payload = r##"{
            "version": 1,
            "games": [
                {
                    "id": "ridge",
                    "title": "Ridge",
                    "developer": "Sample",
                    "blurb": "A road.",
                    "exe": "",
                    "accent": "#E25B45"
                }
            ]
        }"##;
        let library: LibraryFile = serde_json::from_str(payload).unwrap();
        assert_eq!(library.version, 1);
        assert!(library.games[0].artwork.is_none());
        assert!(library.games[0].artwork_credit.is_none());
    }

    #[test]
    fn library_rejects_bad_colors_and_scripts() {
        assert!(validate_game(&game("")).is_ok());
        assert!(validate_game(&game("steam://rungameid/400")).is_ok());
        #[cfg(windows)]
        assert!(validate_game(&game("C:\\Games\\Ridge\\Ridge.exe")).is_ok());
        #[cfg(target_os = "linux")]
        assert!(validate_game(&game("/home/player/Games/runner")).is_ok());
        #[cfg(target_os = "macos")]
        assert!(validate_game(&game("/Applications/Ridge.app")).is_ok());
        #[cfg(windows)]
        assert!(validate_game(&game("C:\\Games\\Ridge\\run.bat")).is_err());
        #[cfg(target_os = "linux")]
        assert!(validate_game(&game("/home/player/Games/game.exe")).is_err());
        #[cfg(target_os = "macos")]
        assert!(validate_game(&game("/Applications/Ridge.exe")).is_err());
        let mut broken = game("");
        broken.accent = "red".into();
        assert!(validate_game(&broken).is_err());
    }

    #[test]
    fn unknown_themes_fall_back_to_night() {
        assert_eq!(canonical_theme("skeu"), "skeu");
        assert_eq!(canonical_theme("famicom"), "famicom");
        assert_eq!(canonical_theme("night"), "night");
        assert_eq!(canonical_theme("gloss"), "night");
    }

    #[test]
    fn state_file_defaults_keep_display_awake_to_false() {
        let state: StateFile =
            serde_json::from_str(r#"{"last_id":"ridge","theme":"night"}"#).unwrap();
        assert!(!state.keep_display_awake);
    }

    #[test]
    fn state_file_preserves_keep_display_awake() {
        let state: StateFile = serde_json::from_str(
            r#"{"last_id":"ridge","theme":"night","keep_display_awake":true}"#,
        )
        .unwrap();
        assert!(state.keep_display_awake);
    }

    #[test]
    fn state_file_pad_mouse_defaults_off_and_is_preserved() {
        let off: StateFile =
            serde_json::from_str(r#"{"last_id":"ridge","theme":"night"}"#).unwrap();
        assert!(!off.pad_mouse);
        let on: StateFile = serde_json::from_str(
            r#"{"last_id":"ridge","theme":"night","pad_mouse":true}"#,
        )
        .unwrap();
        assert!(serde_json::to_value(on).unwrap()["pad_mouse"].as_bool().unwrap());
    }

    #[test]
    fn state_file_defaults_always_animate_to_false() {
        let state: StateFile =
            serde_json::from_str(r#"{"last_id":"ridge","theme":"night"}"#).unwrap();
        let serialized = serde_json::to_value(state).unwrap();
        assert_eq!(serialized["always_animate"], false);
    }

    #[test]
    fn state_file_preserves_always_animate() {
        let state: StateFile =
            serde_json::from_str(r#"{"last_id":"ridge","theme":"night","always_animate":true}"#)
                .unwrap();
        let serialized = serde_json::to_value(state).unwrap();
        assert_eq!(serialized["always_animate"], true);
    }

    #[test]
    fn state_file_defaults_controller_scheme_to_playstation() {
        let state: StateFile =
            serde_json::from_str(r#"{"last_id":"ridge","theme":"night"}"#).unwrap();
        assert_eq!(state.controller_scheme, "playstation");
    }

    #[test]
    fn controller_scheme_validation_accepts_only_supported_values() {
        assert!(valid_controller_scheme("playstation"));
        assert!(valid_controller_scheme("xbox"));
        assert!(valid_controller_scheme("nintendo"));
        assert!(!valid_controller_scheme("steam"));
    }

    #[test]
    fn execution_state_flags_follow_keep_display_awake_preference() {
        assert_eq!(execution_state_flags(true), 0x8000_0002);
        assert_eq!(execution_state_flags(false), 0x8000_0000);
    }

    #[test]
    fn display_request_requires_enabled_visible_unminimized_window() {
        assert!(should_request_display(true, true, false));
        assert!(!should_request_display(false, true, false));
        assert!(!should_request_display(true, false, false));
        assert!(!should_request_display(true, true, true));
    }

    #[test]
    fn old_state_files_default_new_preferences() {
        let state: super::StateFile =
            serde_json::from_str(r#"{"last_id":"ridge","theme":"night"}"#).unwrap();
        assert!(!state.hide_cover_labels);
        assert_eq!(state.language, "en");
        assert_eq!(super::canonical_language("vi"), "vi");
        assert_eq!(super::canonical_language("unknown"), "en");
    }

    #[test]
    fn battery_percentage_rounds_capacity_ratio_and_caps_at_full() {
        assert_eq!(super::battery_percentage(Some(78), Some(100)), Some(78));
        assert_eq!(super::battery_percentage(Some(3), Some(8)), Some(38));
        assert_eq!(super::battery_percentage(Some(110), Some(100)), Some(100));
    }

    #[test]
    fn battery_percentage_is_unavailable_without_valid_full_capacity() {
        assert_eq!(super::battery_percentage(None, Some(100)), None);
        assert_eq!(super::battery_percentage(Some(50), None), None);
        assert_eq!(super::battery_percentage(Some(50), Some(0)), None);
    }

    #[test]
    fn controller_display_name_prefers_the_physical_device_descriptor() {
        assert_eq!(
            super::preferred_controller_display_name(
                "Xbox 360 Controller for Windows",
                Some("Controller (Ultimate C 2.4G Wireless Controller )")
            ),
            "Ultimate C 2.4G Wireless Controller"
        );
    }

    #[test]
    fn controller_display_name_keeps_system_name_when_device_descriptor_is_missing() {
        assert_eq!(
            super::preferred_controller_display_name("Xbox 360 Controller for Windows", None),
            "Xbox 360 Controller for Windows"
        );
    }
}
