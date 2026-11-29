//! The controller Home (Guide) button: who currently owns it on Windows, and
//! the optional takeover that stops Xbox Game Bar from opening on it.
//!
//! Steam's own Guide overlay is not changed here. Steam's Guide handling lives
//! in Steam, so G-spot only reports when Steam is running.

use crate::{read_state_file, shelf_paths, with_shelf, write_json};
use serde::Serialize;
use tauri::AppHandle;

#[cfg(windows)]
const GAME_BAR_KEY: &str = "Software\\Microsoft\\GameBar";
#[cfg(windows)]
const GAME_BAR_VALUE: &str = "UseNexusForGameBarEnabled";
/// Stored in `gamebar_home_original` when the value did not exist before.
const ORIGINAL_ABSENT: i64 = -1;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeButtonStatus {
    /// True when the Settings row should be shown.
    pub available: bool,
    pub takeover: bool,
    pub game_bar_owns: bool,
    pub steam_running: bool,
}

/// Game Bar owns the Home button when the value is absent (the Windows default)
/// or nonzero.
pub fn game_bar_owns_home(value: Option<u32>) -> bool {
    value.is_none_or(|value| value != 0)
}

/// The registry value to write back when the takeover ends. `None` deletes it.
pub fn takeover_restore_value(original: i64) -> Option<u32> {
    if original == ORIGINAL_ABSENT {
        return None;
    }
    u32::try_from(original).ok()
}

fn status_for(takeover: bool, game_bar_owns: bool, steam_running: bool) -> HomeButtonStatus {
    HomeButtonStatus {
        available: takeover || game_bar_owns || steam_running,
        takeover,
        game_bar_owns,
        steam_running,
    }
}

#[cfg(windows)]
fn read_game_bar_value() -> Option<u32> {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(GAME_BAR_KEY)
        .ok()?
        .get_value::<u32, _>(GAME_BAR_VALUE)
        .ok()
}

#[cfg(windows)]
fn write_game_bar_value(value: Option<u32>) -> Result<(), String> {
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, KEY_SET_VALUE};
    let root = RegKey::predef(HKEY_CURRENT_USER);
    match value {
        Some(value) => {
            let (key, _) = root
                .create_subkey(GAME_BAR_KEY)
                .map_err(|error| format!("Couldn't change the Xbox Game Bar setting. {error}"))?;
            key.set_value(GAME_BAR_VALUE, &value)
                .map_err(|error| format!("Couldn't change the Xbox Game Bar setting. {error}"))
        }
        None => {
            let key = match root.open_subkey_with_flags(GAME_BAR_KEY, KEY_SET_VALUE) {
                Ok(key) => key,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
                Err(error) => {
                    return Err(format!(
                        "Couldn't change the Xbox Game Bar setting. {error}"
                    ));
                }
            };
            match key.delete_value(GAME_BAR_VALUE) {
                Ok(()) => Ok(()),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(error) => Err(format!(
                    "Couldn't change the Xbox Game Bar setting. {error}"
                )),
            }
        }
    }
}

#[cfg(windows)]
fn steam_running() -> bool {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };

    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return false;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut found = false;
        let mut more = Process32FirstW(snapshot, &mut entry).is_ok();
        while more {
            let length = entry
                .szExeFile
                .iter()
                .position(|&unit| unit == 0)
                .unwrap_or(entry.szExeFile.len());
            let name = String::from_utf16_lossy(&entry.szExeFile[..length]);
            if name.eq_ignore_ascii_case("steam.exe") {
                found = true;
                break;
            }
            more = Process32NextW(snapshot, &mut entry).is_ok();
        }
        let _ = CloseHandle(snapshot);
        found
    }
}

#[cfg(windows)]
fn current_status(takeover: bool) -> HomeButtonStatus {
    status_for(
        takeover,
        game_bar_owns_home(read_game_bar_value()),
        steam_running(),
    )
}

#[cfg(not(windows))]
fn current_status(takeover: bool) -> HomeButtonStatus {
    status_for(takeover, false, false)
}

#[tauri::command]
pub fn home_button_status(app: AppHandle) -> Result<HomeButtonStatus, String> {
    let (_, state_path) = shelf_paths(&app)?;
    let state = read_state_file(&state_path);
    Ok(current_status(state.home_takeover))
}

/// Turns the takeover on or off. Turning it on stops Xbox Game Bar from taking
/// the Home button and remembers the original value, so turning it off restores
/// exactly what the user had.
#[tauri::command]
pub fn set_home_takeover(app: AppHandle, enabled: bool) -> Result<HomeButtonStatus, String> {
    #[cfg(not(windows))]
    {
        let _ = (app, enabled);
        return Err("The Home button takeover is only available on Windows.".into());
    }

    #[cfg(windows)]
    {
        with_shelf(|| {
            let (_, state_path) = shelf_paths(&app)?;
            let mut state = read_state_file(&state_path);
            if enabled {
                let current = read_game_bar_value();
                if game_bar_owns_home(current) {
                    if state.gamebar_home_original.is_none() {
                        state.gamebar_home_original =
                            Some(current.map_or(ORIGINAL_ABSENT, i64::from));
                    }
                    write_game_bar_value(Some(0))?;
                }
                state.home_takeover = true;
            } else {
                if let Some(original) = state.gamebar_home_original {
                    write_game_bar_value(takeover_restore_value(original))?;
                }
                state.gamebar_home_original = None;
                state.home_takeover = false;
            }
            write_json(&state_path, &state)?;
            Ok(current_status(state.home_takeover))
        })
    }
}

/// Calls `on_press` when the Home button is pressed on any connected controller,
/// while `is_armed` returns true. Polls XInput's undocumented
/// `XInputGetStateEx` (ordinal 100), the only API that reports the Guide bit.
#[cfg(windows)]
pub fn watch_guide(
    is_armed: impl Fn() -> bool + Send + 'static,
    on_press: impl Fn() + Send + 'static,
) {
    use std::thread;
    use std::time::Duration;

    thread::spawn(move || {
        let Some(get_state) = xinput_get_state_ex() else {
            return;
        };
        // `None` until the first armed sample, so a Home press that was already
        // held when the window was hidden does not restore it straight away.
        let mut previous: Option<bool> = None;
        loop {
            if !is_armed() {
                previous = None;
                thread::sleep(Duration::from_millis(100));
                continue;
            }
            let down = guide_down(get_state);
            match previous {
                None => previous = Some(down),
                Some(was_down) => {
                    if down && !was_down {
                        on_press();
                    }
                    previous = Some(down);
                }
            }
            thread::sleep(Duration::from_millis(30));
        }
    });
}

#[cfg(not(windows))]
pub fn watch_guide(
    _is_armed: impl Fn() -> bool + Send + 'static,
    _on_press: impl Fn() + Send + 'static,
) {
}

#[cfg(windows)]
const XINPUT_GAMEPAD_GUIDE: u16 = 0x0400;

#[cfg(windows)]
#[repr(C)]
#[derive(Default, Clone, Copy)]
struct XInputGamepadEx {
    buttons: u16,
    left_trigger: u8,
    right_trigger: u8,
    thumb_lx: i16,
    thumb_ly: i16,
    thumb_rx: i16,
    thumb_ry: i16,
}

#[cfg(windows)]
#[repr(C)]
#[derive(Default, Clone, Copy)]
struct XInputStateEx {
    packet: u32,
    gamepad: XInputGamepadEx,
}

#[cfg(windows)]
type XInputGetStateEx = unsafe extern "system" fn(u32, *mut XInputStateEx) -> u32;

#[cfg(windows)]
fn xinput_get_state_ex() -> Option<XInputGetStateEx> {
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    use windows::core::{PCSTR, w};

    for dll in [w!("xinput1_4.dll"), w!("xinput1_3.dll")] {
        unsafe {
            let Ok(module) = LoadLibraryW(dll) else {
                continue;
            };
            // Ordinal 100 is passed as a small integer pointer, as GetProcAddress expects.
            if let Some(proc) = GetProcAddress(module, PCSTR(100usize as *const u8)) {
                return Some(std::mem::transmute::<
                    unsafe extern "system" fn() -> isize,
                    XInputGetStateEx,
                >(proc));
            }
        }
    }
    None
}

#[cfg(windows)]
fn guide_down(get_state: XInputGetStateEx) -> bool {
    (0..4u32).any(|slot| {
        let mut state = XInputStateEx::default();
        let connected = unsafe { get_state(slot, &mut state) } == 0;
        connected && (state.gamepad.buttons & XINPUT_GAMEPAD_GUIDE) != 0
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn game_bar_owns_home_when_absent_or_enabled() {
        assert!(game_bar_owns_home(None));
        assert!(game_bar_owns_home(Some(1)));
        assert!(!game_bar_owns_home(Some(0)));
    }

    #[test]
    fn takeover_restores_absent_value_by_deleting_it() {
        assert_eq!(takeover_restore_value(-1), None);
        assert_eq!(takeover_restore_value(0), Some(0));
        assert_eq!(takeover_restore_value(1), Some(1));
        assert_eq!(takeover_restore_value(-5), None);
    }

    #[test]
    fn home_status_is_available_while_any_owner_or_takeover_applies() {
        assert!(!status_for(false, false, false).available);
        assert!(status_for(true, false, false).available);
        assert!(status_for(false, true, false).available);
        assert!(status_for(false, false, true).available);
    }

    #[test]
    fn home_takeover_survives_a_state_round_trip() {
        let json = r#"{"home_takeover":true,"gamebar_home_original":-1}"#;
        let state: super::super::StateFile = serde_json::from_str(json).unwrap();
        assert!(state.home_takeover);
        assert_eq!(state.gamebar_home_original, Some(-1));
        let back = serde_json::to_string(&state).unwrap();
        assert!(back.contains("\"home_takeover\":true"));
        assert!(back.contains("\"gamebar_home_original\":-1"));
    }

    #[test]
    fn absent_original_is_not_written_when_no_takeover_happened() {
        let state: super::super::StateFile = serde_json::from_str("{}").unwrap();
        assert!(!state.home_takeover);
        assert_eq!(state.gamebar_home_original, None);
        let back = serde_json::to_string(&state).unwrap();
        assert!(!back.contains("gamebar_home_original"));
    }
}
