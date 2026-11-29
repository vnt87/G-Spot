//! Who owns the controller's Home (Guide) button, and the switch that stops
//! Xbox Game Bar from opening on it so G-Spot can use it instead. Windows only.
//!
//! Game Bar's controller shortcut is a per-user setting, `UseNexusForGameBarEnabled`
//! under `HKCU\Software\Microsoft\GameBar` (1 or absent = on, 0 = off). Taking
//! Home over writes 0 and remembers the old value in `state.json`, so turning
//! the switch off puts it back exactly. Steam's own Guide overlay is set inside
//! Steam and is not changed from here.

use serde_json::{Map, Value, json};
use std::io::ErrorKind;
use windows::Win32::{
    Foundation::CloseHandle,
    System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    },
};
use winreg::{
    RegKey,
    enums::{HKEY_CURRENT_USER, KEY_WRITE},
};

const GAME_BAR_KEY: &str = r"Software\Microsoft\GameBar";
const GAME_BAR_VALUE: &str = "UseNexusForGameBarEnabled";

/// `state.json` key: true while G-Spot has taken the Home button over.
pub const TAKEOVER_KEY: &str = "home_takeover";
/// `state.json` key: Game Bar's value before the takeover (-1 = absent).
pub const ORIGINAL_KEY: &str = "gamebar_home_original";

/// What is currently claiming the Home button.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Owner {
    pub game_bar: bool,
    pub steam: bool,
}

impl Owner {
    pub fn any(self) -> bool {
        self.game_bar || self.steam
    }
}

pub fn owner() -> Owner {
    Owner {
        // An absent value means the Windows default, which is on.
        game_bar: game_bar_value().is_none_or(|value| value != 0),
        steam: steam_running(),
    }
}

/// Turns Game Bar's controller shortcut off, remembering the old value first.
pub fn take_over(extra: &mut Map<String, Value>) -> Result<(), String> {
    let current = game_bar_value();
    if current != Some(0) {
        if !extra.contains_key(ORIGINAL_KEY) {
            let original = current.map_or(-1, i64::from);
            extra.insert(ORIGINAL_KEY.into(), json!(original));
        }
        set_game_bar(0)?;
    }
    extra.insert(TAKEOVER_KEY.into(), Value::Bool(true));
    Ok(())
}

/// Puts Game Bar's controller shortcut back the way it was before the takeover.
pub fn release(extra: &mut Map<String, Value>) -> Result<(), String> {
    if let Some(original) = extra.get(ORIGINAL_KEY).and_then(Value::as_i64) {
        match original {
            -1 => delete_game_bar()?,
            value => set_game_bar(value as u32)?,
        }
    }
    extra.remove(ORIGINAL_KEY);
    extra.insert(TAKEOVER_KEY.into(), Value::Bool(false));
    Ok(())
}

fn game_bar_value() -> Option<u32> {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(GAME_BAR_KEY)
        .ok()?
        .get_value::<u32, _>(GAME_BAR_VALUE)
        .ok()
}

fn set_game_bar(value: u32) -> Result<(), String> {
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(GAME_BAR_KEY)
        .map_err(|e| e.to_string())?;
    key.set_value(GAME_BAR_VALUE, &value)
        .map_err(|e| e.to_string())
}

fn delete_game_bar() -> Result<(), String> {
    let Ok(key) = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(GAME_BAR_KEY, KEY_WRITE)
    else {
        return Ok(());
    };
    match key.delete_value(GAME_BAR_VALUE) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.to_string()),
    }
}

/// True when a process named `steam.exe` is running.
fn steam_running() -> bool {
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return false;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut found = false;
        if Process32FirstW(snapshot, &mut entry).is_ok() {
            loop {
                if exe_name(&entry.szExeFile).eq_ignore_ascii_case("steam.exe") {
                    found = true;
                    break;
                }
                if Process32NextW(snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snapshot);
        found
    }
}

fn exe_name(units: &[u16]) -> String {
    let end = units.iter().position(|&u| u == 0).unwrap_or(units.len());
    String::from_utf16_lossy(&units[..end])
}
