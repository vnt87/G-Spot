//! Turns the raw requirement text from `tools/catalog/gog-fetch.mjs` into tiers
//! using the same classifier the app uses.
//!
//!   cargo run --example build_catalog -- tools/catalog/out/raw.json            (report)
//!   cargo run --example build_catalog -- tools/catalog/out/raw.json out.json   (write catalog)
//!   cargo run --example build_catalog -- raw.json out.json magnets.json        (with magnets)
//!
//! `magnets.json` is the optional output of `tools/catalog/fitgirl-fetch.mjs`:
//! a map of catalog id to FitGirl magnet link. Games without an entry keep an
//! empty magnet and offer the search instead of the download.
//!
//! A game is kept only when its CPU, GPU, memory and OS all resolve. Anything
//! else is listed as skipped, never guessed. The output is validated with the
//! same code the app uses before it is written.

use gspot_discovery::requirements_text::{ParsedRequirements, parse_requirements};
use gspot_discovery::{Catalog, CatalogGame, Requirements, valid_cover_url, valid_store_slug};
use serde_json::Value;

fn text<'a>(game: &'a Value, level: &str, key: &str) -> &'a str {
    game[level][key].as_str().unwrap_or("")
}

fn parse(game: &Value, level: &str) -> Result<ParsedRequirements, String> {
    parse_requirements(
        text(game, level, "processor"),
        text(game, level, "graphics"),
        text(game, level, "memory"),
        text(game, level, "system"),
    )
}

fn requirements(parsed: &ParsedRequirements) -> Requirements {
    Requirements {
        cpu_tier: parsed.cpu_tier,
        gpu_tier: parsed.gpu_tier,
        ram_gb: parsed.ram_gb,
        windows: parsed.windows,
    }
}

/// A stable, readable accent per game: the id picks the hue.
fn accent(seed: &str) -> String {
    let mut hash: u32 = 2_166_136_261;
    for byte in seed.bytes() {
        hash = (hash ^ u32::from(byte)).wrapping_mul(16_777_619);
    }
    let hue = (hash % 360) as f32;
    let (s, l) = (0.55_f32, 0.48_f32);
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((hue / 60.0) % 2.0 - 1.0).abs());
    let m = l - c / 2.0;
    let (r, g, b) = match (hue / 60.0) as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let byte = |v: f32| ((v + m) * 255.0).round() as u8;
    format!("#{:02X}{:02X}{:02X}", byte(r), byte(g), byte(b))
}

fn clean_title(title: &str) -> String {
    title.replace(['®', '™', '©'], "").trim().to_string()
}

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().expect("path to raw.json");
    let out = args.next();
    let magnets_path = args.next();
    let raw: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let games = raw["games"].as_array().unwrap();
    // Catalog id -> magnet link. Entries that fail validation are dropped here
    // so the report counts only magnets the app would accept.
    let magnets: std::collections::HashMap<String, String> = magnets_path
        .map(|path| {
            let value: Value =
                serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
            value["magnets"]
                .as_object()
                .into_iter()
                .flatten()
                .filter_map(|(id, magnet)| {
                    let magnet = magnet.as_str()?.to_string();
                    gspot_discovery::valid_magnet(&magnet)
                        .then(|| (id.clone(), magnet))
                })
                .collect()
        })
        .unwrap_or_default();
    let mut catalog = Vec::new();
    let mut skipped = 0;
    let mut with_magnet = 0;
    for game in games {
        let title = clean_title(game["title"].as_str().unwrap_or("?"));
        let lower_title = title.to_lowercase();
        if [
            "artbook",
            "soundtrack",
            "wallpaper",
            "digital manual",
            "bonus content",
            " ost",
        ]
        .iter()
        .any(|word| lower_title.contains(word))
        {
            skipped += 1;
            println!("SKIP {title}: not a game");
            continue;
        }
        let minimum = match parse(game, "minimum") {
            Ok(parsed) => parsed,
            Err(reason) => {
                skipped += 1;
                println!("SKIP {title}: {reason}");
                continue;
            }
        };
        let mut recommended = if game["recommended"].is_null() {
            None
        } else {
            parse(game, "recommended").ok()
        }
        .map(|parsed| requirements(&parsed));
        let mut min = requirements(&minimum);
        // Store text sometimes lists a recommended spec below the minimum; the
        // higher one wins so the pair stays consistent.
        if let Some(rec) = recommended.as_mut() {
            rec.cpu_tier = rec.cpu_tier.max(min.cpu_tier);
            rec.gpu_tier = rec.gpu_tier.max(min.gpu_tier);
            rec.ram_gb = rec.ram_gb.max(min.ram_gb);
            rec.windows = rec.windows.max(min.windows);
        }
        min.ram_gb = min.ram_gb.clamp(1, 256);
        let gog_id = game["gogId"].as_str().unwrap_or("").to_string();
        let cover = game["coverVertical"].as_str().unwrap_or("").to_string();
        let genres: Vec<String> = game["genres"]
            .as_array()
            .map(|list| {
                list.iter()
                    .filter_map(|g| g.as_str())
                    .take(6)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        let developer = game["developers"][0].as_str().unwrap_or("").to_string();
        let magnet = magnets
            .get(&format!("gog-{gog_id}"))
            .cloned()
            .unwrap_or_default();
        with_magnet += usize::from(!magnet.is_empty());
        catalog.push(CatalogGame {
            id: format!("gog-{gog_id}"),
            title: title.chars().take(80).collect(),
            developer: developer.chars().take(80).collect(),
            blurb: String::new(),
            accent: accent(&gog_id),
            steam_app_id: String::new(),
            gog_id,
            cover_url: if valid_cover_url(&cover) {
                cover
            } else {
                String::new()
            },
            store_slug: game["slug"]
                .as_str()
                .filter(|s| valid_store_slug(s))
                .unwrap_or("")
                .to_string(),
            fitgirl_magnet: magnet,
            genres,
            controller: game["features"]
                .as_array()
                .is_some_and(|f| f.iter().any(|v| v.as_str() == Some("controller_support"))),
            minimum: min,
            recommended,
            source: "GOG store page, mapped to tiers by tools/catalog.".into(),
        });
        if !minimum.notes.is_empty() {
            println!("note {title}: {}", minimum.notes);
        }
    }
    // Most reviewed first: the shelf shows popular games before obscure ones.
    // Stable, so games without a review count keep the order they were fetched.
    let reviews = |id: &str| {
        games
            .iter()
            .find(|g| g["gogId"].as_str() == Some(id))
            .and_then(|g| g["reviewsCount"].as_u64())
            .unwrap_or(0)
    };
    catalog.sort_by_key(|game| std::cmp::Reverse(reviews(&game.gog_id)));
    let kept = catalog.len();
    println!("\nkept {kept}, skipped {skipped} of {}", games.len());
    if !magnets.is_empty() {
        println!("{with_magnet} of {kept} games have a FitGirl magnet");
    }
    if let Some(out) = out {
        let revision = std::env::var("CATALOG_REVISION")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(2);
        let catalog = Catalog {
            schema: 2,
            revision,
            games: catalog,
        };
        catalog.validate().expect("the generated catalog is valid");
        let json = serde_json::to_string_pretty(&catalog).unwrap() + "\n";
        std::fs::write(&out, json).unwrap();
        println!("wrote {kept} games to {out}");
    }
}
