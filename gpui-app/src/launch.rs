//! Starting programs and detecting when they exit.

use crate::library::{has_program_extension, is_steam_url};
use std::{
    ffi::OsStr,
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

enum Tracked {
    Child(std::process::Child),
    Handle(isize),
}

/// Starts `exe`. Returns a flag that flips to true when the program exits, or
/// `None` when the exit can't be observed (Steam URLs are fire-and-forget).
pub fn start(exe: &str) -> Result<Option<Arc<AtomicBool>>, String> {
    let exe = exe.trim();
    if exe.is_empty() {
        return Err("Link a program first.".into());
    }
    let tracked = if is_steam_url(exe) {
        shell_open(OsStr::new(exe), None, false)?;
        None
    } else {
        let path = PathBuf::from(exe);
        if !path.is_file() {
            return Err("That program is not on this PC.".into());
        }
        if !has_program_extension(&path) {
            return Err("Link an .exe or a shortcut.".into());
        }
        let is_exe = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("exe"));
        if is_exe {
            let mut command = Command::new(&path);
            if let Some(dir) = path.parent() {
                command.current_dir(dir);
            }
            let child = command
                .spawn()
                .map_err(|e| format!("Couldn't start it. {e}"))?;
            Some(Tracked::Child(child))
        } else {
            shell_open(path.as_os_str(), path.parent(), true)?.map(Tracked::Handle)
        }
    };

    let Some(tracked) = tracked else {
        return Ok(None);
    };
    let exited = Arc::new(AtomicBool::new(false));
    let flag = exited.clone();
    thread::spawn(move || {
        match tracked {
            Tracked::Child(mut child) => {
                let _ = child.wait();
            }
            Tracked::Handle(raw) => wait_for_process(raw),
        }
        flag.store(true, Ordering::SeqCst);
    });
    Ok(Some(exited))
}

fn wide(value: &OsStr) -> Vec<u16> {
    value.encode_wide().chain(Some(0)).collect()
}

fn shell_open(
    file: &OsStr,
    directory: Option<&Path>,
    track: bool,
) -> Result<Option<isize>, String> {
    use windows::Win32::UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::PCWSTR;

    let file = wide(file);
    let verb = wide(OsStr::new("open"));
    let directory = directory.map(|d| wide(d.as_os_str()));

    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: if track { SEE_MASK_NOCLOSEPROCESS } else { 0 },
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        lpDirectory: directory
            .as_ref()
            .map_or(PCWSTR::null(), |d| PCWSTR(d.as_ptr())),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut info) }.map_err(|e| format!("Couldn't start it. {e}"))?;
    let raw = info.hProcess.0 as isize;
    Ok((track && raw != 0).then_some(raw))
}

fn wait_for_process(raw: isize) {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::Threading::{INFINITE, WaitForSingleObject};
    unsafe {
        let handle = HANDLE(raw as *mut core::ffi::c_void);
        let _ = WaitForSingleObject(handle, INFINITE);
        let _ = CloseHandle(handle);
    }
}
