//! Reads a store page's free-text system requirements ("Intel I5 4690 / AMD FX
//! 8350", "8 GB RAM") into the same tiers the app matches against. Used by the
//! catalog generator, not by the app at runtime.
//!
//! A requirement that cannot be read is an error, never a guess. The only
//! deliberate leniency is for old, generic requirements ("3D graphics card
//! compatible with DirectX 9.0c", "1.8 GHz"): those mean any PC from the last
//! fifteen years, which is tier 1.

use crate::classify::{Confidence, classify_cpu, classify_gpu};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedRequirements {
    pub cpu_tier: u8,
    pub gpu_tier: u8,
    pub ram_gb: u32,
    pub windows: u8,
    /// Which fallbacks were used, for the maintainer's review.
    pub notes: String,
}

const BRANDS: &[&str] = &[
    "nvidia", "intel", "geforce", "radeon", "core", "pentium", "athlon", "ati", "amd", "ryzen",
];

/// Store text often carries mangled (R) and (TM) marks: "NVIDIAr GeForcer", "ATIT".
fn clean(text: &str) -> String {
    let words: Vec<String> = text
        .split_whitespace()
        .map(|word| {
            let lower = word.to_ascii_lowercase();
            for brand in BRANDS {
                if lower.len() == brand.len() + 1
                    && lower.starts_with(brand)
                    && (word.ends_with('r') || word.ends_with('T') || word.ends_with('R'))
                {
                    return word[..word.len() - 1].to_string();
                }
            }
            word.to_string()
        })
        .collect();
    let mut text = words
        .join(" ")
        .replace(['®', '™', '©'], "")
        .replace("+ GHz", " GHz")
        .replace("+ GHZ", " GHz")
        .replace("+GHz", " GHz");
    text = space_model_numbers(&text);
    // Known typos and vague series names in store text, as the nearest listed card.
    for (from, to) in [("GT 950", "GTX 950"), ("Radeon R9 200", "Radeon R9 270")] {
        text = text.replace(from, to);
    }
    // Drop "(... recommended)" and "(... below minimum ...)" asides.
    while let Some(open) = text.find('(') {
        let Some(close) = text[open..].find(')') else {
            break;
        };
        let inner = text[open..open + close].to_ascii_lowercase();
        if inner.contains("recommended") || inner.contains("below") || inner.contains("not supp") {
            text.replace_range(open..=open + close, " ");
        } else {
            break;
        }
    }
    text
}

/// "GTX1070Ti" and "RX6600" become "GTX 1070Ti" and "RX 6600", which is how the
/// classifier's tables write them.
fn space_model_numbers(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len() + 4);
    let mut i = 0;
    while i < bytes.len() {
        let at_word_start = text[..i]
            .chars()
            .next_back()
            .is_none_or(|previous| !previous.is_alphanumeric());
        let prefix = ["GTX", "RTX", "GTS", "RX"].iter().find(|prefix| {
            at_word_start
                && text[i..].starts_with(*prefix)
                && bytes.get(i + prefix.len()).is_some_and(u8::is_ascii_digit)
        });
        if let Some(prefix) = prefix {
            out.push_str(prefix);
            out.push(' ');
            i += prefix.len();
        } else {
            let ch = text[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

fn alternatives(text: &str) -> Vec<String> {
    let mut parts = vec![text.to_string()];
    for sep in [" / ", ";", " or ", " OR ", ", "] {
        parts = parts
            .into_iter()
            .flat_map(|part| part.split(sep).map(str::to_string).collect::<Vec<_>>())
            .collect();
    }
    parts
        .into_iter()
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect()
}

fn ghz(text: &str) -> Option<f32> {
    let lower = text.to_ascii_lowercase();
    let at = lower.find("ghz")?;
    let number: String = lower[..at]
        .trim_end()
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    number.parse().ok()
}

/// "i3-3220 INTEL" and "i5-2500K" are Core models without the family name.
fn with_core_prefix(alt: &str) -> String {
    let lower = alt.trim_start().to_ascii_lowercase();
    let bare = lower.len() > 3
        && lower.starts_with('i')
        && matches!(lower.as_bytes()[1], b'3' | b'5' | b'7' | b'9')
        && matches!(lower.as_bytes()[2], b'-' | b' ')
        && lower.as_bytes().get(3).is_some_and(u8::is_ascii_digit);
    if bare {
        format!("Intel Core {}", alt.trim_start())
    } else {
        alt.to_string()
    }
}

fn cpu_tier(text: &str, notes: &mut Vec<&'static str>) -> Result<u8, String> {
    let cleaned = clean(text);
    let listed = alternatives(&cleaned)
        .iter()
        .map(|alt| with_core_prefix(alt))
        .filter_map(|alt| classify_cpu(&alt, 0))
        .filter(|t| t.confidence == Confidence::Listed)
        .map(|t| t.tier)
        .max();
    if let Some(tier) = listed {
        if alternatives(&cleaned)
            .iter()
            .any(|alt| classify_cpu(alt, 0).is_none())
        {
            notes.push("cpu: some alternatives unclassified");
        }
        return Ok(tier);
    }
    let lower = cleaned.to_ascii_lowercase();
    // "Core i5 or equivalent" with no model number, or a bare "i5".
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    for (needle, tier) in [("i3", 2), ("i5", 3), ("i7", 4)] {
        if lower.contains(&format!("core {needle}"))
            || lower.contains(&format!("intel {needle}"))
            || words.contains(&needle)
        {
            notes.push("cpu: generic Core family");
            return Ok(tier);
        }
    }
    if lower.contains("4th generation") {
        notes.push("cpu: generic Core generation");
        return Ok(2);
    }
    let mentions = |needles: &[&str]| needles.iter().any(|n| lower.contains(n));
    if mentions(&[
        "quad core",
        "quad-core",
        "quadcore",
        "4 core",
        "4-core",
        "4 cores",
    ]) {
        notes.push("cpu: generic core count");
        return Ok(2);
    }
    let old = [
        "pentium",
        "athlon",
        "celeron",
        "core 2",
        "core2",
        "dual core",
        "dual-core",
        "dualcore",
        "core duo",
        "core solo",
        "single core",
        "phenom",
        "duron",
    ];
    let slow_clock = ghz(&lower).is_some_and(|g| g <= 3.0);
    if old.iter().any(|n| lower.contains(n)) || (lower.contains("ghz") && slow_clock) {
        notes.push("cpu: old or generic clock-speed requirement");
        return Ok(1);
    }
    Err(format!("unreadable CPU requirement '{text}'"))
}

fn gpu_tier(text: &str, notes: &mut Vec<&'static str>) -> Result<u8, String> {
    let cleaned = clean(text);
    let listed = alternatives(&cleaned)
        .iter()
        .filter_map(|alt| classify_gpu(alt, 0))
        .filter(|t| t.confidence == Confidence::Listed)
        .map(|t| t.tier)
        .max();
    if let Some(tier) = listed {
        if alternatives(&cleaned)
            .iter()
            .any(|alt| classify_gpu(alt, 0).is_none())
        {
            notes.push("gpu: some alternatives unclassified");
        }
        return Ok(tier);
    }
    let lower = cleaned.to_ascii_lowercase();
    // Anything that looks like a current card is never waved through.
    let modern = [
        "rtx",
        "gtx 9",
        "gtx 1",
        "rx ",
        "arc ",
        "vega",
        "radeon vii",
        "radeon pro",
        "titan",
        "directx 12",
        "dx12",
        "directx 11.1",
    ];
    // "6800 XT" is current; "HD 2600 XT" and "X1950 XT" are old.
    let current_xt = lower.contains(" xt")
        && !(lower.contains("hd ") || lower.contains("hd2") || lower.contains("x1"));
    if current_xt || modern.iter().any(|m| lower.contains(m)) {
        return Err(format!("unreadable GPU requirement '{text}'"));
    }
    // Named old cards and API levels: DX9-era or older, so any PC today.
    let old_specific = [
        "directx 9",
        "directx 8",
        "directx 7",
        "directx 10",
        "shader model",
        "geforce 3",
        "geforce 4",
        "geforce 6",
        "geforce 7",
        "geforce 8",
        "geforce 9",
        "geforce fx",
        "nvidia 6",
        "nvidia 7",
        "nvidia 8",
        "nv8",
        "7600",
        "7800",
        "8600",
        "8800",
        "9600",
        "9800",
        "6600",
        "gf 8",
        "fx 5",
        "radeon 9",
        "radeon x",
        "ati 1",
        "ati x",
        "hd 1950",
        "hd2400",
        "radeon hd 2",
        "radeon hd 3",
        "radeon hd 4",
        "radeon hd 5",
        "radeon hd 6",
        "gtx 2",
        "gtx 4",
        "gtx 5",
        "radeon 2",
        "radeon 3",
        "radeon 4",
        "hd 2000",
        "hd 3000",
        "hd 4000",
        "hd 2600",
        "opengl 1",
        "opengl 2",
    ];
    if old_specific.iter().any(|g| lower.contains(g)) {
        notes.push("gpu: old or generic requirement");
        return Ok(1);
    }
    // API level alone ("DirectX 11 compatible", "Vulkan 1.1") means any recent
    // GPU, but only when the text does not also name a model we cannot place.
    let api_level = ["directx 11", "dx11", "opengl 3", "vulkan 1.0", "vulkan 1.1"];
    if !has_model_number(&lower) && api_level.iter().any(|g| lower.contains(g)) {
        notes.push("gpu: API level only");
        return Ok(1);
    }
    // Vague wording with no model number at all ("3D graphics card", "128 MB").
    let broad = [
        "video memory",
        "vram",
        "video",
        "display memory",
        "graphics card",
        "3d graphics",
        "3d accelerat",
        "hardware t&l",
        "accelerated",
        "discreet",
        "discrete",
        "integrated",
        "dedicated",
    ];
    let small_memory = first_memory_mb(&lower).is_some_and(|mb| mb <= 1024);
    if !has_model_number(&lower) && (broad.iter().any(|g| lower.contains(g)) || small_memory) {
        notes.push("gpu: old or generic requirement");
        return Ok(1);
    }
    Err(format!("unreadable GPU requirement '{text}'"))
}

/// Text with memory and clock figures ("512 MB", "2.4 GHz") removed.
fn without_units(lower: &str) -> String {
    let bytes = lower.as_bytes();
    let mut out = String::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                i += 1;
            }
            let mut j = i;
            while j < bytes.len() && bytes[j] == b' ' {
                j += 1;
            }
            let rest = &lower[j..];
            if ["mb", "gb", "ghz", "mhz"]
                .iter()
                .any(|u| rest.starts_with(u))
            {
                continue;
            }
            out.push_str(&lower[start..i]);
        } else {
            let ch = lower[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

/// Whether the text names a card by a model number of three or more digits.
fn has_model_number(lower: &str) -> bool {
    let mut run = 0;
    for byte in without_units(lower).bytes() {
        if byte.is_ascii_digit() {
            run += 1;
            if run >= 3 {
                return true;
            }
        } else {
            run = 0;
        }
    }
    false
}

/// The first "N MB" or "N GB" figure, in MB.
fn first_memory_mb(lower: &str) -> Option<u32> {
    let compact = lower.replace(',', "");
    let at = compact.find("mb").or_else(|| compact.find("gb"))?;
    let unit_gb = compact[at..].starts_with("gb");
    let number: String = compact[..at]
        .trim_end()
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let value: f32 = number.parse().ok()?;
    Some(if unit_gb { value * 1024.0 } else { value } as u32)
}
fn ram_gb(text: &str) -> Result<u32, String> {
    let lower = text.to_ascii_lowercase().replace(',', "");
    let Some(at) = lower.find("gb").or_else(|| lower.find("mb")) else {
        return Err(format!("unreadable memory requirement '{text}'"));
    };
    let unit_is_gb = lower[at..].starts_with("gb");
    let number: String = lower[..at]
        .trim_end()
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let value: f32 = number
        .parse()
        .map_err(|_| format!("unreadable memory requirement '{text}'"))?;
    let gb = if unit_is_gb { value } else { value / 1024.0 };
    Ok((gb.ceil() as u32).max(1))
}

/// Windows 10 unless only Windows 11 is named. Older versions mean 10 here:
/// the app only runs on 10 and 11.
fn windows(text: &str) -> u8 {
    let lower = text.to_ascii_lowercase();
    if lower.contains("11") && !lower.contains("10") {
        11
    } else {
        10
    }
}

pub fn parse_requirements(
    cpu: &str,
    gpu: &str,
    memory: &str,
    system: &str,
) -> Result<ParsedRequirements, String> {
    let mut notes = Vec::new();
    let cpu_tier = cpu_tier(cpu, &mut notes)?;
    let gpu_tier = gpu_tier(gpu, &mut notes)?;
    Ok(ParsedRequirements {
        cpu_tier,
        gpu_tier,
        ram_gb: ram_gb(memory)?,
        windows: windows(system),
        notes: notes.join("; "),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mangled_trademark_marks_are_cleaned() {
        assert_eq!(
            clean("NVIDIAr GeForcer GTX 550 or ATIT RadeonT HD 6XXX"),
            "NVIDIA GeForce GTX 550 or ATI Radeon HD 6XXX"
        );
    }

    #[test]
    fn model_numbers_get_a_space_only_after_known_prefixes() {
        assert_eq!(
            space_model_numbers("Nvidia GTX1070Ti / RX6600"),
            "Nvidia GTX 1070Ti / RX 6600"
        );
        assert_eq!(
            space_model_numbers("GTX 970 and Core i5"),
            "GTX 970 and Core i5"
        );
        assert_eq!(space_model_numbers("XRX6 ÄRX7"), "XRX6 ÄRX7");
    }

    #[test]
    fn recommended_asides_are_dropped() {
        let text = clean("Pentium 4 2.4 GHz (Pentium 4 3.0 GHz recommended). Athlon XP");
        assert!(!text.contains("recommended"), "{text}");
    }

    #[test]
    fn memory_rounds_up_and_reads_both_units() {
        assert_eq!(ram_gb("8 GB RAM"), Ok(8));
        assert_eq!(ram_gb("1.5 GB RAM"), Ok(2));
        assert_eq!(ram_gb("512 MB"), Ok(1));
        assert_eq!(ram_gb("8GB"), Ok(8));
        assert!(ram_gb("plenty").is_err());
    }

    #[test]
    fn windows_means_10_unless_only_11_is_named() {
        assert_eq!(windows("Windows 10 64-bit"), 10);
        assert_eq!(windows("Windows (10, 11)"), 10);
        assert_eq!(windows("Windows 7 SP1 / 8.1 / 10"), 10);
        assert_eq!(windows("Windows 11"), 11);
    }

    #[test]
    fn generic_old_requirements_are_tier_one_and_flagged() {
        let parsed = parse_requirements(
            "1.8 GHz",
            "3D graphics card compatible with DirectX 9.0c",
            "2 GB RAM",
            "Windows (10, 11)",
        )
        .unwrap();
        assert_eq!((parsed.cpu_tier, parsed.gpu_tier, parsed.ram_gb), (1, 1, 2));
        assert!(!parsed.notes.is_empty());
    }

    #[test]
    fn old_cards_pass_but_current_ones_without_a_listed_model_do_not() {
        let gpu = |text: &str| gpu_tier(text, &mut Vec::new());
        assert_eq!(gpu("ATI Radeon HD 2600 XT, nVidia 8600"), Ok(1));
        assert_eq!(gpu("NVIDIA GeForce GTX260 or ATI Radeon HD 6790"), Ok(1));
        assert_eq!(gpu("DirectX 11 compatible, 1 GB VRAM"), Ok(1));
        assert_eq!(gpu("128 MB"), Ok(1));
        assert!(gpu("AMD Radeon 7800 XT 16GB").is_err());
        assert!(gpu("DirectX 11 compatible, Radeon 6800").is_err());
        assert!(
            gpu("NVIDIA GTX1070Ti 8GB VRAM").is_err()
                || gpu("NVIDIA GTX1070Ti 8GB VRAM").unwrap() > 1
        );
        assert!(
            gpu("Intel Arc A770 16GB").is_ok_and(|tier| tier > 1),
            "a listed modern card keeps its tier"
        );
        assert!(gpu("").is_err());
    }

    #[test]
    fn generic_cpu_wording_is_read_and_unreadable_wording_is_refused() {
        let cpu = |text: &str| cpu_tier(text, &mut Vec::new());
        assert_eq!(cpu("Quad Core"), Ok(2));
        assert_eq!(cpu("Dualcore CPU"), Ok(1));
        assert_eq!(cpu("i5"), Ok(3));
        assert!(cpu("i3-3220 INTEL or AMD Equivalent").is_ok());
        assert!(cpu("SSE2 instruction set support").is_err());
        assert!(cpu("").is_err());
    }

    #[test]
    fn modern_unlisted_hardware_is_refused_not_guessed() {
        assert!(
            parse_requirements(
                "Intel Core i9-99999K",
                "NVIDIA RTX 9090",
                "16 GB",
                "Windows 10"
            )
            .is_err()
        );
    }
}
