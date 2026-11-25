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

#[cfg(test)]
mod tests {
    use super::*;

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
}
