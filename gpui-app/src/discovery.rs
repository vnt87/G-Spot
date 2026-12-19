//! Discovery mode state and behaviour: the bundled catalog matched against this
//! PC, the focused card, and lazily loaded covers. Nothing here touches the
//! library: catalog games are browse-only and never become shelf entries.
//!
//! Hardware detection and cover downloads run on the background executor and
//! report back to the main thread, like the other blocking work in this app.

use crate::{Shelf, art, scan};
use gpui::{Context, Image, ImageFormat};
use gspot_discovery::{
    Owned, Snapshot, Status, bundled_catalog, gog_ids_from_library_ids, installed_steam_app_ids,
    snapshot,
};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::Arc,
};

/// `state.json` keys, shared with the Tauri edition.
const SETUP_DONE_KEY: &str = "discovery_setup_done";
const GENRES_KEY: &str = "discovery_genres";
/// Absent means on; see `controller_only_from`.
const CONTROLLER_KEY: &str = "discovery_controller_only";

/// Which shelf is showing. Startup is always `Local`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Local,
    Discovery,
}

impl Mode {
    pub fn other(self) -> Mode {
        match self {
            Mode::Local => Mode::Discovery,
            Mode::Discovery => Mode::Local,
        }
    }
}

/// Wraps `index` by `delta` over `count` cards. An empty shelf stays at 0.
pub fn wrap_index(index: usize, delta: isize, count: usize) -> usize {
    if count == 0 {
        return 0;
    }
    (index as isize + delta).rem_euclid(count as isize) as usize
}

/// The card that still needs a cover, nearest to `focus` first (wrapping).
pub fn next_cover_index(ids: &[&str], focus: usize, has: impl Fn(&str) -> bool) -> Option<usize> {
    let count = ids.len();
    (0..count).filter(|i| !has(ids[*i])).min_by_key(|i| {
        let direct = i.abs_diff(focus);
        direct.min(count - direct)
    })
}

/// Genre chips per row on the setup screen.
pub const SETUP_COLS: usize = 8;

/// Reads `discovery_controller_only`: an absent or malformed value means on.
pub fn controller_only_from(value: Option<&serde_json::Value>) -> bool {
    value.and_then(|v| v.as_bool()).unwrap_or(true)
}

/// Moves the setup focus. Index 0 is the controller toggle, `1..=chips` are
/// the genre chips (row-major, `cols` per row, chip `i` at `i + 1`), and index
/// `chips + 1` is the confirm button. Movement clamps, so holding a direction
/// never wraps around.
pub fn setup_move(focus: usize, chips: usize, cols: usize, dx: isize, dy: isize) -> usize {
    let confirm = chips + 1;
    let focus = focus.min(confirm);
    if chips == 0 {
        // Only the toggle and the confirm button.
        return if dx > 0 || dy > 0 {
            confirm
        } else if dx < 0 || dy < 0 {
            0
        } else {
            focus
        };
    }
    if focus == 0 {
        return if dx > 0 || dy > 0 { 1 } else { 0 };
    }
    if focus == confirm {
        return if dy < 0 { chips } else { confirm };
    }
    if dx != 0 {
        return (focus as isize + dx).clamp(0, confirm as isize) as usize;
    }
    let chip = focus - 1;
    if dy < 0 {
        return if chip >= cols { focus - cols } else { 0 };
    }
    if dy > 0 {
        let next = chip + cols;
        if next < chips {
            return next + 1;
        }
        let last_row = (chips - 1) / cols;
        return if chip / cols == last_row {
            confirm
        } else {
            chips
        };
    }
    focus
}

/// Adds `genre` to `selected`, or removes it when already there (case-insensitive).
pub fn toggle_genre(selected: &mut Vec<String>, genre: &str) {
    match selected.iter().position(|g| g.eq_ignore_ascii_case(genre)) {
        Some(at) => {
            selected.remove(at);
        }
        None => selected.push(genre.to_string()),
    }
}

/// How many `games` pass the filters: at least one of the `selected` genres
/// (an empty selection means every genre) and, when `controller_only`, controller
/// support.
pub fn count_matching(
    games: &[gspot_discovery::MatchedGame],
    selected: &[String],
    controller_only: bool,
) -> usize {
    games
        .iter()
        .filter(|game| !controller_only || game.controller)
        .filter(|game| {
            selected.is_empty()
                || game
                    .genres
                    .iter()
                    .any(|g| selected.iter().any(|s| s.eq_ignore_ascii_case(g)))
        })
        .count()
}

pub struct Discovery {
    /// Unfiltered match of the catalog against this PC.
    pub snapshot: Option<Snapshot>,
    /// `snapshot` with the saved filters applied; what the shelf shows.
    filtered: Option<Snapshot>,
    /// Saved genre filter; empty means every genre.
    pub genres: Vec<String>,
    /// Saved controller filter (on unless the user turned it off).
    pub controller_only: bool,
    /// The setup screen is showing instead of the shelf.
    pub setup: bool,
    /// Genres ticked on the setup screen (not saved until confirmed).
    pub setup_selected: Vec<String>,
    /// Controller toggle on the setup screen (not saved until confirmed).
    pub setup_controller: bool,
    pub setup_focus: usize,
    /// Every catalog genre, most common first.
    pub chips: Vec<String>,
    pub loading: bool,
    pub failed: bool,
    /// Focused card.
    pub index: usize,
    /// Portrait covers by catalog id, and blurred copies for the backdrop.
    pub covers: HashMap<String, Arc<Image>>,
    pub backdrops: HashMap<String, Arc<Image>>,
    requested: HashSet<String>,
    cover_busy: bool,
    /// Bumped on every selection change; keys the card shuffle animation.
    pub anim_epoch: usize,
    pub anim_dir: f32,
}

impl Default for Discovery {
    fn default() -> Self {
        Discovery {
            snapshot: None,
            filtered: None,
            genres: Vec::new(),
            // The controller filter is on until the user turns it off.
            controller_only: true,
            setup: false,
            setup_selected: Vec::new(),
            setup_controller: true,
            setup_focus: 0,
            chips: Vec::new(),
            loading: false,
            failed: false,
            index: 0,
            covers: HashMap::new(),
            backdrops: HashMap::new(),
            requested: HashSet::new(),
            cover_busy: false,
            anim_epoch: 0,
            anim_dir: 0.0,
        }
    }
}

impl Discovery {
    /// Stores a fresh snapshot and applies the saved filters to it.
    pub fn set_snapshot(&mut self, snapshot: Snapshot) {
        self.snapshot = Some(snapshot);
        self.refilter();
    }

    /// Replaces the saved genre filter.
    pub fn set_genres(&mut self, genres: Vec<String>) {
        self.genres = genres;
        self.refilter();
    }

    /// Replaces both saved filters at once.
    pub fn set_filters(&mut self, genres: Vec<String>, controller_only: bool) {
        self.genres = genres;
        self.controller_only = controller_only;
        self.refilter();
    }

    fn refilter(&mut self) {
        self.filtered = self.snapshot.clone().map(|snapshot| {
            snapshot
                .filter_genres(&self.genres)
                .filter_controller(self.controller_only)
        });
    }

    /// The genre-filtered snapshot the shelf and its empty states describe.
    pub fn view(&self) -> Option<&Snapshot> {
        self.filtered.as_ref()
    }

    /// Games to browse: they fit this PC and the genre filter. Empty unless the
    /// snapshot is `Ready`, and while the setup screen covers the shelf.
    pub fn games(&self) -> &[gspot_discovery::MatchedGame] {
        match &self.filtered {
            Some(snapshot) if snapshot.status == Status::Ready && !self.setup => &snapshot.games,
            _ => &[],
        }
    }

    /// Opens the setup screen with `selected` ticked and the saved controller choice.
    pub fn open_setup(&mut self, selected: Vec<String>, controller_only: bool) {
        self.setup = true;
        self.setup_selected = selected;
        self.setup_controller = controller_only;
        self.setup_focus = 0;
        self.chips = gspot_discovery::catalog_genres(bundled_catalog());
    }

    /// Whether the chips and confirm button are usable (the PC was classified).
    pub fn setup_ready(&self) -> bool {
        self.snapshot
            .as_ref()
            .is_some_and(|s| s.status == Status::Ready)
    }

    pub fn selected(&self) -> Option<&gspot_discovery::MatchedGame> {
        self.games().get(self.index)
    }
}

const HTTPS_PREFIX: &str = "https://";

/// One entry of the open menu: a browser link, or the in-app download.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuTarget {
    Browser(gspot_discovery::OpenTarget),
    Download,
}

/// The targets the open menu offers for `game`: its store page when the
/// catalog has one, the Appnetica search, then the in-app Download when the
/// catalog has a repack magnet, otherwise the FitGirl search. Never empty.
pub fn open_targets(game: &gspot_discovery::MatchedGame) -> Vec<MenuTarget> {
    use gspot_discovery::OpenTarget;
    let mut targets = Vec::with_capacity(3);
    if game.has_store_page {
        targets.push(MenuTarget::Browser(OpenTarget::Store));
    }
    targets.push(MenuTarget::Browser(OpenTarget::Appnetica));
    targets.push(if game.has_magnet {
        MenuTarget::Download
    } else {
        MenuTarget::Browser(OpenTarget::FitGirl)
    });
    targets
}

/// The URL to open a catalog game in `target`: looked up only in the bundled
/// catalog and accepted only over https.
pub fn open_target_url(id: &str, target: gspot_discovery::OpenTarget) -> Result<String, String> {
    checked_open_url(
        gspot_discovery::open_url_for(bundled_catalog(), id, target),
        target,
    )
}

fn checked_open_url(
    url: Option<String>,
    target: gspot_discovery::OpenTarget,
) -> Result<String, String> {
    match url {
        Some(url) if url.starts_with(HTTPS_PREFIX) => Ok(url),
        Some(_) => Err(match target {
            gspot_discovery::OpenTarget::Store => "That store page is not on GOG.".to_string(),
            _ => "That link is not an allowed address.".to_string(),
        }),
        None => Err(match target {
            gspot_discovery::OpenTarget::Store => "This game has no store page.".to_string(),
            _ => "This game has no name to search for.".to_string(),
        }),
    }
}

#[cfg(windows)]
pub(crate) fn open_in_browser(url: &str) -> Result<(), String> {
    use windows::{
        Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
        core::{HSTRING, w},
    };
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(url),
            None,
            None,
            SW_SHOWNORMAL,
        )
    };
    if result.0 as usize > 32 {
        Ok(())
    } else {
        Err("Could not open the browser.".to_string())
    }
}

#[cfg(not(windows))]
fn open_in_browser(_url: &str) -> Result<(), String> {
    Err("Opening browser links is only supported on Windows.".to_string())
}

impl Shelf {
    pub fn discovery_cover_dir(&self) -> PathBuf {
        self.path.with_file_name("discovery").join("artwork")
    }

    /// Switches between Local and Discovery. Only from the plain shelf: dialogs,
    /// settings, rearranging and a running game all block it.
    pub fn toggle_mode(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.screen, crate::Screen::Shelf) || self.running.is_some() {
            return;
        }
        self.mode = self.mode.other();
        self.audio.play_switch(self.theme.key(), &self.audio_prefs);
        if self.mode == Mode::Discovery {
            let genres = self.string_list(GENRES_KEY);
            let controller_only = self.saved_controller_only();
            self.discovery.set_filters(genres.clone(), controller_only);
            self.discovery.setup = false;
            if !self.flag(SETUP_DONE_KEY) {
                self.discovery.open_setup(genres, controller_only);
            }
            self.ensure_discovery(cx);
        } else {
            self.discovery.setup = false;
        }
        cx.notify();
    }

    /// The saved "only games with controller support" choice (on when absent).
    fn saved_controller_only(&self) -> bool {
        controller_only_from(self.state.extra.get(CONTROLLER_KEY))
    }

    /// Reopens the setup screen with the saved choices (footer "Genres").
    /// Nothing is saved until it is confirmed again.
    pub fn open_genres(&mut self, cx: &mut Context<Self>) {
        if self.mode != Mode::Discovery
            || !matches!(self.screen, crate::Screen::Shelf)
            || self.discovery.setup
        {
            return;
        }
        self.discovery.open_setup(
            self.discovery.genres.clone(),
            self.discovery.controller_only,
        );
        cx.notify();
    }

    /// Opens the focused game in `target` in the default browser: its GOG
    /// store page, or a search for its name on appnetica.com or
    /// fitgirl-repacks.site.
    pub fn open_link(&mut self, target: MenuTarget, cx: &mut Context<Self>) {
        if self.mode != Mode::Discovery
            || !matches!(self.screen, crate::Screen::Shelf)
            || self.discovery.setup
        {
            return;
        }
        let Some(game) = self.discovery.selected() else {
            return;
        };
        let target = match target {
            MenuTarget::Browser(target) => target,
            MenuTarget::Download => {
                // A game already in the queue just opens the screen; otherwise
                // queue it first (a refusal shows as a toast).
                let id = game.id.clone();
                if !self.download_jobs.iter().any(|job| job.game_id == id)
                    && let Err(message) = self.downloads_start(&id, cx)
                {
                    self.say(message);
                }
                self.open_downloads(cx);
                cx.notify();
                return;
            }
        };
        let result = open_target_url(&game.id, target).and_then(|url| open_in_browser(&url));
        if let Err(message) = result {
            self.say(message);
        }
        cx.notify();
    }

    /// Keyboard and pad input while the setup screen is showing.
    pub fn setup_cmd(&mut self, cmd: crate::Cmd, cx: &mut Context<Self>) {
        use crate::Cmd;
        let chips = self.discovery.chips.len();
        let (dx, dy) = match cmd {
            Cmd::Left => (-1, 0),
            Cmd::Right => (1, 0),
            Cmd::Up => (0, -1),
            Cmd::Down => (0, 1),
            Cmd::Confirm | Cmd::Space => {
                let focus = self.discovery.setup_focus;
                self.setup_activate(focus, cx);
                return;
            }
            Cmd::Back => {
                self.setup_back(cx);
                return;
            }
            Cmd::Settings => {
                self.open_settings(cx);
                return;
            }
            _ => return,
        };
        if !self.discovery.setup_ready() {
            return;
        }
        let next = setup_move(self.discovery.setup_focus, chips, SETUP_COLS, dx, dy);
        if next != self.discovery.setup_focus {
            self.discovery.setup_focus = next;
            self.audio.play_switch(self.theme.key(), &self.audio_prefs);
            cx.notify();
        }
    }

    /// Esc / B: a first-time setup goes back to Local without saving; a
    /// re-opened one returns to the shelf unchanged.
    pub fn setup_back(&mut self, cx: &mut Context<Self>) {
        if self.flag(SETUP_DONE_KEY) {
            self.discovery.setup = false;
            cx.notify();
        } else {
            self.discovery.setup = false;
            self.toggle_mode(cx);
        }
    }

    /// Toggles the controller option or a chip, confirms, or (when the PC could
    /// not be classified) goes back. Index 0 is the controller toggle, chip `i`
    /// is `i + 1`, and the confirm button is `chips + 1`.
    pub fn setup_activate(&mut self, index: usize, cx: &mut Context<Self>) {
        if !self.discovery.setup_ready() {
            // Nothing to choose: the only action is Back, unless still loading.
            if !self.discovery.loading {
                self.setup_back(cx);
            }
            return;
        }
        let confirm = self.discovery.chips.len() + 1;
        self.discovery.setup_focus = index.min(confirm);
        if index == 0 {
            self.discovery.setup_controller = !self.discovery.setup_controller;
            cx.notify();
            return;
        }
        match self.discovery.chips.get(index - 1).cloned() {
            Some(genre) => {
                toggle_genre(&mut self.discovery.setup_selected, &genre);
                cx.notify();
            }
            None => self.confirm_setup(cx),
        }
    }

    /// Saves the choices and shows the filtered shelf, first card focused.
    fn confirm_setup(&mut self, cx: &mut Context<Self>) {
        let genres = std::mem::take(&mut self.discovery.setup_selected);
        let controller_only = self.discovery.setup_controller;
        self.set_string_list(GENRES_KEY, &genres);
        self.set_flag(CONTROLLER_KEY, controller_only);
        self.set_flag(SETUP_DONE_KEY, true);
        self.discovery.set_filters(genres, controller_only);
        self.discovery.setup = false;
        self.discovery.index = 0;
        self.discovery.anim_epoch += 1;
        self.discovery.anim_dir = 0.0;
        self.audio.play_switch(self.theme.key(), &self.audio_prefs);
        self.queue_discovery_cover(cx);
        cx.notify();
    }

    /// Reads the hardware and matches the catalog the first time Discovery is
    /// shown, so Local mode never pays for it.
    ///
    /// Every entry re-checks what is installed, so a game installed meanwhile
    /// drops off; the previous shelf stays up until the answer arrives.
    pub fn ensure_discovery(&mut self, cx: &mut Context<Self>) {
        if self.discovery.snapshot.is_some() {
            self.queue_discovery_cover(cx);
        }
        if self.discovery.loading {
            return;
        }
        self.discovery.loading = true;
        self.discovery.failed = false;
        let focused = self.discovery.selected().map(|g| g.id.clone());
        let mut owned = Owned {
            steam_app_ids: self
                .games
                .iter()
                .filter_map(|game| art::steam_app_id(&game.exe))
                .collect(),
            gog_ids: gog_ids_from_library_ids(self.games.iter().map(|g| g.id.as_str())),
        };
        let task = cx.background_executor().spawn(async move {
            owned
                .steam_app_ids
                .extend(installed_steam_app_ids(&scan::steam_roots()));
            snapshot(bundled_catalog(), &owned)
        });
        cx.spawn(async move |this, cx| {
            let snapshot = task.await;
            let _ = this.update(cx, |this, cx| {
                this.discovery.loading = false;
                this.discovery.set_snapshot(snapshot);
                this.discovery.index = focused
                    .and_then(|id| this.discovery.games().iter().position(|g| g.id == id))
                    .unwrap_or(0);
                this.queue_discovery_cover(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Left/right wrap through the matched games.
    pub fn discovery_step(&mut self, delta: isize, cx: &mut Context<Self>) {
        let count = self.discovery.games().len();
        if count <= 1 {
            return;
        }
        self.discovery_select(wrap_index(self.discovery.index, delta, count), delta, cx);
    }

    pub fn discovery_select(&mut self, target: usize, dir: isize, cx: &mut Context<Self>) {
        if target == self.discovery.index || target >= self.discovery.games().len() {
            return;
        }
        self.discovery.index = target;
        self.discovery.anim_epoch += 1;
        self.discovery.anim_dir = dir.signum() as f32;
        self.audio.play_switch(self.theme.key(), &self.audio_prefs);
        self.queue_discovery_cover(cx);
        cx.notify();
    }

    /// Fetches one cover at a time, nearest to the focused card first.
    fn queue_discovery_cover(&mut self, cx: &mut Context<Self>) {
        if self.discovery.cover_busy {
            return;
        }
        let games = self.discovery.games();
        let ids: Vec<&str> = games.iter().map(|g| g.id.as_str()).collect();
        let Some(next) = next_cover_index(&ids, self.discovery.index, |id| {
            self.discovery.requested.contains(id)
        }) else {
            return;
        };
        let id = games[next].id.clone();
        let app_id = games[next].steam_app_id.clone();
        let cover_url = games[next].cover_url.clone();
        self.discovery.requested.insert(id.clone());
        self.discovery.cover_busy = true;
        let dir = self.discovery_cover_dir();
        let task_id = id.clone();
        let task = cx.background_executor().spawn(async move {
            let jpeg = art::discovery_cover(&dir, &task_id, &cover_url, &app_id).ok()?;
            let blurred = art::blurred_backdrop(&jpeg);
            Some((jpeg, blurred))
        });
        cx.spawn(async move |this, cx| {
            let found = task.await;
            let _ = this.update(cx, |this, cx| {
                this.discovery.cover_busy = false;
                if let Some((jpeg, blurred)) = found {
                    this.discovery.covers.insert(
                        id.clone(),
                        Arc::new(Image::from_bytes(ImageFormat::Jpeg, jpeg)),
                    );
                    if let Some(blurred) = blurred {
                        this.discovery
                            .backdrops
                            .insert(id, Arc::new(Image::from_bytes(ImageFormat::Jpeg, blurred)));
                    }
                }
                this.queue_discovery_cover(cx);
                cx.notify();
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn catalog_game(title: &str) -> gspot_discovery::CatalogGame {
        gspot_discovery::CatalogGame {
            id: "x".into(),
            title: title.into(),
            developer: String::new(),
            blurb: String::new(),
            accent: "#112233".into(),
            steam_app_id: "10".into(),
            gog_id: String::new(),
            cover_url: String::new(),
            store_slug: String::new(),
            fitgirl_magnet: String::new(),
            genres: Vec::new(),
            controller: false,
            minimum: gspot_discovery::Requirements {
                cpu_tier: 1,
                gpu_tier: 1,
                ram_gb: 4,
                windows: 10,
            },
            recommended: None,
            source: String::new(),
        }
    }

    #[test]
    fn open_target_urls_come_from_the_catalog_and_stay_on_https() {
        use gspot_discovery::OpenTarget;
        let catalog = bundled_catalog();
        let with_page = catalog
            .games
            .iter()
            .find(|g| gspot_discovery::store_url(g).is_some())
            .expect("a game with a store page");
        assert!(
            open_target_url(&with_page.id, OpenTarget::Store)
                .unwrap()
                .starts_with("https://www.gog.com/")
        );
        assert!(
            open_target_url(&with_page.id, OpenTarget::Appnetica)
                .unwrap()
                .starts_with("https://appnetica.com/search?term=")
        );
        assert!(
            open_target_url(&with_page.id, OpenTarget::FitGirl)
                .unwrap()
                .starts_with("https://fitgirl-repacks.site/?s=")
        );
        // An id outside the catalog fails for every target.
        for target in [
            OpenTarget::Store,
            OpenTarget::Appnetica,
            OpenTarget::FitGirl,
        ] {
            assert!(open_target_url("no-such-game-id", target).is_err());
        }
        // Only https addresses reach the browser.
        assert!(
            checked_open_url(Some("http://appnetica.com/x".into()), OpenTarget::Appnetica).is_err()
        );
        assert_eq!(
            checked_open_url(
                Some("https://www.gog.com/en/game/a".into()),
                OpenTarget::Store
            )
            .unwrap(),
            "https://www.gog.com/en/game/a"
        );
        assert_eq!(
            checked_open_url(Some("http://www.gog.com/x".into()), OpenTarget::Store).unwrap_err(),
            "That store page is not on GOG."
        );
        // The None cases: a missing store page and an empty search term.
        assert_eq!(
            checked_open_url(None, OpenTarget::Store).unwrap_err(),
            "This game has no store page."
        );
        let termless = catalog_game("!!!");
        for target in [OpenTarget::Appnetica, OpenTarget::FitGirl] {
            let url = gspot_discovery::open_url(&termless, target);
            assert_eq!(
                checked_open_url(url, target).unwrap_err(),
                "This game has no name to search for."
            );
        }
    }

    #[test]
    fn the_open_menu_offers_the_store_page_only_when_there_is_one() {
        use gspot_discovery::OpenTarget;
        let mut with_page = matched("a", &["Action"]);
        with_page.has_store_page = true;
        let without = matched("b", &["Action"]);
        assert_eq!(
            open_targets(&with_page),
            vec![
                MenuTarget::Browser(OpenTarget::Store),
                MenuTarget::Browser(OpenTarget::Appnetica),
                MenuTarget::Browser(OpenTarget::FitGirl)
            ]
        );
        assert_eq!(
            open_targets(&without),
            vec![
                MenuTarget::Browser(OpenTarget::Appnetica),
                MenuTarget::Browser(OpenTarget::FitGirl)
            ]
        );
    }

    #[test]
    fn a_game_with_a_repack_offers_download_instead_of_the_fitgirl_search() {
        use gspot_discovery::OpenTarget;
        let mut game = matched("a", &["Action"]);
        game.has_magnet = true;
        assert_eq!(
            open_targets(&game),
            vec![
                MenuTarget::Browser(OpenTarget::Appnetica),
                MenuTarget::Download
            ]
        );
    }

    #[test]
    fn mode_toggles_and_defaults_to_local() {
        assert_eq!(Mode::default(), Mode::Local);
        assert_eq!(Mode::Local.other(), Mode::Discovery);
        assert_eq!(Mode::Discovery.other(), Mode::Local);
    }

    #[test]
    fn index_wraps_both_ways_and_survives_an_empty_shelf() {
        assert_eq!(wrap_index(0, -1, 5), 4);
        assert_eq!(wrap_index(4, 1, 5), 0);
        assert_eq!(wrap_index(2, 1, 5), 3);
        assert_eq!(wrap_index(3, 1, 0), 0);
    }

    #[test]
    fn covers_load_nearest_first_across_the_wrap_point() {
        let ids = ["a", "b", "c", "d", "e", "f"];
        assert_eq!(next_cover_index(&ids, 3, |_| false), Some(3));
        let done = ["a", "b", "c", "d"];
        assert_eq!(
            next_cover_index(&ids, 0, |id| done.contains(&id)),
            Some(5),
            "f is one step before a"
        );
        assert_eq!(next_cover_index(&ids, 3, |_| true), None);
        assert_eq!(next_cover_index(&[], 0, |_| false), None);
    }

    #[test]
    fn the_cover_fetch_rejects_ids_that_are_not_safe_catalog_ids() {
        let dir = std::env::temp_dir().join("gspot-discovery-test-never-created");
        for bad in ["", "../x", "a/b", "a\\b", "gog 1", "a.b", &"x".repeat(65)] {
            assert!(art::discovery_cover(&dir, bad, "", "620").is_err(), "{bad}");
        }
        assert!(!dir.exists(), "an invalid id must not touch the disk");
    }

    #[test]
    fn only_ready_snapshots_expose_games() {
        let mut state = Discovery::default();
        assert!(state.games().is_empty());
        let catalog = bundled_catalog();
        let mut snapshot = gspot_discovery::unsupported_snapshot(catalog);
        state.set_snapshot(snapshot.clone());
        assert!(state.games().is_empty());
        snapshot.status = Status::Unclassified;
        state.set_snapshot(snapshot);
        assert!(state.games().is_empty());
    }

    fn matched(id: &str, genres: &[&str]) -> gspot_discovery::MatchedGame {
        matched_with(id, genres, true)
    }

    fn matched_with(id: &str, genres: &[&str], controller: bool) -> gspot_discovery::MatchedGame {
        gspot_discovery::MatchedGame {
            controller,
            id: id.into(),
            title: id.into(),
            developer: String::new(),
            blurb: String::new(),
            accent: "#112233".into(),
            steam_app_id: String::new(),
            gog_id: String::new(),
            cover_url: String::new(),
            genres: genres.iter().map(|g| g.to_string()).collect(),
            level: gspot_discovery::MatchLevel::Minimum,
            checks: Vec::new(),
            has_store_page: false,
            has_magnet: false,
        }
    }

    fn ready_snapshot(games: Vec<gspot_discovery::MatchedGame>) -> Snapshot {
        let mut snapshot = gspot_discovery::unsupported_snapshot(bundled_catalog());
        snapshot.status = Status::Ready;
        snapshot.games = games;
        snapshot
    }

    #[test]
    fn the_genre_filter_applies_when_reading_games_but_keeps_the_original() {
        let mut state = Discovery::default();
        state.set_snapshot(ready_snapshot(vec![
            matched("a", &["Action"]),
            matched("b", &["RPG", "Indie"]),
        ]));
        assert_eq!(state.games().len(), 2);
        state.set_genres(vec!["rpg".into()]);
        assert_eq!(state.games().len(), 1);
        assert_eq!(state.games()[0].id, "b");
        assert_eq!(state.view().unwrap().genre_filtered_count, 1);
        assert_eq!(state.snapshot.as_ref().unwrap().games.len(), 2);
        state.set_genres(vec!["Racing".into()]);
        assert!(state.games().is_empty());
        assert_eq!(state.view().unwrap().status, Status::NoMatches);
        state.set_genres(Vec::new());
        assert_eq!(state.games().len(), 2);
    }

    #[test]
    fn the_setup_screen_hides_the_shelf() {
        let mut state = Discovery::default();
        state.set_snapshot(ready_snapshot(vec![matched("a", &["Action"])]));
        assert_eq!(state.games().len(), 1);
        state.open_setup(vec!["Action".into()], false);
        assert!(state.games().is_empty());
        assert!(state.setup_ready());
        assert_eq!(state.setup_focus, 0);
        assert!(!state.setup_controller, "starts at the saved value");
    }

    #[test]
    fn the_controller_filter_is_on_by_default_and_reads_absent_as_on() {
        use serde_json::json;
        assert!(Discovery::default().controller_only);
        assert!(Discovery::default().setup_controller);
        assert!(controller_only_from(None));
        assert!(controller_only_from(Some(&json!(true))));
        assert!(!controller_only_from(Some(&json!(false))));
        assert!(controller_only_from(Some(&json!("no"))), "malformed is on");
        assert!(controller_only_from(Some(&json!(null))));
    }

    #[test]
    fn the_shelf_applies_genres_then_controller_filter() {
        let mut state = Discovery::default();
        state.set_snapshot(ready_snapshot(vec![
            matched_with("a", &["RPG"], true),
            matched_with("b", &["RPG"], false),
            matched_with("c", &["Action"], false),
        ]));
        assert_eq!(state.games().len(), 1, "on by default");
        assert_eq!(state.games()[0].id, "a");
        state.set_filters(Vec::new(), false);
        assert_eq!(state.games().len(), 3);
        state.set_filters(vec!["rpg".into()], true);
        assert_eq!(state.games().len(), 1);
        assert_eq!(state.view().unwrap().genre_filtered_count, 2);
        state.set_filters(vec!["Action".into()], true);
        assert!(state.games().is_empty());
        assert_eq!(state.view().unwrap().status, Status::NoMatches);
        assert!(state.view().unwrap().genre_filtered_count > 0);
        assert_eq!(state.snapshot.as_ref().unwrap().games.len(), 3);
    }

    #[test]
    fn genre_toggle_adds_and_removes_ignoring_case() {
        let mut selected = Vec::new();
        toggle_genre(&mut selected, "RPG");
        toggle_genre(&mut selected, "Action");
        assert_eq!(selected, ["RPG", "Action"]);
        toggle_genre(&mut selected, "rpg");
        assert_eq!(selected, ["Action"]);
    }

    #[test]
    fn matching_count_follows_the_selection() {
        let games = vec![
            matched("a", &["Action"]),
            matched("b", &["RPG", "Indie"]),
            matched("c", &[]),
        ];
        assert_eq!(count_matching(&games, &[], false), 3);
        assert_eq!(count_matching(&games, &["indie".to_string()], false), 1);
        assert_eq!(
            count_matching(&games, &["Action".to_string(), "RPG".to_string()], false),
            2
        );
        assert_eq!(count_matching(&games, &["Racing".to_string()], false), 0);
    }

    #[test]
    fn matching_count_combines_genres_and_controller_support() {
        let games = vec![
            matched_with("a", &["Action"], true),
            matched_with("b", &["RPG", "Indie"], false),
            matched_with("c", &["RPG"], true),
            matched_with("d", &[], true),
        ];
        assert_eq!(count_matching(&games, &[], false), 4);
        assert_eq!(count_matching(&games, &[], true), 3);
        let rpg = ["rpg".to_string()];
        assert_eq!(count_matching(&games, &rpg, false), 2);
        assert_eq!(count_matching(&games, &rpg, true), 1);
        assert_eq!(count_matching(&games, &["Indie".to_string()], true), 0);
    }

    #[test]
    fn setup_focus_moves_over_the_chip_grid_and_confirm() {
        // Toggle is 0; 8 chips, 3 per row, are 1-3, 4-6, 7-8; confirm is 9.
        let go = |focus, dx, dy| setup_move(focus, 8, 3, dx, dy);
        assert_eq!(
            go(0, 1, 0),
            1,
            "right from the toggle reaches the first chip"
        );
        assert_eq!(
            go(0, 0, 1),
            1,
            "down from the toggle reaches the first chip"
        );
        assert_eq!(go(0, -1, 0), 0, "no wrap on the toggle");
        assert_eq!(go(0, 0, -1), 0);
        assert_eq!(
            go(1, -1, 0),
            0,
            "left from the first chip reaches the toggle"
        );
        assert_eq!(go(1, 0, -1), 0, "up from the first row reaches the toggle");
        assert_eq!(go(3, 0, -1), 0);
        assert_eq!(go(3, 1, 0), 4, "right runs on to the next row");
        assert_eq!(go(8, 1, 0), 9, "right from the last chip reaches confirm");
        assert_eq!(go(9, 1, 0), 9);
        assert_eq!(go(9, -1, 0), 9, "left on confirm stays put");
        assert_eq!(go(2, 0, 1), 5);
        assert_eq!(go(5, 0, -1), 2);
        assert_eq!(
            go(6, 0, 1),
            8,
            "down into a short row lands on its last chip"
        );
        assert_eq!(go(8, 0, 1), 9, "down from the last row reaches confirm");
        assert_eq!(go(7, 0, 1), 9);
        assert_eq!(go(9, 0, -1), 8, "up from confirm returns to the last chip");
        assert_eq!(go(9, 0, 1), 9);
        assert_eq!(go(99, 0, 0), 9, "out-of-range focus clamps to confirm");
    }

    #[test]
    fn setup_focus_with_no_chips_walks_toggle_and_confirm() {
        assert_eq!(setup_move(0, 0, 3, 1, 0), 1);
        assert_eq!(setup_move(0, 0, 3, 0, 1), 1);
        assert_eq!(setup_move(1, 0, 3, -1, 0), 0);
        assert_eq!(setup_move(1, 0, 3, 0, -1), 0);
        assert_eq!(setup_move(1, 0, 3, 1, 0), 1);
        assert_eq!(setup_move(0, 0, 3, -1, 0), 0);
    }
}
