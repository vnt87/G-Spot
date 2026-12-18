//! Launcher autoscan: Steam library manifests, Epic manifests (v1 `.item` and
//! the newer installations.jsonl), and GOG registry entries. Ported from the
//! Tauri backend; it is pure filesystem/registry code with no UI dependency.

use serde::Deserialize;
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone)]
pub struct ScannedGame {
    pub id: String,
    pub title: String,
    pub developer: String,
    pub blurb: String,
    pub exe: String,
    pub accent: String,
}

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

fn valid_game_id(id: &str) -> bool {
    crate::library::is_valid_id(id)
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
    value.trim().replace('/', "\\").to_ascii_lowercase()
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

pub(crate) fn steam_roots() -> Vec<PathBuf> {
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

#[derive(Debug, Deserialize)]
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

fn title_from_executable(exe: &str) -> String {
    humanize_name(
        Path::new(exe)
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("Game"),
    )
}

fn epic_v2_data_root() -> Option<PathBuf> {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;

    if let Ok(key) =
        RegKey::predef(HKEY_CURRENT_USER).open_subkey("SOFTWARE\\Epic Games\\EpicGamesLauncher")
        && let Ok(path) = key.get_value::<String, _>("AppDataPath")
    {
        let root = PathBuf::from(path.trim());
        if root.is_dir() {
            return Some(root);
        }
    }

    let fallback = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .map(|base| base.join("com.epicgames.eglv2"))?;
    fallback.is_dir().then_some(fallback)
}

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

fn registry_string(key: &winreg::RegKey, names: &[&str]) -> Option<String> {
    names
        .iter()
        .find_map(|name| key.get_value::<String, _>(name).ok())
}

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
fn squashed(name: &str) -> String {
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
    let name = squashed(stem);
    EXACT.contains(&name.as_str())
        || PREFIXES.iter().any(|prefix| name.starts_with(prefix))
        || CONTAINS.iter().any(|part| name.contains(part))
}

/// Folders that only hold prerequisites or installer payloads.
fn is_utility_directory(name: &str) -> bool {
    matches!(
        squashed(name).as_str(),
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
            if games_root
                && found.len() == before + 1
                && let Some(name) = name
            {
                let title = humanize_name(name);
                if !title.is_empty() {
                    found[before].title = title.chars().take(80).collect();
                }
            }
            continue;
        }
        if !(path.is_file() && crate::library::has_program_extension(&path)) {
            continue;
        }
        if path
            .file_stem()
            .and_then(|name| name.to_str())
            .is_some_and(is_utility_program)
        {
            continue;
        }
        let exe = path.to_string_lossy().into_owned();
        let Some(title) = path.file_stem().and_then(|name| name.to_str()) else {
            continue;
        };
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

fn windows_drive_roots() -> Vec<PathBuf> {
    use windows::Win32::Storage::FileSystem::GetLogicalDrives;

    let drives = unsafe { GetLogicalDrives() };
    (0..26)
        .filter(|index| drives & (1 << index) != 0)
        .map(|index| PathBuf::from(format!("{}:\\", char::from(b'A' + index as u8))))
        .collect()
}

/// Programs found under `<drive>:\Games` on every drive. These are only
/// offered for review; nothing is added until the user confirms.
pub fn scan_custom_games(
    existing_ids: &HashSet<String>,
    existing_links: &HashSet<String>,
    removed: &[String],
) -> Vec<ScannedGame> {
    let mut found = Vec::new();
    for root in windows_drive_roots() {
        scan_custom_directory(
            &root.join("Games"),
            true,
            existing_ids,
            existing_links,
            &mut found,
        );
    }
    found.retain(|game| !removed.iter().any(|id| id == &game.id));
    found
}

/// Scans every supported launcher. `removed` ids were deleted by the user and
/// are never re-imported.
pub fn scan_all(
    existing_ids: &HashSet<String>,
    existing_links: &HashSet<String>,
    removed: &[String],
) -> Vec<ScannedGame> {
    let mut found = Vec::new();
    scan_steam(existing_ids, existing_links, &mut found);
    scan_epic(existing_ids, existing_links, &mut found);
    scan_epic_v2(existing_ids, existing_links, &mut found);
    scan_gog(existing_ids, existing_links, &mut found);
    found.retain(|game| !removed.iter().any(|id| id == &game.id));
    found
}

pub fn normalized(value: &str) -> String {
    normalized_link(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vdf_values_are_found_case_insensitively() {
        let text = "\"AppState\"\n{\n  \"Name\" \"Portal 2\"\n  \"type\" \"game\"\n}";
        assert_eq!(vdf_values(text, "name"), vec!["Portal 2".to_string()]);
    }

    #[test]
    fn stable_ids_are_slugged_and_bounded() {
        assert_eq!(stable_scan_id("epic", "Cel este!"), "epic-cel-este");
        assert!(stable_scan_id("gog", &"x".repeat(200)).len() <= 64);
    }

    #[test]
    fn custom_ids_are_stable_per_path() {
        let a = custom_game_id(Path::new("D:/Games/A/a.exe"));
        assert_eq!(a, custom_game_id(Path::new("d:\\games\\a\\A.EXE")));
        assert!(a.starts_with("custom-") && valid_game_id(&a));
    }

    #[test]
    fn custom_scan_skips_utilities_but_keeps_games() {
        for utility in [
            "QuickSFV",
            "dxwebsetup",
            "unins000",
            "Unins001",
            "uninstall",
            "Uninstall Cyberpunk",
            "vc_redist.x64",
            "VC_redist.x86",
            "vcredist_x64",
            "DXSETUP",
            "Setup",
            "Setup-Game",
            "UnityCrashHandler64",
            "CrashReporter",
            "crashpad_handler",
            "oalinst",
            "dotnetfx35",
            "Updater",
        ] {
            assert!(is_utility_program(utility), "{utility} should be skipped");
        }
        for game in [
            "Hades",
            "Celeste",
            "Cyberpunk2077",
            "DOOMEternalx64vk",
            "Dig Dug",
            "Ridge Racer",
            "Launcher",
            "Game",
            "Setsuna",
        ] {
            assert!(!is_utility_program(game), "{game} should be kept");
        }
        assert!(is_utility_directory("_CommonRedist"));
        assert!(is_utility_directory("DirectX"));
        assert!(!is_utility_directory("Hades"));
    }

    #[test]
    fn custom_scan_walks_past_utilities_on_disk() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("scan-test-{}", std::process::id()));
        let game = root.join("Hades");
        let redist = root.join("_CommonRedist").join("vcredist");
        fs::create_dir_all(&game).unwrap();
        fs::create_dir_all(&redist).unwrap();
        for file in [
            game.join("Hades.exe"),
            game.join("unins000.exe"),
            game.join("QuickSFV.exe"),
            redist.join("Game.exe"),
        ] {
            fs::write(file, b"").unwrap();
        }
        let mut found = Vec::new();
        scan_custom_directory(&root, true, &HashSet::new(), &HashSet::new(), &mut found);
        let _ = fs::remove_dir_all(&root);
        let titles: Vec<&str> = found.iter().map(|game| game.title.as_str()).collect();
        assert_eq!(titles, vec!["Hades"]);
    }

    #[test]
    fn humanize_name_splits_and_capitalizes() {
        assert_eq!(
            humanize_name("awesomeGameFirstVol"),
            "Awesome Game First Vol"
        );
        assert_eq!(
            humanize_name("awesome_game-first.vol"),
            "Awesome Game First Vol"
        );
        assert_eq!(humanize_name("XCOM2"), "XCOM 2");
        assert_eq!(humanize_name("Half-Life 2"), "Half-Life 2");
        assert_eq!(humanize_name("Orbit"), "Orbit");
    }

    #[test]
    fn single_program_is_titled_after_its_game_folder() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("scan-folder-title-{}", std::process::id()));
        let bin = root.join("awesomeGameFirstVol").join("bin");
        fs::create_dir_all(&bin).unwrap();
        fs::write(bin.join("run.exe"), b"").unwrap();
        let mut found = Vec::new();
        scan_custom_directory(&root, true, &HashSet::new(), &HashSet::new(), &mut found);
        let _ = fs::remove_dir_all(&root);
        let titles: Vec<&str> = found.iter().map(|game| game.title.as_str()).collect();
        assert_eq!(titles, vec!["Awesome Game First Vol"]);
    }

    #[test]
    fn gog_dlc_needs_a_real_parent() {
        assert!(gog_dependency("1", Some("2")).is_some());
        assert!(gog_dependency("1", Some("1")).is_none());
        assert!(gog_dependency("1", Some("0")).is_none());
        assert!(gog_dependency("1", None).is_none());
    }

    /// Machine check: `cargo test -- --ignored --nocapture live_scan`.
    #[test]
    #[ignore]
    fn live_scan() {
        let found = scan_all(&HashSet::new(), &HashSet::new(), &[]);
        println!("found {} games", found.len());
        for game in found.iter().take(8) {
            println!("  {} | {} | {}", game.id, game.title, game.exe);
        }
    }
}
