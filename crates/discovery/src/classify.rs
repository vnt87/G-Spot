//! Maps detected CPU and GPU names onto the six-step capability scale.
//!
//! Tiers are deliberately coarse. They are reference points, not benchmarks:
//!
//! | Tier | GPU reference | CPU reference |
//! | --- | --- | --- |
//! | 1 | GT 1030, Intel HD/UHD | Core 2 era, Pentium, Celeron, old dual cores |
//! | 2 | GTX 750 Ti to GTX 950, Iris Xe, Vega 8 | Core i5-2500 to i5-4690, FX-6300 |
//! | 3 | GTX 960 to GTX 1050 Ti, RX 560, Radeon 780M | Core i5-6600, i7-4770, Ryzen 5 1600 |
//! | 4 | GTX 1060 to GTX 1660, RX 580, RTX 3050 | Core i5-8400, i7-7700, Ryzen 5 3600 |
//! | 5 | GTX 1070 to RTX 2070, RX 5700, RTX 3060 | Core i5-12400, i7-10700, Ryzen 5 5600 |
//! | 6 | RTX 3070 and above, RX 6700 XT and above | Core i7-12700 and above, Ryzen 7 5800X3D, Ryzen 9 |
//!
//! Names that match nothing fall back to a conservative estimate (capped at
//! tier 4) so a new product line never disappears from the shelf, and never
//! over-promises either. Estimates are flagged so the UI can say so.

use serde::Serialize;

pub const MIN_TIER: u8 = 1;
pub const MAX_TIER: u8 = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Confidence {
    /// Matched a known product or a parsed model number.
    Listed,
    /// Guessed from core counts or video memory.
    Estimated,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tiered {
    pub tier: u8,
    pub confidence: Confidence,
}

fn listed(tier: u8) -> Option<Tiered> {
    Some(Tiered {
        tier: tier.clamp(MIN_TIER, MAX_TIER),
        confidence: Confidence::Listed,
    })
}

fn estimated(tier: u8) -> Option<Tiered> {
    Some(Tiered {
        tier: tier.clamp(MIN_TIER, MAX_TIER),
        confidence: Confidence::Estimated,
    })
}

fn demote(tier: u8) -> u8 {
    tier.saturating_sub(1).max(MIN_TIER)
}

// ---------------------------------------------------------------- GPU

/// First match wins, so specific names come before their prefixes.
const GPU_TABLE: &[(&str, u8)] = &[
    // NVIDIA RTX 50 / 40 / 30 / 20
    ("rtx 5090", 6),
    ("rtx 5080", 6),
    ("rtx 5070", 6),
    ("rtx 5060 ti", 6),
    ("rtx 5060", 5),
    ("rtx 5050", 4),
    ("rtx 4090", 6),
    ("rtx 4080", 6),
    ("rtx 4070", 6),
    ("rtx 4060 ti", 6),
    ("rtx 4060", 5),
    ("rtx 4050", 4),
    ("rtx 3090", 6),
    ("rtx 3080", 6),
    ("rtx 3070", 6),
    ("rtx 3060 ti", 6),
    ("rtx 3060", 5),
    ("rtx 3050", 4),
    ("titan rtx", 6),
    ("rtx 2080", 6),
    ("rtx 2070", 5),
    ("rtx 2060", 5),
    // NVIDIA GTX 16 / 10 / 9 / 7 / 6
    ("gtx 1660", 4),
    ("gtx 1650 super", 4),
    ("gtx 1650", 3),
    ("titan x", 5),
    ("titan v", 5),
    ("gtx 1080", 5),
    ("gtx 1070", 5),
    ("gtx 1060", 4),
    ("gtx 1050 ti", 3),
    ("gtx 1050", 3),
    ("gt 1030", 1),
    ("gtx 980 ti", 5),
    ("gtx 980", 4),
    ("gtx 970", 4),
    ("gtx 960", 3),
    ("gtx 950", 2),
    ("gtx 780", 3),
    ("gtx 770", 2),
    ("gtx 760", 2),
    ("gtx 750", 2),
    ("gtx 690", 3),
    ("gtx 680", 2),
    ("gtx 670", 2),
    ("gtx 660", 2),
    ("gtx 650", 1),
    ("gtx 6", 1),
    ("mx570", 2),
    ("mx550", 2),
    ("mx450", 1),
    ("mx350", 1),
    ("mx330", 1),
    ("mx250", 1),
    ("mx150", 1),
    ("mx130", 1),
    ("geforce gt ", 1),
    // AMD discrete
    ("rx 9070", 6),
    ("rx 9060 xt", 6),
    ("rx 7900", 6),
    ("rx 7800", 6),
    ("rx 7700", 6),
    ("rx 7600 xt", 5),
    ("rx 7600", 5),
    ("rx 6950", 6),
    ("rx 6900", 6),
    ("rx 6800", 6),
    ("rx 6750", 6),
    ("rx 6700 xt", 6),
    ("rx 6700", 5),
    ("rx 6650", 5),
    ("rx 6600", 5),
    ("rx 6500", 3),
    ("rx 6400", 3),
    ("rx 5700", 5),
    ("rx 5600", 5),
    ("rx 5500", 4),
    ("radeon vii", 5),
    ("vega 64", 5),
    ("vega 56", 5),
    ("rx 590", 4),
    ("rx 580", 4),
    ("rx 570", 4),
    ("rx 480", 4),
    ("rx 470", 4),
    ("rx 560", 3),
    ("rx 550", 2),
    ("rx 460", 3),
    ("r9 fury", 4),
    ("r9 390", 4),
    ("r9 290", 4),
    ("r9 380", 3),
    ("r9 280", 3),
    ("r9 270", 3),
    ("r7 370", 2),
    ("r7 360", 2),
    ("r7 260", 2),
    ("hd 7970", 3),
    ("hd 7870", 2),
    // AMD integrated
    ("radeon 890m", 4),
    ("radeon 880m", 3),
    ("radeon 780m", 3),
    ("radeon 760m", 3),
    ("radeon 740m", 2),
    ("radeon 680m", 3),
    ("radeon 660m", 2),
    ("radeon 610m", 1),
    ("vega 11", 2),
    ("vega 10", 2),
    ("vega 8", 2),
    ("vega 7", 2),
    ("vega 6", 1),
    ("vega 3", 1),
    // Intel
    ("arc b580", 5),
    ("arc b570", 5),
    ("arc a770", 5),
    ("arc a750", 5),
    ("arc a580", 4),
    ("arc a380", 3),
    ("arc 140", 3),
    ("arc(tm) graphics", 3),
    ("arc graphics", 3),
    ("iris xe", 2),
    ("iris plus", 1),
    ("iris pro", 1),
    ("uhd graphics", 1),
    ("hd graphics", 1),
];

fn is_laptop_gpu(name: &str) -> bool {
    name.contains("laptop")
        || name.contains("max-q")
        || name.contains(" mobile")
        || name.contains("notebook")
}

fn known_gpu_vendor(name: &str) -> bool {
    ["nvidia", "geforce", "amd", "radeon", "intel", "arc"]
        .iter()
        .any(|vendor| name.contains(vendor))
}

pub fn classify_gpu(raw_name: &str, dedicated_mb: u64) -> Option<Tiered> {
    let name = normalize(raw_name);
    for (pattern, tier) in GPU_TABLE {
        if name.contains(pattern) {
            let tier = if is_laptop_gpu(&name) {
                demote(*tier)
            } else {
                *tier
            };
            return listed(tier);
        }
    }
    if !known_gpu_vendor(&name) || dedicated_mb == 0 {
        return None;
    }
    let tier = match dedicated_mb {
        0..2048 => 1,
        2048..4096 => 2,
        4096..8192 => 3,
        _ => 4,
    };
    estimated(tier)
}

// ---------------------------------------------------------------- CPU

fn leading_digits(text: &str) -> Option<(u32, usize, &str)> {
    let digits: String = text.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return None;
    }
    let rest = &text[digits.len()..];
    digits.parse().ok().map(|value| (value, digits.len(), rest))
}

/// Normalizes a product name: lowercase, no trademark marks, single spaces.
fn normalize(raw: &str) -> String {
    raw.to_ascii_lowercase()
        .replace("(r)", "")
        .replace("(tm)", "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Splits a model number such as `13700h` into (generation, suffix). Intel
/// mobile parts use four digits from the 10th generation on (`1165G7` is 11th
/// generation), so a leading 1 means two generation digits there.
fn generation_and_suffix(model: &str, intel: bool) -> Option<(u32, String)> {
    let (value, digits, rest) = leading_digits(model)?;
    let generation = match digits {
        4 if intel && (1000..2000).contains(&value) => value / 100,
        4 | 5 => value / 1000,
        _ => return None,
    };
    let suffix: String = rest
        .chars()
        .take_while(char::is_ascii_alphanumeric)
        .collect();
    Some((generation, suffix))
}

fn low_power(suffix: &str) -> bool {
    suffix.starts_with('u') || suffix.starts_with('y')
}

fn intel_core_tier(name: &str) -> Option<u8> {
    if let Some(at) = name.find("core ultra ") {
        let tail = &name[at..];
        let class = tail.split("ultra ").nth(1)?.chars().next()?;
        let suffix = tail.split_whitespace().nth(3).unwrap_or("");
        let tier = if class == '5' { 5 } else { 6 };
        let suffix: String = suffix.chars().filter(char::is_ascii_alphabetic).collect();
        return Some(if low_power(&suffix) {
            demote(tier)
        } else {
            tier
        });
    }
    let at = name
        .find(" i3-")
        .or_else(|| name.find(" i5-"))
        .or_else(|| name.find(" i7-"))
        .or_else(|| name.find(" i9-"))?;
    let class = name.as_bytes()[at + 2] as char;
    let (generation, suffix) = generation_and_suffix(&name[at + 4..], true)?;
    let tier = match class {
        '3' => match generation {
            0..=4 => 1,
            5..=7 => 2,
            8..=10 => 3,
            _ => 4,
        },
        '5' => match generation {
            0..=4 => 2,
            5..=7 => 3,
            8..=9 => 4,
            _ => 5,
        },
        '7' => match generation {
            0..=6 => 3,
            7 => 4,
            8..=11 => 5,
            _ => 6,
        },
        _ => {
            if generation <= 8 {
                5
            } else {
                6
            }
        }
    };
    Some(if low_power(&suffix) {
        demote(tier)
    } else {
        tier
    })
}

fn amd_ryzen_tier(name: &str) -> Option<u8> {
    let at = name.find("ryzen ")?;
    let tail = &name[at + 6..];
    if tail.starts_with("ai ") {
        return Some(5);
    }
    if tail.starts_with("z1") || tail.starts_with("z2") {
        return Some(4);
    }
    if tail.starts_with("threadripper") {
        return Some(6);
    }
    let mut words = tail.split_whitespace();
    let class = words.next()?.chars().next()?;
    let model = words.next()?;
    let (generation, suffix) = generation_and_suffix(model, false)?;
    if suffix.contains("x3d") && generation >= 5 {
        return Some(6);
    }
    let tier = match class {
        '3' => match generation {
            0..=2 => 2,
            3..=4 => 3,
            _ => 4,
        },
        '5' => match generation {
            0..=1 => 3,
            2..=4 => 4,
            5..=6 => 5,
            _ => 6,
        },
        '7' => match generation {
            0..=2 => 4,
            3..=4 => 5,
            _ => 6,
        },
        _ => {
            if generation <= 2 {
                5
            } else {
                6
            }
        }
    };
    Some(if low_power(&suffix) {
        demote(tier)
    } else {
        tier
    })
}

fn legacy_cpu_tier(name: &str) -> Option<u8> {
    const ONE: &[&str] = &[
        "pentium", "celeron", "atom", "core2", "core 2", "athlon", "phenom", "sempron",
    ];
    if ONE.iter().any(|word| name.contains(word)) {
        return Some(1);
    }
    if name.contains(" fx-") || name.contains("amd fx") {
        return Some(2);
    }
    for series in [" a4-", " a6-", " a8-", " a10-", " a12-"] {
        if name.contains(series) {
            return Some(1);
        }
    }
    if let Some(at) = name.find("intel n")
        && name[at + 7..].starts_with(|c: char| c.is_ascii_digit())
    {
        return Some(2);
    }
    None
}

pub fn classify_cpu(raw_name: &str, logical_cores: usize) -> Option<Tiered> {
    let name = normalize(raw_name);
    if let Some(tier) = legacy_cpu_tier(&name)
        .or_else(|| intel_core_tier(&name))
        .or_else(|| amd_ryzen_tier(&name))
    {
        return listed(tier);
    }
    if logical_cores == 0 {
        return None;
    }
    let tier = match logical_cores {
        1..=2 => 1,
        3..=4 => 2,
        5..=8 => 3,
        _ => 4,
    };
    estimated(tier)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gpu(name: &str) -> Option<u8> {
        classify_gpu(name, 0).map(|t| t.tier)
    }

    fn cpu(name: &str) -> Option<u8> {
        classify_cpu(name, 8)
            .filter(|t| t.confidence == Confidence::Listed)
            .map(|t| t.tier)
    }

    #[test]
    fn nvidia_cards_map_to_reference_tiers() {
        assert_eq!(gpu("NVIDIA GeForce RTX 4090"), Some(6));
        assert_eq!(gpu("NVIDIA GeForce RTX 3060 Ti"), Some(6));
        assert_eq!(gpu("NVIDIA GeForce RTX 3060"), Some(5));
        assert_eq!(gpu("NVIDIA GeForce GTX 1060 6GB"), Some(4));
        assert_eq!(gpu("NVIDIA GeForce GTX 1050 Ti"), Some(3));
        assert_eq!(gpu("NVIDIA GeForce GT 1030"), Some(1));
    }

    #[test]
    fn specific_names_beat_prefixes() {
        assert_eq!(gpu("NVIDIA GeForce RTX 4060 Ti"), Some(6));
        assert_eq!(gpu("NVIDIA GeForce RTX 4060"), Some(5));
        assert_eq!(gpu("AMD Radeon RX 6700 XT"), Some(6));
        assert_eq!(gpu("AMD Radeon RX 6700"), Some(5));
        assert_eq!(gpu("NVIDIA GeForce GTX 1650 SUPER"), Some(4));
        assert_eq!(gpu("NVIDIA GeForce GTX 1650"), Some(3));
    }

    #[test]
    fn laptop_variants_are_demoted() {
        assert_eq!(gpu("NVIDIA GeForce RTX 3060 Laptop GPU"), Some(4));
        assert_eq!(gpu("NVIDIA GeForce RTX 4070 Laptop GPU"), Some(5));
    }

    #[test]
    fn integrated_graphics_classify_low() {
        assert_eq!(gpu("Intel(R) UHD Graphics 630"), Some(1));
        assert_eq!(gpu("Intel(R) Iris(R) Xe Graphics"), Some(2));
        assert_eq!(gpu("AMD Radeon 780M Graphics"), Some(3));
        assert_eq!(gpu("Intel(R) Arc(TM) A770 Graphics"), Some(5));
    }

    #[test]
    fn unlisted_gpu_is_estimated_from_video_memory_and_capped() {
        let guess = classify_gpu("NVIDIA GeForce RTX 9999", 24576).unwrap();
        assert_eq!(guess.confidence, Confidence::Estimated);
        assert_eq!(guess.tier, 4, "estimates never exceed tier 4");
        assert_eq!(classify_gpu("NVIDIA GeForce XYZ", 1024).unwrap().tier, 1);
    }

    #[test]
    fn unknown_vendor_or_no_memory_stays_unclassified() {
        assert!(classify_gpu("Microsoft Basic Render Driver", 0).is_none());
        assert!(classify_gpu("Mystery Adapter", 8192).is_none());
        assert!(classify_gpu("NVIDIA GeForce Future", 0).is_none());
    }

    #[test]
    fn intel_cpus_parse_class_and_generation() {
        assert_eq!(cpu("Intel(R) Core(TM) i7-8700 CPU @ 3.20GHz"), Some(5));
        assert_eq!(cpu("Intel(R) Core(TM) i5-8400 CPU @ 2.80GHz"), Some(4));
        assert_eq!(cpu("12th Gen Intel(R) Core(TM) i5-12400F"), Some(5));
        assert_eq!(cpu("13th Gen Intel(R) Core(TM) i7-13700K"), Some(6));
        assert_eq!(cpu("Intel(R) Core(TM) i5-4590 CPU @ 3.30GHz"), Some(2));
        assert_eq!(cpu("Intel(R) Core(TM) i3-3220 CPU @ 3.30GHz"), Some(1));
    }

    #[test]
    fn low_power_suffix_demotes_one_tier() {
        assert_eq!(cpu("Intel(R) Core(TM) i7-1165G7 @ 2.80GHz"), Some(5));
        assert_eq!(cpu("Intel(R) Core(TM) i7-8550U CPU @ 1.80GHz"), Some(4));
        assert_eq!(cpu("AMD Ryzen 5 5500U with Radeon Graphics"), Some(4));
    }

    #[test]
    fn ryzen_cpus_parse_class_and_generation() {
        assert_eq!(cpu("AMD Ryzen 5 3600 6-Core Processor"), Some(4));
        assert_eq!(cpu("AMD Ryzen 5 5600X 6-Core Processor"), Some(5));
        assert_eq!(cpu("AMD Ryzen 7 5800X3D 8-Core Processor"), Some(6));
        assert_eq!(cpu("AMD Ryzen 9 7950X 16-Core Processor"), Some(6));
        assert_eq!(cpu("AMD Ryzen 5 1600 Six-Core Processor"), Some(3));
    }

    #[test]
    fn legacy_cpus_are_tier_one_or_two() {
        assert_eq!(cpu("Intel(R) Celeron(R) N4020 CPU @ 1.10GHz"), Some(1));
        assert_eq!(cpu("Intel(R) Core(TM)2 Duo CPU E8400 @ 3.00GHz"), Some(1));
        assert_eq!(cpu("AMD FX(tm)-6300 Six-Core Processor"), Some(2));
    }

    #[test]
    fn core_ultra_parses_class_and_suffix() {
        assert_eq!(cpu("Intel(R) Core(TM) Ultra 7 155H"), Some(6));
        assert_eq!(cpu("Intel(R) Core(TM) Ultra 7 165U"), Some(5));
        assert_eq!(cpu("Intel(R) Core(TM) Ultra 5 125H"), Some(5));
    }

    #[test]
    fn unparsed_cpu_is_estimated_from_core_count_and_capped() {
        let guess = classify_cpu("Mystery Processor", 32).unwrap();
        assert_eq!(guess.confidence, Confidence::Estimated);
        assert_eq!(guess.tier, 4);
        assert_eq!(classify_cpu("Mystery Processor", 2).unwrap().tier, 1);
        assert!(classify_cpu("", 0).is_none());
    }
}
