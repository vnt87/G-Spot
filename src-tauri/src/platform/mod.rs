use std::collections::HashSet;
#[cfg(windows)]
use std::ffi::OsStr;
#[cfg(windows)]
use std::path::Path;

#[cfg(any(target_os = "linux", test))]
mod linux;
#[cfg(any(target_os = "macos", test))]
mod macos;
#[cfg(windows)]
mod windows;

pub(crate) enum LaunchTracking {
    Child(std::process::Child),
    #[cfg(windows)]
    WindowsHandle(isize),
    Detached,
}

impl LaunchTracking {
    /// Whether G-Spot can observe this launch's exit (drives minimize/restore).
    pub(crate) fn is_tracked(&self) -> bool {
        !matches!(self, LaunchTracking::Detached)
    }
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

    #[cfg(target_os = "macos")]
    {
        macos::is_supported_target(target)
    }

    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    {
        let _ = target;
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
        macos::is_ready_target(target)
    }
}

pub(crate) fn scan_installed_games(
    existing_ids: &HashSet<String>,
    existing_links: &HashSet<String>,
) -> Vec<super::ScannedGame> {
    #[cfg(windows)]
    {
        let mut found = Vec::new();
        super::scan_all_installed(existing_ids, existing_links, &mut found);
        found
    }

    #[cfg(target_os = "linux")]
    {
        linux::scan_installed_games(existing_ids, existing_links)
    }

    #[cfg(target_os = "macos")]
    {
        macos::scan_installed_games(existing_ids, existing_links)
    }

    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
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

    #[cfg(target_os = "macos")]
    {
        macos::start_program(target)
    }

    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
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
        LaunchTracking::Detached => None,
    }
}

pub(crate) fn uninstall_plan_for(game: &super::Game) -> Result<super::UninstallPlan, String> {
    #[cfg(windows)]
    {
        super::windows_uninstall_plan_for(game)
    }

    #[cfg(target_os = "linux")]
    {
        linux::uninstall_plan_for(game)
    }

    #[cfg(target_os = "macos")]
    {
        let _ = game;
        Err("Uninstalling games is not supported on macOS yet.".into())
    }
}

pub(crate) fn start_uninstaller(
    plan: &super::UninstallPlan,
    track: bool,
) -> Result<Option<LaunchTracking>, String> {
    #[cfg(windows)]
    {
        windows::start_uninstaller(plan, track)
    }

    #[cfg(target_os = "linux")]
    {
        let _ = track;
        linux::start_uninstaller(plan)
    }

    #[cfg(target_os = "macos")]
    {
        let _ = (plan, track);
        Err("Uninstalling games is not supported on macOS yet.".into())
    }
}

pub(crate) fn game_still_installed(game: &super::Game) -> bool {
    #[cfg(windows)]
    {
        super::windows_game_still_installed(game)
    }

    #[cfg(target_os = "linux")]
    {
        linux::game_still_installed(game)
    }

    #[cfg(target_os = "macos")]
    {
        let _ = game;
        false
    }
}

pub(crate) fn gog_dlc_children(game_id: &str) -> Vec<String> {
    #[cfg(windows)]
    {
        super::gog_dlc_parents()
            .into_iter()
            .filter_map(|(child, parent)| (parent == game_id).then_some(child))
            .collect()
    }

    #[cfg(not(windows))]
    {
        let _ = game_id;
        Vec::new()
    }
}
