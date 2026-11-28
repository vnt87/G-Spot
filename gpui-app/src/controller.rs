//! Controller label schemes and device details (XInput).

use windows::Win32::UI::Input::XboxController::{
    XINPUT_BATTERY_INFORMATION, XINPUT_STATE, XInputGetBatteryInformation, XInputGetState,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scheme {
    PlayStation,
    Xbox,
    Nintendo,
}

pub const SCHEMES: [Scheme; 3] = [Scheme::PlayStation, Scheme::Xbox, Scheme::Nintendo];

impl Scheme {
    pub fn key(self) -> &'static str {
        match self {
            Scheme::PlayStation => "playstation",
            Scheme::Xbox => "xbox",
            Scheme::Nintendo => "nintendo",
        }
    }

    /// Unknown values fall back to PlayStation, like the old backend.
    pub fn from_key(key: &str) -> Self {
        match key {
            "xbox" => Scheme::Xbox,
            "nintendo" => Scheme::Nintendo,
            _ => Scheme::PlayStation,
        }
    }

    pub fn i18n_key(self) -> &'static str {
        match self {
            Scheme::PlayStation => "controllerPlayStation",
            Scheme::Xbox => "controllerXbox",
            Scheme::Nintendo => "controllerNintendo",
        }
    }

    pub fn step(self, delta: isize) -> Self {
        let i = SCHEMES.iter().position(|s| *s == self).unwrap_or(0) as isize;
        SCHEMES[(i + delta).rem_euclid(SCHEMES.len() as isize) as usize]
    }
}

/// Button indices follow the standard gamepad mapping: 0 A, 1 B, 2 X, 3 Y,
/// 4 LB, 5 RB, 6 LT, 7 RT, 8 Back, 9 Start.
const LABELS: [[&str; 10]; 3] = [
    [
        "×", "○", "□", "△", "L1", "R1", "L2", "R2", "Select", "Start",
    ],
    ["A", "B", "X", "Y", "LB", "RB", "LT", "RT", "View", "Menu"],
    ["B", "A", "Y", "X", "L", "R", "ZL", "ZR", "−", "+"],
];

pub fn label(index: usize, scheme: Scheme) -> &'static str {
    let row = match scheme {
        Scheme::PlayStation => 0,
        Scheme::Xbox => 1,
        Scheme::Nintendo => 2,
    };
    LABELS[row].get(index).copied().unwrap_or("?")
}

pub fn face_color(index: usize, scheme: Scheme) -> Option<u32> {
    let colors: [u32; 4] = match scheme {
        Scheme::PlayStation => [0x1687FF, 0xF04455, 0xEF4BB7, 0x48BD68],
        Scheme::Xbox => [0x31B96A, 0xF04455, 0x3983EF, 0xF0C33A],
        Scheme::Nintendo => [0x3983EF, 0xF04455, 0xF0C33A, 0x48BD68],
    };
    colors.get(index).copied()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Battery {
    Wired,
    /// 0 empty .. 3 full
    Level(u8),
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Controller {
    pub slot: u32,
    pub battery: Battery,
}

pub fn connected() -> Vec<Controller> {
    (0..4u32)
        .filter_map(|slot| {
            let mut state = XINPUT_STATE::default();
            if unsafe { XInputGetState(slot, &mut state) } != 0 {
                return None;
            }
            let mut info = XINPUT_BATTERY_INFORMATION::default();
            let battery =
                if unsafe { XInputGetBatteryInformation(slot, Default::default(), &mut info) } == 0
                {
                    match info.BatteryType.0 {
                        1 => Battery::Wired,
                        2 | 3 => Battery::Level(info.BatteryLevel.0.min(3)),
                        _ => Battery::Unknown,
                    }
                } else {
                    Battery::Unknown
                };
            Some(Controller { slot, battery })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_follow_the_scheme() {
        assert_eq!(label(0, Scheme::PlayStation), "×");
        assert_eq!(label(0, Scheme::Xbox), "A");
        assert_eq!(label(0, Scheme::Nintendo), "B");
        assert_eq!(label(99, Scheme::Xbox), "?");
    }

    #[test]
    fn scheme_keys_round_trip() {
        for s in SCHEMES {
            assert_eq!(Scheme::from_key(s.key()), s);
        }
        assert_eq!(Scheme::from_key("bogus"), Scheme::PlayStation);
        assert_eq!(Scheme::Xbox.step(-1), Scheme::PlayStation);
    }
}
