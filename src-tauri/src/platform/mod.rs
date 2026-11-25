use std::collections::HashSet;
use std::ffi::OsStr;
use std::path::Path;

#[cfg(any(target_os = "linux", test))]
mod linux;
#[cfg(windows)]
mod windows;

pub(crate) enum LaunchTracking {
    Child(std::process::Child),
    WindowsHandle(isize),
    Detached,
}

pub(crate) fn is_supported_target(target: &str) -> bool {
    let target = target.trim();
    if super::is_steam_url(target) {
        return true;
    }

    #[cfg(windows)]
    {
        let path = Path::new(target);
        matches!(
            path.extension()
                .and_then(OsStr::to_str)
                .map(str::to_ascii_lowercase)
                .as_deref(),
            Some("exe" | "lnk")
        )
    }

    #[cfg(target_os = "linux")]
    {
        linux::is_supported_target(target)
    }

    #[cfg(not(windows))]
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (target, OsStr::new(""));
        false
    }
}

pub(crate) fn is_ready_target(target: &str) -> bool {
    if super::is_steam_url(target) {
        return true;
    }

    #[cfg(windows)]
    {
        Path::new(target).is_file() && is_supported_target(target)
    }

    #[cfg(target_os = "linux")]
    {
        linux::is_ready_target(target)
    }

    #[cfg(target_os = "macos")]
    {
        let _ = target;
        false
    }
}

pub(crate) fn scan_installed_games(
    existing_ids: &HashSet<String>,
    existing_links: &HashSet<String>,
) -> Vec<super::ScannedGame> {
    #[cfg(windows)]
    {
        let mut found = Vec::new();
        super::scan_steam(existing_ids, existing_links, &mut found);
        super::scan_epic(existing_ids, existing_links, &mut found);
        super::scan_gog(existing_ids, existing_links, &mut found);
        found
    }

    #[cfg(not(windows))]
    {
        let _ = (existing_ids, existing_links);
        Vec::new()
    }
}

pub(crate) fn start_program(target: &str) -> Result<LaunchTracking, String> {
    #[cfg(windows)]
    {
        windows::start_program(target)
    }

    #[cfg(target_os = "linux")]
    {
        linux::start_program(target)
    }

    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = target;
        Err("This program type is not supported on this platform.".into())
    }
}

pub(crate) fn wait_for_exit(tracking: LaunchTracking) -> Option<u32> {
    match tracking {
        LaunchTracking::Child(mut child) => child
            .wait()
            .ok()
            .and_then(|status| status.code())
            .and_then(|code| u32::try_from(code).ok()),
        #[cfg(windows)]
        LaunchTracking::WindowsHandle(raw) => Some(windows::wait_for_process_code(raw)),
        #[cfg(not(windows))]
        LaunchTracking::WindowsHandle(_) => None,
        LaunchTracking::Detached => None,
    }
}

pub(crate) fn shell_run(
    file: impl AsRef<OsStr>,
    parameters: Option<&str>,
    directory: Option<&Path>,
    track: bool,
) -> Result<Option<isize>, String> {
    #[cfg(windows)]
    {
        windows::shell_run(file, parameters, directory, track)
    }

    #[cfg(not(windows))]
    {
        let _ = (file, parameters, directory, track);
        Err("Uninstalling through this launcher is not supported on this platform.".into())
    }
}
