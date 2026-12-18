//! Local-machine decisions around a repack: how much disk it needs, which exe
//! the installed game actually is, which file in the staging folder is the
//! installer, and the Inno Setup command that runs it. All pure — the host
//! reads the filesystem, spawns the process, and feeds the results back.

/// FitGirl repacks need roughly twice the final size mid-install: the repack
/// stays in staging while the game extracts beside it.
pub const INSTALL_SPACE_FACTOR: u64 = 2;

/// Bytes that must be free before downloading a repack of `total_bytes`.
pub fn download_space_needed(total_bytes: u64) -> u64 {
    total_bytes
}

/// Bytes that must be free before installing: the repack plus the game.
pub fn install_space_needed(total_bytes: u64) -> u64 {
    total_bytes.saturating_mul(INSTALL_SPACE_FACTOR)
}

/// True when `free_bytes` covers `needed_bytes`.
pub fn has_room(free_bytes: u64, needed_bytes: u64) -> bool {
    free_bytes >= needed_bytes
}

/// An executable found under a folder, as enumerated by the host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExeCandidate {
    /// Full path to the exe.
    pub path: String,
    /// File size in bytes.
    pub size: u64,
    /// True when it sits directly in the folder being scanned (not a subfolder).
    pub direct: bool,
}

fn file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// Lowercase letters and digits only, for comparing names loosely.
fn squash(value: &str) -> String {
    value
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// True for the repack's uninstaller (`unins000.exe`, `Uninstall.exe`, ...).
pub fn is_uninstaller(name: &str) -> bool {
    file_name(name).to_ascii_lowercase().contains("unins")
}

/// True when an exe's name reads as the game's title: the title's letters and
/// digits appear inside the exe name, or a distinctive exe name (four or more
/// characters) appears inside the title. "Hollow Knight" matches
/// "Hollow Knight.exe" and "hollowknight.exe"; "game.exe" matches neither.
pub fn exe_matches_title(exe_name: &str, title: &str) -> bool {
    let stem = file_name(exe_name)
        .rsplit_once('.')
        .map(|(before, _)| before)
        .unwrap_or(file_name(exe_name));
    let exe = squash(stem);
    let title = squash(title);
    if exe.is_empty() || title.is_empty() {
        return false;
    }
    exe.contains(&title) || (title.contains(&exe) && exe.len() >= 4)
}

/// Picks the game's exe from the install folder. An exe whose name matches the
/// title wins (shallower and larger first); otherwise the largest non-
/// uninstaller exe directly in the folder; otherwise the largest non-
/// uninstaller exe anywhere below it. Returns the chosen exe's path.
pub fn pick_exe(candidates: &[ExeCandidate], title: &str) -> Option<String> {
    let mut matched: Vec<&ExeCandidate> = candidates
        .iter()
        .filter(|c| exe_matches_title(file_name(&c.path), title))
        .collect();
    if !matched.is_empty() {
        matched.sort_by(|a, b| b.direct.cmp(&a.direct).then(b.size.cmp(&a.size)));
        return Some(matched[0].path.clone());
    }
    candidates
        .iter()
        .filter(|c| c.direct && !is_uninstaller(&c.path) && c.size > 0)
        .max_by_key(|c| c.size)
        .or_else(|| {
            candidates
                .iter()
                .filter(|c| !is_uninstaller(&c.path) && c.size > 0)
                .max_by_key(|c| c.size)
        })
        .map(|c| c.path.clone())
}

/// Picks the repack's installer from the staging folder: a file named setup or
/// install wins, otherwise the largest exe.
pub fn pick_installer(candidates: &[ExeCandidate]) -> Option<String> {
    let named = candidates
        .iter()
        .filter(|c| {
            let name = file_name(&c.path).to_ascii_lowercase();
            name.starts_with("setup") || name.starts_with("install")
        })
        .max_by_key(|c| c.size);
    if let Some(best) = named {
        return Some(best.path.clone());
    }
    candidates
        .iter()
        .filter(|c| c.size > 0)
        .max_by_key(|c| c.size)
        .map(|c| c.path.clone())
}

/// The Inno Setup command that installs a repack silently into `install_dir`.
/// The flags match the GOG convention; `/DIR` points the install at the game's
/// folder. Returns `(program, args)` for the host to spawn — a spaced install
/// dir is one arg, so the host's process builder quotes it.
pub fn install_command(installer: &str, install_dir: &str) -> (String, Vec<String>) {
    let args = vec![
        "/VERYSILENT".to_string(),
        "/SP-".to_string(),
        "/SUPPRESSMSGBOXES".to_string(),
        "/NORESTART".to_string(),
        format!("/DIR={install_dir}"),
    ];
    (installer.to_string(), args)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exe(path: &str, size: u64, direct: bool) -> ExeCandidate {
        ExeCandidate {
            path: path.to_string(),
            size,
            direct,
        }
    }

    #[test]
    fn space_scales_for_install() {
        assert_eq!(download_space_needed(1000), 1000);
        assert_eq!(install_space_needed(1000), 2000);
        assert_eq!(install_space_needed(u64::MAX), u64::MAX);
        assert!(has_room(2000, 2000));
        assert!(!has_room(1999, 2000));
    }

    #[test]
    fn uninstallers_are_recognised() {
        assert!(is_uninstaller(r"C:\G\unins000.exe"));
        assert!(is_uninstaller("Uninstall Foo.exe"));
        assert!(!is_uninstaller("Hollow Knight.exe"));
        assert!(!is_uninstaller("setup.exe"));
    }

    #[test]
    fn exe_names_match_titles_loosely() {
        assert!(exe_matches_title("Hollow Knight.exe", "Hollow Knight"));
        assert!(exe_matches_title("hollowknight.exe", "Hollow Knight"));
        assert!(exe_matches_title("HollowKnight_x64.exe", "Hollow Knight"));
        assert!(exe_matches_title(
            "deus ex goty.exe",
            "Deus Ex GOTY Edition"
        ));
        assert!(!exe_matches_title("game.exe", "Hollow Knight"));
        assert!(!exe_matches_title("ex.exe", "Deus Ex GOTY Edition"));
        assert!(exe_matches_title("GOTY.exe", "Deus Ex GOTY Edition"));
    }

    #[test]
    fn a_title_match_beats_a_larger_other_exe() {
        let candidates = vec![
            exe(r"C:\G\big.exe", 900, true),
            exe(r"C:\G\Hollow Knight.exe", 100, true),
        ];
        assert_eq!(
            pick_exe(&candidates, "Hollow Knight").as_deref(),
            Some(r"C:\G\Hollow Knight.exe")
        );
    }

    #[test]
    fn without_a_match_the_largest_direct_exe_wins() {
        let candidates = vec![
            exe(r"C:\G\unins000.exe", 800, true),
            exe(r"C:\G\game.exe", 500, true),
            exe(r"C:\G\small.exe", 10, true),
        ];
        assert_eq!(
            pick_exe(&candidates, "Whatever").as_deref(),
            Some(r"C:\G\game.exe")
        );
    }

    #[test]
    fn the_recursive_fallback_reaches_into_subfolders() {
        let candidates = vec![
            exe(r"C:\G\unins000.exe", 800, true),
            exe(r"C:\G\bin\game.exe", 500, false),
        ];
        assert_eq!(
            pick_exe(&candidates, "Whatever").as_deref(),
            Some(r"C:\G\bin\game.exe")
        );
    }

    #[test]
    fn an_empty_folder_picks_nothing() {
        assert_eq!(pick_exe(&[], "Whatever"), None);
    }

    #[test]
    fn setup_is_preferred_as_the_installer() {
        let candidates = vec![
            exe(r"C:\S\data.bin", 900, true),
            exe(r"C:\S\setup.exe", 100, true),
        ];
        assert_eq!(
            pick_installer(&candidates).as_deref(),
            Some(r"C:\S\setup.exe")
        );
        let fallback = vec![exe(r"C:\S\repack.exe", 100, true)];
        assert_eq!(
            pick_installer(&fallback).as_deref(),
            Some(r"C:\S\repack.exe")
        );
        assert_eq!(pick_installer(&[]), None);
    }

    #[test]
    fn the_install_command_carries_inno_flags() {
        let (program, args) = install_command(r"C:\S\setup.exe", r"C:\Games\Foo");
        assert_eq!(program, r"C:\S\setup.exe");
        assert_eq!(args[0], "/VERYSILENT");
        assert!(args.contains(&"/SP-".to_string()));
        assert!(args.contains(&"/SUPPRESSMSGBOXES".to_string()));
        assert!(args.contains(&"/NORESTART".to_string()));
        assert_eq!(args.last().unwrap(), r"/DIR=C:\Games\Foo");
    }
}
