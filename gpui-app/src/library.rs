//! Library storage and validation. Reads and writes the same `library.json`
//! (schema v1/v2) the Tauri build used, preserving fields this crate doesn't
//! model yet (artwork, source, ...), so both builds can share a library.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub const ACCENTS: [&str; 6] = [
    "#E25B45", "#2F8F86", "#E0A045", "#6A7FDB", "#C65B9B", "#7BAF4F",
];

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Game {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub developer: String,
    #[serde(default)]
    pub blurb: String,
    #[serde(default)]
    pub exe: String,
    pub accent: String,
    /// Fields owned by other versions of the app; round-tripped untouched.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Game {
    /// True for a safe `steam://` URL, or an existing `.exe` / `.lnk` file.
    pub fn ready(&self) -> bool {
        let exe = self.exe.trim();
        if is_steam_url(exe) {
            return true;
        }
        let path = Path::new(exe);
        has_program_extension(path) && path.is_file()
    }

    /// Managed cover filename (`<id>.jpg`), as stored by the Tauri build.
    pub fn artwork(&self) -> Option<&str> {
        self.extra
            .get("artwork")
            .and_then(Value::as_str)
            .filter(|name| *name == format!("{}.jpg", self.id))
    }

    pub fn set_artwork(&mut self, artwork: Option<(String, String)>) {
        match artwork {
            Some((name, credit)) => {
                self.extra.insert("artwork".into(), Value::String(name));
                self.extra
                    .insert("artworkCredit".into(), Value::String(credit));
            }
            None => {
                self.extra.remove("artwork");
                self.extra.remove("artworkCredit");
            }
        }
    }
}

#[derive(Serialize, Deserialize)]
struct LibraryFile {
    #[serde(default)]
    version: u32,
    #[serde(default)]
    games: Vec<Game>,
}

pub fn has_program_extension(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref(),
        Some("exe" | "lnk")
    )
}

/// `steam://` links are limited to a tiny alphabet so they can never carry
/// shell metacharacters.
pub fn is_steam_url(value: &str) -> bool {
    value.to_ascii_lowercase().starts_with("steam://")
        && value.len() > "steam://".len()
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '/' | '_' | '-' | '%' | '.'))
}

pub fn is_valid_id(id: &str) -> bool {
    (1..=64).contains(&id.len()) && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

pub fn is_valid_accent(accent: &str) -> bool {
    accent.len() == 7
        && accent.starts_with('#')
        && accent[1..].chars().all(|c| c.is_ascii_hexdigit())
}

pub fn validate(games: &mut [Game]) -> Result<(), String> {
    let mut seen = std::collections::HashSet::new();
    for game in games.iter_mut() {
        game.title = game.title.trim().to_string();
        game.developer = game.developer.trim().to_string();
        game.blurb = game.blurb.trim().to_string();
        game.exe = game.exe.trim().to_string();
        game.accent = game.accent.trim().to_uppercase();
        if !is_valid_id(&game.id) {
            return Err("A game has an invalid id.".into());
        }
        if !seen.insert(game.id.clone()) {
            return Err("Game ids must be unique.".into());
        }
        if game.title.is_empty() || game.title.chars().count() > 80 {
            return Err("A title is required and must be 80 characters or fewer.".into());
        }
        if game.developer.chars().count() > 80 || game.blurb.chars().count() > 180 {
            return Err("Developer or blurb is too long.".into());
        }
        if !is_valid_accent(&game.accent) {
            return Err("Accent must look like #RRGGBB.".into());
        }
        let exe = &game.exe;
        if !exe.is_empty() && !is_steam_url(exe) && !has_program_extension(Path::new(exe)) {
            return Err("Link an .exe, a shortcut, or a Steam game.".into());
        }
    }
    Ok(())
}

/// Dev builds use the repo's `data/` folder (like the Tauri build); release
/// builds use the app-data folder Tauri chose, so existing libraries load.
pub fn library_path() -> PathBuf {
    if cfg!(debug_assertions) {
        return PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data/library.json");
    }
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("com.dmote.launcher").join("library.json")
}

pub fn load(path: &Path) -> Result<Vec<Game>, String> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let text = fs::read_to_string(path).map_err(|e| format!("Couldn't read the library. {e}"))?;
    let mut file: LibraryFile =
        serde_json::from_str(&text).map_err(|e| format!("The library file is damaged. {e}"))?;
    validate(&mut file.games)?;
    Ok(file.games)
}

pub fn save(path: &Path, games: &[Game]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let file = LibraryFile {
        version: 2,
        games: games.to_vec(),
    };
    let mut text = serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?;
    text.push('\n');
    fs::write(path, text).map_err(|e| format!("Couldn't save the library. {e}"))
}

pub fn new_id(existing: &[Game]) -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut id = format!("game-{nanos:x}");
    while existing.iter().any(|g| g.id == id) {
        id.push('x');
    }
    id
}

pub fn title_from_path(path: &Path) -> String {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("New game");
    let title: String = stem
        .chars()
        .map(|c| if c == '_' || c == '-' { ' ' } else { c })
        .collect();
    title.trim().chars().take(80).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(exe: &str) -> Game {
        Game {
            id: "a-1".into(),
            title: "T".into(),
            developer: String::new(),
            blurb: String::new(),
            exe: exe.into(),
            accent: "#e25b45".into(),
            extra: Map::new(),
        }
    }

    #[test]
    fn steam_urls_are_restricted() {
        assert!(is_steam_url("steam://rungameid/400"));
        assert!(!is_steam_url("steam://"));
        assert!(!is_steam_url("steam://run/1 & calc"));
        assert!(!is_steam_url("http://example.com"));
    }

    #[test]
    fn validation_normalizes_and_rejects() {
        let mut ok = vec![game("")];
        validate(&mut ok).unwrap();
        assert_eq!(ok[0].accent, "#E25B45");
        assert!(validate(&mut [game("notepad.txt")]).is_err());
        let mut dup = vec![game(""), game("")];
        assert!(validate(&mut dup).is_err());
        let mut bad = game("");
        bad.id = "has space".into();
        assert!(validate(&mut [bad]).is_err());
    }

    #[test]
    fn unknown_fields_round_trip() {
        let text = r##"{"version":2,"games":[{"id":"x","title":"X","accent":"#112233","source":"steam","artworkPath":"x.jpg"}]}"##;
        let file: LibraryFile = serde_json::from_str(text).unwrap();
        let out = serde_json::to_string(&file).unwrap();
        assert!(out.contains("artworkPath") && out.contains("steam"));
    }
}
