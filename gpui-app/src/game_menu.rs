//! The per-game menu on the shelf: Play, Move, Remove from G-Spot, Uninstall.
//! Opened with Select (or the backtick key); every entry reuses an existing
//! flow, so the dedicated Uninstall key is gone.

use crate::{Cmd, Screen, Shelf, theme::Palette};
use gpui::{AnyElement, Context, FontWeight, Window, div, prelude::*, px, rgb};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuEntry {
    Play,
    Move,
    Remove,
    Uninstall,
}

impl MenuEntry {
    fn label_key(self) -> &'static str {
        match self {
            MenuEntry::Play => "menuPlay",
            MenuEntry::Move => "menuMove",
            MenuEntry::Remove => "menuRemove",
            MenuEntry::Uninstall => "uninstall",
        }
    }
}

/// The entries offered for a game: Play only when it can launch, Move only
/// when there is something to reorder against.
pub fn entries(ready: bool, games: usize) -> Vec<MenuEntry> {
    let mut entries = Vec::with_capacity(4);
    if ready {
        entries.push(MenuEntry::Play);
    }
    if games >= 2 {
        entries.push(MenuEntry::Move);
    }
    entries.push(MenuEntry::Remove);
    entries.push(MenuEntry::Uninstall);
    entries
}

impl Shelf {
    fn menu_entries(&self) -> Vec<MenuEntry> {
        entries(self.is_ready_selected(), self.games.len())
    }

    /// Opens the menu for the focused game (not the Add card).
    pub fn open_game_menu(&mut self, cx: &mut Context<Self>) {
        if self.index >= self.games.len() {
            return;
        }
        self.set_screen(Screen::GameMenu(0), cx);
    }

    pub fn game_menu_cmd(
        &mut self,
        cmd: Cmd,
        choice: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let entries = self.menu_entries();
        let choice = choice.min(entries.len() - 1);
        match cmd {
            Cmd::Up | Cmd::Down | Cmd::Left | Cmd::Right => {
                let delta = if matches!(cmd, Cmd::Up | Cmd::Left) {
                    -1
                } else {
                    1
                };
                let next = (choice as isize + delta).rem_euclid(entries.len() as isize) as usize;
                if next != choice {
                    self.audio.play_switch(self.theme.key(), &self.audio_prefs);
                }
                self.set_screen(Screen::GameMenu(next), cx);
            }
            Cmd::Confirm | Cmd::Space => self.run_menu_entry(entries[choice], window, cx),
            Cmd::Back | Cmd::Menu => self.set_screen(Screen::Shelf, cx),
            _ => {}
        }
    }

    pub fn run_menu_entry(
        &mut self,
        entry: MenuEntry,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.set_screen(Screen::Shelf, cx);
        match entry {
            MenuEntry::Play => self.activate(window, cx),
            MenuEntry::Move => self.start_reorder(cx),
            MenuEntry::Uninstall => self.open_manage(cx),
            MenuEntry::Remove => {
                // The same dialog, already on its "remove?" confirmation.
                self.open_manage(cx);
                if let Screen::Manage(m) = &mut self.screen {
                    m.confirm_remove = true;
                }
            }
        }
    }

    pub fn game_menu_dialog(
        &self,
        choice: usize,
        pal: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let entries = self.menu_entries();
        let choice = choice.min(entries.len() - 1);
        let title = self
            .selected()
            .map(|game| game.title.clone())
            .unwrap_or_default();
        let buttons: Vec<AnyElement> = entries
            .iter()
            .enumerate()
            .map(|(index, entry)| {
                let entry = *entry;
                self.dialog_button(
                    pal,
                    format!("game-menu-{index}"),
                    self.t(entry.label_key()),
                    choice == index,
                    entry == MenuEntry::Uninstall,
                    false,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.run_menu_entry(entry, window, cx);
                }))
                .into_any_element()
            })
            .collect();
        let body = div()
            .flex()
            .flex_col()
            .gap(px(18.0))
            .min_w(px(560.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(18.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(pal.signal))
                            .child(self.t("menuTitle")),
                    )
                    .child(
                        div()
                            .max_w(px(1000.0))
                            .text_size(px(34.0))
                            .line_height(px(42.0))
                            .font_weight(FontWeight::BLACK)
                            .line_clamp(2)
                            .child(title),
                    ),
            )
            .child(div().flex().flex_col().gap(px(14.0)).children(buttons))
            .child(self.hint_line(pal, self.open_menu_hint()))
            .into_any_element();
        self.overlay(pal, body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn play_and_move_appear_only_when_they_can_work() {
        assert_eq!(
            entries(true, 3),
            vec![
                MenuEntry::Play,
                MenuEntry::Move,
                MenuEntry::Remove,
                MenuEntry::Uninstall
            ]
        );
        assert_eq!(
            entries(false, 1),
            vec![MenuEntry::Remove, MenuEntry::Uninstall]
        );
    }
}
