//! Glue between the shared `gspot-padmouse` crate and this edition's window state.
//!
//! The mode is active only when the setting is on, the launcher is out of the
//! way (minimized, or hidden to the tray) and no tracked game is running. The
//! UI poll loop may not run for a hidden window, so a small thread of its own
//! re-evaluates that every 100 ms instead of depending on it.

use std::{
    ffi::c_void,
    sync::atomic::{AtomicBool, AtomicIsize, Ordering},
    thread,
    time::Duration,
};
use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::IsIconic};

const TOAST_EN: &str = "G-Spot Cursor is Active";
const TOAST_VI: &str = "Con trỏ G-Spot đang hoạt động";

static MAIN: AtomicIsize = AtomicIsize::new(0);
static ENABLED: AtomicBool = AtomicBool::new(false);
static GAME_RUNNING: AtomicBool = AtomicBool::new(false);
static VIETNAMESE: AtomicBool = AtomicBool::new(false);
static STARTED: AtomicBool = AtomicBool::new(false);

/// Starts the watcher thread once. `hwnd` is the GPUI window's handle.
pub fn start(hwnd: isize, enabled: bool, vietnamese: bool) {
    MAIN.store(hwnd, Ordering::SeqCst);
    ENABLED.store(enabled, Ordering::SeqCst);
    VIETNAMESE.store(vietnamese, Ordering::SeqCst);
    if STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    thread::spawn(|| {
        let mouse = gspot_padmouse::PadMouse::spawn_windows(|| {
            let text = if VIETNAMESE.load(Ordering::Relaxed) {
                TOAST_VI
            } else {
                TOAST_EN
            };
            gspot_padmouse::show_toast(text);
        });
        loop {
            let active = should_be_active(
                ENABLED.load(Ordering::SeqCst),
                crate::tray::in_tray() || minimized(),
                GAME_RUNNING.load(Ordering::SeqCst),
            );
            mouse.set_active(active);
            thread::sleep(Duration::from_millis(100));
        }
    });
}

pub fn set_enabled(enabled: bool) {
    ENABLED.store(enabled, Ordering::SeqCst);
}

pub fn set_game_running(running: bool) {
    GAME_RUNNING.store(running, Ordering::SeqCst);
}

pub fn set_vietnamese(vietnamese: bool) {
    VIETNAMESE.store(vietnamese, Ordering::Relaxed);
}

/// Whether Home should bring the launcher back from a plain minimize: not while
/// a tracked game runs, because Home belongs to the game and its overlays then.
/// (From the tray it always does; see `tray::spawn_home_watch`.)
pub fn home_restore_armed() -> bool {
    minimized() && !GAME_RUNNING.load(Ordering::SeqCst)
}

fn minimized() -> bool {
    let hwnd = MAIN.load(Ordering::SeqCst);
    hwnd != 0 && unsafe { IsIconic(HWND(hwnd as *mut c_void)).as_bool() }
}

/// Pure rule for when the cursor mode runs.
fn should_be_active(enabled: bool, away: bool, game_running: bool) -> bool {
    enabled && away && !game_running
}

#[cfg(test)]
mod tests {
    use super::should_be_active;

    #[test]
    fn active_only_when_enabled_away_and_no_game() {
        assert!(should_be_active(true, true, false));
        assert!(!should_be_active(false, true, false));
        assert!(!should_be_active(true, false, false));
        assert!(!should_be_active(true, true, true));
    }
}
