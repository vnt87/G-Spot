use std::path::Path;
use std::process::Command;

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
            let path = std::env::temp_dir().join(format!("g-spot-macos-app-{unique}"));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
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
