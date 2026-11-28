//! Small Windows integrations: motion preference, display wake lock, local time.

use crate::i18n::Lang;
use windows::Win32::System::Power::{
    ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, EXECUTION_STATE,
    SetThreadExecutionState,
};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};

/// Windows' "Show animations in Windows" switch (the reduced-motion signal).
pub fn system_animations_enabled() -> bool {
    let mut enabled: i32 = 1;
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(&mut enabled as *mut i32 as *mut core::ffi::c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    ok.is_err() || enabled != 0
}

/// Asks Windows to keep the display on (or releases the request). Must be
/// called from the same thread each time; the app only calls it from the UI thread.
pub fn keep_display_awake(keep: bool) {
    let flags = if keep {
        ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED
    } else {
        ES_CONTINUOUS
    };
    unsafe {
        let _ = SetThreadExecutionState(EXECUTION_STATE(flags.0));
    }
}

pub fn local_time() -> (u16, u16) {
    let now = unsafe { GetLocalTime() };
    (now.wHour, now.wMinute)
}

/// "2:05 PM" for English, "14:05" for Vietnamese, like the old header clock.
pub fn format_clock(lang: Lang, hour: u16, minute: u16) -> String {
    match lang {
        Lang::En => {
            let twelve = match hour % 12 {
                0 => 12,
                h => h,
            };
            format!(
                "{twelve}:{minute:02} {}",
                if hour < 12 { "AM" } else { "PM" }
            )
        }
        Lang::Vi => format!("{hour:02}:{minute:02}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_formats_by_language() {
        assert_eq!(format_clock(Lang::En, 0, 5), "12:05 AM");
        assert_eq!(format_clock(Lang::En, 13, 30), "1:30 PM");
        assert_eq!(format_clock(Lang::Vi, 9, 7), "09:07");
    }
}
