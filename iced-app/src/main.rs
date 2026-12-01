//! G-Spot, Iced prototype. Answers one question: does the couch shelf feel
//! right in Iced? It reads the same `library.json` / `state.json` / artwork as
//! the other editions (library, state, theme and XInput modules are shared by
//! path with `gpui-app`, not copied) and implements: shelf, hero, three themes,
//! keyboard and gamepad input, card shuffle animation, Settings (theme, cover
//! labels), Add / link flow, exit confirmation, launch + minimize + restore.
//!
//! Not here: cover picker, autoscan, uninstall, Save sync, in-app file browser
//! (the Add flow uses the system dialog, which a gamepad cannot drive), audio,
//! tray, update check and i18n.

// The shared modules carry more API than the prototype uses.
#![allow(dead_code)]

#[path = "../../gpui-app/src/gamepad.rs"]
mod gamepad;
#[path = "../../gpui-app/src/library.rs"]
mod library;
#[path = "../../gpui-app/src/state.rs"]
mod state;
#[path = "../../gpui-app/src/theme.rs"]
mod theme;

use gamepad::{Gamepad, Pad};
use iced::{
    Background, Border, Color, ContentFit, Element, Length, Radians, Subscription, Task, Theme,
    alignment, event, gradient, keyboard, time, window,
    widget::{Space, column, container, image, row, stack, text},
};
use keyboard::{Key, key::Named};
use library::Game;
use serde_json::Value;
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
use theme::Theme as Skin;

/// Cards drawn on each side of the focused one.
const REACH: isize = 2;
/// Length of the card shuffle.
const SHUFFLE: Duration = Duration::from_millis(180);
const SETTINGS_ROWS: usize = 3;
const EXIT_CHOICES: [&str; 3] = ["Cancel", "Minimize", "Quit"];

fn main() -> iced::Result {
    iced::application(Shelf::boot, Shelf::update, Shelf::view)
        .title("G-Spot (Iced prototype)")
        .subscription(Shelf::subscription)
        .theme(|_: &Shelf| Theme::Dark)
        .window(window::Settings {
            fullscreen: true,
            min_size: Some(iced::Size::new(960.0, 540.0)),
            ..Default::default()
        })
        .run()
}

#[derive(Clone, Copy, PartialEq)]
enum Screen {
    Shelf,
    Settings { row: usize },
    Exit { choice: usize },
}

struct Shelf {
    games: Vec<Game>,
    /// Over `games` plus an implicit Add card at `games.len()`.
    index: usize,
    screen: Screen,
    skin: Skin,
    library_path: PathBuf,
    state_path: PathBuf,
    state: state::State,
    fullscreen: bool,
    focused: bool,
    /// A game is running (window minimized) or a dialog is open.
    busy: bool,
    /// Game being linked by the picker; `None` means a new game.
    link_target: Option<usize>,
    pad: Gamepad,
    /// Shuffle progress 0..1 and the direction of the last move.
    shuffle: f32,
    dir: isize,
    last_tick: Instant,
    toast: Option<String>,
}

#[derive(Debug, Clone)]
enum Message {
    Input(Pad),
    CycleTheme,
    ToggleFullscreen,
    Tick(Instant),
    Focus(bool),
    Launched(Result<bool, String>),
    Picked(Option<String>),
}

impl Shelf {
    fn boot() -> Self {
        let library_path = library::library_path();
        let state_path = state::state_path(&library_path);
        let state = state::load(&state_path);
        let (games, toast) = match library::load(&library_path) {
            Ok(games) => (games, None),
            Err(error) => (Vec::new(), Some(error)),
        };
        let index = state
            .last_id
            .as_ref()
            .and_then(|id| games.iter().position(|g| &g.id == id))
            .unwrap_or(0);
        Self {
            skin: Skin::from_key(&state.theme),
            games,
            index,
            screen: Screen::Shelf,
            library_path,
            state_path,
            state,
            fullscreen: true,
            focused: true,
            busy: false,
            link_target: None,
            pad: Gamepad::default(),
            shuffle: 1.0,
            dir: 1,
            last_tick: Instant::now(),
            toast,
        }
    }

    fn slots(&self) -> usize {
        self.games.len() + 1
    }

    fn selected(&self) -> Option<&Game> {
        self.games.get(self.index)
    }

    fn hide_labels(&self) -> bool {
        self.state
            .extra
            .get("hide_cover_labels")
            .and_then(Value::as_bool)
            .unwrap_or(false)
    }

    fn remember(&mut self) {
        self.state.last_id = self.selected().map(|g| g.id.clone());
        self.state.theme = self.skin.key().to_string();
        if let Err(error) = state::save(&self.state_path, &self.state) {
            self.toast = Some(error);
        }
    }

    fn step(&mut self, delta: isize) {
        self.index = (self.index as isize + delta).rem_euclid(self.slots() as isize) as usize;
        self.dir = delta.signum();
        self.shuffle = 0.0;
        self.toast = None;
        self.remember();
    }

    fn set_theme(&mut self, delta: isize) {
        self.skin = self.skin.next(delta);
        self.remember();
    }

    /// Validate and save a changed library; on failure keep the old one.
    fn commit(&mut self, mut games: Vec<Game>) -> bool {
        let saved = library::validate(&mut games).and_then(|()| library::save(&self.library_path, &games));
        match saved {
            Ok(()) => {
                self.games = games;
                true
            }
            Err(error) => {
                self.toast = Some(error);
                false
            }
        }
    }

    fn open_picker(&mut self, target: Option<usize>) -> Task<Message> {
        self.link_target = target;
        self.busy = true;
        Task::perform(
            async {
                rfd::AsyncFileDialog::new()
                    .add_filter("Programs", &["exe", "lnk"])
                    .pick_file()
                    .await
                    .map(|file| file.path().to_string_lossy().into_owned())
            },
            Message::Picked,
        )
    }

    fn mode(&self) -> window::Mode {
        if self.fullscreen {
            window::Mode::Fullscreen
        } else {
            window::Mode::Windowed
        }
    }

    fn restore(&self) -> Task<Message> {
        let mode = self.mode();
        window::latest().and_then(move |id| {
            window::minimize(id, false)
                .chain(window::gain_focus(id))
                .chain(window::set_mode(id, mode))
        })
    }

    fn activate(&mut self) -> Task<Message> {
        let Some(game) = self.selected().cloned() else {
            return self.open_picker(None);
        };
        if !game.ready() {
            return self.open_picker(Some(self.index));
        }
        self.busy = true;
        self.toast = None;
        // Minimize, then wait on the program off the UI thread.
        let minimize = window::latest().and_then(|id| window::minimize(id, true));
        minimize.chain(Task::perform(launch(game), Message::Launched))
    }

    fn input(&mut self, pad: Pad) -> Task<Message> {
        match self.screen {
            Screen::Shelf => match pad {
                Pad::Left => self.step(-1),
                Pad::Right => self.step(1),
                Pad::Confirm => return self.activate(),
                Pad::Up | Pad::Start => self.screen = Screen::Settings { row: 0 },
                Pad::Back => self.screen = Screen::Exit { choice: 0 },
                _ => {}
            },
            Screen::Settings { row } => match pad {
                Pad::Up => self.screen = Screen::Settings { row: row.saturating_sub(1) },
                Pad::Down => {
                    self.screen = Screen::Settings { row: (row + 1).min(SETTINGS_ROWS - 1) };
                }
                Pad::Left if row == 0 => self.set_theme(-1),
                Pad::Right if row == 0 => self.set_theme(1),
                Pad::Confirm => match row {
                    0 => self.set_theme(1),
                    1 => {
                        let hide = !self.hide_labels();
                        self.state.extra.insert("hide_cover_labels".into(), Value::Bool(hide));
                        self.remember();
                    }
                    _ => self.screen = Screen::Shelf,
                },
                Pad::Back | Pad::Start => self.screen = Screen::Shelf,
                _ => {}
            },
            Screen::Exit { choice } => match pad {
                Pad::Left => self.screen = Screen::Exit { choice: choice.saturating_sub(1) },
                Pad::Right => {
                    self.screen = Screen::Exit { choice: (choice + 1).min(EXIT_CHOICES.len() - 1) };
                }
                Pad::Confirm => {
                    self.screen = Screen::Shelf;
                    match choice {
                        1 => return window::latest().and_then(|id| window::minimize(id, true)),
                        2 => return iced::exit(),
                        _ => {}
                    }
                }
                Pad::Back => self.screen = Screen::Shelf,
                _ => {}
            },
        }
        Task::none()
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Input(pad) if !self.busy => return self.input(pad),
            Message::Input(_) => {}
            Message::CycleTheme => self.set_theme(1),
            Message::Tick(now) => {
                let dt = now.duration_since(self.last_tick);
                self.last_tick = now;
                self.shuffle = (self.shuffle + dt.as_secs_f32() / SHUFFLE.as_secs_f32()).min(1.0);
                if self.focused && !self.busy {
                    let events = self.pad.poll();
                    let mut tasks = Vec::new();
                    for pad in events {
                        tasks.push(self.input(pad));
                    }
                    return Task::batch(tasks);
                }
            }
            Message::Focus(focused) => self.focused = focused,
            Message::Launched(result) => {
                self.busy = false;
                self.pad.reset();
                match result {
                    // Waited on the program: bring the launcher back.
                    Ok(true) => return self.restore(),
                    // Fire-and-forget (Steam, shortcuts): stay minimized.
                    Ok(false) => {}
                    Err(error) => {
                        self.toast = Some(error);
                        return self.restore();
                    }
                }
            }
            Message::Picked(path) => {
                self.busy = false;
                self.pad.reset();
                if let Some(path) = path {
                    let mut games = self.games.clone();
                    let linked = match self.link_target {
                        Some(i) => {
                            games[i].exe = path;
                            Some(i)
                        }
                        None => {
                            let accent = library::ACCENTS[games.len() % library::ACCENTS.len()];
                            games.push(Game {
                                id: library::new_id(&games),
                                title: library::title_from_path(std::path::Path::new(&path)),
                                developer: String::new(),
                                blurb: String::new(),
                                exe: path,
                                accent: accent.into(),
                                extra: Default::default(),
                            });
                            Some(games.len() - 1)
                        }
                    };
                    if self.commit(games) {
                        if let Some(i) = linked {
                            self.index = i;
                            self.shuffle = 0.0;
                            self.remember();
                        }
                    }
                }
            }
            Message::ToggleFullscreen => {
                self.fullscreen = !self.fullscreen;
                let mode = self.mode();
                return window::latest().and_then(move |id| window::set_mode(id, mode));
            }
        }
        Task::none()
    }

    fn subscription(&self) -> Subscription<Message> {
        let keys = keyboard::listen().filter_map(|event| {
            let keyboard::Event::KeyPressed { key, .. } = event else {
                return None;
            };
            match key.as_ref() {
                Key::Named(Named::ArrowLeft) => Some(Message::Input(Pad::Left)),
                Key::Named(Named::ArrowRight) => Some(Message::Input(Pad::Right)),
                Key::Named(Named::ArrowUp) => Some(Message::Input(Pad::Up)),
                Key::Named(Named::ArrowDown) => Some(Message::Input(Pad::Down)),
                Key::Named(Named::Enter) => Some(Message::Input(Pad::Confirm)),
                Key::Named(Named::Escape | Named::Backspace) => Some(Message::Input(Pad::Back)),
                Key::Named(Named::F11) => Some(Message::ToggleFullscreen),
                Key::Character("t") => Some(Message::CycleTheme),
                _ => None,
            }
        });
        let focus = event::listen_with(|event, _status, _id| match event {
            iced::Event::Window(window::Event::Focused) => Some(Message::Focus(true)),
            iced::Event::Window(window::Event::Unfocused) => Some(Message::Focus(false)),
            _ => None,
        });
        // One loop drives both the gamepad poll and the shuffle animation.
        let tick = time::every(Duration::from_millis(16)).map(Message::Tick);
        Subscription::batch([keys, focus, tick])
    }

    fn view(&self) -> Element<'_, Message> {
        let p = self.skin.palette();
        let accent = self
            .selected()
            .and_then(|g| parse_hex(&g.accent))
            .unwrap_or_else(|| rgb(p.signal));

        let header = row![
            text("G-SPOT").size(28).color(rgb(p.signal)),
            Space::new().width(Length::Fill),
            text(if self.pad.connected { "Controller connected" } else { "Keyboard" })
                .size(20)
                .color(rgb(p.muted)),
        ]
        .align_y(alignment::Vertical::Center);

        let hints = if self.pad.connected {
            "D-pad move   A launch   Start settings   B exit"
        } else {
            "Left/Right move   Enter launch   Up settings   Esc exit   T theme   F11 fullscreen"
        };
        let footer = text(self.toast.clone().unwrap_or_else(|| hints.to_string()))
            .size(20)
            .color(rgb(p.muted));

        let middle: Element<Message> = match self.screen {
            Screen::Settings { row } => self.settings_view(row),
            _ => self.shelf_view(),
        };
        let body = column![header, middle, footer].spacing(24);

        let backdrop = glow_over(rgb(p.bg.0), rgb(p.bg.1), accent, p.glow);
        let screen = container(body)
            .padding(56)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_| container::Style {
                background: Some(backdrop),
                ..Default::default()
            });

        let framed: Element<Message> = match p.frame {
            Some(frame) => container(screen)
                .padding(18)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(rgb(frame))),
                    ..Default::default()
                })
                .into(),
            None => screen.into(),
        };

        match self.screen {
            Screen::Exit { choice } => stack![framed, self.exit_dialog(choice)].into(),
            _ => framed,
        }
    }

    fn shelf_view(&self) -> Element<'_, Message> {
        let p = self.skin.palette();
        let hero: Element<Message> = match self.selected() {
            Some(game) => {
                let status = if self.busy && !self.focused {
                    "Playing..."
                } else if game.ready() {
                    "Launch"
                } else {
                    "Link a program"
                };
                column![
                    text(game.title.clone())
                        .size(hero_size(&game.title))
                        .color(rgb(p.text)),
                    text(game.developer.clone()).size(26).color(rgb(p.muted)),
                    text(game.blurb.clone()).size(24).color(rgb(p.text)),
                    chip(status, rgb(p.signal), rgb(p.on_signal)),
                ]
                .spacing(14)
                .into()
            }
            None => column![
                text("Add a game").size(64).color(rgb(p.text)),
                text("Pick a program, shortcut or Steam game to put on the shelf.")
                    .size(24)
                    .color(rgb(p.muted)),
            ]
            .spacing(14)
            .into(),
        };

        // Ease-out cubic: the incoming card grows, the outgoing one shrinks.
        let t = 1.0 - (1.0 - self.shuffle).powi(3);
        let mut cards = row![].spacing(28).align_y(alignment::Vertical::Center);
        for offset in -REACH..=REACH {
            let slot = (self.index as isize + offset).rem_euclid(self.slots() as isize) as usize;
            let grow = if offset == 0 {
                t
            } else if offset == -self.dir {
                1.0 - t
            } else {
                0.0
            };
            cards = cards.push(self.card(slot, grow));
        }

        column![
            container(hero)
                .width(Length::Fill)
                .height(Length::FillPortion(5))
                .align_y(alignment::Vertical::Center),
            container(cards)
                .width(Length::Fill)
                .height(Length::FillPortion(6))
                .center_x(Length::Fill)
                .align_y(alignment::Vertical::Center),
        ]
        .height(Length::Fill)
        .into()
    }

    fn settings_view(&self, selected: usize) -> Element<'_, Message> {
        let p = self.skin.palette();
        let rows = [
            ("Appearance", self.skin.label().to_string(), self.skin.blurb().to_string()),
            (
                "Cover labels",
                if self.hide_labels() { "Hidden" } else { "Shown" }.to_string(),
                "Title and developer on cards that have cover art.".to_string(),
            ),
            ("Done", String::new(), "Back to the shelf.".to_string()),
        ];
        let mut list = column![text("Settings").size(64).color(rgb(p.text))].spacing(18);
        for (i, (label, value, note)) in rows.into_iter().enumerate() {
            let on = i == selected;
            let (bg, fg) = if on {
                (rgb(p.signal), rgb(p.on_signal))
            } else {
                (rgb(p.panel), rgb(p.text))
            };
            let line = column![
                row![
                    text(label).size(30).color(fg),
                    Space::new().width(Length::Fill),
                    text(value).size(30).color(fg),
                ],
                text(note).size(20).color(fg),
            ]
            .spacing(4);
            list = list.push(
                container(line)
                    .padding([16, 24])
                    .width(Length::Fill)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(bg)),
                        border: Border { radius: 12.0.into(), ..Default::default() },
                        ..Default::default()
                    }),
            );
        }
        container(list)
            .width(Length::Fill)
            .height(Length::Fill)
            .max_width(900)
            .into()
    }

    fn exit_dialog(&self, choice: usize) -> Element<'_, Message> {
        let p = self.skin.palette();
        let mut buttons = row![].spacing(16);
        for (i, label) in EXIT_CHOICES.iter().enumerate() {
            let (bg, fg) = if i == choice {
                (rgb(p.signal), rgb(p.on_signal))
            } else {
                (rgb(p.panel), rgb(p.text))
            };
            buttons = buttons.push(
                container(text(*label).size(28).color(fg))
                    .padding([12, 28])
                    .style(move |_| container::Style {
                        background: Some(Background::Color(bg)),
                        border: Border { radius: 999.0.into(), ..Default::default() },
                        ..Default::default()
                    }),
            );
        }
        let panel = container(
            column![text("Leave G-Spot?").size(44).color(rgb(p.text)), buttons].spacing(28),
        )
        .padding(40)
        .style(move |_| container::Style {
            background: Some(Background::Color(rgb(p.panel))),
            border: Border { color: rgb(p.panel_edge), width: 2.0, radius: 18.0.into() },
            ..Default::default()
        });
        container(panel)
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .style(|_| container::Style {
                background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.6))),
                ..Default::default()
            })
            .into()
    }

    /// `grow` is 0 for a resting card and 1 for the focused one.
    fn card(&self, slot: usize, grow: f32) -> Element<'_, Message> {
        let p = self.skin.palette();
        let lerp = |a: f32, b: f32| a + (b - a) * grow;
        let focused = grow >= 0.5;
        let game = self.games.get(slot);
        let tint = game
            .and_then(|g| parse_hex(&g.accent))
            .unwrap_or_else(|| rgb(p.panel));

        let face: Element<Message> = match game {
            Some(game) => {
                let cover = game
                    .artwork()
                    .map(|name| self.library_path.with_file_name("artwork").join(name))
                    .filter(|path| path.is_file());
                match cover {
                    Some(path) => {
                        let art = image(path)
                            .width(Length::Fill)
                            .height(Length::Fill)
                            .content_fit(ContentFit::Cover);
                        if self.hide_labels() {
                            art.into()
                        } else {
                            stack![
                                art,
                                container(
                                    text(game.title.clone()).size(lerp(22.0, 30.0)).color(Color::WHITE)
                                )
                                .padding(14)
                                .width(Length::Fill)
                                .height(Length::Fill)
                                .align_y(alignment::Vertical::Bottom)
                                .style(|_| container::Style {
                                    background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.35))),
                                    ..Default::default()
                                }),
                            ]
                            .into()
                        }
                    }
                    None => container(
                        text(game.title.clone())
                            .size(lerp(26.0, 34.0))
                            .color(ink_for(tint)),
                    )
                    .padding(18)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_y(alignment::Vertical::Bottom)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(tint)),
                        ..Default::default()
                    })
                    .into(),
                }
            }
            None => container(text("+").size(96).color(rgb(p.muted)))
                .center_x(Length::Fill)
                .center_y(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(rgb(p.panel))),
                    ..Default::default()
                })
                .into(),
        };

        let edge = if focused { rgb(p.signal) } else { rgb(p.panel_edge) };
        container(face)
            .width(lerp(220.0, 300.0))
            .height(lerp(330.0, 450.0))
            .padding(if focused { 4 } else { 1 })
            .clip(true)
            .style(move |_| container::Style {
                border: Border {
                    color: edge,
                    width: if focused { 4.0 } else { 1.0 },
                    radius: 14.0.into(),
                },
                ..Default::default()
            })
            .into()
    }
}

/// Launch a ready game. `.exe` runs directly in its own folder and is waited on
/// (`Ok(true)`: restore the launcher afterwards). `.lnk` and `steam://` go
/// through the shell and return at once (`Ok(false)`: stay minimized, there is
/// nothing to watch), as in the other editions.
async fn launch(game: Game) -> Result<bool, String> {
    tokio::task::spawn_blocking(move || {
        let exe = game.exe.trim();
        let path = std::path::Path::new(exe);
        let is_exe = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("exe"));
        if is_exe {
            let mut child = std::process::Command::new(path)
                .current_dir(path.parent().unwrap_or_else(|| std::path::Path::new(".")))
                .spawn()
                .map_err(|e| format!("Could not start {}. {e}", game.title))?;
            child.wait().map(|_| true).map_err(|e| e.to_string())
        } else {
            // Validated upstream: a safe steam:// URL or an existing .lnk. No shell.
            std::process::Command::new("explorer.exe")
                .arg(exe)
                .spawn()
                .map(|_| false)
                .map_err(|e| format!("Could not open {}. {e}", game.title))
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

fn chip<'a>(label: &'a str, bg: Color, fg: Color) -> Element<'a, Message> {
    container(text(label).size(22).color(fg))
        .padding([8, 18])
        .style(move |_| container::Style {
            background: Some(Background::Color(bg)),
            border: Border {
                radius: 999.0.into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .into()
}

/// Long titles shrink so they stay within a line or two, like the other editions.
fn hero_size(title: &str) -> u32 {
    match title.chars().count() {
        0..=16 => 84,
        17..=28 => 64,
        _ => 48,
    }
}

fn rgb(value: u32) -> Color {
    Color::from_rgb8((value >> 16) as u8, (value >> 8) as u8, value as u8)
}

fn parse_hex(accent: &str) -> Option<Color> {
    u32::from_str_radix(accent.strip_prefix('#')?, 16)
        .ok()
        .map(rgb)
}

/// Light or dark text by luminance, like `inkFor()` in the web edition.
fn ink_for(bg: Color) -> Color {
    let luminance = 0.2126 * bg.r + 0.7152 * bg.g + 0.0722 * bg.b;
    if luminance > 0.55 {
        Color::from_rgb8(0x14, 0x16, 0x1B)
    } else {
        Color::from_rgb8(0xF8, 0xF5, 0xEE)
    }
}

/// Vertical background gradient with the accent mixed into the top by `glow`.
fn glow_over(top: Color, bottom: Color, accent: Color, glow: f32) -> Background {
    let mix = |a: f32, b: f32| a + (b - a) * glow;
    let lit = Color::from_rgb(
        mix(top.r, accent.r),
        mix(top.g, accent.g),
        mix(top.b, accent.b),
    );
    Background::Gradient(
        gradient::Linear::new(Radians(std::f32::consts::PI))
            .add_stop(0.0, lit)
            .add_stop(1.0, bottom)
            .into(),
    )
}
