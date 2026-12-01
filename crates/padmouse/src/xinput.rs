//! Real [`PadSource`]: reads all four XInput slots and merges them.

use crate::{PadSource, PadState, Stick};
use windows::Win32::UI::Input::XboxController::{
    XINPUT_GAMEPAD_A, XINPUT_GAMEPAD_B, XINPUT_GAMEPAD_BACK, XINPUT_GAMEPAD_DPAD_LEFT,
    XINPUT_GAMEPAD_DPAD_RIGHT, XINPUT_GAMEPAD_LEFT_SHOULDER, XINPUT_GAMEPAD_RIGHT_SHOULDER,
    XINPUT_STATE, XInputGetState,
};

#[derive(Default)]
pub struct XInputSource;

impl XInputSource {
    pub fn new() -> Self {
        Self
    }
}

fn axis(raw: i16) -> f32 {
    (f32::from(raw) / 32767.0).clamp(-1.0, 1.0)
}

/// Keeps whichever stick reading is further from centre.
fn larger(a: Stick, b: Stick) -> Stick {
    if b.x * b.x + b.y * b.y > a.x * a.x + a.y * a.y {
        b
    } else {
        a
    }
}

impl PadSource for XInputSource {
    fn read(&mut self) -> Option<PadState> {
        let mut merged: Option<PadState> = None;
        for slot in 0..4u32 {
            let mut state = XINPUT_STATE::default();
            // 0 is ERROR_SUCCESS; anything else means the slot is empty.
            if unsafe { XInputGetState(slot, &mut state) } != 0 {
                continue;
            }
            let pad = state.Gamepad;
            let has = |flag| pad.wButtons.0 & flag != 0;
            let next = PadState {
                left: Stick { x: axis(pad.sThumbLX), y: axis(pad.sThumbLY) },
                right: Stick { x: axis(pad.sThumbRX), y: axis(pad.sThumbRY) },
                a: has(XINPUT_GAMEPAD_A.0),
                b: has(XINPUT_GAMEPAD_B.0),
                select: has(XINPUT_GAMEPAD_BACK.0),
                left_bumper: has(XINPUT_GAMEPAD_LEFT_SHOULDER.0),
                right_bumper: has(XINPUT_GAMEPAD_RIGHT_SHOULDER.0),
                dpad_left: has(XINPUT_GAMEPAD_DPAD_LEFT.0),
                dpad_right: has(XINPUT_GAMEPAD_DPAD_RIGHT.0),
            };
            merged = Some(match merged {
                None => next,
                Some(prev) => PadState {
                    left: larger(prev.left, next.left),
                    right: larger(prev.right, next.right),
                    a: prev.a || next.a,
                    b: prev.b || next.b,
                    select: prev.select || next.select,
                    left_bumper: prev.left_bumper || next.left_bumper,
                    right_bumper: prev.right_bumper || next.right_bumper,
                    dpad_left: prev.dpad_left || next.dpad_left,
                    dpad_right: prev.dpad_right || next.dpad_right,
                },
            });
        }
        merged
    }
}
