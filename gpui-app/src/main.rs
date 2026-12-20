// Hide the console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod art;
mod audio;
mod browse;
mod controller;
mod cursor;
mod discovery;
mod discovery_ui;
mod downloads;
mod extras;
mod flows;
mod game_menu;
mod gamepad;
mod home;
mod i18n;
mod launch;
mod library;
mod padmouse;
mod platform;
mod savesync;
mod scan;
mod settings;
mod state;
mod theme;
mod tray;
mod ui;
mod uninstall;

use audio::{Audio, AudioPrefs};
use controller::Scheme;
use cursor::PointerMode;
use gamepad::{Gamepad, Pad};
use gpui::{
    App, Bounds, Context, FocusHandle, Image, KeyDownEvent, Window, WindowBounds, WindowOptions,
    prelude::*, px, size,
};
use i18n::Lang;
use library::Game;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use theme::Theme;
use windows::Win32::Foundation::POINT;
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, SetCursor};

const TOAST_FOR: Duration = Duration::from_millis(4200);
const REPEAT_FIRST: Duration = Duration::from_millis(380);
const REPEAT: Duration = Duration::from_millis(160);

/// Everything the keyboard and the controller can ask for. Both map into this,
/// so every action is reachable from either.
#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    Left,
    Right,
    Up,
    Down,
    Confirm,
    Back,
    /// Open settings (or close them again).
    Settings,
    Cover,
    Info,
    /// Uninstall / manage on the shelf, remove art in the cover picker.
    Remove,
    TabPrev,
    TabNext,
    Mute,
    Fullscreen,
    Space,
    /// Cover picker: open the name search, or run it once it is open.
    Search,
    Text(String),
    Backspace,
    Paste,
    /// Open the Save sync dialog for the selected game.
    SaveSync,
    /// Switch between the Local and Discovery shelves.
    ToggleMode,
    /// Discovery: reopen the genre setup screen.
    Genres,
    /// Open the Downloads screen, or close it again.
    Download,
    /// Open the focused game's menu (Select / the backtick key).
    Menu,
}

pub struct Reorder {
    pub game_id: String,
    pub original: usize,
    pub slot: usize,
    pub saving: bool,
}

/// Name search inside the cover picker, with an on-screen keyboard cursor.
pub struct Search {
    pub text: String,
    /// Keyboard row 0..=3 are letters, row 4 the action keys.
    pub row: usize,
    pub col: usize,
}

pub struct Picker {
    pub game_id: String,
    /// Bumped for every lookup so a slow earlier answer is ignored.
    pub generation: u64,
    pub search: Option<Search>,
    pub candidates: Vec<art::Candidate>,
    pub thumbs: HashMap<usize, Arc<Image>>,
    pub index: usize,
    pub loading: bool,
    pub busy: bool,
    pub note: Option<String>,
}

pub enum PlanState {
    Loading,
    Ready(uninstall::UninstallPlan),
    Failed(String),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Cancel,
    Remove,
    Uninstall,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Busy {
    Uninstalling,
    Removing,
}

pub struct Manage {
    pub game_id: String,
    pub title: String,
    pub plan: PlanState,
    pub choice: Choice,
    pub confirm_remove: bool,
    pub busy: Option<Busy>,
}

pub struct Review {
    pub candidates: Vec<scan::ScannedGame>,
    pub selected: HashSet<usize>,
    /// 0 select-all, 1..=n candidates, then "Not now", then "Add".
    pub focus: usize,
    pub busy: bool,
}

/// Settings > Library > Ignored programs.
pub struct IgnoredList {
    pub items: Vec<flows::IgnoredProgram>,
    /// 0..n programs, then the Close button.
    pub focus: usize,
}

/// Choices on the exit dialog, in display order. Cancel is the default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExitChoice {
    Cancel,
    Tray,
    Quit,
}

impl ExitChoice {
    const ALL: [ExitChoice; 3] = [ExitChoice::Cancel, ExitChoice::Tray, ExitChoice::Quit];

    /// Moves left or right without wrapping.
    pub fn step(self, delta: isize) -> ExitChoice {
        let index = Self::ALL.iter().position(|c| *c == self).unwrap_or(0) as isize;
        Self::ALL[(index + delta).clamp(0, Self::ALL.len() as isize - 1) as usize]
    }
}

fn pointer_selection(current_index: usize, clicked_index: usize) -> Option<usize> {
    (clicked_index != current_index).then_some(clicked_index)
}

pub enum Screen {
    Shelf,
    Settings,
    Exit(ExitChoice),
    Controller,
    Reorder(Reorder),
    Cover(Box<Picker>),
    Manage(Box<Manage>),
    Custom(Box<Review>),
    Ignored(Box<IgnoredList>),
    Sync(Box<savesync::SyncDialog>),
    Browse(Box<browse::Browse>),
    /// Discovery: the browser-links menu for the focused game. The payload
    /// picks the target; the shelf stays visible behind the overlay.
    DiscoveryOpen(usize),
    /// Downloads: FitGirl repacks being fetched and installed.
    Downloads,
    /// The focused game's menu (Play, Move, Remove, Uninstall); the payload is
    /// the highlighted entry.
    GameMenu(usize),
}

/// A launched game we are waiting on. The shelf stays idle until it closes.
pub struct Running {
    exited: Arc<AtomicBool>,
    was_fullscreen: bool,
    /// The game that is running, for the push after it exits.
    game: Game,
}

pub struct Shelf {
    pub games: Vec<Game>,
    /// Selection runs over `games` plus an implicit Add card at `games.len()`.
    pub index: usize,
    pub screen: Screen,
    pub toast: Option<(String, Instant)>,
    pub running: Option<Running>,
    pub pad: Gamepad,
    pub focus: FocusHandle,
    pub path: PathBuf,
    pub state_path: PathBuf,
    pub state: state::State,
    pub theme: Theme,
    pub lang: Lang,
    pub scheme: Scheme,
    pub settings: settings::Settings,
    /// Installed GOG DLC ids: kept in the library file, hidden from the shelf.
    pub hidden: HashSet<String>,
    /// Parent game id -> installed DLC count.
    pub dlc_counts: HashMap<String, usize>,
    /// Save sync config and background-job flags.
    pub sync: savesync::SyncState,
    /// Local (installed games) or Discovery (a browse-only catalog). Starts Local.
    pub mode: discovery::Mode,
    pub discovery: discovery::Discovery,
    pub covers: HashMap<String, Arc<Image>>,
    /// Blurred copies of covers for the backdrop, built in the background.
    pub backdrops: HashMap<String, Arc<Image>>,
    /// Covers being blurred right now, keyed by game id (value: source image id).
    pub backdrop_pending: HashMap<String, u64>,
    pub scanning: bool,
    pub art_queue: VecDeque<String>,
    pub art_busy: bool,
    /// An automatic cover search failed in the current batch.
    pub art_failed: bool,
    pub audio: Audio,
    pub audio_prefs: AudioPrefs,
    pub controllers: Vec<controller::Controller>,
    /// Bumped on every selection change; keys the card shuffle animation.
    pub anim_epoch: usize,
    pub anim_dir: f32,
    /// False when the system asks for reduced motion and "always animate" is off.
    pub motion: bool,
    last_move: Instant,
    moved_once: bool,
    last_audio_tick: Instant,
    was_active: bool,
    /// When the selection last changed; the game id is saved after 350 ms.
    remember_at: Option<Instant>,
    /// A pad or the keyboard drove the UI since the last tick.
    hands_off: bool,
    /// Whether the app is hiding the pointer, and where it last was.
    pointer: PointerMode,
    /// The Downloads queue as the screen shows it.
    pub download_jobs: Vec<downloads::DownloadJobView>,
    /// Focused card, and the focused control inside it (-1 = the card itself).
    pub download_focus: usize,
    pub download_action: isize,
    /// The open exe re-pick section, if any.
    pub repick: Option<downloads::Repick>,
    pub download_scroll: gpui::ScrollHandle,
}

/// The OS pointer in physical screen pixels.
fn cursor_position() -> Option<(i32, i32)> {
    let mut point = POINT::default();
    unsafe { GetCursorPos(&mut point) }.ok()?;
    Some((point.x, point.y))
}

impl Shelf {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let path = library::library_path();
        let state_path = state::state_path(&path);
        let mut state = state::load(&state_path);

        // Finish or undo any Epic uninstall that was interrupted last time.
        let mut toast = None;
        let mut all = match library::load(&path) {
            Ok(games) => games,
            Err(error) => {
                toast = Some((error, Instant::now()));
                Vec::new()
            }
        };
        let reconciled = uninstall::reconcile_pending_epic_uninstalls(&mut all, &mut state);
        if reconciled.library_changed {
            let _ = library::save(&path, &all);
        }
        if reconciled.state_changed {
            let _ = state::save(&state_path, &state);
        }

        let parents = uninstall::gog_dlc_parents();
        let hidden: HashSet<String> = parents.keys().cloned().collect();
        let mut dlc_counts: HashMap<String, usize> = HashMap::new();
        for parent in parents.values() {
            *dlc_counts.entry(parent.clone()).or_default() += 1;
        }
        let games: Vec<Game> = all
            .into_iter()
            .filter(|g| !hidden.contains(&g.id))
            .collect();

        let theme = Theme::from_key(&state.theme);
        let lang = Lang::from_key(
            state
                .extra
                .get("language")
                .and_then(|v| v.as_str())
                .unwrap_or("en"),
        );
        let scheme = Scheme::from_key(
            state
                .extra
                .get("controller_scheme")
                .and_then(|v| v.as_str())
                .unwrap_or("playstation"),
        );
        let audio_prefs = state
            .extra
            .get("audio")
            .map(AudioPrefs::from_json)
            .unwrap_or_default();
        let index = state
            .last_id
            .as_deref()
            .and_then(|id| games.iter().position(|g| g.id == id))
            .unwrap_or(0);
        let focus = cx.focus_handle();
        window.focus(&focus, cx);

        // One poll loop drives gamepad input, toasts, audio upkeep and game-exit restore.
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(16))
                    .await;
                if this
                    .update_in(cx, |this, window, cx| this.tick(window, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();

        let downloads_paths = downloads::DownloadsPaths::from_library(&path).ok();
        let download_jobs = downloads_paths
            .as_ref()
            .map(|paths| downloads::load_view(&paths.downloads_path))
            .unwrap_or_default();
        let sync = savesync::SyncState::load(&path);
        let mut settings = settings::Settings::default();
        settings.device_draft = sync.config.device_name.clone();
        let mut this = Self {
            games,
            index,
            screen: Screen::Shelf,
            toast,
            running: None,
            pad: Gamepad::default(),
            focus,
            path,
            state_path,
            state,
            theme,
            lang,
            scheme,
            settings,
            hidden,
            dlc_counts,
            sync,
            mode: discovery::Mode::Local,
            discovery: discovery::Discovery::default(),
            covers: HashMap::new(),
            backdrops: HashMap::new(),
            backdrop_pending: HashMap::new(),
            scanning: false,
            art_queue: VecDeque::new(),
            art_busy: false,
            art_failed: false,
            audio: Audio::new(),
            audio_prefs,
            controllers: Vec::new(),
            anim_epoch: 0,
            anim_dir: 0.0,
            motion: true,
            last_move: Instant::now(),
            moved_once: false,
            last_audio_tick: Instant::now(),
            was_active: true,
            remember_at: None,
            hands_off: false,
            pointer: PointerMode::default(),
            download_jobs,
            download_focus: 0,
            download_action: -1,
            repick: None,
            download_scroll: downloads::new_scroll(),
        };
        this.refresh_motion();
        this.load_covers();
        this.sync_awake();
        this.audio.sync_bgm(this.theme.key(), &this.audio_prefs);

        tray::spawn_home_watch();
        if let Ok(RawWindowHandle::Win32(handle)) = window.window_handle().map(|h| h.as_raw()) {
            let hwnd = handle.hwnd.get();
            tray::remember_window(hwnd);
            padmouse::start(hwnd, this.flag("pad_mouse"), this.lang.key() == "vi");
        }

        // Steam games still missing a cover get one from the Steam CDN (no key needed).
        let missing: Vec<String> = this
            .games
            .iter()
            .filter(|g| g.artwork().is_none() && art::steam_app_id(&g.exe).is_some())
            .map(|g| g.id.clone())
            .collect();
        this.queue_art(missing, cx);

        // Launcher autoscan first, then the custom-games review, like before.
        this.start_scan(false, true, cx);
        // Retry any save push that failed last time.
        this.sync_retry_pending(cx);
        // Downloads: poll aria2 in the background and stop the sidecar on quit.
        if let Some(paths) = downloads_paths {
            downloads::start_polling(cx, paths);
        }
        cx.on_app_quit(|_this, _cx| async {
            downloads::shutdown_daemon();
        })
        .detach();
        this
    }

    pub fn slots(&self) -> usize {
        self.games.len() + 1
    }

    pub fn t(&self, key: &str) -> String {
        i18n::t(self.lang, key)
    }

    pub fn tf(&self, key: &str, args: &[(&str, String)]) -> String {
        i18n::tf(self.lang, key, args)
    }

    pub fn say(&mut self, message: impl Into<String>) {
        let message = i18n::localized_error(self.lang, &message.into());
        self.toast = Some((message, Instant::now()));
    }

    pub fn refresh_motion(&mut self) {
        self.motion = self.always_animate() || platform::system_animations_enabled();
    }

    pub fn flag(&self, key: &str) -> bool {
        self.state
            .extra
            .get(key)
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
    }

    pub fn set_flag(&mut self, key: &str, value: bool) {
        self.state
            .extra
            .insert(key.into(), serde_json::Value::Bool(value));
        self.save_state();
    }

    /// A string array stored in `state.json`; missing or malformed reads as empty.
    pub fn string_list(&self, key: &str) -> Vec<String> {
        self.state
            .extra
            .get(key)
            .and_then(|v| v.as_array())
            .map(|items| {
                items
                    .iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn set_string_list(&mut self, key: &str, values: &[String]) {
        self.state.extra.insert(
            key.into(),
            serde_json::Value::Array(
                values
                    .iter()
                    .map(|v| serde_json::Value::String(v.clone()))
                    .collect(),
            ),
        );
        self.save_state();
    }

    pub fn always_animate(&self) -> bool {
        self.flag("always_animate")
    }

    pub fn hide_labels(&self) -> bool {
        self.flag("hide_cover_labels")
    }

    pub fn keep_awake(&self) -> bool {
        self.flag("keep_display_awake")
    }

    /// Keeps the display on only while the shelf is up and the preference is on.
    pub fn sync_awake(&self) {
        let visible = self.was_active && self.running.is_none();
        platform::keep_display_awake(self.keep_awake() && visible);
    }

    pub fn save_state(&mut self) {
        self.state
            .extra
            .insert("audio".into(), self.audio_prefs.to_json());
        if let Err(error) = state::save(&self.state_path, &self.state) {
            self.say(error);
        }
    }

    pub fn selected(&self) -> Option<&Game> {
        self.games.get(self.index)
    }

    pub fn is_ready_selected(&self) -> bool {
        self.selected().is_some_and(|g| g.ready())
    }

    fn tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((_, at)) = &self.toast
            && at.elapsed() > TOAST_FOR
        {
            self.toast = None;
            cx.notify();
        }

        if let Some(running) = &self.running {
            if running.exited.load(Ordering::SeqCst) {
                let was_fullscreen = running.was_fullscreen;
                let finished = running.game.clone();
                self.running = None;
                self.pad.reset();
                window.activate_window();
                if was_fullscreen && !window.is_fullscreen() {
                    window.toggle_fullscreen();
                }
                padmouse::set_game_running(false);
                self.sync_awake();
                self.audio.resume(self.theme.key(), &self.audio_prefs);
                // Push this session's saves now that the game has closed.
                self.sync_after_exit(finished, cx);
                cx.notify();
            }
            self.pointer.reset();
            self.hands_off = false;
            return; // the game owns the controller while it runs
        }

        // "Quit" from the tray menu ends the app here, on the UI thread.
        if tray::take_quit() {
            tray::quit(cx);
            return;
        }

        // Remember the selection once it has been still for 350 ms.
        if self
            .remember_at
            .is_some_and(|at| at.elapsed() >= Duration::from_millis(350))
        {
            self.remember_at = None;
            if let Some(id) = self.selected().map(|g| g.id.clone())
                && self.state.last_id.as_deref() != Some(id.as_str())
            {
                self.state.last_id = Some(id);
                self.save_state();
            }
        }

        self.ensure_backdrop(cx);

        let active = window.is_window_active();
        if active != self.was_active {
            self.was_active = active;
            self.sync_awake();
            if active {
                self.audio.resume(self.theme.key(), &self.audio_prefs);
                self.sync_retry_pending(cx);
            } else {
                self.audio.pause();
            }
        }
        if !active {
            self.pad.reset();
            self.pointer.reset();
            self.hands_off = false;
            return; // don't steer the shelf from behind another window
        }

        if self.last_audio_tick.elapsed() >= Duration::from_secs(1) {
            self.last_audio_tick = Instant::now();
            self.audio.tick(self.theme.key(), &self.audio_prefs);
        }

        let was_connected = self.pad.connected;
        // Downloads steps once per press, so movement doesn't repeat there.
        self.pad.repeat_movement = !matches!(self.screen, Screen::Downloads);
        let events = self.pad.poll();
        if was_connected != self.pad.connected {
            cx.notify();
            // The controller dialog closes itself if the last pad disappears.
            if !self.pad.connected && matches!(self.screen, Screen::Controller) {
                self.screen = Screen::Shelf;
            }
        }
        let hands_off =
            std::mem::take(&mut self.hands_off) || self.pad.touched || !events.is_empty();
        if self.pointer.observe(hands_off, cursor_position()) {
            // Re-applied every tick: opening a dialog under a still pointer makes
            // GPUI set the arrow again, which is exactly the stranded-pointer case.
            unsafe { SetCursor(None) };
        }
        for event in events {
            self.handle_pad(event, window, cx);
        }
    }

    fn handle_pad(&mut self, pad: Pad, window: &mut Window, cx: &mut Context<Self>) {
        let in_settings = matches!(self.screen, Screen::Settings);
        let in_downloads = matches!(self.screen, Screen::Downloads);
        let in_picker = matches!(self.screen, Screen::Cover(_));
        let in_discovery_shelf =
            self.mode == discovery::Mode::Discovery && matches!(self.screen, Screen::Shelf);
        let cmd = match pad {
            Pad::Left => Cmd::Left,
            Pad::Right => Cmd::Right,
            Pad::Up => Cmd::Up,
            Pad::Down => Cmd::Down,
            Pad::Confirm => Cmd::Confirm,
            Pad::Back => Cmd::Back,
            Pad::Start => Cmd::Settings,
            Pad::Select => Cmd::Menu,
            Pad::StickPress => Cmd::SaveSync,
            Pad::Cover if in_picker => Cmd::Back,
            Pad::Cover if in_discovery_shelf => Cmd::Genres,
            Pad::Cover => Cmd::Cover,
            Pad::Info if in_picker => Cmd::Remove,
            Pad::Info => Cmd::Info,
            Pad::Next if in_picker => Cmd::Search,
            // Tabs in Settings and the browser; Local / Discovery on the shelf.
            Pad::Prev => Cmd::TabPrev,
            Pad::Next => Cmd::TabNext,
            Pad::MuteHold => {
                if !in_settings && !in_downloads {
                    self.toggle_bgm(cx);
                }
                return;
            }
        };
        self.command(cmd, window, cx);
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.hands_off = true;
        let key = event.keystroke.key.as_str();
        // Hold-to-repeat for movement: 380 ms first delay, then 160 ms.
        let movement = matches!(key, "left" | "right" | "up" | "down");
        // Downloads steps once per press: no hold-to-repeat.
        if movement && event.is_held && matches!(self.screen, Screen::Downloads) {
            return;
        }
        if movement && event.is_held {
            let wait = if self.moved_once {
                REPEAT
            } else {
                REPEAT_FIRST
            };
            if self.last_move.elapsed() < wait {
                return;
            }
            self.moved_once = true;
        } else if movement {
            self.moved_once = false;
        }
        if movement {
            self.last_move = Instant::now();
        }
        if self.running.is_some() {
            return;
        }

        let ctrl = event.keystroke.modifiers.control || event.keystroke.modifiers.platform;
        let searching = matches!(&self.screen, Screen::Cover(p) if p.search.is_some());
        let in_picker = matches!(self.screen, Screen::Cover(_));
        let in_browse = matches!(self.screen, Screen::Browse(_));
        let typing = searching || self.settings.is_typing(&self.screen);
        if typing {
            if ctrl && key == "v" {
                self.command(Cmd::Paste, window, cx);
                return;
            }
            if key == "backspace" {
                self.command(Cmd::Backspace, window, cx);
                return;
            }
            if !ctrl
                && !event.keystroke.modifiers.alt
                && let Some(text) = event
                    .keystroke
                    .key_char
                    .as_ref()
                    .filter(|t| !t.is_empty() && t.chars().all(|c| !c.is_control()))
            {
                self.command(Cmd::Text(text.clone()), window, cx);
                return;
            }
        }

        let cmd = match key {
            "left" => Cmd::Left,
            "right" => Cmd::Right,
            "up" => Cmd::Up,
            "down" => Cmd::Down,
            "d" if !event.is_held && ctrl && event.keystroke.modifiers.shift => Cmd::ToggleMode,
            "d" if !event.is_held && !ctrl => Cmd::Download,
            "enter" if !event.is_held && searching => Cmd::Search,
            "enter" if !event.is_held => Cmd::Confirm,
            "space" if !event.is_held => Cmd::Space,
            "escape" if !event.is_held => Cmd::Back,
            "backspace" if !event.is_held && !searching => Cmd::Back,
            "s" | "/" if !event.is_held && in_picker => Cmd::Search,
            "p" if !event.is_held && in_browse => Cmd::Info,
            "," if !event.is_held => Cmd::Settings,
            "g" if !event.is_held
                && self.mode == discovery::Mode::Discovery
                && matches!(self.screen, Screen::Shelf) =>
            {
                Cmd::Genres
            }
            "`" if !event.is_held => Cmd::Menu,
            "c" if !event.is_held => Cmd::Cover,
            "s" if !event.is_held => Cmd::SaveSync,
            "u" | "delete" if !event.is_held => Cmd::Remove,
            "i" if !event.is_held && self.pad.connected => Cmd::Info,
            "m" if !event.is_held && audio::should_toggle_bgm(key, false) => Cmd::Mute,
            "pageup" if !event.is_held => Cmd::TabPrev,
            "pagedown" if !event.is_held => Cmd::TabNext,
            "f11" if !event.is_held => Cmd::Fullscreen,
            _ => return,
        };
        self.command(cmd, window, cx);
    }

    /// Routes a command to whichever screen is showing.
    pub fn command(&mut self, cmd: Cmd, window: &mut Window, cx: &mut Context<Self>) {
        if cmd == Cmd::Fullscreen {
            window.toggle_fullscreen();
            return;
        }
        if cmd == Cmd::Mute && !matches!(self.screen, Screen::Settings) {
            self.toggle_bgm(cx);
            return;
        }
        if cmd == Cmd::Download {
            self.toggle_downloads(cx);
            return;
        }
        match self.screen {
            Screen::Shelf => self.shelf_cmd(cmd, window, cx),
            Screen::Settings => self.settings_cmd(cmd, window, cx),
            Screen::Exit(_) => self.exit_cmd(cmd, window, cx),
            Screen::Controller => {
                if matches!(cmd, Cmd::Confirm | Cmd::Back | Cmd::Info) {
                    self.set_screen(Screen::Shelf, cx);
                }
            }
            Screen::Reorder(_) => self.reorder_cmd(cmd, cx),
            Screen::Cover(_) => self.cover_cmd(cmd, cx),
            Screen::Manage(_) => self.manage_cmd(cmd, cx),
            Screen::Custom(_) => self.custom_cmd(cmd, cx),
            Screen::Ignored(_) => self.ignored_cmd(cmd, cx),
            Screen::Sync(_) => self.sync_cmd(cmd, cx),
            Screen::Browse(_) => self.browse_cmd(cmd, cx),
            Screen::DiscoveryOpen(choice) => self.discovery_open_cmd(cmd, choice, cx),
            Screen::Downloads => self.downloads_cmd(cmd, window, cx),
            Screen::GameMenu(choice) => self.game_menu_cmd(cmd, choice, window, cx),
        }
    }

    pub fn set_screen(&mut self, screen: Screen, cx: &mut Context<Self>) {
        self.screen = screen;
        cx.notify();
    }

    pub fn toggle_bgm(&mut self, cx: &mut Context<Self>) {
        self.audio_prefs.bgm_enabled = !self.audio_prefs.bgm_enabled;
        self.audio.sync_bgm(self.theme.key(), &self.audio_prefs);
        self.save_state();
        let key = if self.audio_prefs.bgm_enabled {
            "bgmEnabledToast"
        } else {
            "bgmMutedToast"
        };
        let message = self.t(key);
        self.say(message);
        cx.notify();
    }

    fn shelf_cmd(&mut self, cmd: Cmd, window: &mut Window, cx: &mut Context<Self>) {
        if cmd == Cmd::ToggleMode {
            self.toggle_mode(cx);
            return;
        }
        // LB / RB (PageUp / PageDown) pick the shelf: Local on the left,
        // Discovery on the right; pressing toward the current one does nothing.
        match (cmd.clone(), self.mode) {
            (Cmd::TabPrev, discovery::Mode::Discovery) | (Cmd::TabNext, discovery::Mode::Local) => {
                self.toggle_mode(cx);
                return;
            }
            (Cmd::TabPrev | Cmd::TabNext, _) => return,
            _ => {}
        }
        if self.mode == discovery::Mode::Discovery {
            if self.discovery.setup {
                self.setup_cmd(cmd, cx);
                return;
            }
            // Browse-only: no launch, link, cover, rearrange, uninstall or save sync.
            // Confirm opens the browser-links menu for the focused game.
            match cmd {
                Cmd::Genres => self.open_genres(cx),
                Cmd::Confirm | Cmd::Menu => {
                    if self.discovery.selected().is_some() {
                        self.set_screen(Screen::DiscoveryOpen(0), cx);
                    }
                }
                Cmd::Left => self.discovery_step(-1, cx),
                Cmd::Right => self.discovery_step(1, cx),
                Cmd::Settings => self.open_settings(cx),
                Cmd::Info if self.pad.connected => self.open_controller(cx),
                Cmd::Back => self.set_screen(Screen::Exit(ExitChoice::Cancel), cx),
                _ => {}
            }
            return;
        }
        match cmd {
            Cmd::Left => self.step(-1, cx),
            Cmd::Right => self.step(1, cx),
            Cmd::Confirm => self.activate(window, cx),
            Cmd::Up => self.start_reorder(cx),
            Cmd::Settings => self.open_settings(cx),
            Cmd::Cover => self.open_cover(cx),
            Cmd::SaveSync => self.open_sync(cx),
            Cmd::Menu => self.open_game_menu(cx),
            Cmd::Info if self.pad.connected => self.open_controller(cx),
            Cmd::Back => self.set_screen(Screen::Exit(ExitChoice::Cancel), cx),
            _ => {}
        }
    }

    /// The Discovery open menu (A / Enter on the shelf): choose where the
    /// focused game opens in the browser. Up/Down move the choice (wrapping),
    /// Confirm opens it, and Back dismisses the menu without opening anything.
    fn discovery_open_cmd(&mut self, cmd: Cmd, choice: usize, cx: &mut Context<Self>) {
        let Some(targets) = self.discovery.selected().map(discovery::open_targets) else {
            self.set_screen(Screen::Shelf, cx);
            return;
        };
        if targets.is_empty() {
            self.set_screen(Screen::Shelf, cx);
            return;
        }
        let choice = choice.min(targets.len() - 1);
        match cmd {
            Cmd::Up | Cmd::Down => {
                let delta = if matches!(cmd, Cmd::Down) { 1 } else { -1 };
                let next = (choice as isize + delta).rem_euclid(targets.len() as isize) as usize;
                if next != choice {
                    self.audio.play_switch(self.theme.key(), &self.audio_prefs);
                }
                self.set_screen(Screen::DiscoveryOpen(next), cx);
            }
            Cmd::Confirm | Cmd::Space => {
                if let Some(target) = targets.get(choice).copied() {
                    self.set_screen(Screen::Shelf, cx);
                    self.open_link(target, cx);
                }
            }
            Cmd::Back => self.set_screen(Screen::Shelf, cx),
            _ => {}
        }
    }

    fn exit_cmd(&mut self, cmd: Cmd, window: &mut Window, cx: &mut Context<Self>) {
        let Screen::Exit(choice) = self.screen else {
            return;
        };
        match cmd {
            Cmd::Left => self.set_screen(Screen::Exit(choice.step(-1)), cx),
            Cmd::Right => self.set_screen(Screen::Exit(choice.step(1)), cx),
            Cmd::Confirm => self.confirm_exit(choice, window, cx),
            Cmd::Back => self.set_screen(Screen::Shelf, cx),
            _ => {}
        }
    }

    /// Acts on an exit choice: keep going, hide to the tray, or quit.
    pub fn confirm_exit(
        &mut self,
        choice: ExitChoice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match choice {
            ExitChoice::Cancel => self.set_screen(Screen::Shelf, cx),
            ExitChoice::Tray => self.minimize_to_tray(window, cx),
            ExitChoice::Quit => tray::quit(cx),
        }
    }

    /// Hides the window to the notification area. Home or the tray icon brings it back.
    pub fn minimize_to_tray(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let hwnd = match window.window_handle().map(|handle| handle.as_raw()) {
            Ok(RawWindowHandle::Win32(handle)) => handle.hwnd.get(),
            // No native handle to hide: a plain minimize still gets the window out of the way.
            _ => {
                window.minimize_window();
                self.set_screen(Screen::Shelf, cx);
                return;
            }
        };
        let labels = tray::Labels {
            open: self.t("trayOpen"),
            quit: self.t("trayQuit"),
            tip: "G-Spot".into(),
        };
        self.set_screen(Screen::Shelf, cx);
        if !tray::hide(hwnd, labels) {
            window.minimize_window();
        }
    }

    pub fn open_controller(&mut self, cx: &mut Context<Self>) {
        if !matches!(
            self.screen,
            Screen::Shelf | Screen::Settings | Screen::Downloads
        ) || !self.pad.connected
        {
            return;
        }
        self.controllers = controller::connected();
        self.set_screen(Screen::Controller, cx);
    }

    /// Left/right wrap through the games and the Add card.
    pub fn step(&mut self, delta: isize, cx: &mut Context<Self>) {
        let n = self.slots() as isize;
        if n <= 1 {
            return;
        }
        self.select(
            (self.index as isize + delta).rem_euclid(n) as usize,
            delta,
            cx,
        );
    }

    pub fn select(&mut self, target: usize, dir: isize, cx: &mut Context<Self>) {
        if target == self.index {
            return;
        }
        self.index = target;
        self.remember_at = Some(Instant::now());
        self.anim_epoch += 1;
        self.anim_dir = dir.signum() as f32;
        self.audio.play_switch(self.theme.key(), &self.audio_prefs);
        cx.notify();
    }

    pub fn activate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.index == self.games.len() {
            self.pick_program(None, window, cx);
        } else if self.is_ready_selected() {
            self.launch(window, cx);
        } else {
            // Unlinked or missing program: attach one to this game.
            self.pick_program(Some(self.index), window, cx);
        }
    }

    fn launch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(game) = self.games.get(self.index).cloned() else {
            return;
        };
        if self.sync.launching {
            return;
        }
        if !savesync::automatic_enabled(&self.path, &game) {
            self.start_game(game, window, cx);
            return;
        }
        // Pull the other PC's saves first, off the UI thread. A failure or a
        // pending decision never blocks the launch.
        self.sync.launching = true;
        let message = self.t("saveSyncSyncing");
        self.say(message);
        cx.notify();
        let path = self.path.clone();
        let synced = game.clone();
        let task = cx
            .background_executor()
            .spawn(async move { savesync::before_launch(&path, &synced) });
        cx.spawn_in(window, async move |this, cx| {
            let outcome = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.sync.launching = false;
                if let Some(outcome) = outcome {
                    this.sync_report(&game, outcome, false, cx);
                }
                this.start_game(game, window, cx);
            });
        })
        .detach();
    }

    fn start_game(&mut self, game: Game, window: &mut Window, cx: &mut Context<Self>) {
        match launch::start(&game.exe) {
            Ok(exited) => {
                self.state.last_id = Some(game.id.clone());
                self.save_state();
                let was_fullscreen = window.is_fullscreen();
                window.minimize_window();
                self.audio.pause();
                match exited {
                    Some(exited) => {
                        // A tracked game keeps the pad for itself.
                        padmouse::set_game_running(true);
                        self.running = Some(Running {
                            exited,
                            was_fullscreen,
                            game,
                        });
                    }
                    None => {
                        // Untracked launches (Steam URLs) stay minimized with nothing
                        // to wait on, so there is no exit to push saves after.
                        self.running = None;
                        self.sync_untracked(&game, cx);
                    }
                }
                self.sync_awake();
            }
            Err(error) => {
                savesync::clear_running(&game.id);
                self.say(error);
            }
        }
        cx.notify();
    }

    /// In-app picker (a gamepad can't drive the system dialog). `target == None`
    /// adds a new shelf entry; `Some(i)` links the chosen program to an existing game.
    fn pick_program(&mut self, target: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        let _ = window;
        let title = self.t("pickProgram");
        self.open_browser(
            gspot_browse::Mode::File,
            vec!["exe".into(), "lnk".into()],
            title,
            Box::new(move |this, path, cx| {
                let path = PathBuf::from(path);
                match target {
                    Some(i) => this.link(i, path, cx),
                    None => this.register(path, cx),
                }
            }),
            cx,
        );
    }

    fn register(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if !library::has_program_extension(&path) {
            let message = self.t("pickProgram");
            self.say(message);
            cx.notify();
            return;
        }
        let exe = path.to_string_lossy().to_string();
        // Re-picking a program that is already on the shelf just focuses it.
        if let Some(found) = self
            .games
            .iter()
            .position(|g| g.exe.eq_ignore_ascii_case(&exe))
        {
            self.index = found;
            cx.notify();
            return;
        }
        let game = Game {
            id: library::new_id(&self.games),
            title: library::title_from_path(&path),
            developer: String::new(),
            blurb: String::new(),
            exe,
            accent: library::ACCENTS[self.games.len() % library::ACCENTS.len()].into(),
            extra: Default::default(),
        };
        let id = game.id.clone();
        let mut next = self.games.clone();
        next.push(game);
        match self.persist(&next) {
            Ok(()) => {
                self.games = next;
                self.index = self.games.len() - 1;
                self.queue_art(vec![id], cx);
            }
            Err(error) => self.say(error),
        }
        cx.notify();
    }

    fn link(&mut self, target: usize, path: PathBuf, cx: &mut Context<Self>) {
        if !library::has_program_extension(&path) {
            let message = self.t("pickProgram");
            self.say(message);
        } else if target < self.games.len() {
            let mut next = self.games.clone();
            next[target].exe = path.to_string_lossy().to_string();
            match self.persist(&next) {
                Ok(()) => self.games = next,
                Err(error) => self.say(error),
            }
        }
        cx.notify();
    }

    /// Whole-library save, like the Tauri build. Hidden DLC entries on disk are
    /// kept by re-reading the file and merging them back in.
    pub fn persist(&self, visible: &[Game]) -> Result<(), String> {
        let mut all: Vec<Game> = library::load(&self.path)
            .unwrap_or_default()
            .into_iter()
            .filter(|g| self.hidden.contains(&g.id))
            .collect();
        all.extend(visible.iter().cloned());
        let mut check = all.clone();
        library::validate(&mut check)?;
        library::save(&self.path, &check)
    }
}

/// Source marks (Steam, Epic, GOG, executable) embedded in the binary.
struct Assets;

impl gpui::AssetSource for Assets {
    fn load(&self, path: &str) -> gpui::Result<Option<std::borrow::Cow<'static, [u8]>>> {
        let bytes: &'static [u8] = match path {
            "source-icons/steam.svg" => include_bytes!("../../src/assets/source-icons/steam.svg"),
            "source-icons/epic-games.svg" => {
                include_bytes!("../../src/assets/source-icons/epic-games.svg")
            }
            "source-icons/gog.svg" => include_bytes!("../../src/assets/source-icons/gog.svg"),
            "source-icons/executable.svg" => {
                include_bytes!("../../src/assets/source-icons/executable.svg")
            }
            _ => return Ok(None),
        };
        Ok(Some(std::borrow::Cow::Borrowed(bytes)))
    }

    fn list(&self, _path: &str) -> gpui::Result<Vec<gpui::SharedString>> {
        Ok(Vec::new())
    }
}

#[cfg(test)]
mod tests {
    use super::{ExitChoice, pointer_selection};

    #[test]
    fn pointer_selection_clicking_selected_card_is_a_noop() {
        assert_eq!(pointer_selection(2, 2), None);
    }

    #[test]
    fn pointer_selection_clicking_another_card_selects_it() {
        assert_eq!(pointer_selection(2, 5), Some(5));
    }

    #[test]
    fn exit_choices_step_without_wrapping() {
        assert_eq!(ExitChoice::Cancel.step(-1), ExitChoice::Cancel);
        assert_eq!(ExitChoice::Cancel.step(1), ExitChoice::Tray);
        assert_eq!(ExitChoice::Tray.step(1), ExitChoice::Quit);
        assert_eq!(ExitChoice::Quit.step(1), ExitChoice::Quit);
        assert_eq!(ExitChoice::Quit.step(-1), ExitChoice::Tray);
    }
}

fn main() {
    gpui_platform::application()
        .with_assets(Assets)
        .run(|cx: &mut App| {
            let bounds = Bounds::centered(None, size(px(1920.0), px(1080.0)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Fullscreen(bounds)),
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some("G-Spot".into()),
                    ..Default::default()
                }),
                ..Default::default()
            };
            cx.open_window(options, |window, cx| cx.new(|cx| Shelf::new(window, cx)))
                .expect("open the G-Spot window");
            cx.activate(true);
        });
}
