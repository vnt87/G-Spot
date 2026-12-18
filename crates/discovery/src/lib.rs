//! Discovery mode core, shared by the Tauri and GPUI editions.
//!
//! Detects this machine's hardware, maps it onto a coarse capability scale and
//! matches it against a catalog of games that are not installed. There is no
//! network access here: callers decide where a catalog comes from.
//!
//! Matching is an estimate. See `classify` for the scale and
//! `docs/adr/0004-discovery-tier-matching.md` for why it is tiered.

mod classify;
mod probe;
pub mod requirements_text;

use std::collections::HashSet;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

pub use classify::{Confidence, MAX_TIER, MIN_TIER, Tiered, classify_cpu, classify_gpu};
pub use probe::{GpuInfo, Hardware, detect, detect_cached};

/// Newest catalog schema this build understands. Schema 2 adds `fitgirlMagnet`.
pub const SCHEMA_VERSION: u32 = 2;
/// Largest catalog accepted, in bytes. Applies to bundled and downloaded files.
pub const MAX_CATALOG_BYTES: usize = 1024 * 1024;
const MAX_GAMES: usize = 2000;

const BUNDLED: &str = include_str!("../../../catalog/discovery/catalog.json");

// ------------------------------------------------------------ catalog

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Requirements {
    pub cpu_tier: u8,
    pub gpu_tier: u8,
    pub ram_gb: u32,
    /// 10 or 11.
    pub windows: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CatalogGame {
    pub id: String,
    pub title: String,
    pub developer: String,
    pub blurb: String,
    pub accent: String,
    /// Steam AppID (digits) or empty. Finds Steam cover art and installed copies.
    #[serde(default)]
    pub steam_app_id: String,
    /// GOG product id (digits) or empty. Finds installed copies.
    #[serde(default)]
    pub gog_id: String,
    /// Portrait cover on GOG's image host, or empty (then the Steam cover is used).
    #[serde(default)]
    pub cover_url: String,
    /// GOG store page slug (lowercase letters, digits, `_`, `-`), or empty.
    #[serde(default)]
    pub store_slug: String,
    /// FitGirl repack magnet link, or empty. The download flow is the only
    /// consumer; see `download_magnet`.
    #[serde(default)]
    pub fitgirl_magnet: String,
    /// Store genres, used by the setup screen's filter.
    #[serde(default)]
    pub genres: Vec<String>,
    /// The store lists controller support. GOG has one flag, so this cannot
    /// tell full support from partial.
    #[serde(default)]
    pub controller: bool,
    pub minimum: Requirements,
    pub recommended: Option<Requirements>,
    /// Where the requirement figures came from (maintainer note).
    #[serde(default)]
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Catalog {
    pub schema: u32,
    /// Increases with every published catalog; newer wins.
    pub revision: u32,
    pub games: Vec<CatalogGame>,
}

fn valid_id(id: &str) -> bool {
    (1..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// Covers may only come from GOG's image host, over https, with no credentials.
pub fn valid_cover_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://images.gog-statics.com/") else {
        return false;
    };
    url.len() <= 300
        && !rest.contains('@')
        && rest
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/._-{}".contains(&b))
}

/// A GOG store slug: short, lowercase ASCII letters, digits, `_` and `-` only.
pub fn valid_store_slug(slug: &str) -> bool {
    !slug.is_empty()
        && slug.len() <= 120
        && slug
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

/// A FitGirl magnet link: `magnet:?xt=urn:btih:` followed by a 40-character
/// hex or 32-character base32 info-hash, then any `&` parameters. Only the
/// shape is checked; names and trackers pass through untouched.
pub fn valid_magnet(magnet: &str) -> bool {
    const PREFIX: &str = "magnet:?xt=urn:btih:";
    if magnet.is_empty() || magnet.len() > 500 || !magnet.starts_with(PREFIX) {
        return false;
    }
    let rest = &magnet[PREFIX.len()..];
    let (hash, params) = match rest.find('&') {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, ""),
    };
    let hash_ok = (hash.len() == 40 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
        || {
            let lower = hash.to_ascii_lowercase();
            lower.len() == 32
                && lower
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || (b'2'..=b'7').contains(&b))
        };
    hash_ok && params.bytes().all(|b| (0x20..0x7f).contains(&b))
}

/// The game's GOG store page, built only from the validated slug. `None` when
/// the catalog has no usable slug, so nothing unchecked ever reaches a browser.
pub fn store_url(game: &CatalogGame) -> Option<String> {
    valid_store_slug(&game.store_slug)
        .then(|| format!("https://www.gog.com/en/game/{}", game.store_slug))
}

/// Finds a catalog game by id and returns its store page.
pub fn store_url_for(catalog: &Catalog, id: &str) -> Option<String> {
    catalog
        .games
        .iter()
        .find(|g| g.id == id)
        .and_then(store_url)
}

/// The catalog game's FitGirl magnet, when it carries a valid one. The
/// download flow hands this to aria2; nothing else consumes it.
pub fn download_magnet<'a>(catalog: &'a Catalog, id: &str) -> Option<&'a str> {
    catalog
        .games
        .iter()
        .find(|g| g.id == id)
        .map(|g| g.fitgirl_magnet.as_str())
        .filter(|magnet| valid_magnet(magnet))
}

/// The browser targets a Discovery game can be opened in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenTarget {
    /// The GOG store page, or `None` when the catalog has no usable slug.
    Store,
    /// appnetica.com search.
    Appnetica,
    /// fitgirl-repacks.site search.
    FitGirl,
}

/// The search term for a title: lowercase letters and digits, with every other
/// character turned into a space and runs of spaces joined with ``+``.
/// "Stardew Valley" becomes "stardew+valley".
pub fn search_term(title: &str) -> String {
    let mut term = String::with_capacity(title.len());
    let mut pending_space = false;
    for c in title.chars() {
        if c.is_alphanumeric() {
            if pending_space && !term.is_empty() {
                term.push('+');
            }
            pending_space = false;
            term.extend(c.to_lowercase());
        } else {
            pending_space = true;
        }
    }
    term
}

/// The URL to open a catalog game in `target`. `None` for a store page the
/// catalog cannot build. Titles are truncated to 120 characters, which keeps
/// the search URLs short enough for every browser.
pub fn open_url(game: &CatalogGame, target: OpenTarget) -> Option<String> {
    match target {
        OpenTarget::Store => store_url(game),
        OpenTarget::Appnetica => {
            let term = search_term(&game.title);
            (!term.is_empty()).then(|| format!("https://appnetica.com/search?term={term}"))
        }
        OpenTarget::FitGirl => {
            let term = search_term(&game.title);
            (!term.is_empty()).then(|| format!("https://fitgirl-repacks.site/?s={term}"))
        }
    }
}

/// Finds a catalog game by id and opens it in `target`.
pub fn open_url_for(catalog: &Catalog, id: &str, target: OpenTarget) -> Option<String> {
    catalog
        .games
        .iter()
        .find(|g| g.id == id)
        .and_then(|g| open_url(g, target))
}

fn valid_accent(accent: &str) -> bool {
    accent.len() == 7
        && accent.starts_with('#')
        && accent[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

fn check_requirements(label: &str, requirements: &Requirements) -> Result<(), String> {
    let tiers = MIN_TIER..=MAX_TIER;
    if !tiers.contains(&requirements.cpu_tier) || !tiers.contains(&requirements.gpu_tier) {
        return Err(format!("{label}: tiers must be {MIN_TIER} to {MAX_TIER}."));
    }
    if !(1..=256).contains(&requirements.ram_gb) {
        return Err(format!("{label}: RAM must be 1 to 256 GB."));
    }
    if requirements.windows != 10 && requirements.windows != 11 {
        return Err(format!("{label}: Windows must be 10 or 11."));
    }
    Ok(())
}

impl Catalog {
    pub fn validate(&self) -> Result<(), String> {
        if self.schema == 0 || self.schema > SCHEMA_VERSION {
            return Err(format!("Unsupported catalog schema {}.", self.schema));
        }
        if self.games.len() > MAX_GAMES {
            return Err("The catalog has too many games.".into());
        }
        let mut seen = HashSet::new();
        for game in &self.games {
            let label = game.id.as_str();
            if !valid_id(&game.id) || !seen.insert(game.id.as_str()) {
                return Err(format!("{label}: the id is invalid or repeated."));
            }
            if game.title.trim().is_empty() || game.title.chars().count() > 80 {
                return Err(format!("{label}: the title must be 1 to 80 characters."));
            }
            if game.developer.chars().count() > 80 || game.blurb.chars().count() > 180 {
                return Err(format!("{label}: the developer or blurb is too long."));
            }
            if !valid_accent(&game.accent) {
                return Err(format!("{label}: the accent must be #RRGGBB."));
            }
            let digits = |value: &str, max: usize| {
                value.is_empty()
                    || (value.len() <= max && value.bytes().all(|b| b.is_ascii_digit()))
            };
            if !digits(&game.steam_app_id, 10) || !digits(&game.gog_id, 12) {
                return Err(format!("{label}: store ids must be digits."));
            }
            if game.steam_app_id.is_empty() && game.gog_id.is_empty() {
                return Err(format!("{label}: it needs a Steam AppID or a GOG id."));
            }
            if !game.store_slug.is_empty() && !valid_store_slug(&game.store_slug) {
                return Err(format!("{} has an invalid store slug", game.id));
            }
            if !game.fitgirl_magnet.is_empty() && !valid_magnet(&game.fitgirl_magnet) {
                return Err(format!("{label}: the magnet link is invalid."));
            }
            if !game.cover_url.is_empty() && !valid_cover_url(&game.cover_url) {
                return Err(format!(
                    "{label}: the cover must be an https GOG image link."
                ));
            }
            if game.genres.len() > 8
                || game
                    .genres
                    .iter()
                    .any(|g| g.trim().is_empty() || g.chars().count() > 40)
            {
                return Err(format!("{label}: the genres are invalid."));
            }
            check_requirements(label, &game.minimum)?;
            if let Some(recommended) = &game.recommended {
                check_requirements(label, recommended)?;
                let min = &game.minimum;
                if recommended.cpu_tier < min.cpu_tier
                    || recommended.gpu_tier < min.gpu_tier
                    || recommended.ram_gb < min.ram_gb
                    || recommended.windows < min.windows
                {
                    return Err(format!("{label}: recommended is below minimum."));
                }
            }
        }
        Ok(())
    }
}

/// Parses and validates catalog JSON. Never panics on untrusted input.
pub fn parse_catalog(json: &str) -> Result<Catalog, String> {
    if json.len() > MAX_CATALOG_BYTES {
        return Err("The catalog is too large.".into());
    }
    let catalog: Catalog =
        serde_json::from_str(json).map_err(|e| format!("The catalog is not valid. {e}"))?;
    catalog.validate()?;
    Ok(catalog)
}

/// The catalog embedded at build time.
pub fn bundled_catalog() -> &'static Catalog {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    CATALOG.get_or_init(|| parse_catalog(BUNDLED).expect("the bundled discovery catalog is valid"))
}

// ----------------------------------------------------------- matching

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum CheckKind {
    Os,
    Cpu,
    Gpu,
    Ram,
}

/// One row of the hero checklist. Numbers are tiers, GB or a Windows version
/// depending on `kind`; the UI formats them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    pub kind: CheckKind,
    pub minimum: u32,
    pub recommended: Option<u32>,
    pub detected: u32,
    pub recommended_met: bool,
    /// The detected value is a guess, not a recognized product.
    pub estimated: bool,
    /// Where this row sits on its bar, so both editions draw the same picture.
    pub bar: Bar,
}

/// Positions on a checklist bar, in thousandths of its width (0 to 1000).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bar {
    /// How far this PC reaches.
    pub fill: u16,
    /// The game's minimum.
    pub minimum: u16,
    /// The game's recommended figure, when it lists one.
    pub recommended: Option<u16>,
}

/// Builds the bar for one row. Tiers run 1 to 6, Windows 10 to 11, and memory
/// uses the smallest of 8, 16, 32, 64 or 128 GB that holds every figure, so a
/// 4 GB game and a 32 GB game are both readable at a glance.
pub fn bar_for(kind: CheckKind, minimum: u32, recommended: Option<u32>, detected: u32) -> Bar {
    let at = |value: u32| -> u16 {
        let permille = match kind {
            CheckKind::Cpu | CheckKind::Gpu => value * 1000 / 6,
            CheckKind::Os => value.saturating_sub(9) * 500,
            CheckKind::Ram => {
                let top = minimum.max(recommended.unwrap_or(0)).max(detected);
                let scale = [8, 16, 32, 64, 128]
                    .into_iter()
                    .find(|scale| *scale >= top)
                    .unwrap_or(top.max(1));
                value * 1000 / scale
            }
        };
        permille.min(1000) as u16
    };
    Bar {
        fill: at(detected),
        minimum: at(minimum),
        recommended: recommended.map(at),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum MatchLevel {
    Minimum,
    Recommended,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchedGame {
    pub id: String,
    pub title: String,
    pub developer: String,
    pub blurb: String,
    pub accent: String,
    pub steam_app_id: String,
    pub gog_id: String,
    pub cover_url: String,
    /// Whether the game has a store page to open.
    pub has_store_page: bool,
    /// Whether the catalog carries a FitGirl magnet to download.
    pub has_magnet: bool,
    pub genres: Vec<String>,
    pub controller: bool,
    pub level: MatchLevel,
    pub checks: Vec<Check>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HardwareSummary {
    pub cpu: String,
    pub gpu: String,
    pub ram_gb: u32,
    pub windows: u8,
    pub cpu_tier: Option<u8>,
    pub gpu_tier: Option<u8>,
    pub cpu_estimated: bool,
    pub gpu_estimated: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    /// Games matched.
    Ready,
    /// Hardware was understood but no catalog game fits.
    NoMatches,
    /// The CPU or GPU could not be classified, so nothing is promised.
    Unclassified,
    /// Hardware detection is not available on this platform.
    Unsupported,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub status: Status,
    pub hardware: Option<HardwareSummary>,
    pub games: Vec<MatchedGame>,
    /// Catalog games that need more than this PC has.
    pub hidden_count: usize,
    /// Catalog games left out because they are already installed.
    pub installed_count: usize,
    /// Games that fit but were left out by the genre or controller filter.
    pub genre_filtered_count: usize,
    pub catalog_revision: u32,
}

fn meets(have: &Requirements, need: &Requirements) -> bool {
    have.cpu_tier >= need.cpu_tier
        && have.gpu_tier >= need.gpu_tier
        && have.ram_gb >= need.ram_gb
        && have.windows >= need.windows
}

fn windows_version(build: u32) -> u8 {
    if build >= 22000 { 11 } else { 10 }
}

/// Installed memory rounded to the nearest GB, so 15.8 GB reads as 16.
fn installed_gb(ram_mb: u64) -> u32 {
    ((ram_mb + 512) / 1024) as u32
}

fn best_gpu(hardware: &Hardware) -> Option<(String, Tiered)> {
    hardware
        .gpus
        .iter()
        .filter(|gpu| !gpu.software)
        .filter_map(|gpu| {
            classify_gpu(&gpu.name, gpu.dedicated_mb).map(|tier| (gpu.name.clone(), tier))
        })
        .max_by_key(|(_, tier)| tier.tier)
}

/// Matches `catalog` against `hardware`. Pure: no I/O.
pub fn evaluate(catalog: &Catalog, hardware: &Hardware) -> Snapshot {
    evaluate_excluding(catalog, hardware, &Owned::default())
}

/// Steam AppIDs that have an `appmanifest_<id>.acf` in any of the given
/// library roots (each root holds a `steamapps` folder). Unreadable roots are
/// skipped.
pub fn installed_steam_app_ids(roots: &[std::path::PathBuf]) -> HashSet<String> {
    let mut ids = HashSet::new();
    for root in roots {
        let Ok(entries) = std::fs::read_dir(root.join("steamapps")) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if let Some(id) = name
                .strip_prefix("appmanifest_")
                .and_then(|rest| rest.strip_suffix(".acf"))
                && !id.is_empty()
                && id.bytes().all(|b| b.is_ascii_digit())
            {
                ids.insert(id.to_string());
            }
        }
    }
    ids
}

/// Store ids of games already on this PC.
#[derive(Debug, Default, Clone)]
pub struct Owned {
    pub steam_app_ids: HashSet<String>,
    pub gog_ids: HashSet<String>,
}

impl Owned {
    fn contains(&self, game: &CatalogGame) -> bool {
        (!game.steam_app_id.is_empty() && self.steam_app_ids.contains(&game.steam_app_id))
            || (!game.gog_id.is_empty() && self.gog_ids.contains(&game.gog_id))
    }
}

/// GOG ids of shelf games, from library ids like `gog-1207658924`.
pub fn gog_ids_from_library_ids<'a>(ids: impl IntoIterator<Item = &'a str>) -> HashSet<String> {
    ids.into_iter()
        .filter_map(|id| id.strip_prefix("gog-"))
        .filter(|rest| {
            !rest.is_empty() && rest.len() <= 12 && rest.bytes().all(|b| b.is_ascii_digit())
        })
        .map(str::to_string)
        .collect()
}

/// Like [`evaluate`], but catalog games already owned are left out and counted
/// in `installed_count`.
pub fn evaluate_excluding(catalog: &Catalog, hardware: &Hardware, owned: &Owned) -> Snapshot {
    let candidates: Vec<&CatalogGame> = catalog
        .games
        .iter()
        .filter(|game| !owned.contains(game))
        .collect();
    let installed_count = catalog.games.len() - candidates.len();
    let cpu = classify_cpu(&hardware.cpu_name, hardware.logical_cores);
    let gpu = best_gpu(hardware);
    let ram_gb = installed_gb(hardware.ram_mb);
    let windows = windows_version(hardware.windows_build);
    let summary = HardwareSummary {
        cpu: hardware.cpu_name.clone(),
        gpu: gpu
            .as_ref()
            .map(|(name, _)| name.clone())
            .unwrap_or_else(|| {
                hardware
                    .gpus
                    .iter()
                    .find(|g| !g.software)
                    .map(|g| g.name.clone())
                    .unwrap_or_default()
            }),
        ram_gb,
        windows,
        cpu_tier: cpu.map(|t| t.tier),
        gpu_tier: gpu.as_ref().map(|(_, t)| t.tier),
        cpu_estimated: cpu.is_some_and(|t| t.confidence == Confidence::Estimated),
        gpu_estimated: gpu
            .as_ref()
            .is_some_and(|(_, t)| t.confidence == Confidence::Estimated),
    };
    let (Some(cpu), Some((_, gpu))) = (cpu, gpu) else {
        return Snapshot {
            status: Status::Unclassified,
            hardware: Some(summary),
            games: Vec::new(),
            hidden_count: candidates.len(),
            installed_count,
            genre_filtered_count: 0,
            catalog_revision: catalog.revision,
        };
    };
    let have = Requirements {
        cpu_tier: cpu.tier,
        gpu_tier: gpu.tier,
        ram_gb,
        windows,
    };
    let mut games = Vec::new();
    for game in candidates.iter().copied() {
        if !meets(&have, &game.minimum) {
            continue;
        }
        let rec = game.recommended.as_ref();
        let level = if rec.is_none_or(|rec| meets(&have, rec)) {
            MatchLevel::Recommended
        } else {
            MatchLevel::Minimum
        };
        let row = |kind, minimum: u32, recommended: Option<u32>, detected: u32, estimated| Check {
            kind,
            minimum,
            recommended,
            detected,
            recommended_met: recommended.is_none_or(|r| detected >= r),
            estimated,
            bar: bar_for(kind, minimum, recommended, detected),
        };
        let checks = vec![
            row(
                CheckKind::Os,
                game.minimum.windows.into(),
                rec.map(|r| r.windows.into()),
                windows.into(),
                false,
            ),
            row(
                CheckKind::Cpu,
                game.minimum.cpu_tier.into(),
                rec.map(|r| r.cpu_tier.into()),
                cpu.tier.into(),
                cpu.confidence == Confidence::Estimated,
            ),
            row(
                CheckKind::Gpu,
                game.minimum.gpu_tier.into(),
                rec.map(|r| r.gpu_tier.into()),
                gpu.tier.into(),
                gpu.confidence == Confidence::Estimated,
            ),
            row(
                CheckKind::Ram,
                game.minimum.ram_gb,
                rec.map(|r| r.ram_gb),
                ram_gb,
                false,
            ),
        ];
        games.push(MatchedGame {
            id: game.id.clone(),
            title: game.title.clone(),
            developer: game.developer.clone(),
            blurb: game.blurb.clone(),
            accent: game.accent.clone(),
            steam_app_id: game.steam_app_id.clone(),
            gog_id: game.gog_id.clone(),
            cover_url: game.cover_url.clone(),
            has_store_page: store_url(game).is_some(),
            has_magnet: valid_magnet(&game.fitgirl_magnet),
            genres: game.genres.clone(),
            controller: game.controller,
            level,
            checks,
        });
    }
    // Games this PC runs at the recommended level come first; within each level
    // the catalog's own order (most popular first) is kept.
    games.sort_by_key(|game| game.level != MatchLevel::Recommended);
    let hidden_count = candidates.len() - games.len();
    Snapshot {
        status: if games.is_empty() {
            Status::NoMatches
        } else {
            Status::Ready
        },
        hardware: Some(summary),
        games,
        hidden_count,
        installed_count,
        genre_filtered_count: 0,
        catalog_revision: catalog.revision,
    }
}

impl Snapshot {
    /// With `only` set, keeps just the games whose store lists controller
    /// support. Counts what it removed in `genre_filtered_count`.
    pub fn filter_controller(mut self, only: bool) -> Snapshot {
        if !only || self.status != Status::Ready {
            return self;
        }
        let before = self.games.len();
        self.games.retain(|game| game.controller);
        self.genre_filtered_count += before - self.games.len();
        if self.games.is_empty() {
            self.status = Status::NoMatches;
        }
        self
    }

    /// Keeps only games with at least one of `wanted` genres (case-insensitive).
    /// An empty `wanted` keeps everything.
    pub fn filter_genres(mut self, wanted: &[String]) -> Snapshot {
        if wanted.is_empty() || self.status != Status::Ready {
            return self;
        }
        let wanted: Vec<String> = wanted.iter().map(|g| g.to_lowercase()).collect();
        let before = self.games.len();
        self.games.retain(|game| {
            game.genres
                .iter()
                .any(|g| wanted.contains(&g.to_lowercase()))
        });
        self.genre_filtered_count = before - self.games.len();
        if self.games.is_empty() {
            self.status = Status::NoMatches;
        }
        self
    }
}

/// The setup screen offers at most this many genre chips, so they fit a TV.
pub const MAX_GENRE_CHIPS: usize = 16;

/// Real genres worth a chip, in the order they are offered. Store pages also
/// carry tags ("FPP", "Modern", "Combat") that make poor choices, so they are
/// not offered.
const PREFERRED_GENRES: &[&str] = &[
    "Action",
    "Adventure",
    "Role-playing",
    "Strategy",
    "Simulation",
    "Shooter",
    "Horror",
    "Puzzle",
    "Platformer",
    "Roguelike",
    "Survival",
    "Racing",
    "Fighting",
    "Point-and-click",
    "Visual Novel",
    "Turn-based",
];

/// The genre chips for the setup screen: the preferred genres the catalog has,
/// in order. A catalog with none of them falls back to its most common genres.
pub fn catalog_genres(catalog: &Catalog) -> Vec<String> {
    let mut counts: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for game in &catalog.games {
        for genre in &game.genres {
            *counts.entry(genre.as_str()).or_default() += 1;
        }
    }
    let preferred: Vec<String> = PREFERRED_GENRES
        .iter()
        .filter(|genre| counts.contains_key(*genre))
        .map(|genre| genre.to_string())
        .collect();
    if !preferred.is_empty() {
        return preferred;
    }
    let mut genres: Vec<(&str, usize)> = counts.into_iter().collect();
    genres.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    genres
        .into_iter()
        .take(MAX_GENRE_CHIPS)
        .map(|(g, _)| g.to_string())
        .collect()
}

/// Snapshot used when detection is not possible on this platform.
pub fn unsupported_snapshot(catalog: &Catalog) -> Snapshot {
    Snapshot {
        status: Status::Unsupported,
        hardware: None,
        games: Vec::new(),
        hidden_count: catalog.games.len(),
        installed_count: 0,
        genre_filtered_count: 0,
        catalog_revision: catalog.revision,
    }
}

/// Detects this PC (cached) and matches `catalog`.
pub fn snapshot(catalog: &Catalog, owned: &Owned) -> Snapshot {
    match detect_cached() {
        Some(hardware) => evaluate_excluding(catalog, hardware, owned),
        None => unsupported_snapshot(catalog),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gpu(name: &str, dedicated_mb: u64) -> GpuInfo {
        GpuInfo {
            name: name.into(),
            dedicated_mb,
            software: false,
        }
    }

    fn pc(cpu: &str, cores: usize, gpus: Vec<GpuInfo>, ram_mb: u64, build: u32) -> Hardware {
        Hardware {
            cpu_name: cpu.into(),
            logical_cores: cores,
            gpus,
            ram_mb,
            windows_build: build,
        }
    }

    fn requirements(cpu: u8, gpu: u8, ram: u32) -> Requirements {
        Requirements {
            cpu_tier: cpu,
            gpu_tier: gpu,
            ram_gb: ram,
            windows: 10,
        }
    }

    fn game(id: &str, min: Requirements, rec: Option<Requirements>) -> CatalogGame {
        CatalogGame {
            id: id.into(),
            title: id.into(),
            developer: "Dev".into(),
            blurb: "Blurb".into(),
            accent: "#112233".into(),
            steam_app_id: "10".into(),
            gog_id: String::new(),
            cover_url: String::new(),
            store_slug: String::new(),
            fitgirl_magnet: String::new(),
            genres: Vec::new(),
            controller: false,
            minimum: min,
            recommended: rec,
            source: String::new(),
        }
    }

    fn catalog(games: Vec<CatalogGame>) -> Catalog {
        Catalog {
            schema: 1,
            revision: 7,
            games,
        }
    }

    fn mid_pc() -> Hardware {
        pc(
            "Intel(R) Core(TM) i5-8400 CPU @ 2.80GHz",
            6,
            vec![gpu("NVIDIA GeForce GTX 1060 6GB", 6144)],
            16 * 1024,
            19045,
        )
    }

    #[test]
    fn bundled_catalog_is_valid_and_spans_tiers() {
        let catalog = bundled_catalog();
        assert!(
            catalog.games.len() >= 24,
            "seed catalog should have about two dozen games"
        );
        for tier in MIN_TIER..MAX_TIER {
            assert!(
                catalog.games.iter().any(|g| g.minimum.gpu_tier == tier),
                "no game at GPU tier {tier}"
            );
        }
        assert!(catalog.games.iter().any(|g| {
            g.recommended
                .as_ref()
                .is_some_and(|r| r.gpu_tier == MAX_TIER)
        }));
    }

    #[test]
    fn matching_respects_every_minimum() {
        let catalog = catalog(vec![
            game("fits", requirements(4, 4, 8), None),
            game("gpu-too-high", requirements(1, 5, 8), None),
            game("cpu-too-high", requirements(5, 1, 8), None),
            game("ram-too-high", requirements(1, 1, 32), None),
        ]);
        let snapshot = evaluate(&catalog, &mid_pc());
        let ids: Vec<_> = snapshot.games.iter().map(|g| g.id.as_str()).collect();
        assert_eq!(ids, ["fits"]);
        assert_eq!(snapshot.hidden_count, 3);
        assert_eq!(snapshot.status, Status::Ready);
        assert_eq!(snapshot.catalog_revision, 7);
    }

    #[test]
    fn windows_eleven_games_are_hidden_on_windows_ten() {
        let mut needs_11 = requirements(1, 1, 4);
        needs_11.windows = 11;
        let catalog = catalog(vec![game("needs-11", needs_11, None)]);
        assert!(evaluate(&catalog, &mid_pc()).games.is_empty());
        let mut win11 = mid_pc();
        win11.windows_build = 22631;
        assert_eq!(evaluate(&catalog, &win11).games.len(), 1);
    }

    #[test]
    fn recommended_level_requires_every_recommended_threshold() {
        let catalog = catalog(vec![
            game(
                "comfortable",
                requirements(2, 2, 4),
                Some(requirements(4, 4, 16)),
            ),
            game("tight", requirements(2, 2, 4), Some(requirements(5, 4, 16))),
            game("no-rec", requirements(2, 2, 4), None),
        ]);
        let snapshot = evaluate(&catalog, &mid_pc());
        let level = |id: &str| snapshot.games.iter().find(|g| g.id == id).unwrap().level;
        assert_eq!(level("comfortable"), MatchLevel::Recommended);
        assert_eq!(level("tight"), MatchLevel::Minimum);
        assert_eq!(level("no-rec"), MatchLevel::Recommended);
    }

    #[test]
    fn checks_report_detected_and_recommended_rows() {
        let catalog = catalog(vec![game(
            "a",
            requirements(2, 2, 4),
            Some(requirements(5, 4, 16)),
        )]);
        let matched = &evaluate(&catalog, &mid_pc()).games[0];
        let cpu = matched
            .checks
            .iter()
            .find(|c| c.kind == CheckKind::Cpu)
            .unwrap();
        assert_eq!(
            (
                cpu.minimum,
                cpu.recommended,
                cpu.detected,
                cpu.recommended_met
            ),
            (2, Some(5), 4, false)
        );
        let ram = matched
            .checks
            .iter()
            .find(|c| c.kind == CheckKind::Ram)
            .unwrap();
        assert_eq!((ram.detected, ram.recommended_met), (16, true));
    }

    #[test]
    fn installed_ram_rounds_to_the_nearest_gigabyte() {
        assert_eq!(installed_gb(16 * 1024), 16);
        assert_eq!(installed_gb(15_800), 15);
        assert_eq!(installed_gb(16_100), 16);
        let mut hardware = mid_pc();
        hardware.ram_mb = 16 * 1024 - 300;
        assert_eq!(
            evaluate(&catalog(vec![]), &hardware)
                .hardware
                .unwrap()
                .ram_gb,
            16
        );
    }

    #[test]
    fn software_adapters_are_ignored_and_best_gpu_wins() {
        let hardware = pc(
            "Intel(R) Core(TM) i5-8400 CPU @ 2.80GHz",
            6,
            vec![
                GpuInfo {
                    name: "Microsoft Basic Render Driver".into(),
                    dedicated_mb: 0,
                    software: true,
                },
                gpu("Intel(R) UHD Graphics 630", 128),
                gpu("NVIDIA GeForce RTX 3060", 12288),
            ],
            16 * 1024,
            19045,
        );
        let summary = evaluate(&catalog(vec![]), &hardware).hardware.unwrap();
        assert_eq!(summary.gpu_tier, Some(5));
        assert!(summary.gpu.contains("RTX 3060"));
    }

    #[test]
    fn unclassified_hardware_promises_nothing() {
        let hardware = pc(
            "Mystery CPU",
            0,
            vec![gpu("Mystery Adapter", 8192)],
            16 * 1024,
            19045,
        );
        let catalog = catalog(vec![game("easy", requirements(1, 1, 1), None)]);
        let snapshot = evaluate(&catalog, &hardware);
        assert_eq!(snapshot.status, Status::Unclassified);
        assert!(snapshot.games.is_empty());
        assert_eq!(snapshot.hidden_count, 1);
    }

    #[test]
    fn estimated_hardware_is_flagged_not_hidden() {
        let hardware = pc(
            "Mystery CPU",
            8,
            vec![gpu("NVIDIA GeForce RTX 9999", 16384)],
            16 * 1024,
            19045,
        );
        let catalog = catalog(vec![game("easy", requirements(1, 1, 1), None)]);
        let snapshot = evaluate(&catalog, &hardware);
        assert_eq!(snapshot.status, Status::Ready);
        assert!(snapshot.hardware.as_ref().unwrap().gpu_estimated);
        assert!(
            snapshot.games[0]
                .checks
                .iter()
                .any(|c| c.kind == CheckKind::Gpu && c.estimated)
        );
    }

    #[test]
    fn an_empty_result_is_distinct_from_unclassified() {
        let hardware = pc(
            "Intel(R) Celeron(R) N4020",
            2,
            vec![gpu("Intel(R) UHD Graphics 600", 128)],
            4 * 1024,
            19045,
        );
        let catalog = catalog(vec![game("heavy", requirements(5, 5, 16), None)]);
        assert_eq!(evaluate(&catalog, &hardware).status, Status::NoMatches);
    }

    #[test]
    fn invalid_catalogs_are_rejected() {
        let ok = game("ok", requirements(1, 1, 1), None);
        let mut bad_tier = ok.clone();
        bad_tier.minimum.gpu_tier = 7;
        let mut bad_accent = ok.clone();
        bad_accent.accent = "red".into();
        let mut bad_id = ok.clone();
        bad_id.id = "has space".into();
        let mut bad_app = ok.clone();
        bad_app.steam_app_id = "12x".into();
        let mut long_blurb = ok.clone();
        long_blurb.blurb = "x".repeat(181);
        let inverted = game("inv", requirements(3, 3, 8), Some(requirements(2, 3, 8)));
        for game in [bad_tier, bad_accent, bad_id, bad_app, long_blurb, inverted] {
            assert!(
                catalog(vec![game.clone()]).validate().is_err(),
                "{} should be rejected",
                game.id
            );
        }
        assert!(
            catalog(vec![ok.clone(), ok.clone()]).validate().is_err(),
            "duplicate ids"
        );
        let mut future = catalog(vec![ok]);
        future.schema = SCHEMA_VERSION + 1;
        assert!(future.validate().is_err());
    }

    #[test]
    fn parse_rejects_oversized_malformed_and_unknown_fields() {
        assert!(parse_catalog(&" ".repeat(MAX_CATALOG_BYTES + 1)).is_err());
        assert!(parse_catalog("{").is_err());
        assert!(parse_catalog(r#"{"schema":1,"revision":1,"games":[],"extra":true}"#).is_err());
        assert!(parse_catalog(r#"{"schema":1,"revision":1,"games":[]}"#).is_ok());
    }

    #[test]
    fn snapshot_serializes_to_camel_case() {
        let json = serde_json::to_string(&evaluate(
            &catalog(vec![game("a", requirements(1, 1, 1), None)]),
            &mid_pc(),
        ))
        .unwrap();
        for key in [
            "hiddenCount",
            "catalogRevision",
            "steamAppId",
            "recommendedMet",
            "cpuTier",
        ] {
            assert!(json.contains(key), "missing {key} in {json}");
        }
    }

    #[test]
    fn bars_place_tiers_windows_and_memory_on_one_scale_each() {
        let cpu = bar_for(CheckKind::Cpu, 2, Some(4), 3);
        assert_eq!(
            (cpu.fill, cpu.minimum, cpu.recommended),
            (500, 333, Some(666))
        );
        let os = bar_for(CheckKind::Os, 10, None, 11);
        assert_eq!((os.fill, os.minimum, os.recommended), (1000, 500, None));
        // 4 and 8 GB game on a 16 GB PC: the scale is 16, not 8.
        let ram = bar_for(CheckKind::Ram, 4, Some(8), 16);
        assert_eq!(
            (ram.fill, ram.minimum, ram.recommended),
            (1000, 250, Some(500))
        );
        // Never past the end of the bar.
        assert_eq!(bar_for(CheckKind::Gpu, 6, None, 6).fill, 1000);
        assert_eq!(bar_for(CheckKind::Ram, 200, None, 1000).fill, 1000);
    }

    #[test]
    fn the_bundled_catalog_offers_a_bounded_set_of_real_genres() {
        let genres = catalog_genres(bundled_catalog());
        assert!(!genres.is_empty() && genres.len() <= MAX_GENRE_CHIPS);
        for tag in ["FPP", "TPP", "Modern", "Combat"] {
            assert!(
                !genres.iter().any(|g| g == tag),
                "{tag} is a tag, not a genre"
            );
        }
        let unique: HashSet<&String> = genres.iter().collect();
        assert_eq!(unique.len(), genres.len());
    }

    #[test]
    fn recommended_games_come_first_and_keep_catalog_order_within_a_level() {
        // The mid PC meets "ok" fully, but not the recommended spec of "stretch".
        let mut stretch = game(
            "stretch",
            requirements(1, 1, 4),
            Some(requirements(6, 6, 64)),
        );
        stretch.steam_app_id = "20".into();
        let mut ok_one = game("ok-one", requirements(1, 1, 4), None);
        ok_one.steam_app_id = "21".into();
        let mut ok_two = game("ok-two", requirements(1, 1, 4), None);
        ok_two.steam_app_id = "22".into();
        let snapshot = evaluate(&catalog(vec![stretch, ok_one, ok_two]), &mid_pc());
        let order: Vec<&str> = snapshot.games.iter().map(|g| g.id.as_str()).collect();
        assert_eq!(order, ["ok-one", "ok-two", "stretch"]);
    }

    #[test]
    fn gog_covers_must_be_https_on_gogs_image_host() {
        assert!(valid_cover_url("https://images.gog-statics.com/abc123.jpg"));
        assert!(valid_store_slug("baldurs_gate_iii") && valid_store_slug("a-b_9"));
        for bad in ["", "A", "a/b", "a b", "a?x=1", "a.b", "../x", "é"] {
            assert!(!valid_store_slug(bad), "{bad:?}");
        }
        let g = game("s", requirements(1, 1, 4), None);
        assert_eq!(store_url(&g), None);
        assert_eq!(search_term("Stardew Valley"), "stardew+valley");
        assert_eq!(
            search_term("  Age of Empires II: Definitive  Edition "),
            "age+of+empires+ii+definitive+edition"
        );
        // Non-ASCII letters are kept and encoded by the browser; ® is dropped.
        assert_eq!(search_term("Café ®"), "café");
        assert_eq!(search_term(""), "");
        assert_eq!(search_term("!!!"), "");
        let mut g = game("s", requirements(1, 1, 4), None);
        g.title = "Stardew Valley".into();
        assert_eq!(
            open_url(&g, OpenTarget::Appnetica).as_deref(),
            Some("https://appnetica.com/search?term=stardew+valley")
        );
        assert_eq!(
            open_url(&g, OpenTarget::FitGirl).as_deref(),
            Some("https://fitgirl-repacks.site/?s=stardew+valley")
        );
        g.title = "!!!".into();
        assert_eq!(open_url(&g, OpenTarget::FitGirl), None);
        g.store_slug = "baldurs_gate_iii".into();
        assert_eq!(
            store_url(&g).as_deref(),
            Some("https://www.gog.com/en/game/baldurs_gate_iii")
        );
        g.store_slug = "x/../y".into();
        assert_eq!(store_url(&g), None);
        assert!(!valid_cover_url("http://images.gog-statics.com/abc.jpg"));
        assert!(!valid_cover_url("https://evil.example/abc.jpg"));
        assert!(!valid_cover_url(
            "https://images.gog-statics.com.evil.example/abc.jpg"
        ));
        assert!(!valid_cover_url("https://images.gog-statics.com/a@b.jpg"));
        assert!(!valid_cover_url(&format!(
            "https://images.gog-statics.com/{}",
            "a".repeat(300)
        )));
    }

    #[test]
    fn magnets_are_validated_and_reachable() {
        let hex = "abcdef01".repeat(5);
        assert_eq!(hex.len(), 40);
        let good = format!("magnet:?xt=urn:btih:{hex}&dn=Game&tr=https%3A%2F%2Ftracker.example");
        assert!(valid_magnet(&good));
        // Base32 hashes are case-insensitive and use a-z and 2-7 only.
        assert!(valid_magnet(&format!("magnet:?xt=urn:btih:{}", "z".repeat(32))));
        assert!(valid_magnet(&format!("magnet:?xt=urn:btih:{}", "2".repeat(32))));
        assert!(!valid_magnet(""));
        assert!(!valid_magnet("magnet:?xt=ip4:1.2.3.4"));
        assert!(!valid_magnet("magnet:?xt=urn:btih:short"));
        assert!(!valid_magnet(&format!("magnet:?xt=urn:btih:{}", "g".repeat(40))));
        // A newline in the parameters is not a printable magnet.
        assert!(!valid_magnet(&format!("magnet:?xt=urn:btih:{hex}&dn=a\nb")));
        assert!(!valid_magnet(&format!(
            "magnet:?xt=urn:btih:{hex}&dn={}",
            "x".repeat(500)
        )));

        let with = game("m", requirements(1, 1, 4), None);
        let mut catalog = catalog(vec![with]);
        assert!(catalog.validate().is_ok());
        assert_eq!(download_magnet(&catalog, "m"), None);
        catalog.games[0].fitgirl_magnet = good.clone();
        assert!(catalog.validate().is_ok());
        assert_eq!(
            download_magnet(&catalog, "m").as_deref(),
            Some(good.as_str())
        );
        assert_eq!(download_magnet(&catalog, "missing"), None);
        catalog.games[0].fitgirl_magnet = "broken".into();
        assert!(catalog.validate().is_err());
    }

    #[test]
    fn a_game_needs_a_steam_or_gog_id() {
        let mut none = game("none", requirements(1, 1, 4), None);
        none.steam_app_id = String::new();
        assert!(catalog(vec![none.clone()]).validate().is_err());
        none.gog_id = "1456460669".into();
        assert!(catalog(vec![none.clone()]).validate().is_ok());
        none.gog_id = "12x".into();
        assert!(catalog(vec![none]).validate().is_err());
    }

    #[test]
    fn controller_filter_keeps_only_listed_support_and_counts_the_rest() {
        let mut pad = game("pad", requirements(1, 1, 4), None);
        pad.controller = true;
        let mut keys = game("keys", requirements(1, 1, 4), None);
        keys.steam_app_id = "11".into();
        let all = evaluate(&catalog(vec![pad, keys]), &mid_pc());
        assert_eq!(all.clone().filter_controller(false).games.len(), 2);
        let only = all.clone().filter_controller(true);
        assert_eq!(
            only.games.iter().map(|g| g.id.as_str()).collect::<Vec<_>>(),
            ["pad"]
        );
        assert_eq!(only.genre_filtered_count, 1);
        let none = evaluate(
            &catalog(vec![game("keys", requirements(1, 1, 4), None)]),
            &mid_pc(),
        )
        .filter_controller(true);
        assert_eq!(none.status, Status::NoMatches);
    }

    #[test]
    fn genre_filter_keeps_any_match_and_counts_what_it_removed() {
        let mut rpg = game("rpg", requirements(1, 1, 4), None);
        rpg.genres = vec!["Role-playing".into()];
        let mut puzzle = game("puzzle", requirements(1, 1, 4), None);
        puzzle.steam_app_id = "11".into();
        puzzle.genres = vec!["Puzzle".into()];
        let all = evaluate(&catalog(vec![rpg, puzzle]), &mid_pc());
        assert_eq!(all.clone().filter_genres(&[]).games.len(), 2);
        let only = all.clone().filter_genres(&["role-playing".to_string()]);
        assert_eq!(only.games.len(), 1);
        assert_eq!(only.genre_filtered_count, 1);
        let none = all.filter_genres(&["Racing".to_string()]);
        assert!(none.games.is_empty());
        assert_eq!(none.status, Status::NoMatches);
    }

    #[test]
    fn genres_list_most_common_first_and_gog_ids_come_from_library_ids() {
        let mut a = game("a", requirements(1, 1, 4), None);
        a.genres = vec!["Puzzle".into(), "Action".into()];
        let mut b = game("b", requirements(1, 1, 4), None);
        b.steam_app_id = "11".into();
        b.genres = vec!["Action".into()];
        assert_eq!(
            catalog_genres(&catalog(vec![a, b])),
            vec!["Action", "Puzzle"]
        );
        let ids = gog_ids_from_library_ids(["gog-123", "steam-5", "gog-x", "gog-"]);
        assert_eq!(ids, HashSet::from(["123".to_string()]));
    }

    #[test]
    fn installed_games_are_left_out_and_counted() {
        let mut other = game("other", requirements(1, 1, 4), None);
        other.steam_app_id = "20".into();
        let catalog = catalog(vec![game("a", requirements(1, 1, 4), None), other]);
        let owned = Owned {
            steam_app_ids: ["10".to_string()].into(),
            ..Owned::default()
        };
        let snapshot = evaluate_excluding(&catalog, &mid_pc(), &owned);
        assert_eq!(snapshot.games.len(), 1);
        assert_eq!(snapshot.games[0].id, "other");
        assert_eq!(snapshot.installed_count, 1);
        assert_eq!(snapshot.hidden_count, 0);
        let none = evaluate(&catalog, &mid_pc());
        assert_eq!((none.games.len(), none.installed_count), (2, 0));
    }

    #[test]
    fn steam_manifests_in_library_roots_are_read_as_app_ids() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("steam-roots-test");
        let apps = root.join("steamapps");
        std::fs::create_dir_all(&apps).unwrap();
        for name in [
            "appmanifest_620.acf",
            "appmanifest_x.acf",
            "libraryfolders.vdf",
        ] {
            std::fs::write(apps.join(name), "").unwrap();
        }
        let ids = installed_steam_app_ids(&[root.clone(), root.join("missing")]);
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(ids, HashSet::from(["620".to_string()]));
    }

    /// Reads this PC: `cargo test -- --ignored --nocapture live_`.
    #[test]
    #[ignore]
    fn live_snapshot_of_this_pc() {
        let snapshot = snapshot(bundled_catalog(), &Owned::default());
        println!(
            "{}",
            serde_json::to_string_pretty(&snapshot.hardware).unwrap()
        );
        println!(
            "status {:?}, {} matched, {} hidden",
            snapshot.status,
            snapshot.games.len(),
            snapshot.hidden_count
        );
        #[cfg(windows)]
        assert_ne!(snapshot.status, Status::Unsupported);
    }
}
