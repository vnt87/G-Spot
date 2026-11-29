use super::LaunchTracking;
use std::ffi::{OsStr, c_void};
use std::path::{Path, PathBuf};
use std::process::Command;

pub(super) fn start_program(target: &str) -> Result<LaunchTracking, String> {
    if super::super::is_steam_url(target) {
        shell_run(target, None, None, false)?;
        return Ok(LaunchTracking::Detached);
    }

    let path = PathBuf::from(target);
    if !path.is_file() {
        return Err("That program is not on this PC.".into());
    }

    let extension = path
        .extension()
        .and_then(OsStr::to_str)
        .unwrap_or("")
        .to_ascii_lowercase();
    match extension.as_str() {
        "exe" => {
            let mut command = Command::new(&path);
            if let Some(directory) = path.parent() {
                command.current_dir(directory);
            }
            let child = command
                .spawn()
                .map_err(|error| format!("Couldn't start it. {error}"))?;
            Ok(LaunchTracking::Child(child))
        }
        "lnk" => {
            let handle = shell_run(path.as_os_str(), None, None, true)?;
            Ok(handle
                .map(LaunchTracking::WindowsHandle)
                .unwrap_or(LaunchTracking::Detached))
        }
        _ => Err("Link a program supported on this platform.".into()),
    }
}

pub(super) fn shell_run(
    file: impl AsRef<OsStr>,
    parameters: Option<&str>,
    directory: Option<&Path>,
    track: bool,
) -> Result<Option<isize>, String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::PCWSTR;

    let wide = |value: &OsStr| value.encode_wide().chain(Some(0)).collect::<Vec<u16>>();
    let file = wide(file.as_ref());
    let parameters = parameters.map(|value| wide(OsStr::new(value)));
    let directory = directory.map(|path| wide(path.as_os_str()));
    let verb = wide(OsStr::new("open"));

    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: if track { SEE_MASK_NOCLOSEPROCESS } else { 0 },
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: parameters
            .as_ref()
            .map(|value| PCWSTR(value.as_ptr()))
            .unwrap_or(PCWSTR::null()),
        lpDirectory: directory
            .as_ref()
            .map(|value| PCWSTR(value.as_ptr()))
            .unwrap_or(PCWSTR::null()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };

    unsafe {
        ShellExecuteExW(&mut info).map_err(|error| format!("Couldn't start it. {error}"))?;
    }

    if !track {
        return Ok(None);
    }

    let raw = info.hProcess.0 as isize;
    if raw == 0 { Ok(None) } else { Ok(Some(raw)) }
}

pub(super) fn start_uninstaller(
    plan: &super::super::UninstallPlan,
    track: bool,
) -> Result<Option<LaunchTracking>, String> {
    let parameters = super::super::command_line(&plan.arguments);
    shell_run(PathBuf::from(&plan.command), Some(&parameters), None, track)
        .map(|handle| handle.map(LaunchTracking::WindowsHandle))
}

pub(super) fn wait_for_process_code(raw: isize) -> u32 {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject};

    unsafe {
        let handle = HANDLE(raw as *mut c_void);
        let _ = WaitForSingleObject(handle, INFINITE);
        let mut code = 0;
        let _ = GetExitCodeProcess(handle, &mut code);
        let _ = CloseHandle(handle);
        code
    }
}
