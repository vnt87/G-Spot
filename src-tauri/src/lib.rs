use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::thread;
use tauri::{AppHandle, Manager};

static SHELF_LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Game {
    id: String,
    title: String,
    developer: String,
    blurb: String,
    exe: String,
    accent: String,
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
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GameView {
    id: String,
    title: String,
    developer: String,
    blurb: String,
    exe: String,
    accent: String,
    ready: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ShelfView {
    games: Vec<GameView>,
    last_id: Option<String>,
}

fn shelf_paths(app: &AppHandle) -> Result<(PathBuf, PathBuf), String> {
    let library = if cfg!(debug_assertions) {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data/library.json")
    } else {
        let dir = app.path().app_data_dir().map_err(|error| error.to_string())?;
        fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
        dir.join("library.json")
    };
    let state = library.with_file_name("state.json");
    Ok((library, state))
}

fn with_shelf<T>(work: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    let _guard = SHELF_LOCK.lock().map_err(|_| "The shelf is busy.".to_string())?;
    work()
}

fn read_library(path: &Path) -> Result<LibraryFile, String> {
    if !path.exists() {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        fs::write(path, include_str!("../../data/library.json")).map_err(|error| error.to_string())?;
    }
    let text = fs::read_to_string(path).map_err(|error| format!("Couldn't read {}. {error}", path.display()))?;
    serde_json::from_str(&text).map_err(|error| format!("Couldn't read {}. {error}", path.display()))
}

fn read_state(path: &Path) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str::<StateFile>(&text).ok()?.last_id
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
        && value
            .chars()
            .all(|char| char.is_ascii_alphanumeric() || matches!(char, ':' | '/' | '_' | '-' | '%' | '.'))
}

fn program_ready(exe: &str) -> bool {
    let exe = exe.trim();
    if exe.is_empty() {
        return false;
    }
    if is_steam_url(exe) {
        return true;
    }
    let path = Path::new(exe);
    path.is_file() && is_program_extension(path)
}

fn is_program_extension(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|ext| ext.to_str()).map(|ext| ext.to_ascii_lowercase()),
        Some(ext) if ext == "exe" || ext == "lnk"
    )
}

fn validate_game(game: &Game) -> Result<(), String> {
    if game.id.is_empty() || game.id.chars().count() > 64 || !game.id.chars().all(|char| char.is_ascii_alphanumeric() || char == '-') {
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
    let exe = game.exe.trim();
    if exe.is_empty() || is_steam_url(exe) {
        return Ok(());
    }
    let path = Path::new(exe);
    if !is_program_extension(path) {
        return Err("Link an .exe or a shortcut.".into());
    }
    Ok(())
}

fn is_accent(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 7
        && bytes[0] == b'#'
        && bytes[1..].iter().all(|byte| byte.is_ascii_hexdigit())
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

fn view_for(app: &AppHandle) -> Result<ShelfView, String> {
    let (library_path, state_path) = shelf_paths(app)?;
    let library = read_library(&library_path)?;
    let last_id = read_state(&state_path).filter(|id| library.games.iter().any(|game| &game.id == id));
    let games = library
        .games
        .into_iter()
        .map(|game| {
            let ready = program_ready(&game.exe);
            GameView {
                id: game.id,
                title: game.title,
                developer: game.developer,
                blurb: game.blurb,
                exe: game.exe,
                accent: game.accent,
                ready,
            }
        })
        .collect();
    Ok(ShelfView { games, last_id })
}

fn remember(app: &AppHandle, id: &str) -> Result<(), String> {
    let (library_path, state_path) = shelf_paths(app)?;
    let library = read_library(&library_path)?;
    if !library.games.iter().any(|game| game.id == id) {
        return Err("That game is not on the shelf.".into());
    }
    write_json(&state_path, &StateFile { last_id: Some(id.to_string()) })
}

#[tauri::command]
fn load_shelf(app: AppHandle) -> Result<ShelfView, String> {
    with_shelf(|| view_for(&app))
}

#[tauri::command]
fn save_shelf(app: AppHandle, games: Vec<Game>) -> Result<ShelfView, String> {
    with_shelf(|| {
        let games: Vec<Game> = games.into_iter().map(normalize).collect();
        validate_library(&games)?;
        let (library_path, _) = shelf_paths(&app)?;
        write_json(
            &library_path,
            &LibraryFile { version: 1, games },
        )?;
        view_for(&app)
    })
}

#[tauri::command]
fn remember_game(app: AppHandle, id: String) -> Result<(), String> {
    with_shelf(|| remember(&app, &id))
}

#[tauri::command]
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

    let tracked = start_program(exe)?;
    let _ = with_shelf(|| remember(&app, &id));

    let window = app.get_webview_window("main");
    let was_fullscreen = window
        .as_ref()
        .and_then(|window| window.is_fullscreen().ok())
        .unwrap_or(true);
    if let Some(window) = &window {
        let _ = window.minimize();
    }

    let Some(tracked) = tracked else {
        return Ok(());
    };

    thread::spawn(move || {
        match tracked {
            Tracked::Child(mut child) => {
                let _ = child.wait();
            }
            Tracked::Handle(raw) => wait_for_process(raw),
        }
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.unminimize();
            let _ = window.show();
            if was_fullscreen {
                let _ = window.set_fullscreen(true);
            }
            let _ = window.set_focus();
        }
    });

    Ok(())
}

enum Tracked {
    Child(std::process::Child),
    Handle(isize),
}

fn start_program(exe: &str) -> Result<Option<Tracked>, String> {
    if is_steam_url(exe) {
        shell_open(exe, None, false)?;
        return Ok(None);
    }

    let path = PathBuf::from(exe);
    if !path.is_file() {
        return Err("That program is not on this PC.".into());
    }

    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    match extension.as_str() {
        "exe" => {
            let mut command = Command::new(&path);
            if let Some(directory) = path.parent() {
                command.current_dir(directory);
            }
            let child = command.spawn().map_err(|error| format!("Couldn't start it. {error}"))?;
            Ok(Some(Tracked::Child(child)))
        }
        "lnk" => {
            let handle = shell_open(path.as_os_str(), None, true)?;
            Ok(handle.map(Tracked::Handle))
        }
        _ => Err("Link an .exe or a shortcut.".into()),
    }
}

fn shell_open(file: impl AsRef<std::ffi::OsStr>, directory: Option<&Path>, track: bool) -> Result<Option<isize>, String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let wide = |value: &std::ffi::OsStr| value.encode_wide().chain(Some(0)).collect::<Vec<u16>>();
    let file = wide(file.as_ref());
    let directory = directory.map(|path| wide(path.as_os_str()));
    let verb = wide(std::ffi::OsStr::new("open"));

    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: if track { SEE_MASK_NOCLOSEPROCESS } else { 0 },
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        lpDirectory: directory.as_ref().map(|value| PCWSTR(value.as_ptr())).unwrap_or(PCWSTR::null()),
        nShow: SW_SHOWNORMAL.0 as i32,
        ..Default::default()
    };

    unsafe {
        ShellExecuteExW(&mut info).map_err(|error| format!("Couldn't start it. {error}"))?;
    }

    if !track {
        return Ok(None);
    }

    let raw = info.hProcess.0 as isize;
    if raw == 0 {
        Ok(None)
    } else {
        Ok(Some(raw))
    }
}

fn wait_for_process(raw: isize) {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::Threading::{WaitForSingleObject, INFINITE};

    unsafe {
        let handle = HANDLE(raw as *mut core::ffi::c_void);
        let _ = WaitForSingleObject(handle, INFINITE);
        let _ = CloseHandle(handle);
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![load_shelf, save_shelf, remember_game, launch_game])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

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
        }
    }

    #[test]
    fn steam_urls_are_limited_to_a_safe_set() {
        assert!(is_steam_url("steam://rungameid/400"));
        assert!(!is_steam_url("steam://"));
        assert!(!is_steam_url("steam://run/1 & calc"));
        assert!(!is_steam_url("https://example.com"));
    }

    #[test]
    fn library_rejects_bad_colors_and_scripts() {
        assert!(validate_game(&game("")).is_ok());
        assert!(validate_game(&game("steam://rungameid/400")).is_ok());
        assert!(validate_game(&game("C:\\Games\\Ridge\\Ridge.exe")).is_ok());
        assert!(validate_game(&game("C:\\Games\\Ridge\\run.bat")).is_err());
        let mut broken = game("");
        broken.accent = "red".into();
        assert!(validate_game(&broken).is_err());
    }
}
