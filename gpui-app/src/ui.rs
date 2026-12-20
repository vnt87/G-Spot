//! Rendering: header, hero, card row, footer hints and every dialog.

use crate::{
    Busy, Choice, Cmd, ExitChoice, IgnoredList, Manage, Picker, PlanState, Review, Screen, Search,
    Shelf,
    controller::{self, Battery},
    flows,
    library::Game,
    platform,
    theme::Palette,
};
use gpui::{
    Animation, AnimationExt, AnyElement, Context, FontWeight, Hsla, KeyDownEvent, MouseButton,
    ObjectFit, Window, div, img, linear_color_stop, linear_gradient, prelude::*, px, rgb, svg,
};
use std::time::Duration;

pub fn color(hex: &str) -> Hsla {
    let value = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0x888888);
    rgb(value).into()
}

pub fn with_alpha(mut c: Hsla, alpha: f32) -> Hsla {
    c.a = alpha;
    c
}

/// Light or dark text, whichever reads better on `hex` (by luminance).
/// Width of an unfocused card `d` places from the focused one.
pub(crate) fn near_width(d: usize) -> f32 {
    let k = match d {
        0 | 1 => 1.0,
        2 => 0.92,
        _ => 0.84,
    };
    210.0 * k
}

/// How many cards to draw on each side of the focused one so the row reaches
/// both window edges. The outermost card may be clipped by the edge.
pub(crate) fn cards_per_side(viewport_width: f32) -> usize {
    const FOCUS_HALF: f32 = 135.0;
    const GAP: f32 = 28.0;
    let half = viewport_width / 2.0;
    let mut edge = FOCUS_HALF + GAP;
    let mut per_side = 0;
    let mut d = 1;
    while edge < half && d < 40 {
        per_side = d;
        edge += near_width(d) + GAP;
        d += 1;
    }
    per_side.max(3)
}

pub fn ink_for(hex: &str) -> Hsla {
    let v = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0x888888);
    let (r, g, b) = (
        (v >> 16 & 255) as f32,
        (v >> 8 & 255) as f32,
        (v & 255) as f32,
    );
    let luminance = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    if luminance > 150.0 {
        rgb(0x14161B).into()
    } else {
        rgb(0xFFFFFF).into()
    }
}

fn source_key(game: &Game) -> &'static str {
    if game.id.starts_with("steam-") {
        "sourceSteam"
    } else if game.id.starts_with("epic-") {
        "sourceEpicGames"
    } else if game.id.starts_with("gog-") {
        "sourceGog"
    } else {
        "sourceCustom"
    }
}

fn source_icon(game: &Game) -> &'static str {
    if game.id.starts_with("steam-") {
        "source-icons/steam.svg"
    } else if game.id.starts_with("epic-") {
        "source-icons/epic-games.svg"
    } else if game.id.starts_with("gog-") {
        "source-icons/gog.svg"
    } else {
        "source-icons/executable.svg"
    }
}

/// Brand tint for each source mark; custom executables use the theme colour.
fn source_tint(game: &Game, fallback: u32) -> u32 {
    if game.id.starts_with("steam-") {
        0x66C0F4
    } else if game.id.starts_with("epic-") {
        0xE8E8E8
    } else if game.id.starts_with("gog-") {
        0xB57BEE
    } else {
        fallback
    }
}

pub(crate) fn mark_for(title: &str) -> String {
    title
        .chars()
        .find(|c| c.is_alphanumeric())
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_else(|| "?".into())
}

/// How prominent a card is. GPUI has no 3D transforms, so depth is suggested by
/// shrinking and dimming cards the further they are from the focus.
#[derive(Clone, Copy)]
enum Role {
    Focus,
    /// Distance from the focused card, 1 or more.
    Near(usize),
    /// The card picked up while rearranging.
    Lifted,
}

/// One position in the card row.
#[derive(Clone, Copy)]
enum Slot {
    Game(usize),
    Add,
    /// Rearranging: where the lifted card will land.
    Gap,
}

impl Shelf {
    // ---- small building blocks ----

    pub(crate) fn kbd(&self, pal: &Palette, text: impl Into<String>) -> AnyElement {
        div()
            .px(px(10.0))
            .py(px(2.0))
            .rounded(px(8.0))
            .border_2()
            .border_color(rgb(pal.muted))
            .text_color(rgb(pal.text))
            .text_size(px(18.0))
            .font_weight(FontWeight::BOLD)
            .child(text.into())
            .into_any_element()
    }

    /// A controller button, tinted like the real face button.
    pub(crate) fn pad_button(&self, pal: &Palette, index: usize) -> AnyElement {
        let label = controller::label(index, self.scheme);
        match controller::face_color(index, self.scheme) {
            Some(tint) => div()
                .min_w(px(30.0))
                .h(px(30.0))
                .px(px(6.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(999.0))
                .bg(rgb(tint))
                .text_color(rgb(0xFFFFFF))
                .text_size(px(18.0))
                .font_weight(FontWeight::BLACK)
                .child(label)
                .into_any_element(),
            None => self.kbd(pal, label),
        }
    }

    pub(crate) fn hint(&self, key: AnyElement, label: String, pal: &Palette) -> AnyElement {
        div()
            .flex()
            .items_center()
            .gap(px(10.0))
            .child(key)
            .child(
                div()
                    .text_size(px(19.0))
                    .text_color(rgb(pal.muted))
                    .child(label),
            )
            .into_any_element()
    }

    fn footer(&self, pal: &Palette) -> AnyElement {
        let pad = self.pad.connected;
        let mut hints: Vec<AnyElement> = Vec::new();
        match &self.screen {
            Screen::Reorder(r) => {
                hints.push(self.hint(
                    self.kbd(pal, if pad { "D-pad ← →" } else { "← →" }),
                    self.t("move"),
                    pal,
                ));
                hints.push(self.hint(
                    self.kbd(pal, if pad { "D-pad ↓ / A" } else { "↓ / Enter" }),
                    self.t(if r.saving { "reorderSaving" } else { "drop" }),
                    pal,
                ));
                hints.push(self.hint(
                    self.kbd(pal, if pad { "B" } else { "Esc" }),
                    self.t("cancel"),
                    pal,
                ));
            }
            Screen::Settings => {
                hints.push(self.hint(
                    self.kbd(pal, if pad { "LB / RB" } else { "PgUp / PgDn" }),
                    self.t("switchTab"),
                    pal,
                ));
                hints.push(self.hint(
                    self.kbd(pal, if pad { "D-pad ← →" } else { "← →" }),
                    self.t("choose"),
                    pal,
                ));
                hints.push(self.hint(
                    self.kbd(pal, if pad { "D-pad ↑ ↓" } else { "↑ ↓" }),
                    self.t("move"),
                    pal,
                ));
                let back = if pad {
                    self.pad_button(pal, 1)
                } else {
                    self.kbd(pal, "Esc")
                };
                hints.push(self.hint(back, self.t("back"), pal));
            }
            Screen::Downloads => {
                hints.push(self.hint(
                    self.kbd(pal, if pad { "D-pad ↑ ↓" } else { "↑ ↓" }),
                    self.t("move"),
                    pal,
                ));
                hints.push(self.hint(
                    self.kbd(pal, if pad { "D-pad ← →" } else { "← →" }),
                    self.t("choose"),
                    pal,
                ));
                let activate = if pad {
                    self.pad_button(pal, 0)
                } else {
                    self.kbd(pal, "Enter")
                };
                hints.push(self.hint(activate, self.t("downloadActivate"), pal));
                let back = if pad {
                    self.pad_button(pal, 1)
                } else {
                    self.kbd(pal, "Esc")
                };
                hints.push(self.hint(back, self.t("back"), pal));
            }
            _ if self.mode == crate::discovery::Mode::Discovery => {
                hints.extend(self.discovery_hints(pal));
            }
            _ => {
                let action = if self.running.is_some() {
                    self.t("starting")
                } else {
                    match self.selected() {
                        Some(g) if g.ready() => self.t("play"),
                        Some(_) => self.t("linkProgram"),
                        None => self.t("add"),
                    }
                };
                let confirm = if pad {
                    self.pad_button(pal, 0)
                } else {
                    self.kbd(pal, "Enter")
                };
                hints.push(self.hint(confirm, action, pal));
                if self.selected().is_some() {
                    let cover = if pad {
                        self.pad_button(pal, 3)
                    } else {
                        self.kbd(pal, "C")
                    };
                    hints.push(self.hint(cover, self.t("cover"), pal));
                }
                if let Some(game) = self.selected()
                    && self.sync.config.enabled
                    && gspot_savesync::eligible(&game.id, &game.exe)
                {
                    hints.push(self.hint(
                        self.kbd(pal, if pad { "R3" } else { "S" }),
                        self.t("saveSyncHint"),
                        pal,
                    ));
                }
                hints.push(self.hint(
                    self.kbd(pal, if pad { "Start" } else { "," }),
                    self.t("settings"),
                    pal,
                ));
                hints.push(self.hint(
                    self.kbd(pal, if pad { "Select" } else { "`" }),
                    self.t("menuTitle"),
                    pal,
                ));
                hints.push(self.hint(
                    self.kbd(pal, if pad { "RB" } else { "PgDn" }),
                    self.t("modeDiscovery"),
                    pal,
                ));
                hints.push(self.hint(
                    self.kbd(pal, if pad { "D-pad ↑" } else { "↑" }),
                    self.t("rearrange"),
                    pal,
                ));
                hints.push(self.hint(
                    self.kbd(pal, if pad { "B" } else { "Esc" }),
                    self.t("exit"),
                    pal,
                ));
            }
        }
        let mute = self.t(if self.audio_prefs.bgm_enabled {
            "muteBgmHint"
        } else {
            "unmuteBgmHint"
        });
        hints.push(self.hint(
            self.kbd(
                pal,
                if pad {
                    self.t("muteButton")
                } else {
                    "M".to_string()
                },
            ),
            mute,
            pal,
        ));
        if pad {
            hints.push(self.hint(self.pad_button(pal, 2), self.t("controllerInfo"), pal));
        }
        div()
            .flex()
            .flex_nowrap()
            .justify_center()
            .items_center()
            .gap(px(30.0))
            .pb(px(26.0))
            .children(hints)
            .into_any_element()
    }

    fn header(&self, pal: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let in_settings = matches!(self.screen, Screen::Settings);
        let in_downloads = matches!(self.screen, Screen::Downloads);
        let active_downloads = self
            .download_jobs
            .iter()
            .filter(|job| job.state != "installed")
            .count();
        let (h, m) = platform::local_time();
        let pad = self.pad.connected;
        div()
            .flex()
            .justify_between()
            .items_center()
            .px(px(64.0))
            .pt(px(32.0))
            .child(
                div()
                    .text_size(px(24.0))
                    .font_weight(FontWeight::BLACK)
                    .text_color(rgb(pal.signal))
                    .child("G-Spot"),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(20.0))
                    .child(self.mode_tabs(pal, cx))
                    .child(
                        div()
                            .id("input-status")
                            .px(px(18.0))
                            .py(px(8.0))
                            .rounded(px(999.0))
                            .border_2()
                            .border_color(rgb(if pad { pal.signal } else { pal.panel_edge }))
                            .text_size(px(19.0))
                            .text_color(rgb(if pad { pal.text } else { pal.muted }))
                            .when(pad, |d| d.cursor_pointer())
                            .child(self.t(if pad {
                                "controllerMode"
                            } else {
                                "keyboardMode"
                            }))
                            .on_click(cx.listener(|this, _, _, cx| this.open_controller(cx))),
                    )
                    .child(
                        div()
                            .id("downloads-button")
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .px(px(22.0))
                            .py(px(8.0))
                            .rounded(px(999.0))
                            .border_2()
                            .border_color(rgb(if in_downloads {
                                pal.signal
                            } else {
                                pal.panel_edge
                            }))
                            .text_size(px(20.0))
                            .font_weight(FontWeight::BOLD)
                            .cursor_pointer()
                            .child(self.t("downloads"))
                            .when(active_downloads > 0, |d| {
                                d.child(
                                    div()
                                        .min_w(px(30.0))
                                        .h(px(30.0))
                                        .px(px(8.0))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .rounded(px(999.0))
                                        .bg(rgb(pal.signal))
                                        .text_color(rgb(0x0B0D12))
                                        .text_size(px(16.0))
                                        .font_weight(FontWeight::BLACK)
                                        .child(active_downloads.to_string()),
                                )
                            })
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_downloads(cx))),
                    )
                    .child(
                        div()
                            .id("menu-button")
                            .px(px(22.0))
                            .py(px(8.0))
                            .rounded(px(999.0))
                            .border_2()
                            .border_color(rgb(if in_settings {
                                pal.signal
                            } else {
                                pal.panel_edge
                            }))
                            .text_size(px(20.0))
                            .font_weight(FontWeight::BOLD)
                            .cursor_pointer()
                            .child(self.t("settings"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                let cmd = Cmd::Settings;
                                if matches!(this.screen, Screen::Downloads) {
                                    this.open_settings(cx);
                                } else if matches!(this.screen, Screen::Shelf | Screen::Settings) {
                                    this.command(cmd, window, cx);
                                }
                            })),
                    )
                    .child(
                        div()
                            .text_size(px(22.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(pal.muted))
                            .child(platform::format_clock(self.lang, h, m)),
                    ),
            )
            .into_any_element()
    }

    fn hero(&self, pal: &Palette) -> AnyElement {
        let (title, developer, blurb, status) = match self.selected() {
            Some(g) => {
                let status = if g.ready() {
                    self.t("onThisPc")
                } else if !g.exe.is_empty() {
                    self.t("programMissing")
                } else {
                    self.t("notLinked")
                };
                (
                    g.title.clone(),
                    g.developer.clone(),
                    g.blurb.clone(),
                    Some(status),
                )
            }
            None => (self.t("addGame"), String::new(), self.t("addBlurb"), None),
        };
        let source = self.selected().map(|g| {
            (
                self.t(source_key(g)),
                source_icon(g),
                source_tint(g, pal.signal),
            )
        });
        let dlc = self
            .selected()
            .and_then(|g| self.dlc_counts.get(&g.id).copied())
            .filter(|n| *n > 0);
        // Long titles shrink so they stay within one or two lines.
        let title_size = match title.chars().count() {
            0..=14 => 96.0,
            15..=26 => 72.0,
            27..=44 => 54.0,
            _ => 42.0,
        };
        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .px(px(64.0))
            .pt(px(28.0))
            .h(px(330.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(14.0))
                    .text_size(px(20.0))
                    .text_color(rgb(pal.muted))
                    .when_some(source, |d, (label, icon, tint)| {
                        d.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .px(px(14.0))
                                .py(px(4.0))
                                .rounded(px(999.0))
                                .border_2()
                                .border_color(rgb(pal.signal))
                                .text_color(rgb(pal.signal))
                                .font_weight(FontWeight::BOLD)
                                .child(svg().path(icon).size(px(22.0)).text_color(rgb(tint)))
                                .child(label),
                        )
                    })
                    .when_some(status, |d, status| d.child(status))
                    .when_some(dlc, |d, n| {
                        let key = if n == 1 {
                            "installedDlc"
                        } else {
                            "installedDlcs"
                        };
                        d.child(self.tf(key, &[("count", n.to_string())]))
                    }),
            )
            .child(
                div()
                    .text_size(px(title_size))
                    .line_height(px(title_size * 1.2))
                    .font_weight(FontWeight::BLACK)
                    .line_clamp(2)
                    .child(title),
            )
            .when(!developer.is_empty(), |d| {
                d.child(
                    div()
                        .text_size(px(26.0))
                        .text_color(rgb(pal.muted))
                        .child(developer),
                )
            })
            .child(
                div()
                    .max_w(px(900.0))
                    .text_size(px(24.0))
                    .text_color(rgb(pal.muted))
                    .line_clamp(3)
                    .child(blurb),
            )
            .into_any_element()
    }

    fn card(
        &self,
        slot: Slot,
        role: Role,
        number: usize,
        pal: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let selected = matches!(role, Role::Focus | Role::Lifted);
        let (w, h) = match role {
            Role::Focus => (270.0, 405.0),
            Role::Lifted => (210.0, 315.0),
            Role::Near(d) => (near_width(d), near_width(d) * 1.5),
        };
        let dim = match role {
            Role::Near(d) => 0.62 - 0.07 * d.saturating_sub(1).min(3) as f32,
            _ => 1.0,
        };
        let ring: Hsla = rgb(pal.signal).into();
        let hover_ring = with_alpha(ring, 0.55);
        let click_index = match slot {
            Slot::Game(i) => Some(i),
            Slot::Add => Some(self.games.len()),
            Slot::Gap => None,
        };
        let base = div()
            .id(("card", click_index.unwrap_or(usize::MAX)))
            .relative()
            .flex()
            .flex_col()
            .justify_end()
            .flex_none()
            .w(px(w))
            .h(px(h))
            .rounded(px(18.0))
            .overflow_hidden()
            .p(px(18.0))
            .when(dim < 1.0, |d| d.opacity(dim))
            .when_some(click_index, |d, index| {
                d.cursor_pointer().on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        if !matches!(this.screen, Screen::Shelf) {
                            return;
                        }
                        if let Some(index) = crate::pointer_selection(this.index, index) {
                            let dir = if index > this.index { 1 } else { -1 };
                            this.select(index, dir, cx);
                        }
                    }),
                )
            });

        match slot {
            Slot::Gap => base
                .items_center()
                // Label at the bottom, clear of the lifted card above.
                .justify_end()
                .pb(px(8.0))
                .border_4()
                .border_dashed()
                .border_color(ring)
                .text_color(rgb(pal.signal))
                .child(
                    div()
                        .text_size(px(30.0))
                        .font_weight(FontWeight::BOLD)
                        .child(self.t("drop")),
                )
                .into_any_element(),
            Slot::Add => base
                .items_center()
                .justify_center()
                .bg(rgb(pal.panel))
                .border_4()
                .border_color(if selected {
                    ring
                } else {
                    with_alpha(rgb(pal.muted).into(), 0.45)
                })
                .hover(|style| style.border_color(if selected { ring } else { hover_ring }))
                .text_color(rgb(pal.text))
                .child(
                    div()
                        .text_size(px(80.0))
                        .font_weight(FontWeight::LIGHT)
                        .child("+"),
                )
                .child(
                    div()
                        .text_size(px(22.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(self.t("add")),
                )
                .into_any_element(),
            Slot::Game(i) => {
                let game = &self.games[i];
                let accent = color(&game.accent);
                let cover = self.covers.get(&game.id).cloned();
                let hide_labels = self.hide_labels() && cover.is_some();
                let ink = if cover.is_some() {
                    rgb(0xFFFFFF).into()
                } else {
                    ink_for(&game.accent)
                };
                base.bg(linear_gradient(
                    160.0,
                    linear_color_stop(accent, 0.0),
                    linear_color_stop(with_alpha(accent, 0.55), 1.0),
                ))
                .border_4()
                .border_color(if selected {
                    ring
                } else {
                    with_alpha(accent, 0.0)
                })
                .hover(|style| style.border_color(if selected { ring } else { hover_ring }))
                .text_color(ink)
                .when_some(cover.clone(), |d, image| {
                    d.child(
                        img(image)
                            .absolute()
                            .top_0()
                            .left_0()
                            .size_full()
                            .object_fit(ObjectFit::Cover),
                    )
                    .when(!hide_labels, |d| {
                        // Keep titles readable over any artwork.
                        d.child(
                            div()
                                .absolute()
                                .left_0()
                                .right_0()
                                .bottom_0()
                                .h(px(170.0))
                                .bg(linear_gradient(
                                    180.0,
                                    linear_color_stop(with_alpha(rgb(0x000000).into(), 0.0), 0.0),
                                    linear_color_stop(with_alpha(rgb(0x000000).into(), 0.84), 1.0),
                                )),
                        )
                    })
                })
                .when(cover.is_none(), |d| {
                    d.child(
                        div()
                            .absolute()
                            .top(px(26.0))
                            .left(px(18.0))
                            .text_size(px(if selected { 150.0 } else { 110.0 }))
                            .font_weight(FontWeight::BLACK)
                            .opacity(0.28)
                            .child(mark_for(&game.title)),
                    )
                })
                .child(
                    div()
                        .absolute()
                        .top(px(10.0))
                        .left(px(14.0))
                        .text_size(px(16.0))
                        .font_weight(FontWeight::BOLD)
                        .opacity(0.85)
                        .child(format!("{number:02}")),
                )
                .when_some(self.sync_badge(&game.id), |d, text| {
                    d.child(
                        div()
                            .absolute()
                            .top(px(40.0))
                            .right(px(10.0))
                            .px(px(10.0))
                            .py(px(2.0))
                            .rounded(px(999.0))
                            .bg(with_alpha(rgb(0x000000).into(), 0.62))
                            .text_color(rgb(0xFFFFFF))
                            .text_size(px(13.0))
                            .font_weight(FontWeight::BOLD)
                            .child(text),
                    )
                })
                .when(!game.ready(), |d| {
                    d.child(
                        div()
                            .absolute()
                            .top(px(8.0))
                            .right(px(10.0))
                            .px(px(12.0))
                            .py(px(3.0))
                            .rounded(px(999.0))
                            .bg(rgb(pal.signal))
                            .text_color(rgb(pal.on_signal))
                            .text_size(px(15.0))
                            .font_weight(FontWeight::BOLD)
                            .child(self.t("link")),
                    )
                })
                .when(!hide_labels, |d| {
                    d.child(
                        div()
                            .text_size(px(if selected { 26.0 } else { 21.0 }))
                            .font_weight(FontWeight::BOLD)
                            .line_clamp(2)
                            .child(game.title.clone()),
                    )
                    .when(!game.developer.is_empty(), |d| {
                        d.child(
                            div()
                                .text_size(px(if selected { 18.0 } else { 15.0 }))
                                .opacity(0.8)
                                .line_clamp(1)
                                .child(game.developer.clone()),
                        )
                    })
                })
                .into_any_element()
            }
        }
    }

    /// The card row, centred on the focused card and wrapping like the selection does.
    fn card_row(&self, pal: &Palette, viewport_width: f32, cx: &mut Context<Self>) -> AnyElement {
        let mut slots: Vec<Slot> = Vec::new();

        let center: usize = match &self.screen {
            Screen::Reorder(r) => {
                let remaining: Vec<usize> = (0..self.games.len())
                    .filter(|i| self.games[*i].id != r.game_id)
                    .collect();
                for (pos, game_index) in remaining.iter().enumerate() {
                    if pos == r.slot {
                        slots.push(Slot::Gap);
                    }
                    slots.push(Slot::Game(*game_index));
                }
                if r.slot >= remaining.len() {
                    slots.push(Slot::Gap);
                }
                slots
                    .iter()
                    .position(|s| matches!(s, Slot::Gap))
                    .unwrap_or(0)
            }
            _ => {
                slots.extend((0..self.games.len()).map(Slot::Game));
                slots.push(Slot::Add);
                self.index
            }
        };

        let count = slots.len();
        let visible = count.min(2 * cards_per_side(viewport_width) + 1) as isize;
        let reordering = matches!(self.screen, Screen::Reorder(_));
        let cards: Vec<AnyElement> = (-(visible / 2)..(visible - visible / 2))
            .map(|offset| {
                let at = (center as isize + offset).rem_euclid(count as isize) as usize;
                let slot = slots[at];
                let number = match slot {
                    Slot::Game(i) => i + 1,
                    _ => 0,
                };
                let focused = if reordering {
                    matches!(slot, Slot::Gap)
                } else {
                    offset == 0
                };
                let role = if focused {
                    Role::Focus
                } else {
                    Role::Near(offset.unsigned_abs().max(1))
                };
                self.card(slot, role, number, pal, cx)
            })
            .collect();

        let row = div()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(28.0))
            .children(cards);
        let animate = self.motion && self.anim_epoch > 0 && !reordering;
        let epoch = self.anim_epoch;
        let dir = self.anim_dir;

        // The picked-up card floats above the row, with a shadow and a short raise.
        let lifted: Option<AnyElement> = match &self.screen {
            Screen::Reorder(r) => self.games.iter().position(|g| g.id == r.game_id).map(|i| {
                let card = self.card(Slot::Game(i), Role::Lifted, i + 1, pal, cx);
                let wrap = div()
                    .absolute()
                    .top(px(0.0))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(div().rounded(px(18.0)).shadow_lg().child(card));
                if self.motion {
                    wrap.with_animation(
                        ("lift", r.original),
                        Animation::new(Duration::from_millis(460))
                            .with_easing(|d| 1.0 - (1.0 - d).powi(5)),
                        |wrap, t| wrap.mt(px(70.0 * (1.0 - t))).opacity(0.4 + 0.6 * t),
                    )
                    .into_any_element()
                } else {
                    wrap.into_any_element()
                }
            }),
            _ => None,
        };

        div()
            .relative()
            .flex()
            .flex_1()
            .when(reordering, |d| d.items_end().pb(px(36.0)))
            .when(!reordering, |d| d.items_center())
            .justify_center()
            .overflow_hidden()
            .when_some(lifted, |d, lifted| d.child(lifted))
            .child(if animate {
                // Short, direction-aware shuffle when the selection changes.
                row.with_animation(
                    ("shuffle", epoch),
                    Animation::new(Duration::from_millis(220))
                        .with_easing(|d| 1.0 - (1.0 - d).powi(5)),
                    move |row, t| row.ml(px(dir * 90.0 * (1.0 - t))).opacity(0.55 + 0.45 * t),
                )
                .into_any_element()
            } else {
                row.into_any_element()
            })
            .into_any_element()
    }

    // ---- dialogs ----

    pub(crate) fn overlay(&self, pal: &Palette, body: AnyElement) -> AnyElement {
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(with_alpha(rgb(0x000000).into(), 0.74))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(18.0))
                    .max_w(px(1100.0))
                    .p(px(44.0))
                    .rounded(px(24.0))
                    .bg(rgb(pal.panel))
                    .border_2()
                    .border_color(rgb(pal.panel_edge))
                    .text_color(rgb(pal.text))
                    .child(body),
            )
            .into_any_element()
    }

    pub(crate) fn dialog_button(
        &self,
        pal: &Palette,
        id: String,
        label: String,
        active: bool,
        danger: bool,
        disabled: bool,
    ) -> gpui::Stateful<gpui::Div> {
        let edge = if danger { 0xE25B45 } else { pal.signal };
        div()
            .id(gpui::SharedString::from(id))
            .flex()
            .flex_1()
            .items_center()
            .justify_center()
            .px(px(40.0))
            .py(px(16.0))
            .rounded(px(14.0))
            .text_size(px(26.0))
            .font_weight(FontWeight::BOLD)
            .when(!disabled, |d| d.cursor_pointer())
            .border_4()
            .border_color(rgb(if active { edge } else { pal.panel_edge }))
            .bg(rgb(pal.bg.1))
            .text_color(if disabled {
                rgb(pal.muted)
            } else {
                rgb(pal.text)
            })
            .when(disabled, |d| d.opacity(0.55))
            .child(label)
    }

    pub(crate) fn eyebrow_title(
        &self,
        pal: &Palette,
        eyebrow: String,
        title: String,
    ) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(
                div()
                    .text_size(px(18.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(pal.signal))
                    .child(eyebrow),
            )
            .child(
                div()
                    .text_size(px(40.0))
                    .font_weight(FontWeight::BLACK)
                    .child(title),
            )
            .into_any_element()
    }

    pub(crate) fn confirm_hint(&self) -> String {
        if self.pad.connected {
            self.tf(
                "chooseConfirmCancelGamepad",
                &[
                    ("confirm", controller::label(0, self.scheme).to_string()),
                    ("cancel", controller::label(1, self.scheme).to_string()),
                ],
            )
        } else {
            self.t("chooseConfirmCancelKeyboard")
        }
    }

    /// The hint line under the Discovery open menu.
    pub(crate) fn open_menu_hint(&self) -> String {
        if self.pad.connected {
            self.tf(
                "discoveryOpenMenuGamepad",
                &[
                    ("confirm", controller::label(0, self.scheme).to_string()),
                    ("cancel", controller::label(1, self.scheme).to_string()),
                ],
            )
        } else {
            self.t("discoveryOpenMenuKeyboard")
        }
    }

    pub(crate) fn hint_line(&self, pal: &Palette, text: String) -> AnyElement {
        div()
            .text_size(px(19.0))
            .text_color(rgb(pal.muted))
            .child(text)
            .into_any_element()
    }

    fn exit_dialog(&self, choice: ExitChoice, pal: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let buttons = div()
            .flex()
            .gap(px(24.0))
            .child(
                self.dialog_button(
                    pal,
                    "exit-cancel".into(),
                    self.t("cancel"),
                    choice == ExitChoice::Cancel,
                    false,
                    false,
                )
                .on_click(cx.listener(|this, _, _, cx| this.set_screen(Screen::Shelf, cx))),
            )
            .child(
                self.dialog_button(
                    pal,
                    "exit-tray".into(),
                    self.t("exitToTray"),
                    choice == ExitChoice::Tray,
                    false,
                    false,
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.confirm_exit(ExitChoice::Tray, window, cx)
                })),
            )
            .child(
                self.dialog_button(
                    pal,
                    "exit-quit".into(),
                    self.t("exit"),
                    choice == ExitChoice::Quit,
                    true,
                    false,
                )
                .on_click(cx.listener(|_, _, _, cx| crate::tray::quit(cx))),
            );
        let body = div()
            .flex()
            .flex_col()
            .gap(px(18.0))
            .child(self.eyebrow_title(pal, self.t("exit"), self.t("exitQuestion")))
            .child(
                div()
                    .text_size(px(22.0))
                    .text_color(rgb(pal.muted))
                    .child(self.t("exitDescription")),
            )
            .child(buttons)
            .child(self.hint_line(pal, self.confirm_hint()))
            .into_any_element();
        self.overlay(pal, body)
    }

    fn controller_dialog(&self, pal: &Palette) -> AnyElement {
        let faces: Vec<AnyElement> = (0..4)
            .map(|i| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(self.pad_button(pal, i))
                    .into_any_element()
            })
            .collect();
        let rows: Vec<AnyElement> = self
            .controllers
            .iter()
            .map(|c| {
                let battery = match &c.battery {
                    Battery::Wired => match self.lang {
                        crate::i18n::Lang::En => "Wired".to_string(),
                        crate::i18n::Lang::Vi => "Có dây".to_string(),
                    },
                    Battery::Level(level) => format!("{}%", [0, 33, 66, 100][*level as usize % 4]),
                    Battery::Unknown => self.t("notAvailable"),
                };
                let lines = [
                    (self.t("connection"), self.t("connected")),
                    (self.t("mapping"), self.t("standard")),
                    (self.t("battery"), battery),
                ];
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .p(px(18.0))
                    .rounded(px(14.0))
                    .bg(rgb(pal.bg.1))
                    .child(
                        div()
                            .text_size(px(26.0))
                            .font_weight(FontWeight::BOLD)
                            .child(match self.lang {
                                crate::i18n::Lang::En => {
                                    format!("Xbox-compatible controller {}", c.slot + 1)
                                }
                                crate::i18n::Lang::Vi => {
                                    format!("Tay cầm tương thích Xbox {}", c.slot + 1)
                                }
                            }),
                    )
                    .children(lines.into_iter().map(|(k, v)| {
                        div()
                            .flex()
                            .gap(px(16.0))
                            .text_size(px(20.0))
                            .child(div().w(px(180.0)).text_color(rgb(pal.muted)).child(k))
                            .child(v)
                    }))
                    .into_any_element()
            })
            .collect();
        let hint = if self.pad.connected {
            self.tf(
                "closeControllerHint",
                &[
                    ("confirm", controller::label(0, self.scheme).to_string()),
                    ("cancel", controller::label(1, self.scheme).to_string()),
                ],
            )
        } else {
            self.t("closeKeyboardHint")
        };
        let body = div()
            .flex()
            .flex_col()
            .gap(px(18.0))
            .child(self.eyebrow_title(pal, self.t("controllerInfo"), self.t("controllerDetails")))
            .child(div().flex().flex_col().gap(px(12.0)).children(rows))
            .child(
                div()
                    .text_size(px(20.0))
                    .text_color(rgb(pal.muted))
                    .child(self.t("controllerDiagram")),
            )
            .child(div().flex().gap(px(22.0)).children(faces))
            .child(
                div()
                    .text_size(px(17.0))
                    .text_color(rgb(pal.muted))
                    .child(self.t("batterySystemNote")),
            )
            .child(self.hint_line(pal, hint))
            .into_any_element();
        self.overlay(pal, body)
    }

    fn manage_dialog(&self, m: &Manage, pal: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let title = match &m.plan {
            PlanState::Ready(plan) => plan.title.clone(),
            _ => m.title.clone(),
        };
        let (eyebrow, heading) = if m.confirm_remove {
            (
                self.t("removeFromGSpot"),
                self.tf("removeFromGSpotConfirm", &[("title", title.clone())]),
            )
        } else {
            (
                self.t("manageGame"),
                self.tf("manageGameTitle", &[("title", title.clone())]),
            )
        };
        let detail = if m.confirm_remove {
            self.t("removeFromShelfDescription")
        } else {
            match &m.plan {
                PlanState::Failed(error) => crate::i18n::localized_error(self.lang, error),
                PlanState::Loading => self.t("checkingUninstaller"),
                PlanState::Ready(plan) => match plan.source.as_str() {
                    "GOG" => self.t("gogUninstallDetail"),
                    "Steam" => self.t("steamUninstallDetail"),
                    "Epic Games" => self.t("epicUninstallDetail"),
                    _ if plan.quiet => self.t("quietUninstallDetail"),
                    _ => self.t("interactiveUninstallDetail"),
                },
            }
        };
        let details: Option<AnyElement> = match (&m.plan, m.confirm_remove) {
            (PlanState::Ready(plan), false) => {
                let lines = [
                    (self.t("source"), plan.source.clone()),
                    (self.t("uninstaller"), plan.command.clone()),
                    (
                        self.t("mode"),
                        self.t(if plan.quiet { "silent" } else { "interactive" }),
                    ),
                ];
                Some(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .p(px(16.0))
                        .rounded(px(12.0))
                        .bg(rgb(pal.bg.1))
                        .children(lines.into_iter().map(|(k, v)| {
                            div()
                                .flex()
                                .gap(px(16.0))
                                .text_size(px(19.0))
                                .child(
                                    div()
                                        .w(px(150.0))
                                        .flex_none()
                                        .text_color(rgb(pal.muted))
                                        .child(k),
                                )
                                .child(div().line_clamp(1).child(v))
                        }))
                        .into_any_element(),
                )
            }
            _ => None,
        };

        let busy = m.busy.is_some();
        let uninstall_ready = matches!(m.plan, PlanState::Ready(_));
        let mut buttons = vec![
            self.dialog_button(
                pal,
                "manage-cancel".into(),
                self.t("cancel"),
                m.choice == Choice::Cancel,
                false,
                busy,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                if let Screen::Manage(m) = &mut this.screen {
                    if m.busy.is_some() {
                        return;
                    }
                    if m.confirm_remove {
                        m.confirm_remove = false;
                        m.choice = Choice::Cancel;
                        cx.notify();
                        return;
                    }
                }
                this.set_screen(Screen::Shelf, cx);
            }))
            .into_any_element(),
            self.dialog_button(
                pal,
                "manage-remove".into(),
                self.t("removeFromGSpot"),
                m.choice == Choice::Remove,
                false,
                busy,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                if let Screen::Manage(m) = &mut this.screen {
                    if m.busy.is_some() {
                        return;
                    }
                    if m.confirm_remove {
                        return this.do_remove_public(cx);
                    }
                    m.confirm_remove = true;
                    m.choice = Choice::Cancel;
                    cx.notify();
                }
            }))
            .into_any_element(),
        ];
        if !m.confirm_remove {
            let label = match (m.busy, &m.plan) {
                (Some(Busy::Uninstalling), _) => self.t("uninstalling"),
                (_, PlanState::Ready(plan)) if plan.quiet => self.t("uninstallSilently"),
                _ => self.t("uninstall"),
            };
            buttons.push(
                self.dialog_button(
                    pal,
                    "manage-uninstall".into(),
                    label,
                    m.choice == Choice::Uninstall,
                    true,
                    busy || !uninstall_ready,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Screen::Manage(m) = &mut this.screen {
                        m.choice = Choice::Uninstall;
                    }
                    this.manage_cmd(Cmd::Confirm, cx);
                }))
                .into_any_element(),
            );
        }

        let hint = match m.busy {
            Some(Busy::Removing) => self.t("waitingRemoval"),
            Some(Busy::Uninstalling) => self.t("waitingUninstaller"),
            None => self.confirm_hint(),
        };
        let mut body = div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .w(px(900.0))
            .child(self.eyebrow_title(pal, eyebrow, heading))
            .child(
                div()
                    .text_size(px(22.0))
                    .text_color(rgb(pal.muted))
                    .child(detail),
            );
        if !m.confirm_remove {
            body = body.child(
                div()
                    .text_size(px(20.0))
                    .text_color(rgb(pal.muted))
                    .child(self.t("removeFromShelfDescription")),
            );
        }
        let body = body
            .when_some(details, |d, details| d.child(details))
            .child(div().flex().gap(px(20.0)).children(buttons))
            .child(self.hint_line(pal, hint))
            .into_any_element();
        self.overlay(pal, body)
    }

    fn cover_dialog(&self, p: &Picker, pal: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let title = self
            .games
            .iter()
            .find(|g| g.id == p.game_id)
            .map(|g| g.title.clone())
            .unwrap_or_default();
        if let Some(search) = &p.search {
            return self.search_dialog(search, title, pal, cx);
        }
        let has_art = self.covers.contains_key(&p.game_id);
        let n = p.candidates.len();
        // A window of up to five thumbnails around the highlighted one.
        let visible = n.min(5) as isize;
        let tiles: Vec<AnyElement> = if n == 0 {
            Vec::new()
        } else {
            (-(visible / 2)..(visible - visible / 2))
                .map(|offset| {
                    let at = (p.index as isize + offset).rem_euclid(n as isize) as usize;
                    let selected = offset == 0;
                    let candidate = &p.candidates[at];
                    let (w, h) = if selected {
                        (200.0, 300.0)
                    } else {
                        (150.0, 225.0)
                    };
                    div()
                        .id(("cover-tile", at))
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .flex_none()
                        .w(px(w))
                        .h(px(h))
                        .rounded(px(12.0))
                        .overflow_hidden()
                        .bg(rgb(pal.bg.1))
                        .border_4()
                        .border_color(rgb(if selected { pal.signal } else { pal.panel_edge }))
                        .when(!selected, |d| d.opacity(0.7))
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Screen::Cover(p) = &mut this.screen {
                                if p.index == at {
                                    this.cover_cmd(Cmd::Confirm, cx);
                                } else {
                                    p.index = at;
                                    cx.notify();
                                }
                            }
                        }))
                        .child(match p.thumbs.get(&at) {
                            Some(image) => img(image.clone())
                                .size_full()
                                .object_fit(ObjectFit::Cover)
                                .into_any_element(),
                            None => div()
                                .text_size(px(16.0))
                                .text_color(rgb(pal.muted))
                                .child(candidate.label.clone())
                                .into_any_element(),
                        })
                        .into_any_element()
                })
                .collect()
        };
        let current = p.candidates.get(p.index);
        let credit = current.map(|c| c.credit.clone());
        let hint = if self.pad.connected {
            self.tf(
                "pickerControllerHint",
                &[
                    ("confirm", controller::label(0, self.scheme).to_string()),
                    ("remove", controller::label(2, self.scheme).to_string()),
                    ("search", controller::label(5, self.scheme).to_string()),
                    ("cancel", controller::label(1, self.scheme).to_string()),
                ],
            )
        } else {
            self.t("pickerKeyboardHint")
        };
        let status = if p.loading {
            Some(self.t("lookingForArt"))
        } else {
            p.note.clone()
        };
        let body = div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .w(px(1000.0))
            .child(self.eyebrow_title(pal, self.t("coverArtChoices"), title))
            .when_some(status, |d, text| {
                d.child(
                    div()
                        .text_size(px(22.0))
                        .text_color(rgb(pal.muted))
                        .child(text),
                )
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(18.0))
                    .h(px(320.0))
                    .children(tiles),
            )
            .when_some(credit, |d, credit| {
                d.child(
                    div()
                        .flex()
                        .justify_center()
                        .text_size(px(20.0))
                        .text_color(rgb(pal.muted))
                        .child(format!("{}/{} · {}", p.index + 1, n, credit)),
                )
            })
            .child(
                div()
                    .flex()
                    .gap(px(20.0))
                    .justify_center()
                    .child(
                        self.dialog_button(
                            pal,
                            "cover-use".into(),
                            self.t("useThisArt"),
                            true,
                            false,
                            p.busy || n == 0,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.cover_cmd(Cmd::Confirm, cx))),
                    )
                    .child(
                        self.dialog_button(
                            pal,
                            "cover-search".into(),
                            self.t("searchByName"),
                            n == 0 && !p.loading,
                            false,
                            p.busy || p.loading,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.cover_cmd(Cmd::Search, cx))),
                    )
                    .when(has_art, |d| {
                        d.child(
                            self.dialog_button(
                                pal,
                                "cover-remove".into(),
                                self.t("removeArt"),
                                false,
                                true,
                                p.busy,
                            )
                            .on_click(
                                cx.listener(|this, _, _, cx| this.cover_cmd(Cmd::Remove, cx)),
                            ),
                        )
                    })
                    .child(
                        self.dialog_button(
                            pal,
                            "cover-back".into(),
                            self.t("back"),
                            false,
                            false,
                            false,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.cover_cmd(Cmd::Back, cx))),
                    ),
            )
            .child(self.hint_line(pal, hint))
            .into_any_element();
        self.overlay(pal, body)
    }

    /// Name search with an on-screen keyboard, so a controller can type too.
    fn search_dialog(
        &self,
        search: &Search,
        title: String,
        pal: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let key = |id: String,
                   label: String,
                   focused: bool,
                   row: usize,
                   col: usize,
                   cx: &mut Context<Self>| {
            div()
                .id(gpui::SharedString::from(id))
                .flex()
                .items_center()
                .justify_center()
                .flex_1()
                .h(px(62.0))
                .rounded(px(10.0))
                .border_4()
                .border_color(rgb(if focused { pal.signal } else { pal.panel_edge }))
                .bg(rgb(if focused { pal.bg.0 } else { pal.bg.1 }))
                .text_size(px(26.0))
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(pal.text))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Screen::Cover(p) = &mut this.screen
                        && let Some(s) = &mut p.search
                    {
                        s.row = row;
                        s.col = col;
                    }
                    this.press_osk_key(cx);
                }))
                .child(label)
        };
        let mut rows: Vec<AnyElement> = Vec::new();
        for (row, letters) in flows::OSK_ROWS.iter().enumerate() {
            let keys: Vec<AnyElement> = letters
                .chars()
                .enumerate()
                .map(|(col, c)| {
                    key(
                        format!("osk-{row}-{col}"),
                        c.to_ascii_uppercase().to_string(),
                        search.row == row && search.col == col,
                        row,
                        col,
                        cx,
                    )
                    .into_any_element()
                })
                .collect();
            rows.push(div().flex().gap(px(8.0)).children(keys).into_any_element());
        }
        let action_row = flows::OSK_ROWS.len();
        let labels = [
            self.t("oskSpace"),
            self.t("oskDelete"),
            self.t("oskClear"),
            self.t("oskSearch"),
            self.t("oskCancel"),
        ];
        let actions: Vec<AnyElement> = labels
            .into_iter()
            .enumerate()
            .map(|(col, label)| {
                key(
                    format!("osk-{action_row}-{col}"),
                    label,
                    search.row == action_row && search.col == col,
                    action_row,
                    col,
                    cx,
                )
                .into_any_element()
            })
            .collect();
        rows.push(
            div()
                .flex()
                .gap(px(8.0))
                .children(actions)
                .into_any_element(),
        );

        let hint = if self.pad.connected {
            self.tf(
                "searchControllerHint",
                &[
                    ("confirm", controller::label(0, self.scheme).to_string()),
                    ("remove", controller::label(2, self.scheme).to_string()),
                    ("search", controller::label(5, self.scheme).to_string()),
                    ("cancel", controller::label(1, self.scheme).to_string()),
                ],
            )
        } else {
            self.t("searchKeyboardHint")
        };
        let body = div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .w(px(1000.0))
            .child(self.eyebrow_title(pal, self.t("searchCoverArt"), title))
            .child(
                div()
                    .flex()
                    .items_center()
                    .h(px(72.0))
                    .px(px(22.0))
                    .rounded(px(12.0))
                    .border_4()
                    .border_color(rgb(pal.signal))
                    .bg(rgb(pal.bg.1))
                    .text_size(px(34.0))
                    .text_color(rgb(pal.text))
                    .child(format!("{}▏", search.text)),
            )
            .child(div().flex().flex_col().gap(px(8.0)).children(rows))
            .child(self.hint_line(pal, hint))
            .into_any_element();
        self.overlay(pal, body)
    }

    fn custom_dialog(&self, r: &Review, pal: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let n = r.candidates.len();
        let not_now = n + 1;
        let add = n + 2;
        let ignore = n + 3;
        let ignore_label = self.tf(
            "ignoreSelectedGames",
            &[("count", r.selected.len().to_string())],
        );
        let check = |on: bool| if on { "☑" } else { "☐" };
        let row = |id: usize,
                   focused: bool,
                   on: bool,
                   title: String,
                   subtitle: Option<String>,
                   cx: &mut Context<Self>| {
            div()
                .id(("custom-row", id))
                .flex()
                .items_center()
                .gap(px(16.0))
                .px(px(16.0))
                .py(px(8.0))
                .rounded(px(10.0))
                .border_2()
                .border_color(rgb(if focused { pal.signal } else { pal.panel }))
                .bg(rgb(pal.bg.1))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Screen::Custom(r) = &mut this.screen {
                        r.focus = id;
                    }
                    this.custom_cmd(Cmd::Confirm, cx);
                }))
                .child(div().text_size(px(26.0)).child(check(on)))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_size(px(22.0))
                                .font_weight(FontWeight::BOLD)
                                .child(title),
                        )
                        .when_some(subtitle, |d, s| {
                            d.child(
                                div()
                                    .text_size(px(16.0))
                                    .text_color(rgb(pal.muted))
                                    .line_clamp(1)
                                    .child(s),
                            )
                        }),
                )
        };

        // Show a window of the list around the focused row.
        let window_size = 6usize;
        let focus_row = r.focus.min(n);
        let start = focus_row
            .saturating_sub(window_size / 2)
            .min((n + 1).saturating_sub(window_size));
        let mut rows: Vec<AnyElement> = Vec::new();
        for id in start..(start + window_size).min(n + 1) {
            if id == 0 {
                rows.push(
                    row(
                        0,
                        r.focus == 0,
                        r.selected.len() == n,
                        self.t("selectAllGames"),
                        None,
                        cx,
                    )
                    .into_any_element(),
                );
            } else {
                let game = &r.candidates[id - 1];
                rows.push(
                    row(
                        id,
                        r.focus == id,
                        r.selected.contains(&(id - 1)),
                        game.title.clone(),
                        Some(game.exe.clone()),
                        cx,
                    )
                    .into_any_element(),
                );
            }
        }
        let hint = if self.pad.connected {
            self.tf(
                "customGamesGamepadHint",
                &[
                    ("confirm", controller::label(0, self.scheme).to_string()),
                    ("cancel", controller::label(1, self.scheme).to_string()),
                ],
            )
        } else {
            self.t("customGamesKeyboardHint")
        };
        let add_label = if r.busy {
            self.t("addingGames")
        } else {
            self.tf(
                "addSelectedGames",
                &[("count", r.selected.len().to_string())],
            )
        };
        let body = div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .w(px(900.0))
            .child(self.eyebrow_title(
                pal,
                self.t("customGamesEyebrow"),
                self.t("customGamesTitle"),
            ))
            .child(
                div()
                    .text_size(px(21.0))
                    .text_color(rgb(pal.muted))
                    .child(self.tf("customGamesDescription", &[("count", n.to_string())])),
            )
            .child(div().flex().flex_col().gap(px(8.0)).children(rows))
            .child(
                div()
                    .flex()
                    .gap(px(20.0))
                    .child(
                        self.dialog_button(
                            pal,
                            "custom-skip".into(),
                            self.t("notNow"),
                            r.focus == not_now,
                            false,
                            r.busy,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.set_screen(Screen::Shelf, cx))),
                    )
                    .child(
                        self.dialog_button(
                            pal,
                            "custom-add".into(),
                            add_label,
                            r.focus == add,
                            false,
                            r.busy || r.selected.is_empty(),
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.confirm_custom(cx))),
                    )
                    .child(
                        self.dialog_button(
                            pal,
                            "custom-ignore".into(),
                            ignore_label,
                            r.focus == ignore,
                            true,
                            r.busy || r.selected.is_empty(),
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.ignore_custom(cx))),
                    ),
            )
            .child(self.hint_line(pal, hint))
            .into_any_element();
        self.overlay(pal, body)
    }

    fn ignored_dialog(
        &self,
        list: &IgnoredList,
        pal: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let n = list.items.len();
        // A window of rows around the focused one.
        let window_size = 6usize;
        let focus_row = list.focus.min(n.saturating_sub(1));
        let start = focus_row
            .saturating_sub(window_size / 2)
            .min(n.saturating_sub(window_size));
        let rows: Vec<AnyElement> = (start..(start + window_size).min(n))
            .map(|id| {
                let item = &list.items[id];
                let focused = list.focus == id;
                div()
                    .id(("ignored-row", id))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(16.0))
                    .px(px(16.0))
                    .py(px(8.0))
                    .rounded(px(10.0))
                    .border_2()
                    .border_color(rgb(if focused { pal.signal } else { pal.panel }))
                    .bg(rgb(pal.bg.1))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Screen::Ignored(l) = &mut this.screen {
                            l.focus = id;
                        }
                        this.ignored_cmd(Cmd::Confirm, cx);
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_size(px(22.0))
                                    .font_weight(FontWeight::BOLD)
                                    .child(item.title.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(16.0))
                                    .text_color(rgb(pal.muted))
                                    .line_clamp(1)
                                    .child(item.exe.clone()),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(18.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(pal.signal))
                            .child(self.t("restore")),
                    )
                    .into_any_element()
            })
            .collect();
        let hint = if self.pad.connected {
            self.tf(
                "ignoredGamepadHint",
                &[
                    ("confirm", controller::label(0, self.scheme).to_string()),
                    ("cancel", controller::label(1, self.scheme).to_string()),
                ],
            )
        } else {
            self.t("ignoredKeyboardHint")
        };
        let body = div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .w(px(900.0))
            .child(self.eyebrow_title(pal, self.t("settingsLibrary"), self.t("ignoredPrograms")))
            .child(
                div()
                    .text_size(px(21.0))
                    .text_color(rgb(pal.muted))
                    .child(if n == 0 {
                        self.t("ignoredEmpty")
                    } else {
                        self.t("ignoredProgramsDescription")
                    }),
            )
            .child(div().flex().flex_col().gap(px(8.0)).children(rows))
            .child(
                div().flex().child(
                    self.dialog_button(
                        pal,
                        "ignored-close".into(),
                        self.t("done"),
                        list.focus >= n,
                        false,
                        false,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.set_screen(Screen::Settings, cx))),
                ),
            )
            .child(self.hint_line(pal, hint))
            .into_any_element();
        self.overlay(pal, body)
    }

    pub fn do_remove_public(&mut self, cx: &mut Context<Self>) {
        self.manage_cmd(Cmd::Confirm, cx);
    }

    fn reorder_banner(&self, pal: &Palette) -> Option<AnyElement> {
        let Screen::Reorder(r) = &self.screen else {
            return None;
        };
        let game = self.games.iter().find(|g| g.id == r.game_id)?;
        let position = self.tf(
            "reorderPosition",
            &[
                ("position", (r.slot + 1).to_string()),
                ("count", self.games.len().to_string()),
            ],
        );
        Some(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(4.0))
                .child(
                    div()
                        .text_size(px(34.0))
                        .font_weight(FontWeight::BLACK)
                        .text_color(rgb(pal.signal))
                        .child(game.title.clone()),
                )
                .child(
                    div()
                        .text_size(px(20.0))
                        .text_color(rgb(pal.muted))
                        .child(position),
                )
                .into_any_element(),
        )
    }
}

impl Render for Shelf {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = self.theme.palette();
        let discovering = self.mode == crate::discovery::Mode::Discovery;
        let accent = if discovering {
            self.discovery.selected().map(|g| color(&g.accent))
        } else {
            self.selected().map(|g| color(&g.accent))
        };
        let in_settings = matches!(self.screen, Screen::Settings | Screen::Ignored(_));
        let in_downloads = matches!(self.screen, Screen::Downloads);
        let backdrop = if discovering {
            self.discovery.selected().and_then(|g| {
                self.discovery
                    .backdrops
                    .get(&g.id)
                    .or_else(|| self.discovery.covers.get(&g.id))
            })
        } else {
            self.selected()
                .and_then(|g| self.backdrops.get(&g.id).or_else(|| self.covers.get(&g.id)))
        }
        .cloned()
        .filter(|_| !in_settings && !in_downloads);
        let backdrop_missing = backdrop.is_none();

        let body: AnyElement = if in_downloads {
            self.render_downloads(&pal, cx)
        } else if in_settings {
            self.render_settings(&pal, cx)
        } else if discovering && self.discovery.setup {
            self.discovery_setup(&pal, cx)
        } else if discovering {
            div()
                .flex()
                .flex_col()
                .flex_1()
                .child(self.discovery_hero(&pal))
                .child(self.discovery_card_row(&pal, f32::from(window.viewport_size().width), cx))
                .into_any_element()
        } else {
            let banner = self.reorder_banner(&pal);
            div()
                .flex()
                .flex_col()
                .flex_1()
                .child(self.hero(&pal))
                .when_some(banner, |d, b| {
                    d.child(div().flex().justify_center().child(b))
                })
                .child(self.card_row(&pal, f32::from(window.viewport_size().width), cx))
                .into_any_element()
        };

        let mut dialog: Option<AnyElement> = None;
        match &self.screen {
            Screen::Exit(choice) => dialog = Some(self.exit_dialog(*choice, &pal, cx)),
            Screen::Controller => dialog = Some(self.controller_dialog(&pal)),
            Screen::Cover(p) => dialog = Some(self.cover_dialog(p, &pal, cx)),
            Screen::Manage(m) => dialog = Some(self.manage_dialog(m, &pal, cx)),
            Screen::Custom(r) => dialog = Some(self.custom_dialog(r, &pal, cx)),
            Screen::Ignored(list) => dialog = Some(self.ignored_dialog(list, &pal, cx)),
            Screen::Sync(d) => dialog = Some(self.sync_dialog(d, &pal, cx)),
            Screen::Browse(b) => dialog = Some(self.browse_dialog(b, &pal, cx)),
            Screen::GameMenu(choice) => dialog = Some(self.game_menu_dialog(*choice, &pal, cx)),
            Screen::DiscoveryOpen(choice) => {
                dialog = Some(self.discovery_open_dialog(*choice, &pal, cx))
            }
            _ => {}
        }

        let screen = div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(linear_gradient(
                180.0,
                linear_color_stop(rgb(pal.bg.0), 0.0),
                linear_color_stop(rgb(pal.bg.1), 1.0),
            ))
            .text_color(rgb(pal.text))
            .overflow_hidden()
            .when(pal.frame.is_some(), |d| d.rounded(px(34.0)))
            // The selected cover, dimmed, with the scrim darkest behind the title.
            .when_some(backdrop, |d, image| {
                d.child(
                    img(image)
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .object_fit(ObjectFit::Cover)
                        .opacity(0.34),
                )
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .bg(linear_gradient(
                            90.0,
                            linear_color_stop(with_alpha(rgb(pal.bg.0).into(), 0.94), 0.0),
                            linear_color_stop(with_alpha(rgb(pal.bg.1).into(), 0.30), 1.0),
                        )),
                )
            })
            // Molded-material layers for the Physical and Famicom themes.
            .when(self.theme == crate::theme::Theme::Physical, |d| {
                d.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .bg(linear_gradient(
                            135.0,
                            linear_color_stop(with_alpha(rgb(0xFFD6A0).into(), 0.26), 0.0),
                            linear_color_stop(with_alpha(rgb(0xFFD6A0).into(), 0.0), 0.5),
                        )),
                )
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .bg(linear_gradient(
                            315.0,
                            linear_color_stop(with_alpha(rgb(0x000000).into(), 0.30), 0.0),
                            linear_color_stop(with_alpha(rgb(0x000000).into(), 0.0), 0.5),
                        )),
                )
            })
            .when(self.theme == crate::theme::Theme::Famicom, |d| {
                d.child(div().absolute().top_0().left_0().right_0().h(px(520.0)).bg(
                    linear_gradient(
                        180.0,
                        linear_color_stop(with_alpha(rgb(0xFFFFFF).into(), 0.60), 0.0),
                        linear_color_stop(with_alpha(rgb(0xFFFFFF).into(), 0.0), 1.0),
                    ),
                ))
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left(px(150.0))
                        .w(px(4.0))
                        .bg(with_alpha(rgb(0xFFFFFF).into(), 0.16)),
                )
            })
            // Accent glow behind the hero.
            .when_some(
                accent.filter(|_| !in_settings && !in_downloads && backdrop_missing),
                |d, accent| {
                    d.child(div().absolute().top_0().left_0().right_0().h(px(620.0)).bg(
                        linear_gradient(
                            180.0,
                            linear_color_stop(with_alpha(accent, pal.glow), 0.0),
                            linear_color_stop(with_alpha(accent, 0.0), 1.0),
                        ),
                    ))
                },
            )
            .child(self.header(&pal, cx))
            .child(body)
            .child(self.footer(&pal))
            .when_some(self.toast.as_ref().map(|(m, _)| m.clone()), |d, message| {
                d.child(
                    div()
                        .absolute()
                        .bottom(px(96.0))
                        .left_0()
                        .right_0()
                        .flex()
                        .justify_center()
                        .child(
                            div()
                                .px(px(28.0))
                                .py(px(14.0))
                                .rounded(px(14.0))
                                .bg(rgb(pal.panel))
                                .border_2()
                                .border_color(rgb(pal.muted))
                                .text_size(px(22.0))
                                .child(message),
                        ),
                )
            })
            .when_some(dialog, |d, dialog| d.child(dialog));

        // Physical and Famicom sit inside a molded bezel; Night is edge to edge.
        div()
            .id("shelf")
            .key_context("Shelf")
            .track_focus(&self.focus)
            .on_key_down(
                cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    this.on_key(event, window, cx)
                }),
            )
            .size_full()
            .font_family("Segoe UI")
            .bg(rgb(pal.frame.unwrap_or(pal.bg.1)))
            .when(pal.frame.is_some(), |d| d.p(px(16.0)))
            .child(screen)
    }
}
