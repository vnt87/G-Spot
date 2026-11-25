use std::path::Path;
use std::process::Command;
use std::{collections::HashSet, path::PathBuf};

#[derive(Clone, Copy)]
enum OpenAction {
    WaitForApp,
    OpenUri,
}

fn open_command(action: OpenAction, target: &str) -> Command {
    let mut command = Command::new("open");
    if matches!(action, OpenAction::WaitForApp) {
        command.arg("-W");
    }
    command.arg(target);
    command
}

pub(super) fn is_supported_target(target: &str) -> bool {
    if super::super::is_steam_url(target) {
        return true;
    }
    target.starts_with('/')
        && Path::new(target)
            .extension()
            .and_then(std::ffi::OsStr::to_str)
            .is_some_and(|extension| extension.eq_ignore_ascii_case("app"))
}

#[cfg(any(target_os = "macos", test))]
#[cfg_attr(test, allow(dead_code))]
pub(super) fn scan_installed_games(
    existing_ids: &HashSet<String>,
    existing_links: &HashSet<String>,
) -> Vec<super::super::ScannedGame> {
    scan_steam_from_roots(steam_roots(), existing_ids, existing_links)
}

#[cfg(any(target_os = "macos", test))]
#[cfg_attr(test, allow(dead_code))]
fn steam_roots() -> Vec<PathBuf> {
    let Some(home) = std::env::var_os("HOME") else {
        return Vec::new();
    };
    steam_roots_from_home(&PathBuf::from(home))
}

fn steam_roots_from_home(home: &Path) -> Vec<PathBuf> {
    let roots = [
        home.join("Library")
            .join("Application Support")
            .join("Steam"),
        home.join(".steam").join("steam"),
    ];
    let mut seen = HashSet::new();
    roots
        .into_iter()
        .filter(|root| {
            root.is_dir()
                && seen.insert(
                    std::fs::canonicalize(root)
                        .unwrap_or_else(|_| root.clone())
                        .to_string_lossy()
                        .into_owned(),
                )
        })
        .collect()
}

fn steam_libraries(roots: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut libraries = Vec::new();
    for root in roots {
        libraries.push(root.clone());
        if let Ok(text) = std::fs::read_to_string(root.join("steamapps").join("libraryfolders.vdf"))
        {
            libraries.extend(
                super::super::vdf_values(&text, "path")
                    .into_iter()
                    .map(PathBuf::from),
            );
        }
    }

    let mut seen = HashSet::new();
    libraries
        .into_iter()
        .filter(|library| {
            library.is_dir()
                && seen.insert(
                    std::fs::canonicalize(library)
                        .unwrap_or_else(|_| library.clone())
                        .to_string_lossy()
                        .into_owned(),
                )
        })
        .collect()
}

fn scan_steam_from_roots(
    roots: Vec<PathBuf>,
    existing_ids: &HashSet<String>,
    existing_links: &HashSet<String>,
) -> Vec<super::super::ScannedGame> {
    let mut found = Vec::new();
    for library in steam_libraries(roots) {
        let Ok(entries) = std::fs::read_dir(library.join("steamapps")) else {
            continue;
        };
        let mut entries: Vec<_> = entries.flatten().collect();
        entries.sort_by_key(std::fs::DirEntry::file_name);
        for entry in entries {
            let Some(app_id) = entry
                .file_name()
                .to_str()
                .and_then(|name| name.strip_prefix("appmanifest_"))
                .and_then(|name| name.strip_suffix(".acf"))
                .filter(|id| !id.is_empty() && id.chars().all(|char| char.is_ascii_digit()))
                .map(str::to_owned)
            else {
                continue;
            };
            let Ok(text) = std::fs::read_to_string(entry.path()) else {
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

fn is_valid_app_bundle(path: &Path) -> bool {
    path.is_dir()
        && path
            .extension()
            .and_then(std::ffi::OsStr::to_str)
            .is_some_and(|extension| extension.eq_ignore_ascii_case("app"))
        && path.join("Contents").join("Info.plist").is_file()
}

#[cfg(target_os = "macos")]
pub(super) fn is_ready_target(target: &str) -> bool {
    if super::super::is_steam_url(target) {
        return true;
    }
    is_supported_target(target) && is_valid_app_bundle(Path::new(target))
}

#[cfg(target_os = "macos")]
pub(super) fn start_program(target: &str) -> Result<super::LaunchTracking, String> {
    if !is_supported_target(target) {
        return Err("Link a .app bundle or use a safe Steam link.".into());
    }
    if super::super::is_steam_url(target) {
        let status = open_command(OpenAction::OpenUri, target)
            .status()
            .map_err(|error| format!("Couldn't open Steam. {error}"))?;
        if !status.success() {
            return Err("macOS could not open that Steam link.".into());
        }
        return Ok(super::LaunchTracking::Detached);
    }
    if !is_valid_app_bundle(Path::new(target)) {
        return Err("That .app bundle is missing or invalid.".into());
    }
    let child = open_command(OpenAction::WaitForApp, target)
        .spawn()
        .map_err(|error| format!("Couldn't start that app. {error}"))?;
    Ok(super::LaunchTracking::Child(child))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    struct TestDirectory(PathBuf);

    impl TestDirectory {
        fn new() -> Self {
            let unique = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let path = std::env::temp_dir().join(format!("g-spot-macos-steam-{unique}"));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn write_app_manifest(library: &Path, app_id: &str, title: &str) {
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

    fn escape_vdf_path(path: &Path) -> String {
        path.to_string_lossy().replace('\\', "\\\\")
    }

    fn game_id(id: &str) -> String {
        id.into()
    }

    #[test]
    fn accepts_absolute_app_bundles_and_safe_steam_links() {
        assert!(is_supported_target("/Applications/Ridge.app"));
        assert!(is_supported_target("steam://rungameid/400"));
    }

    #[test]
    fn rejects_relative_or_non_app_targets_and_unsafe_urls() {
        assert!(!is_supported_target("Ridge.app"));
        assert!(!is_supported_target("/Applications/Ridge.exe"));
        assert!(!is_supported_target("https://example.com"));
        assert!(!is_supported_target(
            "steam://run/1; open /Applications/Bad.app"
        ));
    }

    #[test]
    fn app_bundle_readiness_requires_contents_info_plist() {
        let temp = TestDirectory::new();
        let valid = temp.0.join("Ridge.app");
        fs::create_dir_all(valid.join("Contents")).unwrap();
        fs::write(valid.join("Contents").join("Info.plist"), "fixture").unwrap();
        let invalid = temp.0.join("NotAnApp.app");
        fs::create_dir_all(&invalid).unwrap();

        assert!(is_valid_app_bundle(&valid));
        assert!(!is_valid_app_bundle(&invalid));
        assert!(!is_valid_app_bundle(&temp.0.join("missing.app")));
    }

    #[test]
    fn steam_scan_reads_default_and_additional_libraries_once() {
        let temp = TestDirectory::new();
        let default = temp.0.join("Steam");
        let additional = temp.0.join("External").join("SteamLibrary");
        write_app_manifest(&default, "400", "Portal");
        write_app_manifest(&additional, "620", "Portal 2");
        fs::write(
            default.join("steamapps").join("libraryfolders.vdf"),
            format!(
                "\"libraryfolders\" {{ \"0\" {{ \"path\" \"{}\" }} \"1\" {{ \"path\" \"{}\" }} }}",
                escape_vdf_path(&default),
                escape_vdf_path(&additional),
            ),
        )
        .unwrap();

        let found = scan_steam_from_roots(
            vec![default.clone(), default],
            &HashSet::new(),
            &HashSet::new(),
        );
        let ids: Vec<_> = found.iter().map(|entry| entry.id.as_str()).collect();
        assert_eq!(ids, ["steam-400", "steam-620"]);
        assert_eq!(found[1].exe, "steam://rungameid/620");
    }

    #[test]
    fn steam_scan_skips_malformed_manifests_and_existing_entries() {
        let temp = TestDirectory::new();
        let root = temp.0.join("Steam");
        write_app_manifest(&root, "400", "Portal");
        let steamapps = root.join("steamapps");
        fs::write(steamapps.join("appmanifest_500.acf"), "malformed").unwrap();

        let mut ids = HashSet::new();
        ids.insert(game_id("steam-400"));
        assert!(scan_steam_from_roots(vec![root.clone()], &ids, &HashSet::new()).is_empty());

        let mut links = HashSet::new();
        links.insert(crate::normalized_link("steam://rungameid/400"));
        assert!(scan_steam_from_roots(vec![root], &HashSet::new(), &links).is_empty());
    }

    #[test]
    fn steam_root_discovery_uses_macos_application_support() {
        let temp = TestDirectory::new();
        let root = temp
            .0
            .join("Library")
            .join("Application Support")
            .join("Steam");
        fs::create_dir_all(&root).unwrap();
        assert!(steam_roots_from_home(&temp.0).contains(&root));
    }

    #[test]
    fn native_open_arguments_never_interpret_target_as_shell_input() {
        let app = open_command(OpenAction::WaitForApp, "/Applications/Run; open Bad.app");
        let app_args: Vec<String> = app
            .get_args()
            .map(|argument| argument.to_string_lossy().into_owned())
            .collect();
        assert_eq!(app_args, ["-W", "/Applications/Run; open Bad.app"]);

        let uri = open_command(OpenAction::OpenUri, "steam://rungameid/400");
        let uri_args: Vec<String> = uri
            .get_args()
            .map(|argument| argument.to_string_lossy().into_owned())
            .collect();
        assert_eq!(uri_args, ["steam://rungameid/400"]);
    }
}
