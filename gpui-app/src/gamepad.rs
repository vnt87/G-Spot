//! XInput polling. Turns controller state into discrete navigation events with
//! the same hold-to-repeat feel as the keyboard (380 ms delay, then 160 ms).

use std::time::{Duration, Instant};
use windows::Win32::UI::Input::XboxController::{
    XINPUT_GAMEPAD_A, XINPUT_GAMEPAD_B, XINPUT_GAMEPAD_BACK, XINPUT_GAMEPAD_BUTTON_FLAGS,
    XINPUT_GAMEPAD_DPAD_DOWN, XINPUT_GAMEPAD_DPAD_LEFT, XINPUT_GAMEPAD_DPAD_RIGHT,
    XINPUT_GAMEPAD_DPAD_UP, XINPUT_GAMEPAD_LEFT_SHOULDER, XINPUT_GAMEPAD_RIGHT_SHOULDER,
    XINPUT_GAMEPAD_RIGHT_THUMB, XINPUT_GAMEPAD_START, XINPUT_GAMEPAD_X, XINPUT_GAMEPAD_Y,
    XINPUT_STATE, XInputGetState,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pad {
    Left,
    Right,
    Up,
    Down,
    /// A
    Confirm,
    /// B
    Back,
    Start,
    /// Back / Select: switch between Local and Discovery
    Select,
    /// Right stick press (R3): the Save sync dialog
    StickPress,
    /// Y
    Cover,
    /// X
    Info,
    /// LB / RB taps
    Prev,
    Next,
    /// LB held for one second: mute or unmute background music.
    MuteHold,
}

const DEAD_ZONE: i16 = 16_000;
const TOUCH_ZONE: i16 = 16_384;
const FIRST_REPEAT: Duration = Duration::from_millis(380);
const REPEAT: Duration = Duration::from_millis(160);
const LONG_PRESS: Duration = Duration::from_millis(1000);

#[derive(Default)]
pub struct Gamepad {
    /// (input, next repeat deadline)
    held: Vec<(Pad, Instant)>,
    lb_since: Option<Instant>,
    lb_fired: bool,
    pub connected: bool,
    /// True when the last poll saw a pressed button or a moved stick on any pad.
    pub touched: bool,
    /// Whether held movement repeats. Set by the caller before each poll.
    pub repeat_movement: bool,
}

impl Gamepad {
    /// Reads all four XInput slots and returns the events that fire now.
    pub fn poll(&mut self) -> Vec<Pad> {
        let mut buttons: u16 = 0;
        let mut stick_x: i16 = 0;
        let mut stick_y: i16 = 0;
        self.connected = false;
        self.touched = false;
        for slot in 0..4u32 {
            let mut state = XINPUT_STATE::default();
            if unsafe { XInputGetState(slot, &mut state) } == 0 {
                self.connected = true;
                buttons |= state.Gamepad.wButtons.0;
                if state.Gamepad.wButtons.0 != 0
                    || state.Gamepad.sThumbLX.saturating_abs() > TOUCH_ZONE
                    || state.Gamepad.sThumbLY.saturating_abs() > TOUCH_ZONE
                    || state.Gamepad.sThumbRX.saturating_abs() > TOUCH_ZONE
                    || state.Gamepad.sThumbRY.saturating_abs() > TOUCH_ZONE
                {
                    self.touched = true;
                }
                if state.Gamepad.sThumbLY.saturating_abs() > stick_y.saturating_abs() {
                    stick_y = state.Gamepad.sThumbLY;
                }
                if state.Gamepad.sThumbLX.saturating_abs() > stick_x.saturating_abs() {
                    stick_x = state.Gamepad.sThumbLX;
                }
            }
        }
        let has = |flag: XINPUT_GAMEPAD_BUTTON_FLAGS| buttons & flag.0 != 0;
        let down = [
            (
                Pad::Left,
                has(XINPUT_GAMEPAD_DPAD_LEFT) || stick_x < -DEAD_ZONE,
            ),
            (
                Pad::Right,
                has(XINPUT_GAMEPAD_DPAD_RIGHT) || stick_x > DEAD_ZONE,
            ),
            (Pad::Up, has(XINPUT_GAMEPAD_DPAD_UP) || stick_y > DEAD_ZONE),
            (
                Pad::Down,
                has(XINPUT_GAMEPAD_DPAD_DOWN) || stick_y < -DEAD_ZONE,
            ),
            (Pad::Confirm, has(XINPUT_GAMEPAD_A)),
            (Pad::Back, has(XINPUT_GAMEPAD_B)),
            (Pad::Start, has(XINPUT_GAMEPAD_START)),
            (Pad::Select, has(XINPUT_GAMEPAD_BACK)),
            (Pad::StickPress, has(XINPUT_GAMEPAD_RIGHT_THUMB)),
            (Pad::Cover, has(XINPUT_GAMEPAD_Y)),
            (Pad::Info, has(XINPUT_GAMEPAD_X)),
            (Pad::Prev, has(XINPUT_GAMEPAD_LEFT_SHOULDER)),
            (Pad::Next, has(XINPUT_GAMEPAD_RIGHT_SHOULDER)),
        ];

        let now = Instant::now();
        let mut fired = Vec::new();
        for (pad, is_down) in down {
            let position = self.held.iter().position(|(held, _)| *held == pad);
            match (is_down, position) {
                (true, None) => {
                    fired.push(pad);
                    self.held.push((pad, now + FIRST_REPEAT));
                }
                (true, Some(i)) => {
                    // Only movement repeats; buttons fire once per press.
                    if self.repeat_movement
                        && matches!(pad, Pad::Left | Pad::Right | Pad::Up | Pad::Down)
                        && now >= self.held[i].1
                    {
                        fired.push(pad);
                        self.held[i].1 = now + REPEAT;
                    }
                }
                (false, Some(i)) => {
                    self.held.remove(i);
                }
                (false, None) => {}
            }
        }

        // LB held for a second toggles music, once per hold.
        if has(XINPUT_GAMEPAD_LEFT_SHOULDER) {
            let since = *self.lb_since.get_or_insert(now);
            if !self.lb_fired && now.duration_since(since) >= LONG_PRESS {
                self.lb_fired = true;
                fired.push(Pad::MuteHold);
            }
        } else {
            self.lb_since = None;
            self.lb_fired = false;
        }
        fired
    }

    /// Forget held inputs, e.g. after a game closes, so nothing fires spuriously.
    pub fn reset(&mut self) {
        self.held.clear();
        self.lb_since = None;
        self.lb_fired = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Machine check: `cargo test -- --ignored --nocapture live_pad`.
    #[test]
    #[ignore]
    fn live_pad_poll() {
        let mut pad = Gamepad::default();
        let events = pad.poll();
        println!(
            "pad connected: {}, events right now: {events:?}",
            pad.connected
        );
        let pads = crate::controller::connected();
        println!("controllers: {pads:?}");
    }
}
