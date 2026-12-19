//! Settings: five tabs, twelve rows, same navigation as the old screen.

use crate::{
    Cmd, Screen, Shelf, audio,
    controller::{self, SCHEMES},
    home, i18n, savesync,
    theme::THEMES,
    ui::with_alpha,
};
use gpui::{AnyElement, Context, FontWeight, Window, div, prelude::*, px, rgb};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    General,
    Audio,
    Controls,
    Library,
    SaveSync,
}

/// Home button takeover. Listed in General, but only shown while Home is owned
/// by Steam or Game Bar, or while the takeover is on (see `rows_of`).
pub const ROW_HOME: usize = 20;

/// Controller cursor while the launcher is minimized (same row id as the Tauri edition).
pub const ROW_PAD_MOUSE: usize = 22;

/// The Downloads queue (same row id as the Tauri edition).
pub const ROW_DOWNLOADS: usize = 23;

/// Rows each tab shows, in order (row numbers match the old Settings screen).
pub const TABS: [(Tab, &str, &[usize]); 5] = [
    (
        Tab::General,
        "settingsGeneral",
        &[0, 1, 4, 9, 10, ROW_HOME, ROW_PAD_MOUSE, ROW_DOWNLOADS],
    ),
    (Tab::Audio, "settingsAudio", &[5, 6, 7]),
    (Tab::Controls, "settingsControlsTab", &[2]),
    (Tab::Library, "settingsLibrary", &[3, 8, 11]),
    (
        Tab::SaveSync,
        "settingsSaveSync",
        &[13, 14, 15, 16, 17, 18, 19],
    ),
];

const ROW_DONE: usize = 12;

/// The rows a tab shows right now. The Home row only appears when `home_shown` is set.
pub fn rows_of(tab: Tab, home_shown: bool) -> Vec<usize> {
    TABS.iter()
        .find(|(t, ..)| *t == tab)
        .map(|(.., rows)| {
            rows.iter()
                .copied()
                .filter(|row| *row != ROW_HOME || home_shown)
                .collect()
        })
        .unwrap_or_default()
}

pub fn move_tab(tab: Tab, delta: isize) -> Tab {
    let i = TABS.iter().position(|(t, ..)| *t == tab).unwrap_or(0) as isize;
    TABS[(i + delta).rem_euclid(TABS.len() as isize) as usize].0
}

#[cfg(test)]
pub fn move_row(tab: Tab, row: usize, delta: isize, home_shown: bool) -> usize {
    let rows = rows_of(tab, home_shown);
    let i = rows.iter().position(|r| *r == row).unwrap_or(0) as isize;
    rows[(i + delta).clamp(0, rows.len() as isize - 1) as usize]
}

/// Like [`move_row`], but steps over the rows in `skip` (dimmed ones), so the
/// gamepad never stops on a control that does nothing.
pub fn move_row_skipping(
    tab: Tab,
    row: usize,
    delta: isize,
    home_shown: bool,
    skip: &[usize],
) -> usize {
    let rows = rows_of(tab, home_shown);
    let mut index = rows.iter().position(|r| *r == row).unwrap_or(0) as isize;
    let step = delta.signum();
    for _ in 0..delta.abs() {
        let mut next = index + step;
        while next >= 0 && (next as usize) < rows.len() && skip.contains(&rows[next as usize]) {
            next += step;
        }
        if next < 0 || next as usize >= rows.len() {
            break;
        }
        index = next;
    }
    rows[index as usize]
}

pub struct Settings {
    pub tab: Tab,
    pub row: usize,
    pub key_draft: String,
    /// Control inside the SteamGridDB key row: 0 input, 1 save, 2 remove.
    pub key_control: usize,
    /// Which music track is highlighted in the tracks row.
    pub track_control: usize,
    pub scan_message: Option<String>,
    /// The device name being typed in the Save sync tab.
    pub device_draft: String,
    /// Button inside the Git sync row: 0 pull, 1 push, 2 abort rebase.
    pub git_control: usize,
    /// Who owned the Home button when Settings opened.
    pub home_owner: home::Owner,
    /// Whether the Home button row is listed (see `rows_of`).
    pub home_shown: bool,
    /// Where closing Settings returns to: the Downloads screen when it was
    /// opened from there, the shelf otherwise (see `open_settings`).
    pub return_to_downloads: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            tab: Tab::General,
            row: 0,
            key_draft: String::new(),
            key_control: 0,
            track_control: 0,
            scan_message: None,
            device_draft: String::new(),
            git_control: 0,
            home_owner: home::Owner::default(),
            home_shown: false,
            return_to_downloads: false,
        }
    }
}

impl Settings {
    /// True while keystrokes should go into the API key field.
    pub fn is_typing(&self, screen: &Screen) -> bool {
        matches!(screen, Screen::Settings)
            && ((self.row == 3 && self.key_control == 0) || self.row == savesync::ROW_DEVICE)
    }
}

fn valid_key(key: &str) -> bool {
    (8..=128).contains(&key.len())
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

impl Shelf {
    pub fn open_settings(&mut self, cx: &mut Context<Self>) {
        self.settings.return_to_downloads = matches!(self.screen, Screen::Downloads);
        self.refresh_home();
        self.settings.tab = Tab::General;
        self.settings.row = rows_of(Tab::General, self.settings.home_shown)[0];
        self.settings.key_control = 0;
        self.set_screen(Screen::Settings, cx);
    }

    /// Re-reads who owns Home. The row stays listed while the takeover is on,
    /// even after Game Bar's value has been changed.
    fn refresh_home(&mut self) {
        self.settings.home_owner = home::owner();
        self.settings.home_shown = self.settings.home_owner.any() || self.flag(home::TAKEOVER_KEY);
    }

    pub fn close_settings(&mut self, cx: &mut Context<Self>) {
        self.settings.key_draft.clear();
        let screen = if std::mem::take(&mut self.settings.return_to_downloads) {
            Screen::Downloads
        } else {
            Screen::Shelf
        };
        self.set_screen(screen, cx);
    }

    fn select_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.settings.tab = tab;
        self.settings.row = rows_of(tab, self.settings.home_shown)[0];
        self.settings.key_control = 0;
        self.settings.track_control = 0;
        self.settings.git_control = 0;
        if tab == Tab::SaveSync {
            self.git_refresh(cx);
        }
        cx.notify();
    }

    fn key_configured(&self) -> bool {
        self.sgdb_key().is_some()
    }

    fn key_controls(&self) -> usize {
        2 + usize::from(self.key_configured())
    }

    pub fn settings_cmd(&mut self, cmd: Cmd, window: &mut Window, cx: &mut Context<Self>) {
        let _ = window;
        let row = self.settings.row;
        match cmd {
            Cmd::Back | Cmd::Settings => self.close_settings(cx),
            Cmd::TabPrev => self.select_tab(move_tab(self.settings.tab, -1), cx),
            Cmd::TabNext => self.select_tab(move_tab(self.settings.tab, 1), cx),
            Cmd::Info => self.open_controller(cx),
            Cmd::Mute => self.toggle_bgm(cx),
            Cmd::Up | Cmd::Down => {
                let delta = if cmd == Cmd::Up { -1 } else { 1 };
                self.settings.row = move_row_skipping(
                    self.settings.tab,
                    row,
                    delta,
                    self.settings.home_shown,
                    self.sync_skipped_rows(),
                );
                self.settings.key_control = 0;
                self.settings.track_control = 0;
                self.settings.git_control = 0;
                cx.notify();
            }
            Cmd::Left | Cmd::Right => {
                let delta = if cmd == Cmd::Left { -1 } else { 1 };
                match row {
                    0 => self.set_theme(self.theme_step(delta), cx),
                    1 => self.toggle_language(cx),
                    2 => self.set_scheme(self.scheme.step(delta), cx),
                    3 => {
                        let n = self.key_controls() as isize;
                        self.settings.key_control =
                            (self.settings.key_control as isize + delta).rem_euclid(n) as usize;
                        cx.notify();
                    }
                    7 => {
                        let n = audio::tracks(self.theme.key()).len().max(1) as isize;
                        self.settings.track_control =
                            (self.settings.track_control as isize + delta).rem_euclid(n) as usize;
                        cx.notify();
                    }
                    savesync::ROW_GIT => {
                        let n = self.git_buttons() as isize;
                        self.settings.git_control =
                            (self.settings.git_control as isize + delta).rem_euclid(n) as usize;
                        cx.notify();
                    }
                    _ => {}
                }
            }
            Cmd::Confirm => self.activate_row(row, cx),
            Cmd::Space if row != 3 && row != savesync::ROW_DEVICE => self.activate_row(row, cx),
            Cmd::Text(text) if row == savesync::ROW_DEVICE => {
                let clean: String = text.chars().filter(|c| !c.is_control()).collect();
                if self.settings.device_draft.chars().count() + clean.chars().count() <= 40 {
                    self.settings.device_draft.push_str(&clean);
                    cx.notify();
                }
            }
            Cmd::Backspace if row == savesync::ROW_DEVICE => {
                self.settings.device_draft.pop();
                cx.notify();
            }
            Cmd::Paste if row == savesync::ROW_DEVICE => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    let line = text.lines().next().unwrap_or("");
                    self.settings.device_draft =
                        line.chars().filter(|c| !c.is_control()).take(40).collect();
                    cx.notify();
                }
            }
            Cmd::Text(text) => {
                let clean: String = text.chars().filter(|c| !c.is_whitespace()).collect();
                if self.settings.key_draft.len() + clean.len() <= 128 {
                    self.settings.key_draft.push_str(&clean);
                    cx.notify();
                }
            }
            Cmd::Backspace => {
                self.settings.key_draft.pop();
                cx.notify();
            }
            Cmd::Paste => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    let clean: String = text.chars().filter(|c| !c.is_whitespace()).collect();
                    self.settings.key_draft = clean.chars().take(128).collect();
                    cx.notify();
                }
            }
            _ => {}
        }
    }

    fn theme_step(&self, delta: isize) -> crate::theme::Theme {
        self.theme.next(delta)
    }

    pub fn activate_row(&mut self, row: usize, cx: &mut Context<Self>) {
        self.settings.row = row;
        match row {
            0 => self.set_theme(self.theme_step(1), cx),
            1 => self.toggle_language(cx),
            2 => self.set_scheme(self.scheme.step(1), cx),
            3 => match self.settings.key_control {
                2 => self.remove_key(cx),
                _ => self.save_key(cx),
            },
            4 => {
                let next = !self.hide_labels();
                self.set_flag("hide_cover_labels", next);
                cx.notify();
            }
            5 => {
                self.audio_prefs.bgm_enabled = !self.audio_prefs.bgm_enabled;
                self.audio.sync_bgm(self.theme.key(), &self.audio_prefs);
                self.save_state();
                cx.notify();
            }
            6 => {
                self.audio_prefs.sfx_enabled = !self.audio_prefs.sfx_enabled;
                self.save_state();
                cx.notify();
            }
            7 => self.toggle_track(cx),
            8 => {
                self.settings.scan_message = None;
                self.start_scan(true, false, cx);
            }
            9 => {
                let next = !self.always_animate();
                self.set_flag("always_animate", next);
                self.refresh_motion();
                cx.notify();
            }
            10 => {
                let next = !self.keep_awake();
                self.set_flag("keep_display_awake", next);
                self.sync_awake();
                cx.notify();
            }
            11 => self.open_ignored(cx),
            savesync::ROW_ENABLED..=savesync::ROW_GIT => self.sync_activate_row(row, cx),
            ROW_HOME => self.toggle_home_takeover(cx),
            ROW_PAD_MOUSE => {
                let next = !self.flag("pad_mouse");
                self.set_flag("pad_mouse", next);
                crate::padmouse::set_enabled(next);
                cx.notify();
            }
            ROW_DOWNLOADS => self.open_downloads(cx),
            _ => self.close_settings(cx),
        }
    }

    /// Turns the Home takeover on or off. Game Bar's value is changed in the
    /// registry, so a failure is reported and the switch stays where it was.
    pub fn toggle_home_takeover(&mut self, cx: &mut Context<Self>) {
        let result = if self.flag(home::TAKEOVER_KEY) {
            home::release(&mut self.state.extra)
        } else {
            home::take_over(&mut self.state.extra)
        };
        match result {
            Ok(()) => self.save_state(),
            Err(error) => {
                let message = self.tf("homeButtonFailed", &[("error", error)]);
                self.say(message);
            }
        }
        self.refresh_home();
        cx.notify();
    }

    fn home_description(&self) -> String {
        let owner = self.settings.home_owner;
        let key = match (owner.game_bar, owner.steam) {
            (true, true) => "homeButtonBoth",
            (false, true) => "homeButtonSteam",
            _ => "homeButtonGameBar",
        };
        self.t(key)
    }

    /// Applies the theme immediately, then persists it.
    pub fn set_theme(&mut self, theme: crate::theme::Theme, cx: &mut Context<Self>) {
        self.theme = theme;
        self.state.theme = theme.key().into();
        self.save_state();
        self.audio.sync_bgm(self.theme.key(), &self.audio_prefs);
        cx.notify();
    }

    fn toggle_language(&mut self, cx: &mut Context<Self>) {
        self.lang = self.lang.other();
        self.state.extra.insert(
            "language".into(),
            serde_json::Value::String(self.lang.key().into()),
        );
        self.save_state();
        crate::padmouse::set_vietnamese(self.lang.key() == "vi");
        cx.notify();
    }

    fn set_scheme(&mut self, scheme: controller::Scheme, cx: &mut Context<Self>) {
        self.scheme = scheme;
        self.state.extra.insert(
            "controller_scheme".into(),
            serde_json::Value::String(scheme.key().into()),
        );
        self.save_state();
        cx.notify();
    }

    fn toggle_track(&mut self, cx: &mut Context<Self>) {
        let tracks = audio::tracks(self.theme.key());
        let Some(track) = tracks.get(self.settings.track_control) else {
            return;
        };
        let selected = self
            .audio_prefs
            .selected_bgm_tracks
            .entry(self.theme.key().to_string())
            .or_default();
        if let Some(pos) = selected.iter().position(|id| id == track.id) {
            selected.remove(pos);
        } else {
            selected.push(track.id.to_string());
        }
        self.audio.sync_bgm(self.theme.key(), &self.audio_prefs);
        self.save_state();
        cx.notify();
    }

    fn save_key(&mut self, cx: &mut Context<Self>) {
        let draft = self.settings.key_draft.trim().to_string();
        if draft.is_empty() {
            return;
        }
        if !valid_key(&draft) {
            self.say("That API key doesn't look right. Copy it from SteamGridDB preferences.");
            cx.notify();
            return;
        }
        self.state
            .extra
            .insert("steamgriddb_key".into(), serde_json::Value::String(draft));
        self.save_state();
        self.settings.key_draft.clear();
        self.settings.key_control = 0;
        let message = self.t("keySaved");
        self.say(message);
        cx.notify();
    }

    fn remove_key(&mut self, cx: &mut Context<Self>) {
        self.state.extra.remove("steamgriddb_key");
        self.save_state();
        self.settings.key_draft.clear();
        self.settings.key_control = 0;
        let message = self.t("keyRemoved");
        self.say(message);
        cx.notify();
    }

    // ---- rendering ----

    pub fn render_settings(
        &self,
        pal: &crate::theme::Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tabs: Vec<_> = TABS
            .iter()
            .map(|&(tab, label_key, _)| {
                let active = tab == self.settings.tab;
                div()
                    .id(label_key)
                    .px(px(26.0))
                    .py(px(12.0))
                    .rounded(px(12.0))
                    .text_size(px(22.0))
                    .font_weight(FontWeight::BOLD)
                    .cursor_pointer()
                    .bg(if active {
                        rgb(pal.signal)
                    } else {
                        rgb(pal.panel)
                    })
                    .text_color(if active {
                        rgb(pal.on_signal)
                    } else {
                        rgb(pal.text)
                    })
                    .child(self.t(label_key))
                    .on_click(cx.listener(move |this, _, _, cx| this.select_tab(tab, cx)))
            })
            .collect();

        // Shoulder-button badges beside the tabs, only when a pad is connected.
        let bumpers = self.pad.connected;
        let bumper = |label: &'static str| {
            div()
                .px(px(14.0))
                .py(px(8.0))
                .rounded(px(10.0))
                .border_2()
                .border_color(rgb(pal.panel_edge))
                .text_size(px(18.0))
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(pal.muted))
                .child(label)
        };

        let rows: Vec<AnyElement> = rows_of(self.settings.tab, self.settings.home_shown)
            .into_iter()
            .map(|row| self.render_row(row, pal, cx))
            .collect();

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap(px(18.0))
            .px(px(64.0))
            .pt(px(24.0))
            .child(
                div()
                    .child(
                        div()
                            .text_size(px(18.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(pal.signal))
                            .child(self.t("settingsEyebrow")),
                    )
                    .child(
                        div()
                            .text_size(px(54.0))
                            .font_weight(FontWeight::BLACK)
                            .child(self.t("settingsTitle")),
                    )
                    .child(
                        div()
                            .text_size(px(20.0))
                            .text_color(rgb(pal.muted))
                            .child(self.t("settingsIntro")),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .when(bumpers, |d| {
                        d.child(bumper(controller::label(4, self.scheme)))
                    })
                    .children(tabs)
                    .when(bumpers, |d| {
                        d.child(bumper(controller::label(5, self.scheme)))
                    }),
            )
            .child(
                div()
                    .id("settings-list")
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(rows),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(18.0))
                            .text_color(rgb(pal.muted))
                            .child(self.t("changesSaved")),
                    )
                    .child(
                        div()
                            .id("settings-done")
                            .px(px(40.0))
                            .py(px(14.0))
                            .rounded(px(14.0))
                            .text_size(px(26.0))
                            .font_weight(FontWeight::BOLD)
                            .cursor_pointer()
                            .border_4()
                            .border_color(rgb(if self.settings.row == ROW_DONE {
                                pal.signal
                            } else {
                                pal.panel_edge
                            }))
                            .bg(rgb(pal.panel))
                            .child(self.t("done"))
                            .on_click(cx.listener(|this, _, _, cx| this.close_settings(cx))),
                    ),
            )
            .into_any_element()
    }

    fn row_shell(
        &self,
        row: usize,
        pal: &crate::theme::Palette,
        title: String,
        description: String,
        control: AnyElement,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let focused = self.settings.row == row;
        let dimmed = self.sync_dimmed(row);
        let description = if dimmed {
            format!("{description} {}", self.t("saveSyncTurnOnFirst"))
        } else {
            description
        };
        div()
            .id(("setting", row))
            .opacity(if dimmed { 0.45 } else { 1.0 })
            .flex()
            .items_center()
            .justify_between()
            .gap(px(24.0))
            .px(px(26.0))
            .py(px(18.0))
            .rounded(px(18.0))
            .bg(rgb(pal.panel))
            .border_4()
            .border_color(if focused {
                rgb(pal.signal).into()
            } else {
                with_alpha(rgb(pal.panel_edge).into(), 0.6)
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                this.settings.row = row;
                cx.notify();
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(20.0))
                    // Numbered like the old settings list: 01, 02, ...
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_center()
                            .size(px(48.0))
                            .rounded(px(999.0))
                            .border_2()
                            .border_color(with_alpha(rgb(pal.muted).into(), 0.45))
                            .text_color(rgb(pal.muted))
                            .text_size(px(19.0))
                            .font_weight(FontWeight::BOLD)
                            .child(format!("{:02}", row + 1)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .max_w(px(820.0))
                            .child(
                                div()
                                    .text_size(px(28.0))
                                    .font_weight(FontWeight::BOLD)
                                    .child(title),
                            )
                            .child(
                                div()
                                    .text_size(px(19.0))
                                    .text_color(rgb(pal.muted))
                                    .child(description),
                            ),
                    ),
            )
            .child(control)
            .into_any_element()
    }

    fn toggle_pill(
        &self,
        pal: &crate::theme::Palette,
        id: usize,
        on: bool,
        on_text: String,
        off_text: String,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .id(("toggle", id))
            .px(px(30.0))
            .py(px(12.0))
            .rounded(px(999.0))
            .text_size(px(24.0))
            .font_weight(FontWeight::BOLD)
            .cursor_pointer()
            .bg(if on { rgb(pal.signal) } else { rgb(pal.bg.1) })
            .text_color(if on {
                rgb(pal.on_signal)
            } else {
                rgb(pal.text)
            })
            .child(if on { on_text } else { off_text })
            .on_click(cx.listener(move |this, _, _, cx| this.activate_row(id, cx)))
            .into_any_element()
    }

    fn chip(
        &self,
        pal: &crate::theme::Palette,
        id: String,
        label: String,
        active: bool,
    ) -> gpui::Stateful<gpui::Div> {
        div()
            .id(gpui::SharedString::from(id))
            .px(px(26.0))
            .py(px(12.0))
            .rounded(px(12.0))
            .text_size(px(22.0))
            .font_weight(FontWeight::BOLD)
            .cursor_pointer()
            .border_2()
            .border_color(if active {
                rgb(pal.signal)
            } else {
                rgb(pal.panel_edge)
            })
            .bg(if active {
                rgb(pal.signal)
            } else {
                rgb(pal.bg.1)
            })
            .text_color(if active {
                rgb(pal.on_signal)
            } else {
                rgb(pal.text)
            })
            .child(label)
    }

    fn render_row(
        &self,
        row: usize,
        pal: &crate::theme::Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match row {
            0 => {
                let chips: Vec<_> = THEMES
                    .iter()
                    .map(|&theme| {
                        self.chip(
                            pal,
                            format!("theme-{}", theme.key()),
                            self.t(theme_key(theme)),
                            theme == self.theme,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.settings.row = 0;
                            this.set_theme(theme, cx);
                        }))
                    })
                    .collect();
                self.row_shell(
                    0,
                    pal,
                    self.t("appearance"),
                    self.t(theme_description_key(self.theme)),
                    div()
                        .flex()
                        .gap(px(12.0))
                        .children(chips)
                        .into_any_element(),
                    cx,
                )
            }
            1 => {
                let chips: Vec<_> = [crate::i18n::Lang::En, crate::i18n::Lang::Vi]
                    .into_iter()
                    .map(|lang| {
                        let label = if lang == crate::i18n::Lang::En {
                            self.t("english")
                        } else {
                            self.t("vietnamese")
                        };
                        self.chip(
                            pal,
                            format!("lang-{}", lang.key()),
                            label,
                            lang == self.lang,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.settings.row = 1;
                            if this.lang != lang {
                                this.toggle_language(cx);
                            }
                        }))
                    })
                    .collect();
                self.row_shell(
                    1,
                    pal,
                    self.t("language"),
                    self.t("languageDescription"),
                    div()
                        .flex()
                        .gap(px(12.0))
                        .children(chips)
                        .into_any_element(),
                    cx,
                )
            }
            2 => {
                let chips: Vec<_> = SCHEMES
                    .iter()
                    .map(|&scheme| {
                        self.chip(
                            pal,
                            format!("scheme-{}", scheme.key()),
                            self.t(scheme.i18n_key()),
                            scheme == self.scheme,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.settings.row = 2;
                            this.set_scheme(scheme, cx);
                        }))
                    })
                    .collect();
                self.row_shell(
                    2,
                    pal,
                    self.t("controllerLabelScheme"),
                    self.t("controllerLabelSchemeDescription"),
                    div()
                        .flex()
                        .gap(px(12.0))
                        .children(chips)
                        .into_any_element(),
                    cx,
                )
            }
            3 => {
                let configured = self.key_configured();
                let focused = self.settings.row == 3;
                let masked: String = "•".repeat(self.settings.key_draft.chars().count());
                let placeholder = if configured {
                    self.t("replaceSavedKey")
                } else {
                    self.t("pasteKey")
                };
                let input_active = focused && self.settings.key_control == 0;
                let field = div()
                    .id("sgdb-key")
                    .w(px(420.0))
                    .px(px(18.0))
                    .py(px(12.0))
                    .rounded(px(12.0))
                    .text_size(px(22.0))
                    .border_2()
                    .border_color(if input_active {
                        rgb(pal.signal)
                    } else {
                        rgb(pal.panel_edge)
                    })
                    .bg(rgb(pal.bg.1))
                    .text_color(if masked.is_empty() {
                        rgb(pal.muted)
                    } else {
                        rgb(pal.text)
                    })
                    .child(if masked.is_empty() {
                        placeholder
                    } else {
                        format!("{masked}{}", if input_active { "▏" } else { "" })
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.settings.row = 3;
                        this.settings.key_control = 0;
                        cx.notify();
                    }));
                let save_label = if configured {
                    self.t("replaceKey")
                } else {
                    self.t("saveKey")
                };
                let mut controls = vec![
                    field.into_any_element(),
                    self.chip(
                        pal,
                        "key-save".into(),
                        save_label,
                        focused && self.settings.key_control == 1,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.settings.row = 3;
                        this.settings.key_control = 1;
                        this.save_key(cx);
                    }))
                    .into_any_element(),
                ];
                if configured {
                    controls.push(
                        self.chip(
                            pal,
                            "key-remove".into(),
                            self.t("removeKey"),
                            focused && self.settings.key_control == 2,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.settings.row = 3;
                            this.remove_key(cx);
                        }))
                        .into_any_element(),
                    );
                }
                let description = format!(
                    "{} {}",
                    if configured {
                        self.t("keySavedReady")
                    } else {
                        self.t("keyOptional")
                    },
                    self.t("storedLocallyKeyHelp")
                );
                self.row_shell(
                    3,
                    pal,
                    self.t("steamGridDb"),
                    description,
                    div()
                        .flex()
                        .gap(px(12.0))
                        .children(controls)
                        .into_any_element(),
                    cx,
                )
            }
            4 => {
                let on = self.hide_labels();
                let control = self.toggle_pill(
                    pal,
                    4,
                    on,
                    self.t("labelsHidden"),
                    self.t("labelsVisible"),
                    cx,
                );
                self.row_shell(
                    4,
                    pal,
                    self.t("coverLabels"),
                    self.t("coverLabelsDescription"),
                    control,
                    cx,
                )
            }
            5 => {
                let on = self.audio_prefs.bgm_enabled;
                let control =
                    self.toggle_pill(pal, 5, on, self.t("audioOn"), self.t("audioOff"), cx);
                self.row_shell(
                    5,
                    pal,
                    self.t("backgroundMusic"),
                    self.t("backgroundMusicDescription"),
                    control,
                    cx,
                )
            }
            6 => {
                let on = self.audio_prefs.sfx_enabled;
                let control =
                    self.toggle_pill(pal, 6, on, self.t("audioOn"), self.t("audioOff"), cx);
                self.row_shell(
                    6,
                    pal,
                    self.t("navigationSound"),
                    self.t("navigationSoundDescription"),
                    control,
                    cx,
                )
            }
            7 => {
                let selected = self
                    .audio_prefs
                    .selected_bgm_tracks
                    .get(self.theme.key())
                    .cloned()
                    .unwrap_or_default();
                let focused = self.settings.row == 7;
                let chips: Vec<_> = audio::tracks(self.theme.key())
                    .iter()
                    .enumerate()
                    .map(|(i, track)| {
                        let on = selected.iter().any(|id| id == track.id);
                        let label = format!("{} {}", if on { "☑" } else { "☐" }, track.label);
                        self.chip(
                            pal,
                            format!("track-{}", track.id),
                            label,
                            on || (focused && self.settings.track_control == i),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.settings.row = 7;
                            this.settings.track_control = i;
                            this.toggle_track(cx);
                        }))
                    })
                    .collect();
                self.row_shell(
                    7,
                    pal,
                    self.t("musicTracks"),
                    self.t("musicTracksDescription"),
                    div()
                        .flex()
                        .gap(px(12.0))
                        .children(chips)
                        .into_any_element(),
                    cx,
                )
            }
            8 => {
                let label = if self.scanning {
                    self.t("scanning")
                } else {
                    self.t("scanNow")
                };
                let status = if self.scanning {
                    self.t("scanningLaunchers")
                } else {
                    self.settings.scan_message.clone().unwrap_or_default()
                };
                let control = div()
                    .flex()
                    .items_center()
                    .gap(px(18.0))
                    .child(
                        div()
                            .text_size(px(19.0))
                            .text_color(rgb(pal.muted))
                            .child(status),
                    )
                    .child(
                        self.chip(pal, "scan-launchers".into(), label, self.settings.row == 8)
                            .on_click(cx.listener(|this, _, _, cx| this.activate_row(8, cx))),
                    )
                    .into_any_element();
                self.row_shell(
                    8,
                    pal,
                    self.t("installedLaunchers"),
                    self.t("launchersDescription"),
                    control,
                    cx,
                )
            }
            9 => {
                let on = self.always_animate();
                let control =
                    self.toggle_pill(pal, 9, on, self.t("audioOn"), self.t("audioOff"), cx);
                self.row_shell(
                    9,
                    pal,
                    self.t("alwaysAnimate"),
                    self.t("alwaysAnimateDescription"),
                    control,
                    cx,
                )
            }
            savesync::ROW_ENABLED => {
                let on = self.sync.config.enabled;
                let control = self.toggle_pill(
                    pal,
                    savesync::ROW_ENABLED,
                    on,
                    self.t("saveSyncOn"),
                    self.t("saveSyncOff"),
                    cx,
                );
                self.row_shell(
                    savesync::ROW_ENABLED,
                    pal,
                    self.t("saveSyncSettingsTitle"),
                    self.t("saveSyncDescription"),
                    control,
                    cx,
                )
            }
            savesync::ROW_FOLDER => {
                let folder = self
                    .sync
                    .config
                    .folder
                    .clone()
                    .unwrap_or_else(|| self.t("saveSyncFolderNone"));
                let control = div()
                    .flex()
                    .items_center()
                    .gap(px(18.0))
                    .child(
                        div()
                            .max_w(px(420.0))
                            .text_size(px(19.0))
                            .text_color(rgb(pal.muted))
                            .line_clamp(2)
                            .child(folder),
                    )
                    .child(
                        self.chip(
                            pal,
                            "savesync-folder".into(),
                            self.t("saveSyncChooseFolder"),
                            self.settings.row == savesync::ROW_FOLDER,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.sync_activate_row(savesync::ROW_FOLDER, cx)
                        })),
                    )
                    .into_any_element();
                self.row_shell(
                    savesync::ROW_FOLDER,
                    pal,
                    self.t("saveSyncFolderTitle"),
                    self.t("saveSyncFolderDescription"),
                    control,
                    cx,
                )
            }
            savesync::ROW_DEVICE => {
                let input_active = self.settings.row == savesync::ROW_DEVICE;
                let draft = self.settings.device_draft.clone();
                let field = div()
                    .id("savesync-device")
                    .w(px(420.0))
                    .px(px(18.0))
                    .py(px(12.0))
                    .rounded(px(12.0))
                    .text_size(px(22.0))
                    .border_2()
                    .border_color(if input_active {
                        rgb(pal.signal)
                    } else {
                        rgb(pal.panel_edge)
                    })
                    .bg(rgb(pal.bg.1))
                    .text_color(rgb(pal.text))
                    .child(format!("{draft}{}", if input_active { "▏" } else { "" }))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.settings.row = savesync::ROW_DEVICE;
                        cx.notify();
                    }));
                self.row_shell(
                    savesync::ROW_DEVICE,
                    pal,
                    self.t("saveSyncDeviceTitle"),
                    self.t("saveSyncDeviceDescription"),
                    field.into_any_element(),
                    cx,
                )
            }
            savesync::ROW_CAP => {
                let control = self
                    .chip(
                        pal,
                        "savesync-cap".into(),
                        i18n::tf(
                            self.lang,
                            "saveSyncCapValue",
                            &[("count", self.sync.config.size_cap_mb.to_string())],
                        ),
                        self.settings.row == savesync::ROW_CAP,
                    )
                    .on_click(
                        cx.listener(|this, _, _, cx| this.sync_activate_row(savesync::ROW_CAP, cx)),
                    )
                    .into_any_element();
                self.row_shell(
                    savesync::ROW_CAP,
                    pal,
                    self.t("saveSyncCapTitle"),
                    self.t("saveSyncCapDescription"),
                    control,
                    cx,
                )
            }
            savesync::ROW_MANIFEST => {
                let status = if self.sync.manifest_games > 0 {
                    i18n::tf(
                        self.lang,
                        "saveSyncManifestStatus",
                        &[("count", self.sync.manifest_games.to_string())],
                    )
                } else {
                    self.t("saveSyncManifestNever")
                };
                let label = if self.sync.busy {
                    self.t("saveSyncManifestUpdating")
                } else {
                    self.t("saveSyncManifestUpdate")
                };
                let control = div()
                    .flex()
                    .items_center()
                    .gap(px(18.0))
                    .child(
                        div()
                            .text_size(px(19.0))
                            .text_color(rgb(pal.muted))
                            .child(status),
                    )
                    .child(
                        self.chip(
                            pal,
                            "savesync-manifest".into(),
                            label,
                            self.settings.row == savesync::ROW_MANIFEST,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.sync_activate_row(savesync::ROW_MANIFEST, cx)
                        })),
                    )
                    .into_any_element();
                self.row_shell(
                    savesync::ROW_MANIFEST,
                    pal,
                    self.t("saveSyncManifestTitle"),
                    self.t("saveSyncManifestDescription"),
                    control,
                    cx,
                )
            }
            savesync::ROW_ENABLE_ALL => {
                let control = self
                    .chip(
                        pal,
                        "savesync-enable-all".into(),
                        self.t("saveSyncEnableAll"),
                        self.settings.row == savesync::ROW_ENABLE_ALL,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.sync_activate_row(savesync::ROW_ENABLE_ALL, cx)
                    }))
                    .into_any_element();
                self.row_shell(
                    savesync::ROW_ENABLE_ALL,
                    pal,
                    self.t("saveSyncEnableAllTitle"),
                    self.t("saveSyncEnableAllDescription"),
                    control,
                    cx,
                )
            }
            savesync::ROW_GIT => {
                let focused = self.settings.row == savesync::ROW_GIT;
                let mut labels = vec![self.t("gitPull"), self.t("gitPush")];
                if self.git_buttons() > 2 {
                    labels.push(self.t("gitAbort"));
                }
                let mut buttons = div().flex().gap(px(14.0));
                for (index, label) in labels.into_iter().enumerate() {
                    buttons = buttons.child(
                        self.chip(
                            pal,
                            format!("savesync-git-{index}"),
                            label,
                            focused && self.settings.git_control == index,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.settings.git_control = index;
                            this.sync_activate_row(savesync::ROW_GIT, cx)
                        })),
                    );
                }
                let line = if self.sync.git_busy {
                    self.t("gitRunning")
                } else if !self.sync.config.enabled {
                    self.t("gitStatusSyncOff")
                } else {
                    savesync::git_status_line(
                        self.lang,
                        self.sync.config.folder.is_some(),
                        self.sync.git_status.as_ref(),
                    )
                };
                let mut control = div()
                    .flex()
                    .flex_col()
                    .items_end()
                    .gap(px(10.0))
                    .max_w(px(560.0))
                    .child(buttons)
                    .child(
                        div()
                            .text_size(px(19.0))
                            .text_color(rgb(pal.muted))
                            .child(line),
                    );
                if let Some((ok, summary, output)) = self.sync.git_result.clone() {
                    control = control.child(
                        div()
                            .text_size(px(20.0))
                            .font_weight(if ok {
                                FontWeight::NORMAL
                            } else {
                                FontWeight::BOLD
                            })
                            .child(summary),
                    );
                    if !output.is_empty() {
                        control = control.child(
                            div()
                                .text_size(px(15.0))
                                .text_color(rgb(pal.muted))
                                .line_clamp(8)
                                .child(output),
                        );
                    }
                }
                self.row_shell(
                    savesync::ROW_GIT,
                    pal,
                    self.t("gitSyncTitle"),
                    self.t("gitSyncDescription"),
                    control.into_any_element(),
                    cx,
                )
            }
            11 => {
                let count = crate::flows::ignored_programs(&self.state.extra).len();
                let control = self
                    .chip(
                        pal,
                        "manage-ignored".into(),
                        self.tf("manageIgnored", &[("count", count.to_string())]),
                        self.settings.row == 11,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.activate_row(11, cx)))
                    .into_any_element();
                self.row_shell(
                    11,
                    pal,
                    self.t("ignoredPrograms"),
                    self.t("ignoredProgramsDescription"),
                    control,
                    cx,
                )
            }
            ROW_HOME => {
                let on = self.flag(home::TAKEOVER_KEY);
                let control =
                    self.toggle_pill(pal, ROW_HOME, on, self.t("audioOn"), self.t("audioOff"), cx);
                self.row_shell(
                    ROW_HOME,
                    pal,
                    self.t("homeButton"),
                    self.home_description(),
                    control,
                    cx,
                )
            }
            ROW_PAD_MOUSE => {
                let on = self.flag("pad_mouse");
                let control = self.toggle_pill(
                    pal,
                    ROW_PAD_MOUSE,
                    on,
                    self.t("audioOn"),
                    self.t("audioOff"),
                    cx,
                );
                self.row_shell(
                    ROW_PAD_MOUSE,
                    pal,
                    self.t("padMouse"),
                    self.t("padMouseDescription"),
                    control,
                    cx,
                )
            }
            ROW_DOWNLOADS => {
                let active = self
                    .download_jobs
                    .iter()
                    .filter(|job| job.state != "installed")
                    .count();
                let control = div()
                    .flex()
                    .items_center()
                    .gap(px(18.0))
                    .child(div().text_size(px(19.0)).text_color(rgb(pal.muted)).child(
                        if active > 0 {
                            self.tf("downloadsActiveCount", &[("count", active.to_string())])
                        } else {
                            String::new()
                        },
                    ))
                    .child(
                        self.chip(
                            pal,
                            "open-downloads".into(),
                            self.t("downloadsOpen"),
                            self.settings.row == ROW_DOWNLOADS,
                        )
                        .on_click(
                            cx.listener(|this, _, _, cx| this.activate_row(ROW_DOWNLOADS, cx)),
                        ),
                    )
                    .into_any_element();
                self.row_shell(
                    ROW_DOWNLOADS,
                    pal,
                    self.t("downloads"),
                    self.t("downloadsDescription"),
                    control,
                    cx,
                )
            }
            _ => {
                let on = self.keep_awake();
                let control =
                    self.toggle_pill(pal, 10, on, self.t("audioOn"), self.t("audioOff"), cx);
                self.row_shell(
                    10,
                    pal,
                    self.t("displayAwake"),
                    self.t("displayAwakeDescription"),
                    control,
                    cx,
                )
            }
        }
    }
}

fn theme_key(theme: crate::theme::Theme) -> &'static str {
    match theme {
        crate::theme::Theme::Night => "night",
        crate::theme::Theme::Physical => "physical",
        crate::theme::Theme::Famicom => "famicom",
    }
}

fn theme_description_key(theme: crate::theme::Theme) -> &'static str {
    match theme {
        crate::theme::Theme::Night => "themeNightDescription",
        crate::theme::Theme::Physical => "themePhysicalDescription",
        crate::theme::Theme::Famicom => "themeFamicomDescription",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_stay_inside_their_tab() {
        assert_eq!(move_row(Tab::General, 0, 1, false), 1);
        assert_eq!(move_row(Tab::General, 1, 1, false), 4);
        assert_eq!(move_row(Tab::General, 10, 1, false), ROW_PAD_MOUSE);
        assert_eq!(
            move_row(Tab::General, ROW_PAD_MOUSE, 1, false),
            ROW_DOWNLOADS
        );
        assert_eq!(
            move_row(Tab::General, ROW_DOWNLOADS, 1, false),
            ROW_DOWNLOADS
        );
        assert_eq!(move_row(Tab::General, 0, -1, false), 0);
        assert_eq!(move_row(Tab::Controls, 2, 1, false), 2);
    }

    #[test]
    fn home_row_is_listed_only_when_shown() {
        assert!(!rows_of(Tab::General, false).contains(&ROW_HOME));
        assert_eq!(rows_of(Tab::General, true).last(), Some(&ROW_DOWNLOADS));
        // Hidden: Down from the row before it skips straight to the pad mouse row.
        assert_eq!(move_row(Tab::General, 10, 1, false), ROW_PAD_MOUSE);
        assert_eq!(move_row(Tab::General, 10, 1, true), ROW_HOME);
    }

    #[test]
    fn tabs_wrap() {
        assert_eq!(move_tab(Tab::General, -1), Tab::SaveSync);
        assert_eq!(move_tab(Tab::SaveSync, 1), Tab::General);
        assert_eq!(move_tab(Tab::Library, 1), Tab::SaveSync);
    }

    #[test]
    fn every_row_belongs_to_exactly_one_tab() {
        let mut seen: Vec<usize> = TABS
            .iter()
            .flat_map(|(.., rows)| rows.iter().copied())
            .collect();
        seen.sort();
        let mut expected: Vec<usize> = (0..=11).collect();
        expected.extend(13..=20);
        expected.push(ROW_PAD_MOUSE);
        expected.push(ROW_DOWNLOADS);
        assert_eq!(seen, expected);
        assert_eq!(
            rows_of(Tab::SaveSync, false),
            vec![13, 14, 15, 16, 17, 18, 19]
        );
        assert_eq!(move_row(Tab::SaveSync, 18, 1, false), 19);
        assert_eq!(move_row(Tab::SaveSync, 19, 1, false), 19);
        assert_eq!(move_row(Tab::SaveSync, 13, -1, false), 13);
        let off = &savesync::DEPENDENT_ROWS;
        assert_eq!(move_row_skipping(Tab::SaveSync, 13, 1, false, off), 14);
        assert_eq!(move_row_skipping(Tab::SaveSync, 15, 1, false, off), 15);
        assert_eq!(move_row_skipping(Tab::SaveSync, 17, -1, false, off), 15);
        assert_eq!(move_row_skipping(Tab::SaveSync, 15, 1, false, &[]), 16);
    }

    #[test]
    fn api_keys_are_validated_like_the_backend() {
        assert!(valid_key("abcd1234"));
        assert!(!valid_key("short"));
        assert!(!valid_key("has space 1234"));
    }
}
