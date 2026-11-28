//! Theme background music and navigation sound effects.
//!
//! Port of `src/audio.ts` + `src/audioShortcuts.ts`. MP3 files are embedded with
//! `include_bytes!` and decoded in pure Rust (rodio `symphonia-mp3`).
//!
//! Threading: [`Audio`] owns rodio's `OutputStream`, which is `!Send` on some
//! platforms. Create it and call it on the main (UI) thread only.
//!
//! Degradation: if no output device exists or a file fails to decode, every
//! method silently does nothing.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::io::Cursor;

use rodio::{Decoder, OutputStream, OutputStreamBuilder, Sink};
use serde_json::{Value, json};

const BGM_VOLUME: f32 = 0.18;
const SFX_VOLUME: f32 = 0.32;
/// Hold duration for the controller mute shortcut (milliseconds).
pub const LONG_PRESS_MS: u64 = 1000;

pub const THEME_KEYS: [&str; 3] = ["night", "skeu", "famicom"];

#[derive(Debug, Clone, Copy)]
pub struct BgmTrack {
    pub id: &'static str,
    pub label: &'static str,
    data: &'static [u8],
}

static NIGHT_TRACKS: [BgmTrack; 2] = [
    BgmTrack {
        id: "night-epic-a",
        label: "Heroic Overture",
        data: include_bytes!("../../public/audio/night-epic-a.mp3"),
    },
    BgmTrack {
        id: "night-epic-b",
        label: "Rising Horizon",
        data: include_bytes!("../../public/audio/night-epic-b.mp3"),
    },
];
static SKEU_TRACKS: [BgmTrack; 1] = [BgmTrack {
    id: "physical-arcade",
    label: "Arcade Lounge",
    data: include_bytes!("../../public/audio/physical-bgm.mp3"),
}];
static FAMICOM_TRACKS: [BgmTrack; 1] = [BgmTrack {
    id: "famicom-chiptune",
    label: "Pixel Parade",
    data: include_bytes!("../../public/audio/famicom-bgm.mp3"),
}];

static NIGHT_SFX: [&[u8]; 1] = [include_bytes!("../../public/audio/night-switch.mp3")];
static SKEU_SFX: [&[u8]; 1] = [include_bytes!("../../public/audio/physical-switch.mp3")];
static FAMICOM_SFX: [&[u8]; 2] = [
    include_bytes!("../../public/audio/famicom-switch-a.mp3"),
    include_bytes!("../../public/audio/famicom-switch-b.mp3"),
];

/// Background tracks for a theme key ("night" | "skeu" | "famicom"); unknown
/// keys fall back to night, like the app's theme fallback.
pub fn tracks(theme: &str) -> &'static [BgmTrack] {
    match theme {
        "skeu" => &SKEU_TRACKS,
        "famicom" => &FAMICOM_TRACKS,
        _ => &NIGHT_TRACKS,
    }
}

fn switch_sfx(theme: &str) -> &'static [&'static [u8]] {
    match theme {
        "skeu" => &SKEU_SFX,
        "famicom" => &FAMICOM_SFX,
        _ => &NIGHT_SFX,
    }
}

fn is_theme(key: &str) -> bool {
    THEME_KEYS.contains(&key)
}

fn default_selection(theme: &str) -> Vec<String> {
    match theme {
        "skeu" => vec!["physical-arcade".into()],
        "famicom" => vec!["famicom-chiptune".into()],
        _ => vec!["night-epic-a".into()],
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioPrefs {
    pub bgm_enabled: bool,
    pub sfx_enabled: bool,
    pub selected_bgm_tracks: BTreeMap<String, Vec<String>>,
}

impl Default for AudioPrefs {
    fn default() -> Self {
        Self {
            bgm_enabled: true,
            sfx_enabled: true,
            selected_bgm_tracks: THEME_KEYS
                .iter()
                .map(|t| (t.to_string(), default_selection(t)))
                .collect(),
        }
    }
}

impl AudioPrefs {
    /// Stored shape (camelCase, like the TS preferences):
    /// `{ "bgmEnabled", "sfxEnabled", "selectedBgmTracks": { theme: [ids] } }`.
    pub fn to_json(&self) -> Value {
        json!({
            "bgmEnabled": self.bgm_enabled,
            "sfxEnabled": self.sfx_enabled,
            "selectedBgmTracks": self.selected_bgm_tracks,
        })
    }

    /// Validating loader, mirroring `readAudioPreferences`: unknown themes and
    /// track ids are dropped; a non-empty list with no valid ids falls back to
    /// the theme default; an explicitly empty list stays empty (BGM off for
    /// that theme); bad types fall back to defaults.
    pub fn from_json(value: &Value) -> Self {
        let mut prefs = Self::default();
        let Some(obj) = value.as_object() else {
            return prefs;
        };
        if let Some(b) = obj.get("bgmEnabled").and_then(Value::as_bool) {
            prefs.bgm_enabled = b;
        }
        if let Some(b) = obj.get("sfxEnabled").and_then(Value::as_bool) {
            prefs.sfx_enabled = b;
        }
        if let Some(map) = obj.get("selectedBgmTracks").and_then(Value::as_object) {
            for (theme, ids) in map {
                if !is_theme(theme) {
                    continue;
                }
                let Some(ids) = ids.as_array() else { continue };
                let valid: Vec<String> = ids
                    .iter()
                    .filter_map(Value::as_str)
                    .filter(|id| tracks(theme).iter().any(|t| t.id == *id))
                    .map(str::to_string)
                    .collect();
                let selection = if valid.is_empty() && !ids.is_empty() {
                    default_selection(theme)
                } else {
                    valid
                };
                prefs.selected_bgm_tracks.insert(theme.clone(), selection);
            }
        }
        prefs
    }

    /// Selected track ids for a theme, in track-table order.
    fn selected_tracks(&self, theme: &str) -> Vec<&'static BgmTrack> {
        let Some(ids) = self.selected_bgm_tracks.get(theme) else {
            return Vec::new();
        };
        tracks(theme)
            .iter()
            .filter(|t| ids.iter().any(|id| id == t.id))
            .collect()
    }
}

/// Audio engine. Not `Send` on some platforms: keep it on the main thread.
pub struct Audio {
    stream: Option<OutputStream>,
    bgm: Option<Sink>,
    sfx: Option<Sink>,
    /// (theme, track ids) currently queued on the BGM sink.
    active: Option<(String, Vec<&'static str>)>,
    sfx_index: usize,
    suspended: bool,
}

impl Audio {
    /// Never fails; without an output device all calls are no-ops.
    pub fn new() -> Audio {
        let stream = OutputStreamBuilder::open_default_stream()
            .map(|mut s| {
                s.log_on_drop(false);
                s
            })
            .ok();
        Audio {
            stream,
            bgm: None,
            sfx: None,
            active: None,
            sfx_index: 0,
            suspended: false,
        }
    }

    pub fn is_available(&self) -> bool {
        self.stream.is_some()
    }

    fn make_sink(&self, volume: f32) -> Option<Sink> {
        let stream = self.stream.as_ref()?;
        let sink = Sink::connect_new(stream.mixer());
        sink.set_volume(volume);
        Some(sink)
    }

    fn queue_tracks(sink: &Sink, selected: &[&'static BgmTrack]) {
        for track in selected {
            if let Ok(decoder) = Decoder::new(Cursor::new(track.data)) {
                sink.append(decoder);
            }
        }
    }

    /// Make the background music match `theme` and `prefs`: start, switch
    /// tracks, or pause. Keeps the current queue if nothing relevant changed.
    pub fn sync_bgm(&mut self, theme: &str, prefs: &AudioPrefs) {
        if self.stream.is_none() {
            return;
        }
        if self.suspended {
            if let Some(sink) = &self.bgm {
                sink.pause();
            }
            return;
        }
        let selected = prefs.selected_tracks(theme);
        if !prefs.bgm_enabled || selected.is_empty() {
            self.active = None;
            if let Some(sink) = &self.bgm {
                sink.pause();
            }
            return;
        }
        let ids: Vec<&'static str> = selected.iter().map(|t| t.id).collect();
        let unchanged = self
            .active
            .as_ref()
            .is_some_and(|(t, i)| t == theme && *i == ids)
            && self.bgm.as_ref().is_some_and(|s| !s.empty());
        if unchanged {
            if let Some(sink) = &self.bgm {
                sink.play();
            }
            return;
        }
        // Rebuild: stop the old queue and enqueue the selected tracks, two
        // rounds so a multi-track list keeps rolling between `tick` calls
        // (a single track is looped by the repeat below).
        self.bgm = None;
        let Some(sink) = self.make_sink(BGM_VOLUME) else {
            return;
        };
        Self::queue_tracks(&sink, &selected);
        Self::queue_tracks(&sink, &selected);
        self.bgm = Some(sink);
        self.active = Some((theme.to_string(), ids));
    }

    /// Call occasionally (e.g. once a second) to keep the playlist rolling:
    /// refills the queue when the rotation has run out.
    pub fn tick(&mut self, theme: &str, prefs: &AudioPrefs) {
        if self.suspended || !prefs.bgm_enabled {
            return;
        }
        if self
            .bgm
            .as_ref()
            .is_some_and(|s| s.empty() && !s.is_paused())
        {
            self.active = None;
            self.sync_bgm(theme, prefs);
        } else if self.bgm.as_ref().is_some_and(|s| s.len() <= 1)
            && let Some((_, _)) = &self.active
        {
            let selected = prefs.selected_tracks(theme);
            if let Some(sink) = &self.bgm {
                Self::queue_tracks(sink, &selected);
            }
        }
    }

    /// Pause all audio and stay silent until [`Audio::resume`] (used while a
    /// game runs or the launcher is hidden).
    pub fn pause(&mut self) {
        self.suspended = true;
        if let Some(sink) = &self.bgm {
            sink.pause();
        }
        if let Some(sink) = &self.sfx {
            sink.pause();
        }
    }

    pub fn resume(&mut self, theme: &str, prefs: &AudioPrefs) {
        self.suspended = false;
        self.sync_bgm(theme, prefs);
    }

    /// Navigation "switch" sound; also re-syncs BGM like the TS does.
    pub fn play_switch(&mut self, theme: &str, prefs: &AudioPrefs) {
        self.sync_bgm(theme, prefs);
        if self.stream.is_none() || !prefs.sfx_enabled || self.suspended {
            return;
        }
        let files = switch_sfx(theme);
        let data = files[self.sfx_index % files.len()];
        self.sfx_index = self.sfx_index.wrapping_add(1);
        let Ok(decoder) = Decoder::new(Cursor::new(data)) else {
            return;
        };
        self.sfx = None; // dropping the previous sink cuts it off
        if let Some(sink) = self.make_sink(SFX_VOLUME) {
            sink.append(decoder);
            self.sfx = Some(sink);
        }
    }
}

impl Default for Audio {
    fn default() -> Self {
        Self::new()
    }
}

// ---- shortcuts (audioShortcuts.ts) ----

/// `M` toggles BGM unless the key event is a repeat. Callers must not forward
/// keys while a text field has focus (the TS skipped INPUT/TEXTAREA/SELECT).
pub fn should_toggle_bgm(key: &str, repeat: bool) -> bool {
    key.eq_ignore_ascii_case("m") && !repeat
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LongPressState {
    pub started_at: u64,
    pub activated: bool,
}

/// Returns the next state and whether the long press just activated.
/// `now` and `duration` are in milliseconds.
pub fn update_long_press(
    state: Option<LongPressState>,
    pressed: bool,
    now: u64,
    duration: u64,
) -> (Option<LongPressState>, bool) {
    if !pressed {
        return (None, false);
    }
    let current = state.unwrap_or(LongPressState {
        started_at: now,
        activated: false,
    });
    if !current.activated && now.saturating_sub(current.started_at) >= duration {
        return (
            Some(LongPressState {
                activated: true,
                ..current
            }),
            true,
        );
    }
    (Some(current), false)
}

/// Per-gamepad LB hold tracking. `pads` is `(index, left_bumper_pressed)` for
/// every connected pad; returns true if any pad just activated.
pub fn update_gamepad_holds(
    holds: &mut BTreeMap<usize, LongPressState>,
    pads: &[(usize, bool)],
    now: u64,
    duration: u64,
) -> bool {
    let mut activated = false;
    for &(index, pressed) in pads {
        let (state, activate) =
            update_long_press(holds.get(&index).copied(), pressed, now, duration);
        match state {
            Some(s) => {
                holds.insert(index, s);
            }
            None => {
                holds.remove(&index);
            }
        }
        activated |= activate;
    }
    holds.retain(|index, _| pads.iter().any(|(i, _)| i == index));
    activated
}

pub fn reset_gamepad_holds(holds: &mut BTreeMap<usize, LongPressState>) {
    holds.clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    const D: u64 = LONG_PRESS_MS;

    #[test]
    fn m_toggles_unless_repeat() {
        assert!(should_toggle_bgm("m", false));
        assert!(should_toggle_bgm("M", false));
        assert!(!should_toggle_bgm("m", true));
        assert!(!should_toggle_bgm("n", false));
    }

    #[test]
    fn lb_must_remain_pressed() {
        let (s, a) = update_long_press(None, true, 100, D);
        let (early, a2) = update_long_press(s, false, 700, D);
        assert!(!a && !a2);
        assert_eq!(early, None);
    }

    #[test]
    fn lb_activates_once() {
        let (s, _) = update_long_press(None, true, 100, D);
        let (s, act) = update_long_press(s, true, 1100, D);
        let (s, again) = update_long_press(s, true, 2100, D);
        assert!(act);
        assert!(!again);
        assert!(s.unwrap().activated);
    }

    #[test]
    fn fresh_press_after_release_activates() {
        let (s, _) = update_long_press(None, true, 0, D);
        let (s, _) = update_long_press(s, false, 1100, D);
        let (s, _) = update_long_press(s, true, 1200, D);
        let (_, act) = update_long_press(s, true, 2200, D);
        assert!(act);
    }

    #[test]
    fn continuous_hold_cannot_activate_twice() {
        let mut holds = BTreeMap::new();
        assert!(!update_gamepad_holds(&mut holds, &[(0, true)], 0, D));
        assert!(update_gamepad_holds(&mut holds, &[(0, true)], 1000, D));
        assert!(!update_gamepad_holds(&mut holds, &[(0, true)], 2000, D));
    }

    #[test]
    fn controllers_hold_independently() {
        let mut holds = BTreeMap::new();
        assert!(!update_gamepad_holds(&mut holds, &[(0, true)], 0, D));
        assert!(!update_gamepad_holds(
            &mut holds,
            &[(0, true), (1, true)],
            700,
            D
        ));
        assert!(!update_gamepad_holds(&mut holds, &[(1, true)], 1000, D));
        assert!(update_gamepad_holds(&mut holds, &[(1, true)], 1700, D));
    }

    #[test]
    fn reset_prevents_hidden_time_counting() {
        let mut holds = BTreeMap::new();
        assert!(!update_gamepad_holds(&mut holds, &[(0, true)], 100, D));
        reset_gamepad_holds(&mut holds);
        assert!(holds.is_empty());
        assert!(!update_gamepad_holds(&mut holds, &[(0, true)], 5000, D));
    }

    #[test]
    fn prefs_default_and_roundtrip() {
        let p = AudioPrefs::default();
        assert!(p.bgm_enabled && p.sfx_enabled);
        assert_eq!(p.selected_bgm_tracks["night"], vec!["night-epic-a"]);
        assert_eq!(AudioPrefs::from_json(&p.to_json()), p);
    }

    #[test]
    fn prefs_validation() {
        let v = json!({
            "bgmEnabled": false,
            "sfxEnabled": "yes",
            "selectedBgmTracks": {
                "night": ["night-epic-b", "bogus"],
                "skeu": ["bogus"],
                "famicom": [],
                "mystery": ["x"],
            }
        });
        let p = AudioPrefs::from_json(&v);
        assert!(!p.bgm_enabled);
        assert!(p.sfx_enabled);
        assert_eq!(p.selected_bgm_tracks["night"], vec!["night-epic-b"]);
        assert_eq!(p.selected_bgm_tracks["skeu"], vec!["physical-arcade"]);
        assert!(p.selected_bgm_tracks["famicom"].is_empty());
        assert!(!p.selected_bgm_tracks.contains_key("mystery"));
        assert_eq!(AudioPrefs::from_json(&json!(5)), AudioPrefs::default());
    }

    #[test]
    fn track_tables() {
        assert_eq!(tracks("night").len(), 2);
        assert_eq!(tracks("skeu")[0].label, "Arcade Lounge");
        assert_eq!(tracks("famicom")[0].id, "famicom-chiptune");
    }

    #[test]
    fn audio_never_panics_headless() {
        let prefs = AudioPrefs::default();
        let mut audio = Audio::new();
        audio.sync_bgm("night", &prefs);
        audio.play_switch("famicom", &prefs);
        audio.tick("night", &prefs);
        audio.pause();
        audio.resume("skeu", &prefs);
    }

    /// Machine check: `cargo test -- --ignored --nocapture live_audio`.
    #[test]
    #[ignore]
    fn live_audio_device() {
        let mut audio = Audio::new();
        let prefs = AudioPrefs::default();
        println!("audio output available: {}", audio.is_available());
        audio.sync_bgm("night", &prefs);
        audio.play_switch("night", &prefs);
        std::thread::sleep(std::time::Duration::from_millis(600));
        audio.pause();
    }
}
