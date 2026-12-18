//! Discovery mode: Tauri commands over the shared `gspot-discovery` crate.
//!
//! Catalog entries are never written to the library. Their covers are cached
//! in `discovery/artwork/`, beside (not inside) the installed games' artwork.

use super::{
    AppHandle, BASE64, MAX_ART_BYTES, allowed_art_url, cover_jpeg, fs, http_client,
    read_state_file, shelf_paths, with_shelf, write_json,
};
use base64::Engine as _;
use gspot_discovery::{
    CatalogGame, Owned, Snapshot, bundled_catalog, catalog_genres, gog_ids_from_library_ids,
    installed_steam_app_ids, snapshot,
};
use serde::Serialize;
use std::path::PathBuf;

/// Whether this build can read hardware and match games.
pub const SUPPORTED: bool = cfg!(windows);

fn cache_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let (library_path, _) = shelf_paths(app)?;
    let dir = library_path.with_file_name("discovery").join("artwork");
    fs::create_dir_all(&dir)
        .map_err(|error| format!("Couldn't open the Discovery cover folder. {error}"))?;
    Ok(dir)
}

/// Cover files are named after the catalog id, which the catalog validator
/// restricts to ASCII letters, digits and `-`, so a name never contains a
/// path separator.
fn cover_name(id: &str) -> Option<String> {
    let valid = (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-');
    valid.then(|| format!("{id}.jpg"))
}

/// Where a game's cover may come from, best first: GOG's own portrait, then
/// Steam's library art.
fn cover_urls(game: &CatalogGame) -> Vec<String> {
    let mut urls = Vec::new();
    if !game.cover_url.is_empty() {
        urls.push(game.cover_url.clone());
    }
    if !game.steam_app_id.is_empty() {
        for file in ["library_600x900_2x.jpg", "library_600x900.jpg"] {
            urls.push(format!(
                "https://cdn.akamai.steamstatic.com/steam/apps/{}/{file}",
                game.steam_app_id
            ));
        }
    }
    urls
}

fn data_url(bytes: &[u8]) -> String {
    format!("data:image/jpeg;base64,{}", BASE64.encode(bytes))
}

async fn download(url: &str) -> Option<Vec<u8>> {
    let parsed = reqwest::Url::parse(url).ok()?;
    if !allowed_art_url(&parsed) {
        return None;
    }
    let mut response = http_client().ok()?.get(parsed).send().await.ok()?;
    if !response.status().is_success() || !allowed_art_url(response.url()) {
        return None;
    }
    if response
        .content_length()
        .is_some_and(|length| length > MAX_ART_BYTES as u64)
    {
        return None;
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        if bytes.len() + chunk.len() > MAX_ART_BYTES {
            return None;
        }
        bytes.extend_from_slice(&chunk);
    }
    Some(bytes)
}

/// Store ids of games already on this PC: shelf games (Steam links and `gog-`
/// ids) plus every installed Steam manifest, so games never added to the shelf
/// count too.
fn owned_games(app: &AppHandle) -> Owned {
    let mut owned = Owned::default();
    #[cfg(windows)]
    owned
        .steam_app_ids
        .extend(installed_steam_app_ids(&super::steam_roots()));
    if let Ok((library_path, _)) = shelf_paths(app)
        && let Ok(library) = with_shelf(|| super::read_library(&library_path))
    {
        owned.steam_app_ids.extend(
            library
                .games
                .iter()
                .filter_map(|game| super::steam_app_id(&game.exe)),
        );
        owned.gog_ids = gog_ids_from_library_ids(library.games.iter().map(|game| game.id.as_str()));
    }
    owned
}

/// What the Discovery screen needs: whether setup was done, the saved genre
/// narrowing, every genre to offer, and the catalog matched against this PC
/// (not narrowed by genre, so the setup screen can count live).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveryState {
    setup_done: bool,
    selected_genres: Vec<String>,
    /// Only games with controller support are shown. On unless turned off.
    controller_only: bool,
    all_genres: Vec<String>,
    snapshot: Snapshot,
}

fn saved_setup(app: &AppHandle) -> Result<(bool, Vec<String>, bool), String> {
    let (_, state_path) = shelf_paths(app)?;
    let state = with_shelf(|| Ok(read_state_file(&state_path)))?;
    Ok((
        state.discovery_setup_done,
        state.discovery_genres,
        state.discovery_controller_only,
    ))
}

/// The bundled catalog matched against this PC, minus games already
/// installed. Hardware is read once.
#[tauri::command]
pub async fn discovery_state(app: AppHandle) -> Result<DiscoveryState, String> {
    let (setup_done, selected_genres, controller_only) = saved_setup(&app)?;
    let owned = owned_games(&app);
    let snapshot =
        tauri::async_runtime::spawn_blocking(move || snapshot(bundled_catalog(), &owned))
            .await
            .map_err(|_| "Couldn't read this PC's hardware.".to_string())?;
    Ok(DiscoveryState {
        setup_done,
        selected_genres,
        controller_only,
        all_genres: catalog_genres(bundled_catalog()),
        snapshot,
    })
}

/// Keeps only genres that exist in the catalog, once each.
fn known_genres(requested: Vec<String>) -> Vec<String> {
    let known = catalog_genres(bundled_catalog());
    let mut kept: Vec<String> = Vec::new();
    for genre in requested.into_iter().take(64) {
        if known.contains(&genre) && !kept.contains(&genre) {
            kept.push(genre);
        }
    }
    kept
}

/// Saves the first-time setup: it is done, narrowed to `genres` (empty = all),
/// and to controller-supported games when `controller_only` is set.
#[tauri::command]
pub fn discovery_complete_setup(
    app: AppHandle,
    genres: Vec<String>,
    controller_only: bool,
) -> Result<Vec<String>, String> {
    let genres = known_genres(genres);
    let (_, state_path) = shelf_paths(&app)?;
    with_shelf(|| {
        let mut state = read_state_file(&state_path);
        state.discovery_setup_done = true;
        state.discovery_genres = genres.clone();
        state.discovery_controller_only = controller_only;
        write_json(&state_path, &state)
    })?;
    Ok(genres)
}

/// A catalog game's portrait cover as a data URL, or `None` when it is not
/// Which browser target a Discovery game opens in. The frontend names them;
/// the address is always built from the bundled catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OpenTarget {
    /// The GOG store page.
    Store,
    /// appnetica.com search.
    Appnetica,
    /// fitgirl-repacks.site search.
    FitGirl,
}

impl OpenTarget {
    fn shared(&self) -> gspot_discovery::OpenTarget {
        match self {
            OpenTarget::Store => gspot_discovery::OpenTarget::Store,
            OpenTarget::Appnetica => gspot_discovery::OpenTarget::Appnetica,
            OpenTarget::FitGirl => gspot_discovery::OpenTarget::FitGirl,
        }
    }

    fn absent(self) -> &'static str {
        match self {
            OpenTarget::Store => "This game has no store page.",
            OpenTarget::Appnetica | OpenTarget::FitGirl => "This game has no name to search for.",
        }
    }
}

/// Opens a Discovery game in the default browser: its GOG store page, or a
/// search for its name on appnetica.com or fitgirl-repacks.site. Only the game
/// id and the target are used; the address comes from the bundled catalog.
#[tauri::command]
pub fn discovery_open_link(id: String, target: OpenTarget) -> Result<(), String> {
    let url = gspot_discovery::open_url_for(bundled_catalog(), &id, target.shared())
        .ok_or_else(|| target.absent().to_string())?;
    open_in_browser(&url)
}

/// The address prefixes Discovery may open: GOG store pages, appnetica
/// searches, and fitgirl-repacks.site searches — exactly the three URLs the
/// shared crate builds from validated catalog data.
fn allowed_browser_url(url: &str) -> bool {
    url.starts_with("https://www.gog.com/")
        || url.starts_with("https://appnetica.com/")
        || url.starts_with("https://fitgirl-repacks.site/")
}

#[cfg(windows)]
fn open_in_browser(url: &str) -> Result<(), String> {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::{HSTRING, w};
    if !allowed_browser_url(url) {
        return Err("That address isn't allowed.".into());
    }
    let target = HSTRING::from(url);
    // SAFETY: all pointers are valid for the call; ShellExecuteW returns a value above 32 on success.
    let result = unsafe { ShellExecuteW(None, w!("open"), &target, None, None, SW_SHOWNORMAL) };
    if result.0 as usize > 32 {
        Ok(())
    } else {
        Err("Couldn't open the page.".into())
    }
}

#[cfg(not(windows))]
fn open_in_browser(_url: &str) -> Result<(), String> {
    Err("Opening browser links isn't supported on this system yet.".into())
}

/// available. Failures are quiet: the card falls back to its monogram.
#[tauri::command]
pub async fn discovery_artwork(app: AppHandle, id: String) -> Result<Option<String>, String> {
    let Some(game) = bundled_catalog().games.iter().find(|game| game.id == id) else {
        return Ok(None);
    };
    let Some(name) = cover_name(&game.id) else {
        return Ok(None);
    };
    let path = cache_dir(&app)?.join(&name);
    if let Ok(bytes) = fs::read(&path)
        && bytes.len() <= MAX_ART_BYTES
    {
        return Ok(Some(data_url(&bytes)));
    }
    for url in cover_urls(game) {
        let Some(bytes) = download(&url).await else {
            continue;
        };
        let Ok(Ok(jpeg)) = tauri::async_runtime::spawn_blocking(move || cover_jpeg(&bytes)).await
        else {
            continue;
        };
        let temporary = path.with_extension("jpg.tmp");
        if fs::write(&temporary, &jpeg).is_ok() {
            let _ = fs::remove_file(&path);
            if fs::rename(&temporary, &path).is_err() {
                let _ = fs::remove_file(&temporary);
            }
        }
        return Ok(Some(data_url(&jpeg)));
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cover_names_accept_only_catalog_style_ids() {
        assert_eq!(
            cover_name("gog-1456460669").as_deref(),
            Some("gog-1456460669.jpg")
        );
        assert_eq!(cover_name(""), None);
        assert_eq!(cover_name("../etc"), None);
        assert_eq!(cover_name("a/b"), None);
        assert_eq!(cover_name(&"a".repeat(65)), None);
    }

    #[test]
    fn cover_urls_stay_on_allowed_hosts_and_prefer_gog() {
        for game in &bundled_catalog().games {
            let urls = cover_urls(game);
            for url in &urls {
                let parsed = reqwest::Url::parse(url).unwrap();
                assert!(allowed_art_url(&parsed), "{url}");
            }
            if !game.cover_url.is_empty() {
                assert_eq!(urls[0], game.cover_url);
            }
        }
    }

    #[test]
    fn every_bundled_game_has_a_safe_cover_name_and_some_cover_source() {
        for game in &bundled_catalog().games {
            assert!(cover_name(&game.id).is_some(), "{}", game.id);
            assert!(
                !cover_urls(game).is_empty(),
                "{} has no cover source",
                game.id
            );
        }
    }

    #[test]
    fn controller_only_is_on_unless_the_state_file_turns_it_off() {
        let fresh: super::super::StateFile = serde_json::from_str("{}").unwrap();
        assert!(fresh.discovery_controller_only, "a missing key means on");
        assert!(super::super::StateFile::default().discovery_controller_only);
        let off: super::super::StateFile =
            serde_json::from_str(r#"{"discovery_controller_only":false}"#).unwrap();
        assert!(!off.discovery_controller_only);
    }

    #[test]
    fn browser_allowlist_covers_every_target_the_crate_builds() {
        assert!(allowed_browser_url(
            "https://www.gog.com/en/game/stardew_valley"
        ));
        assert!(allowed_browser_url(
            "https://appnetica.com/search?term=stardew+valley"
        ));
        assert!(allowed_browser_url(
            "https://fitgirl-repacks.site/?s=stardew+valley"
        ));
        assert!(!allowed_browser_url("http://www.gog.com/en/game/x"));
        assert!(!allowed_browser_url("https://example.com/"));
        assert!(!allowed_browser_url("javascript:alert(1)"));
    }

    #[test]
    fn unknown_and_repeated_genres_are_dropped() {
        let known = catalog_genres(bundled_catalog());
        let Some(first) = known.first().cloned() else {
            return;
        };
        let kept = known_genres(vec![first.clone(), "Not a genre".into(), first.clone()]);
        assert_eq!(kept, vec![first]);
    }
}
