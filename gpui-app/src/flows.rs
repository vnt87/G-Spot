//! Multi-step flows: rearranging, the cover picker, uninstall / remove, and
//! the custom-games review. Blocking work runs on the background executor and
//! reports back to the main thread, the only place the library changes.

use crate::{
    Busy, Choice, Cmd, IgnoredList, Manage, Picker, PlanState, Reorder, Review, Screen, Search,
    Shelf, art, library, scan, uninstall,
};
use gpui::{Context, Image, ImageFormat};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{collections::HashSet, sync::Arc};

/// A program the user chose to hide from the custom-games scan for good.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IgnoredProgram {
    pub id: String,
    pub title: String,
    pub exe: String,
}

const IGNORED_KEY: &str = "ignored_programs";

/// Reads the ignored list from `state.json`'s extra keys; malformed entries are dropped.
pub fn ignored_programs(extra: &Map<String, Value>) -> Vec<IgnoredProgram> {
    extra
        .get(IGNORED_KEY)
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|v| serde_json::from_value(v.clone()).ok())
                .collect()
        })
        .unwrap_or_default()
}

pub fn store_ignored(extra: &mut Map<String, Value>, items: &[IgnoredProgram]) {
    if items.is_empty() {
        extra.remove(IGNORED_KEY);
        return;
    }
    let values = items
        .iter()
        .filter_map(|p| serde_json::to_value(p).ok())
        .collect();
    extra.insert(IGNORED_KEY.into(), Value::Array(values));
}

/// Letter rows of the on-screen keyboard. Row 4 is the action row.
pub const OSK_ROWS: [&str; 4] = ["1234567890", "qwertyuiop", "asdfghjkl'", "zxcvbnm.:-"];
/// Action keys: space, backspace, clear, search, cancel.
pub const OSK_ACTIONS: usize = 5;
const SEARCH_MAX: usize = 60;

pub fn osk_len(row: usize) -> usize {
    if row < OSK_ROWS.len() {
        10
    } else {
        OSK_ACTIONS
    }
}

/// Moves the cursor up or down, wrapping, keeping its horizontal position as
/// closely as the differing row widths allow.
pub fn osk_move_row(search: &mut Search, delta: isize) {
    let rows = OSK_ROWS.len() + 1;
    let next = (search.row as isize + delta).rem_euclid(rows as isize) as usize;
    let column = if search.row < OSK_ROWS.len() && next == OSK_ROWS.len() {
        search.col * OSK_ACTIONS / 10
    } else if search.row == OSK_ROWS.len() && next < OSK_ROWS.len() {
        search.col * 2 + 1
    } else {
        search.col
    };
    search.row = next;
    search.col = column.min(osk_len(next) - 1);
}

/// Appends printable text, keeping the query short.
pub fn osk_push(text: &mut String, more: &str) {
    for c in more.chars().filter(|c| !c.is_control()) {
        if text.chars().count() >= SEARCH_MAX {
            break;
        }
        text.push(c);
    }
}

/// Moves the game at `from` so it lands at `slot` among the remaining games.
pub fn insert_at<T: Clone>(items: &[T], from: usize, slot: usize) -> Vec<T> {
    if from >= items.len() {
        return items.to_vec();
    }
    let mut out = items.to_vec();
    let item = out.remove(from);
    out.insert(slot.min(out.len()), item);
    out
}

fn sniff(bytes: &[u8]) -> Option<ImageFormat> {
    match image::guess_format(bytes).ok()? {
        image::ImageFormat::Png => Some(ImageFormat::Png),
        image::ImageFormat::Jpeg => Some(ImageFormat::Jpeg),
        image::ImageFormat::WebP => Some(ImageFormat::Webp),
        _ => None,
    }
}

impl Shelf {
    // ---- rearranging ----

    pub fn start_reorder(&mut self, cx: &mut Context<Self>) {
        if self.games.len() < 2 || self.index >= self.games.len() {
            return;
        }
        let game = &self.games[self.index];
        let title = game.title.clone();
        let reorder = Reorder {
            game_id: game.id.clone(),
            original: self.index,
            slot: self.index,
            saving: false,
        };
        let message = self.tf("reorderStarted", &[("title", title)]);
        self.say(message);
        self.set_screen(Screen::Reorder(reorder), cx);
    }

    pub fn reorder_cmd(&mut self, cmd: Cmd, cx: &mut Context<Self>) {
        let count = self.games.len();
        let Screen::Reorder(r) = &mut self.screen else {
            return;
        };
        if r.saving {
            return;
        }
        match cmd {
            Cmd::Left => r.slot = (r.slot + count - 1) % count,
            Cmd::Right => r.slot = (r.slot + 1) % count,
            Cmd::Down | Cmd::Confirm => return self.commit_reorder(cx),
            Cmd::Back => {
                let message = self.t("reorderCancelled");
                self.say(message);
                return self.set_screen(Screen::Shelf, cx);
            }
            _ => return,
        }
        cx.notify();
    }

    fn commit_reorder(&mut self, cx: &mut Context<Self>) {
        let Screen::Reorder(r) = &self.screen else {
            return;
        };
        let (original, slot) = (r.original, r.slot);
        if original == slot {
            let message = self.t("reorderUnchanged");
            self.say(message);
            return self.set_screen(Screen::Shelf, cx);
        }
        let next = insert_at(&self.games, original, slot);
        match self.persist(&next) {
            Ok(()) => {
                self.games = next;
                self.index = slot.min(self.games.len().saturating_sub(1));
                let message = self.t("reorderSaved");
                self.say(message);
            }
            Err(_) => {
                let message = self.t("reorderSaveFailed");
                self.say(message);
            }
        }
        self.set_screen(Screen::Shelf, cx);
    }

    // ---- cover picker ----

    pub fn open_cover(&mut self, cx: &mut Context<Self>) {
        let Some(game) = self.games.get(self.index) else {
            return;
        };
        let (id, title, exe) = (game.id.clone(), game.title.clone(), game.exe.clone());
        self.set_screen(
            Screen::Cover(Box::new(Picker {
                game_id: id.clone(),
                generation: 0,
                search: None,
                candidates: Vec::new(),
                thumbs: Default::default(),
                index: 0,
                loading: true,
                busy: false,
                note: None,
            })),
            cx,
        );
        self.lookup_cover(id, title, exe, 0, cx);
    }

    /// Looks up candidates in the background. `generation` identifies this
    /// lookup so a slower, older one cannot overwrite a newer search.
    fn lookup_cover(
        &mut self,
        id: String,
        query: String,
        exe: String,
        generation: u64,
        cx: &mut Context<Self>,
    ) {
        let key = self.sgdb_key();
        let task = cx
            .background_executor()
            .spawn(async move { art::candidates(&query, &exe, key.as_deref()) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.cover_candidates(&id, generation, result, cx)
            });
        })
        .detach();
    }

    /// Runs the typed name. The game's own link is ignored on purpose: a Steam
    /// game whose automatic match was wrong would otherwise give the same
    /// answer again.
    fn run_cover_search(&mut self, cx: &mut Context<Self>) {
        let Screen::Cover(p) = &mut self.screen else {
            return;
        };
        let Some(search) = p.search.take() else {
            return;
        };
        let query = search.text.trim().to_string();
        if query.is_empty() {
            p.search = Some(search);
            return;
        }
        p.generation += 1;
        p.candidates.clear();
        p.thumbs.clear();
        p.index = 0;
        p.loading = true;
        p.note = None;
        let (id, generation) = (p.game_id.clone(), p.generation);
        cx.notify();
        self.lookup_cover(id, query, String::new(), generation, cx);
    }

    fn open_cover_search(&mut self, cx: &mut Context<Self>) {
        let title = match &self.screen {
            Screen::Cover(p) if !p.busy && !p.loading => self
                .games
                .iter()
                .find(|g| g.id == p.game_id)
                .map(|g| g.title.clone())
                .unwrap_or_default(),
            _ => return,
        };
        if let Screen::Cover(p) = &mut self.screen {
            p.search = Some(Search {
                text: title,
                row: 4,
                col: 3,
            });
        }
        cx.notify();
    }

    fn cover_search_cmd(&mut self, cmd: Cmd, cx: &mut Context<Self>) {
        let Screen::Cover(p) = &mut self.screen else {
            return;
        };
        let Some(search) = &mut p.search else {
            return;
        };
        match cmd {
            Cmd::Left => {
                let len = osk_len(search.row);
                search.col = (search.col + len - 1) % len;
            }
            Cmd::Right => search.col = (search.col + 1) % osk_len(search.row),
            Cmd::Up => osk_move_row(search, -1),
            Cmd::Down => osk_move_row(search, 1),
            Cmd::Confirm => return self.press_osk_key(cx),
            Cmd::Search => return self.run_cover_search(cx),
            Cmd::Text(text) => osk_push(&mut search.text, &text),
            Cmd::Space => osk_push(&mut search.text, " "),
            Cmd::Backspace | Cmd::Remove => {
                search.text.pop();
            }
            Cmd::Paste => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    let one_line = text.split_whitespace().collect::<Vec<_>>().join(" ");
                    osk_push(&mut search.text, &one_line);
                }
            }
            Cmd::Back | Cmd::Cover => p.search = None,
            _ => return,
        }
        cx.notify();
    }

    /// Activates the on-screen key under the cursor (also used by clicks).
    pub fn press_osk_key(&mut self, cx: &mut Context<Self>) {
        let Screen::Cover(p) = &mut self.screen else {
            return;
        };
        let Some(search) = &mut p.search else {
            return;
        };
        if search.row < OSK_ROWS.len() {
            if let Some(c) = OSK_ROWS[search.row].chars().nth(search.col) {
                osk_push(&mut search.text, &c.to_string());
            }
        } else {
            match search.col {
                0 => osk_push(&mut search.text, " "),
                1 => {
                    search.text.pop();
                }
                2 => search.text.clear(),
                3 => return self.run_cover_search(cx),
                _ => p.search = None,
            }
        }
        cx.notify();
    }

    fn cover_candidates(
        &mut self,
        game_id: &str,
        generation: u64,
        result: Result<Vec<art::Candidate>, String>,
        cx: &mut Context<Self>,
    ) {
        let no_art = self.t("noCoverArt");
        let more = self.t("addKeyForMoreArt");
        let has_key = self.sgdb_key().is_some();
        let Screen::Cover(picker) = &mut self.screen else {
            return;
        };
        if picker.game_id != game_id || picker.generation != generation {
            return;
        }
        picker.loading = false;
        let thumbs: Vec<(usize, String)> = match result {
            Ok(candidates) => {
                picker.note = if candidates.is_empty() {
                    Some(if has_key {
                        no_art
                    } else {
                        format!("{no_art} {more}")
                    })
                } else if !has_key {
                    Some(more)
                } else {
                    None
                };
                let urls = candidates
                    .iter()
                    .map(|c| c.thumb.clone())
                    .enumerate()
                    .collect();
                picker.candidates = candidates;
                urls
            }
            Err(error) => {
                picker.note = Some(error);
                Vec::new()
            }
        };
        cx.notify();

        for (i, url) in thumbs {
            let id = game_id.to_string();
            let task = cx
                .background_executor()
                .spawn(async move { art::thumbnail(&url) });
            cx.spawn(async move |this, cx| {
                if let Ok(bytes) = task.await
                    && let Some(format) = sniff(&bytes)
                {
                    let image = Arc::new(Image::from_bytes(format, bytes));
                    let _ = this.update(cx, |this, cx| {
                        if let Screen::Cover(p) = &mut this.screen
                            && p.game_id == id
                            && p.generation == generation
                        {
                            p.thumbs.insert(i, image);
                            cx.notify();
                        }
                    });
                }
            })
            .detach();
        }
    }

    pub fn cover_cmd(&mut self, cmd: Cmd, cx: &mut Context<Self>) {
        let Screen::Cover(p) = &mut self.screen else {
            return;
        };
        if p.search.is_some() {
            return self.cover_search_cmd(cmd, cx);
        }
        let n = p.candidates.len();
        match cmd {
            Cmd::Search => return self.open_cover_search(cx),
            Cmd::Left | Cmd::Up if n > 0 && !p.busy => p.index = (p.index + n - 1) % n,
            Cmd::Right | Cmd::Down if n > 0 && !p.busy => p.index = (p.index + 1) % n,
            Cmd::Confirm | Cmd::Space => return self.apply_picked_cover(cx),
            Cmd::Remove => return self.clear_cover(cx),
            Cmd::Back | Cmd::Cover => return self.set_screen(Screen::Shelf, cx),
            _ => return,
        }
        cx.notify();
    }

    fn apply_picked_cover(&mut self, cx: &mut Context<Self>) {
        let dir = self.art_dir();
        let Screen::Cover(p) = &mut self.screen else {
            return;
        };
        let Some(candidate) = p.candidates.get(p.index).cloned() else {
            return;
        };
        if p.busy {
            return;
        }
        p.busy = true;
        let id = p.game_id.clone();
        cx.notify();
        let job = id.clone();
        let task = cx.background_executor().spawn(async move {
            art::fetch_and_store(&dir, &job, &candidate.url).map(|n| (n, candidate.credit))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok((name, credit)) => {
                        this.apply_cover(&id, name, credit, true);
                        let message = this.t("artSaved");
                        this.say(message);
                        this.set_screen(Screen::Shelf, cx);
                    }
                    Err(error) => {
                        this.say(error);
                        if let Screen::Cover(p) = &mut this.screen {
                            p.busy = false;
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn clear_cover(&mut self, cx: &mut Context<Self>) {
        let Screen::Cover(p) = &self.screen else {
            return;
        };
        let id = p.game_id.clone();
        let Some(position) = self.games.iter().position(|g| g.id == id) else {
            return;
        };
        if self.games[position].artwork().is_none() {
            return;
        }
        art::remove_cover(&self.art_dir(), &id);
        let mut next = self.games.clone();
        next[position].set_artwork(None);
        match self.persist(&next) {
            Ok(()) => {
                self.games = next;
                self.covers.remove(&id);
                self.backdrops.remove(&id);
                let message = self.t("artRemoved");
                self.say(message);
            }
            Err(error) => self.say(error),
        }
        self.set_screen(Screen::Shelf, cx);
    }

    // ---- uninstall / remove ----

    pub fn open_manage(&mut self, cx: &mut Context<Self>) {
        let Some(game) = self.games.get(self.index).cloned() else {
            return;
        };
        self.set_screen(
            Screen::Manage(Box::new(Manage {
                game_id: game.id.clone(),
                title: game.title.clone(),
                plan: PlanState::Loading,
                choice: Choice::Cancel,
                confirm_remove: false,
                busy: None,
            })),
            cx,
        );
        let id = game.id.clone();
        let task = cx
            .background_executor()
            .spawn(async move { uninstall::plan(&game) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if let Screen::Manage(m) = &mut this.screen
                    && m.game_id == id
                {
                    m.plan = match result {
                        Ok(plan) => PlanState::Ready(plan),
                        Err(error) => PlanState::Failed(error),
                    };
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn manage_cmd(&mut self, cmd: Cmd, cx: &mut Context<Self>) {
        let Screen::Manage(m) = &mut self.screen else {
            return;
        };
        if m.busy.is_some() {
            return;
        }
        let uninstall_available = !m.confirm_remove && matches!(m.plan, PlanState::Ready(_));
        let choices: &[Choice] = if uninstall_available {
            &[Choice::Cancel, Choice::Remove, Choice::Uninstall]
        } else {
            &[Choice::Cancel, Choice::Remove]
        };
        match cmd {
            Cmd::Left | Cmd::Right => {
                let i = choices.iter().position(|c| *c == m.choice).unwrap_or(0) as isize;
                let delta = if cmd == Cmd::Left { -1 } else { 1 };
                m.choice = choices[(i + delta).rem_euclid(choices.len() as isize) as usize];
            }
            Cmd::Back => {
                if m.confirm_remove {
                    m.confirm_remove = false;
                    m.choice = Choice::Cancel;
                } else {
                    return self.set_screen(Screen::Shelf, cx);
                }
            }
            Cmd::Confirm | Cmd::Space => match (m.confirm_remove, m.choice) {
                (true, Choice::Remove) => return self.do_remove(cx),
                (true, _) => {
                    m.confirm_remove = false;
                    m.choice = Choice::Cancel;
                }
                (false, Choice::Uninstall) => return self.do_uninstall(cx),
                (false, Choice::Remove) => {
                    m.confirm_remove = true;
                    m.choice = Choice::Cancel;
                }
                (false, Choice::Cancel) => return self.set_screen(Screen::Shelf, cx),
            },
            _ => return,
        }
        cx.notify();
    }

    /// Rebuilds the visible shelf from a full library (hidden DLC included),
    /// then selects `prefer` or keeps the selection in range.
    fn adopt_library(&mut self, all: Vec<library::Game>, prefer: Option<String>) {
        let parents = uninstall::gog_dlc_parents();
        self.hidden = parents.keys().cloned().collect();
        self.dlc_counts.clear();
        for parent in parents.values() {
            *self.dlc_counts.entry(parent.clone()).or_default() += 1;
        }
        self.games = all
            .into_iter()
            .filter(|g| !self.hidden.contains(&g.id))
            .collect();
        self.covers
            .retain(|id, _| self.games.iter().any(|g| &g.id == id));
        self.backdrops
            .retain(|id, _| self.games.iter().any(|g| &g.id == id));
        self.index = prefer
            .and_then(|id| self.games.iter().position(|g| g.id == id))
            .unwrap_or_else(|| self.index.min(self.games.len()));
    }

    fn neighbour_id(&self, id: &str) -> Option<String> {
        let at = self.games.iter().position(|g| g.id == id)?;
        self.games
            .get(at + 1)
            .or_else(|| at.checked_sub(1).and_then(|i| self.games.get(i)))
            .map(|g| g.id.clone())
    }

    fn do_remove(&mut self, cx: &mut Context<Self>) {
        let Screen::Manage(m) = &mut self.screen else {
            return;
        };
        m.busy = Some(Busy::Removing);
        let (id, title) = (m.game_id.clone(), m.title.clone());
        let next = self.neighbour_id(&id);
        let mut all = library::load(&self.path).unwrap_or_default();
        let parents = uninstall::gog_dlc_parents();
        let result = uninstall::remove_game(&mut all, &mut self.state, &id, &parents);
        match result {
            Ok(()) => match library::save(&self.path, &all) {
                Ok(()) => {
                    self.save_state();
                    art::remove_cover(&self.art_dir(), &id);
                    self.adopt_library(all, next);
                    let message = self.tf("removedFromShelfToast", &[("title", title)]);
                    self.say(message);
                }
                Err(error) => self.say(error),
            },
            Err(error) => self.say(error),
        }
        self.set_screen(Screen::Shelf, cx);
    }

    fn do_uninstall(&mut self, cx: &mut Context<Self>) {
        let Screen::Manage(m) = &mut self.screen else {
            return;
        };
        let PlanState::Ready(plan) = &m.plan else {
            return;
        };
        let plan = plan.clone();
        let id = m.game_id.clone();
        let Some(game) = self.games.iter().find(|g| g.id == id).cloned() else {
            return;
        };

        let guard = match uninstall::begin(&plan, &mut self.state.extra) {
            Ok(guard) => guard,
            Err(error) => return self.say(error),
        };
        self.save_state();
        if let Screen::Manage(m) = &mut self.screen {
            m.busy = Some(Busy::Uninstalling);
        }
        cx.notify();

        let (job_plan, job_guard) = (plan.clone(), guard.clone());
        let task = cx
            .background_executor()
            .spawn(async move { uninstall::run(&job_plan, &game, job_guard.as_ref()) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(()) => this.finish_uninstall(plan, guard, cx),
                Err(error) => {
                    if error.launch_failed()
                        && let Some(guard) = guard
                    {
                        uninstall::rollback(&mut this.state.extra, guard);
                        this.save_state();
                    }
                    this.say(error.message().to_string());
                    if let Screen::Manage(m) = &mut this.screen {
                        m.busy = None;
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn finish_uninstall(
        &mut self,
        plan: uninstall::UninstallPlan,
        guard: Option<uninstall::PendingGuard>,
        cx: &mut Context<Self>,
    ) {
        let next = self.neighbour_id(&plan.game_id);
        let mut all = library::load(&self.path).unwrap_or_default();
        let parents = uninstall::gog_dlc_parents();
        let result =
            uninstall::complete(&plan, &mut all, &mut self.state, guard.as_ref(), &parents);
        self.save_state();
        match result {
            Ok(_) => {
                if let Err(error) = library::save(&self.path, &all) {
                    self.say(error);
                } else {
                    art::remove_cover(&self.art_dir(), &plan.game_id);
                    self.adopt_library(all, next);
                    let message = self.tf("uninstalledToast", &[("title", plan.title.clone())]);
                    self.say(message);
                }
                self.set_screen(Screen::Shelf, cx);
            }
            Err(error) => {
                self.say(error);
                if let Screen::Manage(m) = &mut self.screen {
                    m.busy = None;
                }
                cx.notify();
            }
        }
    }

    // ---- custom games review ----

    pub fn start_custom_scan(&mut self, cx: &mut Context<Self>) {
        let ids: HashSet<String> = self
            .games
            .iter()
            .map(|g| g.id.clone())
            .chain(self.hidden.iter().cloned())
            .collect();
        let links: HashSet<String> = self
            .games
            .iter()
            .filter(|g| !g.exe.trim().is_empty())
            .map(|g| scan::normalized(&g.exe))
            .collect();
        let mut removed = uninstall::manually_removed_game_ids(&self.state.extra);
        removed.extend(
            ignored_programs(&self.state.extra)
                .into_iter()
                .map(|p| p.id),
        );
        let task = cx
            .background_executor()
            .spawn(async move { scan::scan_custom_games(&ids, &links, &removed) });
        cx.spawn(async move |this, cx| {
            let found = task.await;
            let _ = this.update(cx, |this, cx| {
                if !found.is_empty() && matches!(this.screen, Screen::Shelf) {
                    this.set_screen(
                        Screen::Custom(Box::new(Review {
                            candidates: found,
                            selected: HashSet::new(),
                            focus: 0,
                            busy: false,
                        })),
                        cx,
                    );
                }
            });
        })
        .detach();
    }

    pub fn custom_cmd(&mut self, cmd: Cmd, cx: &mut Context<Self>) {
        let Screen::Custom(r) = &mut self.screen else {
            return;
        };
        let n = r.candidates.len();
        let stops = n + 4;
        let not_now = n + 1;
        let add = n + 2;
        let ignore = n + 3;
        match cmd {
            Cmd::Left | Cmd::Up => r.focus = (r.focus + stops - 1) % stops,
            Cmd::Right | Cmd::Down => r.focus = (r.focus + 1) % stops,
            Cmd::Back => return self.set_screen(Screen::Shelf, cx),
            Cmd::Confirm | Cmd::Space => match r.focus {
                0 => {
                    if r.selected.len() == n {
                        r.selected.clear();
                    } else {
                        r.selected = (0..n).collect();
                    }
                }
                f if f == not_now => return self.set_screen(Screen::Shelf, cx),
                f if f == add => return self.confirm_custom(cx),
                f if f == ignore => return self.ignore_custom(cx),
                f => {
                    if !r.selected.remove(&(f - 1)) {
                        r.selected.insert(f - 1);
                    }
                }
            },
            _ => return,
        }
        cx.notify();
    }

    /// Permanently hides the selected programs from future custom scans. The
    /// ids go into the shared "manually removed" list in `state.json`.
    pub fn ignore_custom(&mut self, cx: &mut Context<Self>) {
        let Screen::Custom(r) = &mut self.screen else {
            return;
        };
        if r.selected.is_empty() || r.busy {
            return;
        }
        let mut ignored = 0usize;
        let mut kept = Vec::new();
        let mut all = ignored_programs(&self.state.extra);
        let candidates = std::mem::take(&mut r.candidates);
        for (i, game) in candidates.into_iter().enumerate() {
            if r.selected.contains(&i) {
                if !all.iter().any(|p| p.id == game.id) {
                    all.push(IgnoredProgram {
                        id: game.id,
                        title: game.title,
                        exe: game.exe,
                    });
                }
                ignored += 1;
            } else {
                kept.push(game);
            }
        }
        store_ignored(&mut self.state.extra, &all);
        r.candidates = kept;
        r.selected.clear();
        r.focus = 0;
        let empty = r.candidates.is_empty();
        self.save_state();
        let message = self.tf("customGamesIgnored", &[("count", ignored.to_string())]);
        self.say(message);
        if empty {
            self.set_screen(Screen::Shelf, cx);
        } else {
            cx.notify();
        }
    }

    // ---- ignored programs (Settings > Library) ----

    pub fn open_ignored(&mut self, cx: &mut Context<Self>) {
        let items = ignored_programs(&self.state.extra);
        self.set_screen(
            Screen::Ignored(Box::new(IgnoredList { items, focus: 0 })),
            cx,
        );
    }

    pub fn ignored_cmd(&mut self, cmd: Cmd, cx: &mut Context<Self>) {
        let Screen::Ignored(list) = &mut self.screen else {
            return;
        };
        let n = list.items.len();
        let stops = n + 1;
        match cmd {
            Cmd::Left | Cmd::Up => list.focus = (list.focus + stops - 1) % stops,
            Cmd::Right | Cmd::Down => list.focus = (list.focus + 1) % stops,
            Cmd::Back => return self.set_screen(Screen::Settings, cx),
            Cmd::Confirm | Cmd::Space => {
                if list.focus >= n {
                    return self.set_screen(Screen::Settings, cx);
                }
                let restored = list.items.remove(list.focus);
                list.focus = list.focus.min(list.items.len());
                let remaining = list.items.clone();
                store_ignored(&mut self.state.extra, &remaining);
                self.save_state();
                let message = self.tf("ignoredRestored", &[("title", restored.title)]);
                self.say(message);
            }
            _ => return,
        }
        cx.notify();
    }

    pub fn confirm_custom(&mut self, cx: &mut Context<Self>) {
        let Screen::Custom(r) = &self.screen else {
            return;
        };
        if r.selected.is_empty() {
            return;
        }
        let picked: Vec<scan::ScannedGame> = r
            .candidates
            .iter()
            .enumerate()
            .filter(|(i, _)| r.selected.contains(i))
            .map(|(_, g)| g.clone())
            .collect();
        let mut next = self.games.clone();
        let mut added = Vec::new();
        for scanned in picked {
            let duplicate = next.iter().any(|g| {
                g.id == scanned.id
                    || (!scanned.exe.is_empty()
                        && scan::normalized(&g.exe) == scan::normalized(&scanned.exe))
            });
            if duplicate || self.hidden.contains(&scanned.id) {
                continue;
            }
            added.push(scanned.id.clone());
            next.push(library::Game {
                id: scanned.id,
                title: scanned.title,
                developer: scanned.developer,
                blurb: scanned.blurb,
                exe: scanned.exe,
                accent: scanned.accent,
                extra: Default::default(),
            });
        }
        if added.is_empty() {
            let message = self.t("customGamesNoLongerAvailable");
            self.say(message);
        } else {
            match self.persist(&next) {
                Ok(()) => {
                    self.games = next;
                    let message = if added.len() == 1 {
                        self.t("customGameAddedOne")
                    } else {
                        self.tf(
                            "customGamesAddedMany",
                            &[("count", added.len().to_string())],
                        )
                    };
                    self.say(message);
                    self.queue_art(added, cx);
                }
                Err(error) => {
                    self.say(error);
                    return;
                }
            }
        }
        self.set_screen(Screen::Shelf, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignored_programs_round_trip_through_state_extra() {
        let mut extra = Map::new();
        assert!(ignored_programs(&extra).is_empty());
        let items = vec![IgnoredProgram {
            id: "custom-00ff".into(),
            title: "unins000".into(),
            exe: "C:\\Games\\X\\unins000.exe".into(),
        }];
        store_ignored(&mut extra, &items);
        assert_eq!(ignored_programs(&extra), items);
        store_ignored(&mut extra, &[]);
        assert!(!extra.contains_key(IGNORED_KEY));
    }

    #[test]
    fn insert_at_moves_forward_and_back() {
        let v = vec!["a", "b", "c", "d"];
        assert_eq!(insert_at(&v, 0, 2), vec!["b", "c", "a", "d"]);
        assert_eq!(insert_at(&v, 3, 0), vec!["d", "a", "b", "c"]);
        assert_eq!(insert_at(&v, 1, 1), v);
        assert_eq!(insert_at(&v, 9, 0), v);
    }

    fn cursor(row: usize, col: usize) -> Search {
        Search {
            text: String::new(),
            row,
            col,
        }
    }

    #[test]
    fn keyboard_cursor_wraps_and_maps_between_row_widths() {
        let mut s = cursor(3, 9);
        osk_move_row(&mut s, 1); // letters -> action row: far right is Cancel
        assert_eq!((s.row, s.col), (4, 4));
        osk_move_row(&mut s, 1); // wraps to the digits
        assert_eq!(s.row, 0);
        osk_move_row(&mut s, -1); // and back to the action row
        assert_eq!(s.row, 4);
        let mut s = cursor(4, 3); // Search key
        osk_move_row(&mut s, -1);
        assert_eq!((s.row, s.col), (3, 7));
        for row in 0..=4 {
            for col in 0..osk_len(row) {
                let mut s = cursor(row, col);
                osk_move_row(&mut s, 1);
                assert!(s.col < osk_len(s.row));
            }
        }
    }

    #[test]
    fn typed_text_is_printable_and_bounded() {
        let mut text = String::new();
        osk_push(&mut text, "Dis\npatch\t");
        assert_eq!(text, "Dispatch");
        osk_push(&mut text, &"x".repeat(200));
        assert_eq!(text.chars().count(), 60);
    }
}
