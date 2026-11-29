//! The in-app file and folder browser. The system file dialog can't be driven
//! with a gamepad, so every place the app asks for a path opens this screen
//! instead. It is a plain list: up/down to move, open to go in, back to go out,
//! and one button to choose the folder you are standing in. The listing and row
//! logic is the shared `gspot-browse` crate, the same one the Tauri edition uses.

use crate::{Cmd, Screen, Shelf, controller, i18n, theme::Palette};
use gpui::{AnyElement, Context, FontWeight, div, prelude::*, px, rgb};
use gspot_browse::{
    Action, Listing, Mode, PAGE, RowKind, View, action_for_row, build_rows, list_dir, move_index,
    places,
};
use std::{path::PathBuf, sync::Mutex};

/// Runs with the chosen path once the browser has closed.
pub type OnPick = Box<dyn FnOnce(&mut Shelf, String, &mut Context<Shelf>)>;

/// Where each mode last picked, so reopening starts there. Kept for the session.
static LAST_DIR: Mutex<[Option<String>; 2]> = Mutex::new([None, None]);

fn mode_slot(mode: Mode) -> usize {
    match mode {
        Mode::Folder => 0,
        Mode::File => 1,
    }
}

fn last_dir(mode: Mode) -> Option<String> {
    LAST_DIR
        .lock()
        .ok()
        .and_then(|dirs| dirs[mode_slot(mode)].clone())
}

fn remember_dir(mode: Mode, path: &str) {
    if let Ok(mut dirs) = LAST_DIR.lock() {
        dirs[mode_slot(mode)] = Some(path.to_string());
    }
}

pub struct Browse {
    pub mode: Mode,
    pub extensions: Vec<String>,
    pub title: String,
    pub view: View,
    pub index: usize,
    pub loading: bool,
    pub error: Option<String>,
    /// Bumped per load so a slow, superseded listing can't overwrite a newer one.
    token: u64,
    /// The screen the browser was opened over, restored when it closes.
    back: Option<Screen>,
    on_pick: Option<OnPick>,
}

/// What the status line under the list says. Pure so it can be tested.
pub fn note_key(view: &View, loading: bool, error: bool) -> Option<&'static str> {
    if error {
        None
    } else if loading {
        Some("fbLoading")
    } else {
        match view {
            View::Folder(listing) if listing.truncated => Some("fbTruncated"),
            View::Folder(listing) if listing.entries.is_empty() => Some("fbEmpty"),
            _ => None,
        }
    }
}

/// The rows to draw: a window around the highlighted one so long folders stay on screen.
pub fn visible_window(index: usize, len: usize, size: usize) -> std::ops::Range<usize> {
    let start = index
        .min(len.saturating_sub(1))
        .saturating_sub(size / 2)
        .min(len.saturating_sub(size));
    start..(start + size).min(len)
}

impl Shelf {
    /// Opens the browser over the current screen. `on_pick` runs with the chosen
    /// path after the previous screen is back; cancelling just returns.
    pub fn open_browser(
        &mut self,
        mode: Mode,
        extensions: Vec<String>,
        title: String,
        on_pick: OnPick,
        cx: &mut Context<Self>,
    ) {
        if matches!(self.screen, Screen::Browse(_)) {
            return;
        }
        let back = std::mem::replace(&mut self.screen, Screen::Shelf);
        self.screen = Screen::Browse(Box::new(Browse {
            mode,
            extensions,
            title,
            view: View::Places(Vec::new()),
            index: 0,
            loading: true,
            error: None,
            token: 0,
            back: Some(back),
            on_pick: Some(on_pick),
        }));
        match last_dir(mode) {
            Some(path) => self.browse_load(PathBuf::from(path), None, true, cx),
            None => self.browse_places(cx),
        }
        cx.notify();
    }

    fn browse_mut(&mut self) -> Option<&mut Browse> {
        match &mut self.screen {
            Screen::Browse(browse) => Some(&mut **browse),
            _ => None,
        }
    }

    fn browse_places(&mut self, cx: &mut Context<Self>) {
        let Some(browse) = self.browse_mut() else {
            return;
        };
        browse.token += 1;
        browse.loading = true;
        browse.error = None;
        let token = browse.token;
        let task = cx.background_executor().spawn(async move { places() });
        cx.spawn(async move |this, cx| {
            let found = task.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(browse) = this.browse_mut()
                    && browse.token == token
                {
                    browse.view = View::Places(found);
                    browse.index = 0;
                    browse.loading = false;
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Loads a folder. `from` is the folder being left, so going up keeps it
    /// highlighted. `or_places` falls back to the starting points on failure
    /// (used for the remembered folder, which may be gone).
    fn browse_load(
        &mut self,
        path: PathBuf,
        from: Option<String>,
        or_places: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(browse) = self.browse_mut() else {
            return;
        };
        browse.token += 1;
        browse.loading = true;
        browse.error = None;
        let token = browse.token;
        let mode = browse.mode;
        let extensions = browse.extensions.clone();
        let task = cx
            .background_executor()
            .spawn(async move { list_dir(&path, mode == Mode::File, &extensions) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                let current = this.browse_mut().is_some_and(|b| b.token == token);
                if !current {
                    return;
                }
                match result {
                    Ok(listing) => {
                        remember_dir(mode, &listing.path);
                        let at = from
                            .as_ref()
                            .and_then(|from| listing.entries.iter().position(|e| &e.path == from));
                        if let Some(browse) = this.browse_mut() {
                            browse.index = at.map_or(0, |at| at + 1);
                            browse.view = View::Folder(listing);
                            browse.loading = false;
                        }
                    }
                    Err(_) if or_places => this.browse_places(cx),
                    Err(error) => {
                        if let Some(browse) = this.browse_mut() {
                            browse.error = Some(error);
                            browse.loading = false;
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn browse_open(&mut self, cx: &mut Context<Self>) {
        let up = self.t("fbUp");
        let Some(browse) = self.browse_mut() else {
            return;
        };
        let rows = build_rows(&browse.view, &up);
        let row = rows.get(browse.index);
        let leaving = match (&browse.view, row.map(|r| r.kind)) {
            (View::Folder(listing), Some(RowKind::Up)) => Some(listing.path.clone()),
            _ => None,
        };
        match action_for_row(row, browse.mode) {
            Some(Action::Load(path)) => self.browse_load(PathBuf::from(path), leaving, false, cx),
            Some(Action::Places) => self.browse_places(cx),
            Some(Action::Pick(path)) => self.browse_finish(Some(path), cx),
            None => {}
        }
    }

    fn browse_parent(&mut self, cx: &mut Context<Self>) {
        let Some(browse) = self.browse_mut() else {
            return;
        };
        match &browse.view {
            View::Places(_) => self.browse_finish(None, cx),
            View::Folder(Listing { parent, path, .. }) => match parent.clone() {
                Some(parent) => {
                    let from = Some(path.clone());
                    self.browse_load(PathBuf::from(parent), from, false, cx);
                }
                None => self.browse_places(cx),
            },
        }
    }

    fn browse_choose(&mut self, cx: &mut Context<Self>) {
        let Some(browse) = self.browse_mut() else {
            return;
        };
        if browse.mode != Mode::Folder {
            return;
        }
        if let View::Folder(listing) = &browse.view {
            let path = listing.path.clone();
            self.browse_finish(Some(path), cx);
        }
    }

    /// Closes the browser, restores the screen it covered, then reports the pick.
    fn browse_finish(&mut self, path: Option<String>, cx: &mut Context<Self>) {
        let Screen::Browse(mut browse) = std::mem::replace(&mut self.screen, Screen::Shelf) else {
            return;
        };
        self.screen = browse.back.take().unwrap_or(Screen::Shelf);
        if let (Some(path), Some(on_pick)) = (path, browse.on_pick.take()) {
            on_pick(self, path, cx);
        }
        cx.notify();
    }

    /// Hands over to the system dialog (for pointer users) and reports its pick.
    fn browse_system_dialog(&mut self, cx: &mut Context<Self>) {
        let Screen::Browse(mut browse) = std::mem::replace(&mut self.screen, Screen::Shelf) else {
            return;
        };
        self.screen = browse.back.take().unwrap_or(Screen::Shelf);
        let on_pick = browse.on_pick.take();
        let receiver = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: browse.mode == Mode::File,
            directories: browse.mode == Mode::Folder,
            multiple: false,
            prompt: Some(browse.title.clone().into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = receiver.await
                && let Some(path) = paths.into_iter().next()
                && let Some(on_pick) = on_pick
            {
                let path = path.to_string_lossy().to_string();
                let _ = this.update(cx, move |this, cx| on_pick(this, path, cx));
            }
        })
        .detach();
        cx.notify();
    }

    pub fn browse_cmd(&mut self, cmd: Cmd, cx: &mut Context<Self>) {
        let up = self.t("fbUp");
        let Some(browse) = self.browse_mut() else {
            return;
        };
        let len = build_rows(&browse.view, &up).len();
        // While a listing loads only back and cancel respond.
        if browse.loading && !matches!(cmd, Cmd::Back | Cmd::Settings) {
            return;
        }
        match cmd {
            Cmd::Up => browse.index = move_index(browse.index, -1, len),
            Cmd::Down => browse.index = move_index(browse.index, 1, len),
            Cmd::TabPrev => browse.index = move_index(browse.index, -(PAGE as isize), len),
            Cmd::TabNext => browse.index = move_index(browse.index, PAGE as isize, len),
            Cmd::Confirm | Cmd::Right => return self.browse_open(cx),
            Cmd::Left | Cmd::Back => return self.browse_parent(cx),
            Cmd::Space | Cmd::Cover => return self.browse_choose(cx),
            Cmd::Info => return self.browse_places(cx),
            Cmd::Settings => return self.browse_finish(None, cx),
            _ => return,
        }
        cx.notify();
    }

    pub fn browse_dialog(
        &self,
        browse: &Browse,
        pal: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let rows = build_rows(&browse.view, &self.t("fbUp"));
        let file_mode = browse.mode == Mode::File;
        let range = visible_window(browse.index, rows.len(), 9);
        let list: Vec<AnyElement> = range
            .map(|i| {
                let row = &rows[i];
                let active = i == browse.index;
                let marker = match row.kind {
                    RowKind::Up => "↑",
                    RowKind::Place | RowKind::Dir => "▸",
                    RowKind::File => "•",
                };
                div()
                    .id(("browse-row", i))
                    .flex()
                    .items_center()
                    .gap(px(14.0))
                    .px(px(20.0))
                    .py(px(10.0))
                    .rounded(px(12.0))
                    .border_2()
                    .border_color(rgb(if active { pal.signal } else { pal.panel_edge }))
                    .bg(rgb(pal.bg.1))
                    .text_size(px(24.0))
                    .cursor_pointer()
                    .text_color(if row.kind == RowKind::Up {
                        rgb(pal.muted)
                    } else {
                        rgb(pal.text)
                    })
                    .when(active, |d| d.font_weight(FontWeight::BOLD))
                    .child(div().w(px(24.0)).text_color(rgb(pal.signal)).child(marker))
                    .child(div().flex_1().overflow_hidden().child(row.label.clone()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(browse) = this.browse_mut() {
                            browse.index = i;
                        }
                        this.browse_cmd(Cmd::Confirm, cx);
                    }))
                    .into_any_element()
            })
            .collect();

        let location = match &browse.view {
            View::Folder(listing) => {
                i18n::tf(self.lang, "fbCurrent", &[("path", listing.path.clone())])
            }
            View::Places(_) => self.t("fbPlacesHint"),
        };
        let note = match (
            &browse.error,
            note_key(&browse.view, browse.loading, browse.error.is_some()),
        ) {
            (Some(error), _) => Some(error.clone()),
            (None, Some("fbTruncated")) => {
                let count = match &browse.view {
                    View::Folder(listing) => listing.entries.len(),
                    View::Places(_) => 0,
                };
                Some(i18n::tf(
                    self.lang,
                    "fbTruncated",
                    &[("count", count.to_string())],
                ))
            }
            (None, Some(key)) => Some(self.t(key)),
            (None, None) => None,
        };

        let in_folder = matches!(browse.view, View::Folder(_));
        let button = |id: &'static str, label: String, enabled: bool| {
            div()
                .id(id)
                .flex()
                .items_center()
                .justify_center()
                .px(px(22.0))
                .py(px(10.0))
                .rounded(px(12.0))
                .border_2()
                .border_color(rgb(pal.panel_edge))
                .bg(rgb(pal.bg.1))
                .text_size(px(21.0))
                .font_weight(FontWeight::BOLD)
                .text_color(if enabled {
                    rgb(pal.text)
                } else {
                    rgb(pal.muted)
                })
                .when(enabled, |d| d.cursor_pointer())
                .when(!enabled, |d| d.opacity(0.55))
                .child(label)
        };
        let mut actions = div().flex().flex_wrap().gap(px(14.0));
        if !file_mode {
            actions = actions.child(
                button("browse-choose", self.t("fbChooseHere"), in_folder)
                    .on_click(cx.listener(|this, _, _, cx| this.browse_cmd(Cmd::Space, cx))),
            );
        }
        actions = actions
            .child(
                button("browse-places", self.t("fbPlaces"), true)
                    .on_click(cx.listener(|this, _, _, cx| this.browse_cmd(Cmd::Info, cx))),
            )
            .child(
                button("browse-system", self.t("fbSystemDialog"), true)
                    .on_click(cx.listener(|this, _, _, cx| this.browse_system_dialog(cx))),
            )
            .child(
                button("browse-cancel", self.t("fbCancel"), true)
                    .on_click(cx.listener(|this, _, _, cx| this.browse_cmd(Cmd::Settings, cx))),
            );

        let hint = if self.pad.connected {
            self.tf(
                if file_mode {
                    "fbHintPadFile"
                } else {
                    "fbHintPad"
                },
                &[
                    ("open", controller::label(0, self.scheme).to_string()),
                    ("back", controller::label(1, self.scheme).to_string()),
                    ("choose", controller::label(3, self.scheme).to_string()),
                    ("places", controller::label(2, self.scheme).to_string()),
                    ("cancel", controller::label(9, self.scheme).to_string()),
                ],
            )
        } else {
            self.t(if file_mode {
                "fbHintKeysFile"
            } else {
                "fbHintKeys"
            })
        };

        let body = div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .w(px(900.0))
            .child(self.eyebrow_title(
                pal,
                self.t(if file_mode {
                    "fbEyebrowFile"
                } else {
                    "fbEyebrowFolder"
                }),
                browse.title.clone(),
            ))
            .child(
                div()
                    .text_size(px(20.0))
                    .text_color(rgb(pal.muted))
                    .child(location),
            )
            .child(div().flex().flex_col().gap(px(8.0)).children(list))
            .child(
                div()
                    .min_h(px(26.0))
                    .text_size(px(20.0))
                    .text_color(rgb(pal.signal))
                    .child(note.unwrap_or_default()),
            )
            .child(actions)
            .child(self.hint_line(pal, hint))
            .into_any_element();
        self.overlay(pal, body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gspot_browse::BrowseEntry;

    fn listing(entries: usize, truncated: bool) -> Listing {
        Listing {
            path: "C:\\Games".into(),
            parent: Some("C:\\".into()),
            truncated,
            entries: (0..entries)
                .map(|i| BrowseEntry {
                    name: format!("e{i}"),
                    path: format!("C:\\Games\\e{i}"),
                    is_dir: true,
                })
                .collect(),
        }
    }

    #[test]
    fn the_status_line_follows_what_the_list_is_doing() {
        let folder = View::Folder(listing(3, false));
        assert_eq!(note_key(&folder, true, false), Some("fbLoading"));
        assert_eq!(note_key(&folder, false, false), None);
        assert_eq!(note_key(&folder, true, true), None);
        assert_eq!(
            note_key(&View::Folder(listing(3, true)), false, false),
            Some("fbTruncated")
        );
        assert_eq!(
            note_key(&View::Folder(listing(0, false)), false, false),
            Some("fbEmpty")
        );
        assert_eq!(note_key(&View::Places(Vec::new()), false, false), None);
    }

    #[test]
    fn the_visible_window_follows_the_highlight_and_stays_in_range() {
        assert_eq!(visible_window(0, 20, 9), 0..9);
        assert_eq!(visible_window(10, 20, 9), 6..15);
        assert_eq!(visible_window(19, 20, 9), 11..20);
        assert_eq!(visible_window(0, 3, 9), 0..3);
        assert_eq!(visible_window(0, 0, 9), 0..0);
    }

    #[test]
    fn every_browser_string_exists_in_both_languages() {
        for lang in [i18n::Lang::En, i18n::Lang::Vi] {
            for key in [
                "fbEyebrowFolder",
                "fbEyebrowFile",
                "fbPlacesHint",
                "fbUp",
                "fbEmpty",
                "fbLoading",
                "fbChooseHere",
                "fbPlaces",
                "fbSystemDialog",
                "fbCancel",
                "fbHintKeys",
                "fbHintKeysFile",
            ] {
                assert_ne!(i18n::t(lang, key), key, "{key}");
            }
            let pad = i18n::tf(
                lang,
                "fbHintPad",
                &[
                    ("open", "A".into()),
                    ("back", "B".into()),
                    ("choose", "Y".into()),
                    ("places", "X".into()),
                    ("cancel", "Menu".into()),
                ],
            );
            assert!(pad.contains('A') && pad.contains('Y') && pad.contains("Menu"));
            let counts = i18n::tf(lang, "fbTruncated", &[("count", "3000".into())]);
            assert!(counts.contains("3000"));
            let here = i18n::tf(lang, "fbCurrent", &[("path", "C:\\x".into())]);
            assert!(here.contains("C:\\x"));
        }
    }
}
