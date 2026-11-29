use std::process::Command;

#[derive(Clone, Copy)]
enum GioAction {
    LaunchDesktopEntry,
    OpenUri,
}

fn gio_command(action: GioAction, target: &str) -> Command {
    let mut command = Command::new("gio");
    match action {
        GioAction::LaunchDesktopEntry => {
            command.arg("launch");
        }
        GioAction::OpenUri => {
            command.arg("open");
        }
    }
    command.arg(target);
    command
}

fn has_execute_permission(mode: u32) -> bool {
    mode & 0o111 != 0
}

pub(super) fn is_supported_target(target: &str) -> bool {
    let target = target.trim();
    if super::super::is_steam_url(target) {
        return true;
    }

    if !target.starts_with('/') {
        return false;
    }

    match std::path::Path::new(target)
        .extension()
        .and_then(std::ffi::OsStr::to_str)
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("desktop") => true,
        Some("exe" | "lnk") => false,
        _ => true,
    }
}

#[cfg(target_os = "linux")]
pub(super) fn is_ready_target(target: &str) -> bool {
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;

    if super::super::is_steam_url(target) {
        return true;
    }
    if !is_supported_target(target) {
        return false;
    }
    let path = Path::new(target);
    if !path.is_file() {
        return false;
    }
    if path
        .extension()
        .and_then(std::ffi::OsStr::to_str)
        .is_some_and(|extension| extension.eq_ignore_ascii_case("desktop"))
    {
        return true;
    }
    path.metadata()
        .map(|metadata| has_execute_permission(metadata.permissions().mode()))
        .unwrap_or(false)
}

#[cfg(target_os = "linux")]
pub(super) fn start_program(target: &str) -> Result<super::LaunchTracking, String> {
    use std::path::PathBuf;

    if !is_supported_target(target) {
        return Err("Link a Linux executable, .desktop entry, or safe Steam link.".into());
    }
    if super::super::is_steam_url(target) {
        gio_command(GioAction::OpenUri, target)
            .spawn()
            .map_err(|error| format!("Couldn't open Steam. {error}"))?;
        return Ok(super::LaunchTracking::Detached);
    }

    let path = PathBuf::from(target);
    if !path.is_file() {
        return Err("That program is not on this PC.".into());
    }
    if path
        .extension()
        .and_then(std::ffi::OsStr::to_str)
        .is_some_and(|extension| extension.eq_ignore_ascii_case("desktop"))
    {
        gio_command(GioAction::LaunchDesktopEntry, target)
            .spawn()
            .map_err(|error| format!("Couldn't open that desktop entry. {error}"))?;
        return Ok(super::LaunchTracking::Detached);
    }
    if !is_ready_target(target) {
        return Err("Choose a file marked as executable.".into());
    }

    let mut command = Command::new(&path);
    if let Some(directory) = path.parent() {
        command.current_dir(directory);
    }
    let child = command
        .spawn()
        .map_err(|error| format!("Couldn't start it. {error}"))?;
    Ok(super::LaunchTracking::Child(child))
}

#[cfg(any(target_os = "linux", test))]
#[cfg_attr(test, allow(dead_code))]
pub(super) fn scan_installed_games(
    existing_ids: &std::collections::HashSet<String>,
    existing_links: &std::collections::HashSet<String>,
) -> Vec<super::super::ScannedGame> {
    scan_steam_from_roots(steam_roots(), existing_ids, existing_links)
}

#[cfg(any(target_os = "linux", test))]
#[cfg_attr(test, allow(dead_code))]
fn steam_roots() -> Vec<std::path::PathBuf> {
    let Some(home) = std::env::var_os("HOME") else {
        return Vec::new();
    };
    steam_roots_from_home(&std::path::PathBuf::from(home))
}

fn steam_roots_from_home(home: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut roots = vec![
        home.join(".steam").join("steam"),
        home.join(".steam").join("root"),
        home.join(".local").join("share").join("Steam"),
        home.join(".var")
            .join("app")
            .join("com.valvesoftware.Steam")
            .join(".local")
            .join("share")
            .join("Steam"),
    ];
    let mut seen = std::collections::HashSet::new();
    roots.retain(|root| {
        root.is_dir()
            && seen.insert(
                std::fs::canonicalize(root)
                    .unwrap_or_else(|_| root.clone())
                    .to_string_lossy()
                    .into_owned(),
            )
    });
    roots
}

fn steam_libraries(roots: Vec<std::path::PathBuf>) -> Vec<std::path::PathBuf> {
    let mut libraries = Vec::new();
    for root in roots {
        libraries.push(root.clone());
        let library_file = root.join("steamapps").join("libraryfolders.vdf");
        if let Ok(text) = std::fs::read_to_string(library_file) {
            libraries.extend(
                super::super::vdf_values(&text, "path")
                    .into_iter()
                    .map(std::path::PathBuf::from),
            );
        }
    }

    let mut seen_libraries = std::collections::HashSet::new();
    libraries.retain(|library| {
        library.is_dir()
            && seen_libraries.insert(
                std::fs::canonicalize(library)
                    .unwrap_or_else(|_| library.clone())
                    .to_string_lossy()
                    .into_owned(),
            )
    });
    libraries
}

fn scan_steam_from_roots(
    roots: Vec<std::path::PathBuf>,
    existing_ids: &std::collections::HashSet<String>,
    existing_links: &std::collections::HashSet<String>,
) -> Vec<super::super::ScannedGame> {
    let mut found = Vec::new();
    for library in steam_libraries(roots) {
        let steamapps = library.join("steamapps");
        let Ok(entries) = std::fs::read_dir(&steamapps) else {
            continue;
        };
        let mut entries: Vec<_> = entries.flatten().collect();
        entries.sort_by_key(std::fs::DirEntry::file_name);
        for entry in entries {
            let path = entry.path();
            let Some(app_id) = path
                .file_name()
                .and_then(std::ffi::OsStr::to_str)
                .and_then(|name| name.strip_prefix("appmanifest_"))
                .and_then(|name| name.strip_suffix(".acf"))
                .filter(|id| !id.is_empty() && id.chars().all(|char| char.is_ascii_digit()))
                .map(str::to_owned)
            else {
                continue;
            };
            let Ok(text) = std::fs::read_to_string(path) else {
                continue;
            };
            let app_type = super::super::vdf_values(&text, "type")
                .into_iter()
                .next()
                .unwrap_or_default();
            if ["tool", "config", "video", "music"]
                .iter()
                .any(|excluded| app_type.eq_ignore_ascii_case(excluded))
            {
                continue;
            }
            let Some(title) = super::super::vdf_values(&text, "name")
                .into_iter()
                .next()
                .filter(|title| !title.trim().is_empty())
            else {
                continue;
            };
            super::super::scan_candidate(
                &mut found,
                existing_ids,
                existing_links,
                format!("steam-{app_id}"),
                title,
                format!("steam://rungameid/{app_id}"),
            );
        }
    }
    found
}

fn steam_library_installed_from_roots(roots: &[std::path::PathBuf], app_id: &str) -> bool {
    let manifest = format!("appmanifest_{app_id}.acf");
    steam_libraries(roots.to_vec())
        .iter()
        .any(|root| root.join("steamapps").join(&manifest).is_file())
}

#[cfg(any(target_os = "linux", test))]
#[cfg_attr(test, allow(dead_code))]
pub(super) fn uninstall_plan_for(
    game: &super::super::Game,
) -> Result<super::super::UninstallPlan, String> {
    steam_uninstall_plan_for_roots(game, steam_roots())
}

fn steam_uninstall_plan_for_roots(
    game: &super::super::Game,
    roots: Vec<std::path::PathBuf>,
) -> Result<super::super::UninstallPlan, String> {
    let Some(app_id) = super::super::numeric_id("steam-", &game.id) else {
        return Err(
            "No supported uninstaller was found for this game. Remove it from Steam manually."
                .into(),
        );
    };
    if !steam_library_installed_from_roots(&roots, app_id) {
        return Err("The Steam game is not installed on this PC.".into());
    }
    Ok(super::super::UninstallPlan {
        game_id: game.id.clone(),
        title: game.title.clone(),
        source: "Steam".into(),
        command: format!("steam://uninstall/{app_id}"),
        arguments: Vec::new(),
        quiet: false,
        detail: "Steam will open its uninstall confirmation.".into(),
        install_location: None,
    })
}

#[cfg(any(target_os = "linux", test))]
pub(super) fn start_uninstaller(
    plan: &super::super::UninstallPlan,
) -> Result<Option<super::LaunchTracking>, String> {
    if plan.source != "Steam" || !super::super::is_steam_url(&plan.command) {
        return Err("No supported uninstaller was found for this game.".into());
    }
    let status = gio_command(GioAction::OpenUri, &plan.command)
        .status()
        .map_err(|error| format!("Couldn't open Steam. {error}"))?;
    if !status.success() {
        return Err("Steam could not open the uninstall confirmation.".into());
    }
    Ok(None)
}

#[cfg(any(target_os = "linux", test))]
#[cfg_attr(test, allow(dead_code))]
pub(super) fn game_still_installed(game: &super::super::Game) -> bool {
    let Some(app_id) = super::super::steam_app_id(&game.exe) else {
        return false;
    };
    steam_library_installed_from_roots(&steam_roots(), &app_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use std::fs;
    use std::path::PathBuf;

    struct TestDirectory(PathBuf);

    impl TestDirectory {
        fn new() -> Self {
            let unique = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let path = std::env::temp_dir().join(format!("g-spot-linux-steam-{unique}"));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn write_app_manifest(library: &std::path::Path, app_id: &str, title: &str) {
        let steamapps = library.join("steamapps");
        fs::create_dir_all(&steamapps).unwrap();
        fs::write(
            steamapps.join(format!("appmanifest_{app_id}.acf")),
            format!(
                "\"AppState\" {{ \"appid\" \"{app_id}\" \"name\" \"{title}\" \"type\" \"game\" }}"
            ),
        )
        .unwrap();
    }

    fn game(id: &str, target: &str) -> super::super::super::Game {
        super::super::super::Game {
            id: id.into(),
            title: "Example Game".into(),
            developer: String::new(),
            blurb: String::new(),
            exe: target.into(),
            accent: "#E25B45".into(),
            artwork: None,
            artwork_credit: None,
        }
    }

    fn escape_vdf_path(path: &std::path::Path) -> String {
        path.to_string_lossy().replace('\\', "\\\\")
    }

    fn write_library_folders(root: &std::path::Path, libraries: &[&std::path::Path]) {
        let steamapps = root.join("steamapps");
        fs::create_dir_all(&steamapps).unwrap();
        let paths = libraries
            .iter()
            .enumerate()
            .map(|(index, path)| {
                format!("\"{index}\" {{ \"path\" \"{}\" }}", escape_vdf_path(path))
            })
            .collect::<Vec<_>>()
            .join(" ");
        fs::write(
            steamapps.join("libraryfolders.vdf"),
            format!("\"libraryfolders\" {{ {paths} }}"),
        )
        .unwrap();
    }

    #[test]
    fn accepts_linux_executable_desktop_and_safe_steam_targets() {
        assert!(is_supported_target("/home/player/Games/runner"));
        assert!(is_supported_target(
            "/home/player/.local/share/applications/game.desktop"
        ));
        assert!(is_supported_target("steam://rungameid/400"));
    }

    #[test]
    fn rejects_windows_shortcuts_and_unsafe_urls() {
        assert!(!is_supported_target("/home/player/Games/game.lnk"));
        assert!(!is_supported_target("/home/player/Games/game.exe"));
        assert!(!is_supported_target("https://example.com"));
        assert!(!is_supported_target("steam://run/1; touch /tmp/unsafe"));
    }

    #[test]
    fn linux_executable_mode_requires_an_execute_bit() {
        assert!(has_execute_permission(0o755));
        assert!(has_execute_permission(0o100));
        assert!(!has_execute_permission(0o644));
    }

    #[test]
    fn steam_scan_walks_additional_libraries_and_deduplicates_roots() {
        let temp = TestDirectory::new();
        let steam_root = temp.0.join("Steam");
        let additional_library = temp.0.join("Games");
        write_app_manifest(&steam_root, "620", "Portal 2");
        write_app_manifest(&additional_library, "440", "Team Fortress 2");

        write_library_folders(&steam_root, &[&steam_root, &additional_library]);

        let found = scan_steam_from_roots(
            vec![steam_root.clone(), steam_root],
            &HashSet::new(),
            &HashSet::new(),
        );

        assert_eq!(
            found
                .iter()
                .map(|game| game.id.as_str())
                .collect::<Vec<_>>(),
            ["steam-620", "steam-440"]
        );
        assert_eq!(found[0].exe, "steam://rungameid/620");
        assert_eq!(found[1].title, "Team Fortress 2");
    }

    #[test]
    fn steam_root_discovery_includes_native_and_flatpak_paths() {
        let temp = TestDirectory::new();
        let native = temp.0.join(".local").join("share").join("Steam");
        let flatpak = temp
            .0
            .join(".var")
            .join("app")
            .join("com.valvesoftware.Steam")
            .join(".local")
            .join("share")
            .join("Steam");
        fs::create_dir_all(&native).unwrap();
        fs::create_dir_all(&flatpak).unwrap();

        let roots = steam_roots_from_home(&temp.0);

        assert!(roots.contains(&native));
        assert!(roots.contains(&flatpak));
    }

    #[test]
    fn linux_uninstall_plan_only_offers_verified_steam_uninstall() {
        let temp = TestDirectory::new();
        let steam_root = temp.0.join("Steam");
        write_app_manifest(&steam_root, "620", "Portal 2");
        let plan = steam_uninstall_plan_for_roots(
            &game("steam-620", "steam://rungameid/620"),
            vec![steam_root],
        )
        .unwrap();

        assert_eq!(plan.source, "Steam");
        assert_eq!(plan.command, "steam://uninstall/620");
        assert!(plan.arguments.is_empty());
        assert!(
            steam_uninstall_plan_for_roots(
                &game("manual-game", "/home/player/Games/game"),
                Vec::new()
            )
            .is_err()
        );
    }

    #[test]
    fn steam_uninstall_verification_checks_manifests_in_all_roots() {
        let temp = TestDirectory::new();
        let first = temp.0.join("Steam");
        let second = temp.0.join("Games");
        write_app_manifest(&second, "620", "Portal 2");
        write_library_folders(&first, &[&second]);

        assert!(steam_library_installed_from_roots(
            &[first, second.clone()],
            "620"
        ));
        assert!(!steam_library_installed_from_roots(&[second], "999"));
    }

    #[test]
    fn steam_scan_skips_existing_ids_and_links() {
        let temp = TestDirectory::new();
        let steam_root = temp.0.join("Steam");
        write_app_manifest(&steam_root, "620", "Portal 2");
        let mut ids = HashSet::new();
        ids.insert("steam-620".to_string());
        assert!(scan_steam_from_roots(vec![steam_root.clone()], &ids, &HashSet::new()).is_empty());

        let mut links = HashSet::new();
        links.insert(super::super::super::normalized_link(
            "steam://rungameid/620",
        ));
        assert!(scan_steam_from_roots(vec![steam_root], &HashSet::new(), &links).is_empty());
    }

    #[test]
    fn gio_activation_passes_untrusted_text_as_one_argument() {
        let target = "/home/player/Games/Run; touch /tmp/unsafe.desktop";
        let command = gio_command(GioAction::LaunchDesktopEntry, target);
        let args: Vec<String> = command
            .get_args()
            .map(|argument| argument.to_string_lossy().into_owned())
            .collect();

        assert_eq!(
            args,
            vec!["launch", target],
            "the target must remain one argument and never be shell-evaluated"
        );

        let uri_command = gio_command(GioAction::OpenUri, "steam://rungameid/400");
        let uri_args: Vec<String> = uri_command
            .get_args()
            .map(|argument| argument.to_string_lossy().into_owned())
            .collect();
        assert_eq!(uri_args, ["open", "steam://rungameid/400"]);
    }

    #[test]
    fn steam_uninstall_uses_a_single_gio_uri_argument() {
        let command = gio_command(GioAction::OpenUri, "steam://uninstall/620");
        let args: Vec<String> = command
            .get_args()
            .map(|argument| argument.to_string_lossy().into_owned())
            .collect();
        assert_eq!(args, ["open", "steam://uninstall/620"]);
    }

    #[test]
    fn non_steam_uninstall_is_rejected_before_gio_runs() {
        let result = start_uninstaller(&super::super::super::UninstallPlan {
            game_id: "manual-game".into(),
            title: "Example".into(),
            source: "Manual".into(),
            command: "/home/player/Games/uninstall".into(),
            arguments: Vec::new(),
            quiet: false,
            detail: String::new(),
            install_location: None,
        });
        assert!(result.is_err());
    }
}
