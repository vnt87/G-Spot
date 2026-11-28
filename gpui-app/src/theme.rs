//! Night, Physical and Famicom palettes, taken from the CSS theme variables.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Theme {
    Night,
    /// Stored as "skeu" to stay compatible with existing state files.
    Physical,
    Famicom,
}

pub const THEMES: [Theme; 3] = [Theme::Night, Theme::Physical, Theme::Famicom];

pub struct Palette {
    /// Top and bottom of the screen background gradient.
    pub bg: (u32, u32),
    /// Outer bezel colour; `None` means edge-to-edge (Night).
    pub frame: Option<u32>,
    pub text: u32,
    pub muted: u32,
    pub panel: u32,
    pub panel_edge: u32,
    pub signal: u32,
    /// Strength of the accent glow behind the hero.
    pub glow: f32,
    /// Text colour for readable chips sitting on `signal`.
    pub on_signal: u32,
}

impl Theme {
    pub fn key(self) -> &'static str {
        match self {
            Theme::Night => "night",
            Theme::Physical => "skeu",
            Theme::Famicom => "famicom",
        }
    }

    /// Unknown values fall back to Night, like the backend did.
    pub fn from_key(key: &str) -> Self {
        match key {
            "skeu" => Theme::Physical,
            "famicom" => Theme::Famicom,
            _ => Theme::Night,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Theme::Night => "Night",
            Theme::Physical => "Physical",
            Theme::Famicom => "Famicom",
        }
    }

    pub fn blurb(self) -> &'static str {
        match self {
            Theme::Night => "Dark and quiet. Best for a dim room.",
            Theme::Physical => "Warm wood and metal, like a console from the den.",
            Theme::Famicom => "Molded plastic with red cartridge-era details.",
        }
    }

    pub fn next(self, delta: isize) -> Self {
        let i = THEMES.iter().position(|t| *t == self).unwrap_or(0) as isize;
        THEMES[(i + delta).rem_euclid(THEMES.len() as isize) as usize]
    }

    pub fn palette(self) -> Palette {
        match self {
            Theme::Night => Palette {
                bg: (0x0B0D12, 0x090A0C),
                frame: None,
                text: 0xF4F1EA,
                muted: 0xA9A398,
                panel: 0x151922,
                panel_edge: 0x2A2F3B,
                signal: 0xF0B429,
                glow: 0.30,
                on_signal: 0x14161B,
            },
            Theme::Physical => Palette {
                bg: (0x8A5A38, 0x4D2E1B),
                frame: Some(0xD7D0C4),
                text: 0xF6EFE4,
                muted: 0xD9CBB6,
                panel: 0x5A3822,
                panel_edge: 0xE2B15A,
                signal: 0xE2B15A,
                glow: 0.16,
                on_signal: 0x2A1A0E,
            },
            Theme::Famicom => Palette {
                bg: (0xD9C9AA, 0xB8A17E),
                frame: Some(0xE1D5BF),
                text: 0x49322E,
                muted: 0x664944,
                panel: 0xEADFC8,
                panel_edge: 0x80645B,
                signal: 0xD84136,
                glow: 0.12,
                on_signal: 0xFFFFFF,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_round_trip_and_fall_back() {
        for theme in THEMES {
            assert_eq!(Theme::from_key(theme.key()), theme);
        }
        assert_eq!(Theme::from_key("bogus"), Theme::Night);
    }

    #[test]
    fn cycling_wraps() {
        assert_eq!(Theme::Night.next(-1), Theme::Famicom);
        assert_eq!(Theme::Famicom.next(1), Theme::Night);
    }
}
