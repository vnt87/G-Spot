//! Cover art: finds portrait candidates (Steam CDN, SteamGridDB), downloads one
//! and normalizes it to a 600x900 JPEG in `artwork/<game-id>.jpg`.
//!
//! Only HTTPS hosts on the allow-list are ever contacted, including across
//! redirects, and downloads are capped at 12 MiB before decoding.

use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

const ART_WIDTH: u32 = 600;
const ART_HEIGHT: u32 = 900;
const MAX_ART_BYTES: u64 = 12 * 1024 * 1024;
/// How many SteamGridDB search hits to try before giving up.
const MAX_GAME_MATCHES: usize = 5;
const USER_AGENT: &str = "G-Spot/0.1 (Windows)";

#[derive(Clone, Debug)]
pub struct Candidate {
    pub url: String,
    pub thumb: String,
    pub credit: String,
    /// Short description shown in the picker, e.g. "Steam portrait" or a style.
    pub label: String,
}

/// `steam://rungameid/<id>` -> the numeric app id.
pub fn steam_app_id(exe: &str) -> Option<String> {
    let lower = exe.trim().to_ascii_lowercase();
    let rest = lower.strip_prefix("steam://rungameid/")?;
    let id: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    (!id.is_empty() && id.len() <= 10).then_some(id)
}

pub fn allowed_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.contains('@') {
        return false; // credentials in the URL
    }
    let host = authority
        .split(':')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let allowed = |suffix: &str| host == suffix.trim_start_matches('.') || host.ends_with(suffix);
    allowed(".steamgriddb.com") || allowed(".steamstatic.com") || allowed(".images.gog-statics.com")
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .user_agent(USER_AGENT)
        .timeout_global(Some(Duration::from_secs(20)))
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::NativeTls)
                // Trust the Windows certificate store. The default (bundled Mozilla
                // roots) disables it and fails for SteamGridDB's certificate chain.
                .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                .build(),
        )
        .max_redirects(0)
        .max_redirects_will_error(false)
        .http_status_as_error(false)
        .build()
        .into()
}

fn encode_segment(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn sgdb_get(agent: &ureq::Agent, key: &str, path: &str) -> Result<Value, String> {
    let mut response = agent
        .get(&format!("https://www.steamgriddb.com/api/v2{path}"))
        .header("Authorization", &format!("Bearer {key}"))
        .call()
        .map_err(|e| format!("Couldn't reach SteamGridDB. {e}"))?;
    match response.status().as_u16() {
        200..=299 => {
            let body: Value = response
                .body_mut()
                .read_json()
                .map_err(|_| "SteamGridDB sent an answer G-Spot couldn't read.".to_string())?;
            if body.get("success").and_then(Value::as_bool) != Some(true) {
                return Err("SteamGridDB could not complete the request.".into());
            }
            Ok(body)
        }
        401 => Err("SteamGridDB rejected that API key.".into()),
        429 => Err("SteamGridDB is rate limiting. Try again in a minute.".into()),
        status => Err(format!("SteamGridDB returned {status}.")),
    }
}

/// SteamGridDB game ids worth trying, best first: the Steam app match, then
/// exact-name search hits, then the other top hits. Several are returned
/// because the first match is sometimes an entry that has no portrait art.
fn sgdb_game_ids(
    agent: &ureq::Agent,
    key: &str,
    title: &str,
    app_id: Option<&str>,
) -> Result<Vec<u64>, String> {
    let mut ids = Vec::new();
    if let Some(app_id) = app_id {
        match sgdb_get(agent, key, &format!("/games/steam/{app_id}")) {
            Ok(body) => {
                if let Some(id) = body.pointer("/data/id").and_then(Value::as_u64) {
                    ids.push(id);
                }
            }
            Err(e) if e.contains("rejected") || e.contains("rate limiting") => return Err(e),
            Err(_) => {}
        }
    }
    let body = sgdb_get(
        agent,
        key,
        &format!("/search/autocomplete/{}", encode_segment(title.trim())),
    )?;
    let hits: Vec<(u64, bool)> = body
        .get("data")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|g| {
            let id = g.get("id").and_then(Value::as_u64)?;
            let exact = g
                .get("name")
                .and_then(Value::as_str)
                .is_some_and(|n| n.eq_ignore_ascii_case(title.trim()));
            Some((id, exact))
        })
        .collect();
    let exact = hits.iter().filter(|(_, exact)| *exact);
    let rest = hits.iter().filter(|(_, exact)| !*exact);
    for (id, _) in exact.chain(rest) {
        if !ids.contains(id) {
            ids.push(*id);
        }
    }
    ids.truncate(MAX_GAME_MATCHES);
    Ok(ids)
}

/// Candidates for a game, best first. SteamGridDB results come first when a
/// key is configured; Steam library portraits are used for Steam links.
pub fn candidates(title: &str, exe: &str, key: Option<&str>) -> Result<Vec<Candidate>, String> {
    let agent = agent();
    let app_id = steam_app_id(exe);
    let mut found = Vec::new();

    if let Some(key) = key {
        for game in sgdb_game_ids(&agent, key, title, app_id.as_deref())? {
            collect_grids(&agent, key, game, &mut found)?;
            if !found.is_empty() {
                break;
            }
        }
    }

    if let Some(app_id) = app_id {
        for suffix in ["library_600x900_2x.jpg", "library_600x900.jpg"] {
            let url = format!("https://cdn.akamai.steamstatic.com/steam/apps/{app_id}/{suffix}");
            let ok = agent
                .head(&url)
                .call()
                .map(|r| r.status().is_success())
                .unwrap_or(false);
            if ok {
                found.push(Candidate {
                    thumb: url.clone(),
                    label: if suffix.contains("2x") {
                        "Steam portrait 2x"
                    } else {
                        "Steam portrait"
                    }
                    .into(),
                    url,
                    credit: "Steam".into(),
                });
            }
        }
    }
    Ok(found)
}

/// Portrait grids for one SteamGridDB game, appended to `found`.
fn collect_grids(
    agent: &ureq::Agent,
    key: &str,
    game: u64,
    found: &mut Vec<Candidate>,
) -> Result<(), String> {
    {
        let body = sgdb_get(
            agent,
            key,
            &format!(
                "/grids/game/{game}?dimensions=600x900,660x930,342x482&types=static&mimes=image/png,image/jpeg,image/webp&nsfw=false&humor=false&epilepsy=false"
            ),
        )?;
        for grid in body
            .get("data")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .take(12)
        {
            let Some(url) = grid.get("url").and_then(Value::as_str) else {
                continue;
            };
            if !allowed_url(url) {
                continue;
            }
            let author = grid
                .pointer("/author/name")
                .and_then(Value::as_str)
                .filter(|n| !n.trim().is_empty());
            let thumb = grid
                .get("thumb")
                .and_then(Value::as_str)
                .filter(|t| allowed_url(t))
                .unwrap_or(url);
            let style = grid.get("style").and_then(Value::as_str).unwrap_or("");
            found.push(Candidate {
                url: url.to_string(),
                thumb: thumb.to_string(),
                label: if style.is_empty() {
                    "SteamGridDB".into()
                } else {
                    style.to_string()
                },
                credit: author
                    .map(|a| format!("Art by {a} · SteamGridDB"))
                    .unwrap_or_else(|| "SteamGridDB".into()),
            });
        }
    }
    Ok(())
}

/// Downloads `url`, following up to 5 redirects that stay on allowed hosts.
fn download(url: &str) -> Result<Vec<u8>, String> {
    let agent = agent();
    let mut current = url.to_string();
    for _ in 0..=5 {
        if !allowed_url(&current) {
            return Err("That artwork link is not from a supported source.".into());
        }
        let mut response = agent
            .get(&current)
            .call()
            .map_err(|e| format!("Couldn't download that artwork. {e}"))?;
        let status = response.status();
        if status.is_redirection() {
            let Some(next) = response
                .headers()
                .get("location")
                .and_then(|v| v.to_str().ok())
            else {
                return Err("Couldn't download that artwork.".into());
            };
            current = next.to_string();
            continue;
        }
        if !status.is_success() {
            return Err(format!("Couldn't download that artwork ({status})."));
        }
        return response
            .body_mut()
            .with_config()
            .limit(MAX_ART_BYTES)
            .read_to_vec()
            .map_err(|_| "That artwork file is too large or unreadable.".to_string());
    }
    Err("That artwork link redirected too many times.".into())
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

/// Raw bytes of a candidate thumbnail (host-checked, size-capped).
pub fn thumbnail(url: &str) -> Result<Vec<u8>, String> {
    download(url)
}

/// Deletes a game's managed cover file, if present.
pub fn remove_cover(dir: &Path, game_id: &str) {
    if crate::library::is_valid_id(game_id) {
        let _ = fs::remove_file(dir.join(format!("{game_id}.jpg")));
    }
}

/// A softened copy of a cover for the shelf backdrop: Gaussian blur plus a
/// slight desaturation, like the old `blur(10px) saturate(0.88)` filter.
/// GPUI has no per-element blur, so it is done once on the CPU.
pub fn blurred_backdrop(jpeg: &[u8]) -> Option<Vec<u8>> {
    let image = image::load_from_memory(jpeg).ok()?;
    // The cover is 600 px wide and shown roughly 3x larger, so 10 px of blur
    // at screen size is about 3 px here.
    let blurred = image.blur(3.2).to_rgb8();
    let mut out = blurred;
    for pixel in out.pixels_mut() {
        let [r, g, b] = pixel.0;
        let luma = 0.2126 * r as f32 + 0.7152 * g as f32 + 0.0722 * b as f32;
        let mix = |c: u8| (luma + (c as f32 - luma) * 0.88).round().clamp(0.0, 255.0) as u8;
        pixel.0 = [mix(r), mix(g), mix(b)];
    }
    let mut buffer = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(out)
        .write_to(&mut buffer, image::ImageFormat::Jpeg)
        .ok()?;
    Some(buffer.into_inner())
}

pub fn artwork_dir(library: &Path) -> PathBuf {
    library.with_file_name("artwork")
}

/// Cover URLs to try for a Discovery game, best first: the catalog's GOG image
/// (only when non-empty and on an allowed host), then Steam's CDN portraits
/// when the game has a Steam AppID (digits only, at most 10).
pub fn discovery_cover_urls(cover_url: &str, steam_app_id: &str) -> Vec<String> {
    let mut urls = Vec::new();
    if !cover_url.is_empty() && allowed_url(cover_url) {
        urls.push(cover_url.to_string());
    }
    if !steam_app_id.is_empty()
        && steam_app_id.len() <= 10
        && steam_app_id.bytes().all(|b| b.is_ascii_digit())
    {
        for file in ["library_600x900_2x.jpg", "library_600x900.jpg"] {
            urls.push(format!(
                "https://cdn.akamai.steamstatic.com/steam/apps/{steam_app_id}/{file}"
            ));
        }
    }
    urls
}

/// A Discovery game's portrait cover: the cached JPEG in `dir`, or a fresh
/// download (host-checked, size-capped, normalized to 600x900) that is then
/// cached as `<catalog id>.jpg`. The id is validated with the library's id
/// rules, so the cache name can never contain a path separator.
pub fn discovery_cover(
    dir: &Path,
    id: &str,
    cover_url: &str,
    steam_app_id: &str,
) -> Result<Vec<u8>, String> {
    if !crate::library::is_valid_id(id) {
        return Err("That game's cover id is not valid.".into());
    }
    let target = dir.join(format!("{id}.jpg"));
    if let Ok(bytes) = fs::read(&target)
        && bytes.len() as u64 <= MAX_ART_BYTES
    {
        return Ok(bytes);
    }
    let mut last_error = "No cover art found.".to_string();
    for url in discovery_cover_urls(cover_url, steam_app_id) {
        match download(&url).and_then(|bytes| cover_jpeg(&bytes)) {
            Ok(jpeg) => {
                if fs::create_dir_all(dir).is_ok() {
                    let temporary = dir.join(format!("{id}.jpg.tmp"));
                    if fs::write(&temporary, &jpeg).is_ok() {
                        let _ = fs::remove_file(&target);
                        if fs::rename(&temporary, &target).is_err() {
                            let _ = fs::remove_file(&temporary);
                        }
                    }
                }
                return Ok(jpeg);
            }
            Err(error) => last_error = error,
        }
    }
    Err(last_error)
}

/// Downloads and stores a cover; returns the managed filename (`<id>.jpg`).
pub fn fetch_and_store(dir: &Path, game_id: &str, url: &str) -> Result<String, String> {
    if !crate::library::is_valid_id(game_id) {
        return Err("That game's id is not valid for artwork storage.".into());
    }
    let jpeg = cover_jpeg(&download(url)?)?;
    fs::create_dir_all(dir).map_err(|e| format!("Couldn't save that artwork. {e}"))?;
    let name = format!("{game_id}.jpg");
    let temporary = dir.join(format!("{game_id}.jpg.tmp"));
    let target = dir.join(&name);
    fs::write(&temporary, &jpeg).map_err(|e| format!("Couldn't save that artwork. {e}"))?;
    let _ = fs::remove_file(&target);
    fs::rename(&temporary, &target).map_err(|e| format!("Couldn't save that artwork. {e}"))?;
    Ok(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_allowed_https_hosts_pass() {
        assert!(allowed_url("https://cdn.akamai.steamstatic.com/a.jpg"));
        assert!(allowed_url("https://cdn2.steamgriddb.com/grid/x.png"));
        assert!(!allowed_url("http://cdn.steamgriddb.com/x.png"));
        assert!(!allowed_url("https://steamgriddb.com.evil.test/x.png"));
        assert!(!allowed_url("https://user@cdn.steamgriddb.com/x.png"));
        assert!(!allowed_url("https://evil.test/cdn.steamgriddb.com"));
    }

    #[test]
    fn gog_image_host_is_allowed_strictly() {
        assert!(allowed_url("https://images.gog-statics.com/abc_196.jpg"));
        assert!(allowed_url("https://cdn.images.gog-statics.com/abc.jpg"));
        assert!(allowed_url("https://images.gog-statics.com:443/abc.jpg"));
        assert!(!allowed_url("http://images.gog-statics.com/abc.jpg"));
        assert!(!allowed_url("https://gog-statics.com/abc.jpg"));
        assert!(!allowed_url(
            "https://evil-images.gog-statics.com.evil.test/a.jpg"
        ));
        assert!(!allowed_url(
            "https://images.gog-statics.com.evil.test/a.jpg"
        ));
        assert!(!allowed_url("https://user@images.gog-statics.com/a.jpg"));
        assert!(!allowed_url(
            "https://evil.test/images.gog-statics.com/a.jpg"
        ));
    }

    #[test]
    fn cover_urls_try_gog_first_then_steam() {
        let gog = "https://images.gog-statics.com/abc_196.jpg";
        let urls = discovery_cover_urls(gog, "620");
        assert_eq!(urls.len(), 3);
        assert_eq!(urls[0], gog);
        assert!(urls[1].contains("/620/library_600x900_2x.jpg"));
        assert_eq!(discovery_cover_urls("", "620").len(), 2);
        assert_eq!(discovery_cover_urls(gog, "").len(), 1);
        assert!(discovery_cover_urls("https://evil.test/a.jpg", "").is_empty());
        assert!(discovery_cover_urls("", "62x").is_empty());
        assert!(discovery_cover_urls("", "12345678901").is_empty());
    }

    #[test]
    fn app_id_comes_from_launch_links() {
        assert_eq!(
            steam_app_id("steam://rungameid/620").as_deref(),
            Some("620")
        );
        assert_eq!(steam_app_id("steam://store/620"), None);
        assert_eq!(steam_app_id("C:\\Games\\a.exe"), None);
    }

    /// Network check: `cargo test -- --ignored live_steam_cover`.
    #[test]
    #[ignore]
    fn live_steam_cover() {
        let found = candidates("Portal 2", "steam://rungameid/620", None).unwrap();
        assert!(!found.is_empty(), "no Steam candidates");
        let dir = std::env::temp_dir().join("gspot-art-test");
        let name = fetch_and_store(&dir, "steam-620", &found[0].url).unwrap();
        let bytes = std::fs::read(dir.join(&name)).unwrap();
        let image = image::load_from_memory(&bytes).unwrap();
        assert_eq!((image.width(), image.height()), (600, 900));
        println!(
            "stored {} bytes at {}",
            bytes.len(),
            dir.join(&name).display()
        );
    }

    /// Network check: `cargo test -- --ignored live_sgdb`. A dummy key should be
    /// rejected by the server (401), which proves the TLS handshake worked.
    #[test]
    #[ignore]
    fn live_sgdb_tls() {
        let error = sgdb_get(&agent(), "dummykey12345678", "/games/steam/620")
            .expect_err("a dummy key must not be accepted");
        println!("sgdb answered: {error}");
        assert!(
            error.contains("rejected"),
            "expected the server to reject the key, got: {error}"
        );
    }
}
