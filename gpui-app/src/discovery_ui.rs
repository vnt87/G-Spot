//! Rendering for Discovery mode: header tabs, the requirements hero, the card
//! row and the footer hints. Mirrors the Local shelf's look; browse-only, so
//! there is no Add card and nothing here launches or links.

use crate::{
    Shelf,
    discovery::Mode,
    theme::Palette,
    ui::{cards_per_side, color, ink_for, mark_for, near_width, with_alpha},
};
use gpui::{
    Animation, AnimationExt, AnyElement, Context, FontWeight, Hsla, MouseButton, ObjectFit, div,
    img, linear_color_stop, linear_gradient, prelude::*, px, rgb,
};
use gspot_discovery::{Check, CheckKind, MatchLevel, MatchedGame, Snapshot, Status};
use std::time::Duration;

const BAR_WIDTH: f32 = 360.0;
const BAR_HEIGHT: f32 = 10.0;
/// Height of the bar's container; the marks are this tall.
const BAR_AREA: f32 = 18.0;

/// Left edge of a 2px mark centred on `permille` of a track `width` wide.
fn mark_left(width: f32, permille: u16) -> f32 {
    width * f32::from(permille.min(1000)) / 1000.0 - 1.0
}

fn check_label_key(kind: CheckKind) -> &'static str {
    match kind {
        CheckKind::Os => "discoveryCheckOs",
        CheckKind::Cpu => "discoveryCheckCpu",
        CheckKind::Gpu => "discoveryCheckGpu",
        CheckKind::Ram => "discoveryCheckRam",
    }
}

fn level_key(level: MatchLevel, pill: bool) -> &'static str {
    match (level, pill) {
        (MatchLevel::Recommended, false) => "discoveryMeetsRecommended",
        (MatchLevel::Minimum, false) => "discoveryMeetsMinimum",
        (MatchLevel::Recommended, true) => "discoveryPillRecommended",
        (MatchLevel::Minimum, true) => "discoveryPillMinimum",
    }
}

impl Shelf {
    fn check_value(&self, kind: CheckKind, value: u32) -> String {
        match kind {
            CheckKind::Ram => self.tf("discoveryRamValue", &[("gb", value.to_string())]),
            CheckKind::Os => self.tf("discoveryWindowsValue", &[("version", value.to_string())]),
            CheckKind::Cpu | CheckKind::Gpu => {
                self.tf("discoveryTierValue", &[("tier", value.to_string())])
            }
        }
    }

    /// One checklist line: a small caps label over "Needs X · you have Y".
    fn check_row(&self, check: &Check, pal: &Palette) -> AnyElement {
        let mut detail = self.tf(
            "discoveryRow",
            &[
                ("need", self.check_value(check.kind, check.minimum)),
                ("have", self.check_value(check.kind, check.detected)),
            ],
        );
        if check.estimated {
            detail.push_str(&format!(" · {}", self.t("discoveryRowEstimated")));
        }
        if let Some(recommended) = check.recommended
            && recommended != check.minimum
        {
            detail.push_str(&format!(
                " · {}",
                self.tf(
                    "discoveryRowRecommended",
                    &[("rec", self.check_value(check.kind, recommended))],
                )
            ));
        }
        let met = check.recommended.is_none() || check.recommended_met;
        let bar = check.bar;
        let muted: Hsla = rgb(pal.muted).into();
        let text: Hsla = rgb(pal.text).into();
        let fill_color = if met {
            rgb(pal.signal).into()
        } else {
            with_alpha(text, 0.7)
        };
        let mark = |permille: u16, color: Hsla| {
            div()
                .absolute()
                .top_0()
                .left(px(mark_left(BAR_WIDTH, permille)))
                .w(px(2.0))
                .h(px(BAR_AREA))
                .bg(color)
        };
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .text_size(px(14.0))
                    .line_height(px(16.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(pal.muted))
                    .child(self.t(check_label_key(check.kind)).to_uppercase()),
            )
            .child(
                div()
                    .text_size(px(19.0))
                    .line_height(px(23.0))
                    .text_color(rgb(if met { pal.text } else { pal.muted }))
                    .child(detail),
            )
            .child(
                div()
                    .relative()
                    .w(px(BAR_WIDTH))
                    .h(px(BAR_AREA))
                    .child(
                        div()
                            .absolute()
                            .top(px((BAR_AREA - BAR_HEIGHT) / 2.0))
                            .left_0()
                            .w(px(BAR_WIDTH))
                            .h(px(BAR_HEIGHT))
                            .rounded(px(999.0))
                            .bg(with_alpha(muted, 0.25)),
                    )
                    .child(
                        div()
                            .absolute()
                            .top(px((BAR_AREA - BAR_HEIGHT) / 2.0))
                            .left_0()
                            .w(px(BAR_WIDTH * f32::from(bar.fill.min(1000)) / 1000.0))
                            .h(px(BAR_HEIGHT))
                            .rounded(px(999.0))
                            .bg(fill_color),
                    )
                    .child(mark(bar.minimum, text))
                    .when_some(
                        bar.recommended.filter(|rec| *rec != bar.minimum),
                        |d, rec| d.child(mark(rec, rgb(pal.signal).into())),
                    ),
            )
            .into_any_element()
    }

    /// Header button that reopens the genre setup. Only on the Discovery shelf.
    fn genres_button(&self, pal: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let mut label = self.t("discoveryGenresButton");
        let picked = self.discovery.genres.len();
        if picked > 0 {
            label.push_str(&format!(" ({picked})"));
        }
        div()
            .id("discovery-genres")
            .px(px(22.0))
            .py(px(8.0))
            .rounded(px(999.0))
            .border_2()
            .border_color(rgb(pal.panel_edge))
            .text_size(px(20.0))
            .font_weight(FontWeight::BOLD)
            .cursor_pointer()
            .child(label)
            .on_click(cx.listener(|this, _, _, cx| this.open_genres(cx)))
            .into_any_element()
    }

    fn mode_tab(&self, pal: &Palette, mode: Mode, cx: &mut Context<Self>) -> AnyElement {
        let active = self.mode == mode;
        let (id, key) = match mode {
            Mode::Local => ("mode-local", "modeLocal"),
            Mode::Discovery => ("mode-discovery", "modeDiscovery"),
        };
        div()
            .id(id)
            .px(px(22.0))
            .py(px(8.0))
            .rounded(px(999.0))
            .border_2()
            .border_color(rgb(if active { pal.signal } else { pal.panel_edge }))
            .text_size(px(20.0))
            .font_weight(FontWeight::BOLD)
            .cursor_pointer()
            .child(self.t(key))
            .on_click(cx.listener(move |this, _, _, cx| {
                if this.mode != mode {
                    this.toggle_mode(cx);
                }
            }))
            .into_any_element()
    }

    /// The Local | Discovery switch in the header.
    pub(crate) fn mode_tabs(&self, pal: &Palette, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .items_center()
            .gap(px(10.0))
            .child(self.mode_tab(pal, Mode::Local, cx))
            .child(self.mode_tab(pal, Mode::Discovery, cx))
            .when(
                self.mode == Mode::Discovery
                    && !self.discovery.setup
                    && matches!(self.screen, crate::Screen::Shelf),
                |d| d.child(self.genres_button(pal, cx)),
            )
            .into_any_element()
    }

    /// Title and optional body for a Discovery screen with nothing to browse.
    fn empty_copy(&self, snapshot: Option<&Snapshot>) -> (String, Option<String>) {
        if self.discovery.loading || (snapshot.is_none() && !self.discovery.failed) {
            return (self.t("discoveryLoading"), None);
        }
        match snapshot.map(|s| s.status) {
            None => (self.t("discoveryLoadFailed"), None),
            Some(Status::Unsupported) => (
                self.t("discoveryUnsupportedTitle"),
                Some(self.t("discoveryUnsupportedBody")),
            ),
            Some(Status::Unclassified) => (
                self.t("discoveryUnclassifiedTitle"),
                Some(self.t("discoveryUnclassifiedBody")),
            ),
            Some(_) if snapshot.is_some_and(|s| s.genre_filtered_count > 0) => (
                self.t("discoveryNoFilterTitle"),
                Some(self.tf(
                    "discoveryNoFilterBody",
                    &[(
                        "key",
                        (if self.pad.connected { "Y" } else { "G" }).to_string(),
                    )],
                )),
            ),
            Some(_) => (
                self.t("discoveryNoMatchesTitle"),
                Some(self.tf(
                    "discoveryNoMatchesBody",
                    &[("count", snapshot.map_or(0, |s| s.hidden_count).to_string())],
                )),
            ),
        }
    }

    /// Shown instead of a game when there is nothing to browse.
    fn discovery_empty_hero(&self, pal: &Palette) -> AnyElement {
        let snapshot = self.discovery.view();
        let (title, body) = self.empty_copy(snapshot);
        let hardware = snapshot.and_then(|s| s.hardware.as_ref()).map(|h| {
            self.tf(
                "discoveryHardwareLine",
                &[
                    ("cpu", h.cpu.clone()),
                    ("gpu", h.gpu.clone()),
                    ("ram", h.ram_gb.to_string()),
                ],
            )
        });
        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .px(px(64.0))
            .pt(px(28.0))
            .h(px(330.0))
            .child(
                div()
                    .text_size(px(20.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(pal.signal))
                    .child(self.t("modeDiscovery").to_uppercase()),
            )
            .child(
                div()
                    .text_size(px(54.0))
                    .line_height(px(64.0))
                    .font_weight(FontWeight::BLACK)
                    .line_clamp(2)
                    .child(title),
            )
            .when_some(body, |d, body| {
                d.child(
                    div()
                        .max_w(px(900.0))
                        .text_size(px(24.0))
                        .text_color(rgb(pal.muted))
                        .line_clamp(3)
                        .child(body),
                )
            })
            .when_some(hardware, |d, line| {
                d.child(
                    div()
                        .text_size(px(20.0))
                        .text_color(rgb(pal.muted))
                        .child(line),
                )
            })
            .into_any_element()
    }

    pub(crate) fn discovery_hero(&self, pal: &Palette) -> AnyElement {
        let Some(game) = self.discovery.selected() else {
            return self.discovery_empty_hero(pal);
        };
        let count = self.discovery.games().len();
        let title_size = match game.title.chars().count() {
            0..=14 => 96.0,
            15..=26 => 72.0,
            27..=44 => 54.0,
            _ => 42.0,
        };
        let position = self.tf(
            "discoveryPosition",
            &[
                ("position", (self.discovery.index + 1).to_string()),
                ("count", count.to_string()),
            ],
        );
        let tally = self.tf(
            if count == 1 {
                "discoveryCountOne"
            } else {
                "discoveryCount"
            },
            &[("count", count.to_string())],
        );
        let recommended = game.level == MatchLevel::Recommended;
        div()
            .flex()
            .h(px(330.0))
            .px(px(64.0))
            .pt(px(28.0))
            .gap(px(48.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(14.0))
                            .text_size(px(20.0))
                            .text_color(rgb(pal.muted))
                            .child(
                                div()
                                    .px(px(14.0))
                                    .py(px(4.0))
                                    .rounded(px(999.0))
                                    .border_2()
                                    .border_color(rgb(if recommended {
                                        pal.signal
                                    } else {
                                        pal.muted
                                    }))
                                    .text_color(rgb(if recommended {
                                        pal.signal
                                    } else {
                                        pal.muted
                                    }))
                                    .font_weight(FontWeight::BOLD)
                                    .child(self.t(level_key(game.level, false))),
                            )
                            .child(position),
                    )
                    .child(
                        div()
                            .text_size(px(title_size))
                            .line_height(px(title_size * 1.2))
                            .font_weight(FontWeight::BLACK)
                            .line_clamp(2)
                            .child(game.title.clone()),
                    )
                    .when(!game.developer.is_empty(), |d| {
                        d.child(
                            div()
                                .text_size(px(26.0))
                                .text_color(rgb(pal.muted))
                                .child(game.developer.clone()),
                        )
                    })
                    .child(
                        div()
                            .max_w(px(900.0))
                            .text_size(px(24.0))
                            .text_color(rgb(pal.muted))
                            .line_clamp(3)
                            .child(if game.blurb.is_empty() {
                                game.genres.join(" · ")
                            } else {
                                game.blurb.clone()
                            }),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .justify_end()
                    .w(px(560.0))
                    .gap(px(4.0))
                    .children(game.checks.iter().map(|check| self.check_row(check, pal)))
                    .child(
                        div()
                            .text_size(px(14.0))
                            .line_height(px(18.0))
                            .text_color(rgb(pal.muted))
                            .child(self.t("discoveryBarLegend")),
                    )
                    .child(
                        div()
                            .text_size(px(16.0))
                            .line_height(px(20.0))
                            .text_color(rgb(pal.muted))
                            .child(format!("{} {tally}", self.t("discoveryEstimate"))),
                    ),
            )
            .into_any_element()
    }

    fn discovery_card(
        &self,
        game: &MatchedGame,
        number: usize,
        offset: isize,
        pal: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let index = number - 1;
        let selected = offset == 0;
        let distance = offset.unsigned_abs().max(1);
        let (w, h) = if selected {
            (270.0, 405.0)
        } else {
            (near_width(distance), near_width(distance) * 1.5)
        };
        let dim = if selected {
            1.0
        } else {
            0.62 - 0.07 * distance.saturating_sub(1).min(3) as f32
        };
        let ring: Hsla = rgb(pal.signal).into();
        let hover_ring = with_alpha(ring, 0.55);
        let accent = color(&game.accent);
        let cover = self.discovery.covers.get(&game.id).cloned();
        let hide_labels = self.hide_labels() && cover.is_some();
        let ink = if cover.is_some() {
            rgb(0xFFFFFF).into()
        } else {
            ink_for(&game.accent)
        };
        div()
            .id(("discovery-card", index))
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
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    if !matches!(this.screen, crate::Screen::Shelf) {
                        return;
                    }
                    if let Some(target) = crate::pointer_selection(this.discovery.index, index) {
                        let dir = if target > this.discovery.index { 1 } else { -1 };
                        this.discovery_select(target, dir, cx);
                    } else if this.discovery.selected().is_some() {
                        // Clicking the focused card opens the browser-links
                        // menu, like activating it in Local mode.
                        this.set_screen(crate::Screen::DiscoveryOpen(0), cx);
                    }
                }),
            )
            .bg(linear_gradient(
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
                .child(
                    div()
                        .pt(px(4.0))
                        .text_size(px(if selected { 15.0 } else { 13.0 }))
                        .font_weight(FontWeight::BOLD)
                        .opacity(if game.level == MatchLevel::Recommended {
                            1.0
                        } else {
                            0.7
                        })
                        .child(self.t(level_key(game.level, true)).to_uppercase()),
                )
            })
            .into_any_element()
    }

    /// The Discovery card row: centred on the focused card and wrapping like the
    /// selection does. No Add card.
    pub(crate) fn discovery_card_row(
        &self,
        pal: &Palette,
        viewport_width: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let games = self.discovery.games();
        let count = games.len();
        if count == 0 {
            return div().flex_1().into_any_element();
        }
        let visible = count.min(2 * cards_per_side(viewport_width) + 1) as isize;
        let center = self.discovery.index.min(count - 1);
        let cards: Vec<AnyElement> = (-(visible / 2)..(visible - visible / 2))
            .map(|offset| {
                let at = (center as isize + offset).rem_euclid(count as isize) as usize;
                self.discovery_card(&games[at], at + 1, offset, pal, cx)
            })
            .collect();
        let row = div()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(28.0))
            .children(cards);
        let animate = self.motion && self.discovery.anim_epoch > 0;
        let epoch = self.discovery.anim_epoch;
        let dir = self.discovery.anim_dir;
        div()
            .relative()
            .flex()
            .flex_1()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .child(if animate {
                row.with_animation(
                    ("discovery-shuffle", epoch),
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

    /// A pill button on the setup screen: a genre chip or the confirm button.
    fn setup_pill(
        &self,
        pal: &Palette,
        index: usize,
        label: String,
        on: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let focused = self.discovery.setup_focus == index;
        div()
            .id(("discovery-setup", index))
            .px(px(24.0))
            .py(px(9.0))
            .rounded(px(999.0))
            .border_2()
            .border_color(rgb(if focused { pal.text } else { pal.panel_edge }))
            .bg(rgb(if on { pal.signal } else { pal.panel }))
            .text_color(rgb(if on { pal.on_signal } else { pal.text }))
            .text_size(px(21.0))
            .font_weight(FontWeight::BOLD)
            .cursor_pointer()
            .child(label)
            .on_click(cx.listener(move |this, _, _, cx| {
                if this.discovery.setup {
                    this.setup_activate(index, cx);
                }
            }))
            .into_any_element()
    }

    fn setup_head(&self, pal: &Palette) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .text_size(px(20.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(pal.signal))
                    .child(self.t("modeDiscovery").to_uppercase()),
            )
            .child(
                div()
                    .text_size(px(54.0))
                    .line_height(px(64.0))
                    .font_weight(FontWeight::BLACK)
                    .child(self.t("discoverySetupTitle")),
            )
            .into_any_element()
    }

    /// Six small bars, `tier` of them filled.
    fn tier_pips(&self, pal: &Palette, tier: u8) -> AnyElement {
        let text: Hsla = rgb(pal.text).into();
        div()
            .flex()
            .items_center()
            .gap(px(3.0))
            .children((1..=6u8).map(|step| {
                let fill: Hsla = if step <= tier {
                    rgb(pal.signal).into()
                } else {
                    with_alpha(text, 0.2)
                };
                div().w(px(14.0)).h(px(6.0)).rounded(px(2.0)).bg(fill)
            }))
            .into_any_element()
    }

    fn tier_badge(&self, pal: &Palette, tier: u8, size: f32, font: f32) -> AnyElement {
        div()
            .flex()
            .items_center()
            .justify_center()
            .flex_none()
            .w(px(size))
            .h(px(size))
            .rounded(px(6.0))
            .border_1()
            .border_color(rgb(pal.signal))
            .text_size(px(font))
            .font_weight(FontWeight::BOLD)
            .child(tier.to_string())
            .into_any_element()
    }

    fn setup_spec(
        &self,
        pal: &Palette,
        label_key: &str,
        value: String,
        estimated: bool,
        tier: Option<u8>,
    ) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(0.0))
            .gap(px(6.0))
            .child(
                div()
                    .text_size(px(18.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(pal.muted))
                    .child(self.t(label_key)),
            )
            .child(
                div()
                    .text_size(px(20.0))
                    .line_height(px(25.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .line_clamp(2)
                    .child(if estimated {
                        format!("≈ {value}")
                    } else {
                        value
                    }),
            )
            .when_some(tier, |d, tier| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(self.tier_badge(pal, tier, 32.0, 18.0))
                        .child(self.tier_pips(pal, tier)),
                )
            })
            .into_any_element()
    }

    /// First-time setup (and the "Genres" re-open): detected hardware, genre
    /// chips and a confirm button, with the tier scale beside them.
    pub(crate) fn discovery_setup(&self, pal: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let Some(snapshot) = self
            .discovery
            .snapshot
            .as_ref()
            .filter(|s| !self.discovery.loading && s.status == Status::Ready)
        else {
            // Loading, failed, unsupported, unclassified or nothing fits.
            let (title, body) = self.empty_copy(self.discovery.snapshot.as_ref());
            let waiting = self.discovery.loading || self.discovery.snapshot.is_none();
            return div()
                .flex()
                .flex_col()
                .flex_1()
                .gap(px(8.0))
                .px(px(64.0))
                .pt(px(28.0))
                .child(self.setup_head(pal))
                .child(
                    div()
                        .text_size(px(30.0))
                        .font_weight(FontWeight::BOLD)
                        .child(title),
                )
                .when_some(body, |d, body| {
                    d.child(
                        div()
                            .max_w(px(900.0))
                            .text_size(px(24.0))
                            .text_color(rgb(pal.muted))
                            .line_clamp(3)
                            .child(body),
                    )
                })
                .when(!waiting, |d| {
                    d.child(div().pt(px(10.0)).flex().child(self.setup_pill(
                        pal,
                        0,
                        self.t("discoverySetupBack"),
                        false,
                        cx,
                    )))
                })
                .into_any_element();
        };
        let matching = crate::discovery::count_matching(
            &snapshot.games,
            &self.discovery.setup_selected,
            self.discovery.setup_controller,
        );
        let tally = if matching == 0 {
            self.t("discoverySetupNoMatches")
        } else {
            self.tf(
                if matching == 1 {
                    "discoverySetupMatchesOne"
                } else {
                    "discoverySetupMatches"
                },
                &[("count", matching.to_string())],
            )
        };
        let chips = self.discovery.chips.len();
        let mut specs: Vec<AnyElement> = Vec::new();
        if let Some(h) = &snapshot.hardware {
            specs.push(self.setup_spec(
                pal,
                "discoveryCheckCpu",
                h.cpu.clone(),
                h.cpu_estimated,
                h.cpu_tier,
            ));
            specs.push(self.setup_spec(
                pal,
                "discoveryCheckGpu",
                h.gpu.clone(),
                h.gpu_estimated,
                h.gpu_tier,
            ));
            specs.push(self.setup_spec(
                pal,
                "discoveryCheckRam",
                self.tf("discoveryRamValue", &[("gb", h.ram_gb.to_string())]),
                false,
                None,
            ));
            specs.push(self.setup_spec(
                pal,
                "discoveryCheckOs",
                self.tf(
                    "discoveryWindowsValue",
                    &[("version", h.windows.to_string())],
                ),
                false,
                None,
            ));
        }
        let rows: Vec<AnyElement> = self
            .discovery
            .chips
            .chunks(crate::discovery::SETUP_COLS)
            .enumerate()
            .map(|(row, genres)| {
                div()
                    .flex()
                    .gap(px(12.0))
                    .children(genres.iter().enumerate().map(|(col, genre)| {
                        // Index 0 is the controller toggle.
                        let index = row * crate::discovery::SETUP_COLS + col + 1;
                        let on = self
                            .discovery
                            .setup_selected
                            .iter()
                            .any(|g| g.eq_ignore_ascii_case(genre));
                        let label = if on {
                            format!("✓ {genre}")
                        } else {
                            genre.clone()
                        };
                        self.setup_pill(pal, index, label, on, cx)
                    }))
                    .into_any_element()
            })
            .collect();
        let rule = || {
            div()
                .w_full()
                .h(px(1.0))
                .bg(with_alpha(rgb(pal.text).into(), 0.18))
        };
        let main = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(0.0))
            .gap(px(14.0))
            .child(self.setup_head(pal))
            .child(rule())
            .child(div().flex().gap(px(24.0)).children(specs))
            .child(rule())
            .child(self.setup_pill(
                pal,
                0,
                format!(
                    "{} {}",
                    if self.discovery.setup_controller {
                        "✓"
                    } else {
                        "☐"
                    },
                    self.t("discoverySetupControllerOnly")
                ),
                self.discovery.setup_controller,
                cx,
            ))
            .child(
                div()
                    .pt(px(4.0))
                    .text_size(px(24.0))
                    .font_weight(FontWeight::BOLD)
                    .child(self.t("discoverySetupGenres")),
            )
            .when(chips == 0, |d| {
                d.child(
                    div()
                        .text_size(px(20.0))
                        .text_color(rgb(pal.muted))
                        .child(self.t("discoverySetupNoGenres")),
                )
            })
            .child(div().flex().flex_col().gap(px(12.0)).children(rows))
            .child(
                div()
                    .pt(px(8.0))
                    .flex()
                    .items_center()
                    .gap(px(28.0))
                    .child(self.setup_pill(
                        pal,
                        chips + 1,
                        self.t("discoverySetupConfirm"),
                        true,
                        cx,
                    ))
                    .child(
                        div()
                            .text_size(px(22.0))
                            .text_color(rgb(pal.muted))
                            .child(tally),
                    ),
            );
        div()
            .flex()
            .flex_1()
            .gap(px(56.0))
            .px(px(64.0))
            .pt(px(28.0))
            .child(main)
            .child(self.setup_tier_rail(pal))
            .into_any_element()
    }

    /// The tier scale beside the setup choices: tier number, short name, bars.
    fn setup_tier_rail(&self, pal: &Palette) -> AnyElement {
        let rows = TIER_KEYS.iter().enumerate().map(|(i, key)| {
            let tier = i as u8 + 1;
            div()
                .flex()
                .items_center()
                .gap(px(14.0))
                .text_size(px(22.0))
                .font_weight(FontWeight::SEMIBOLD)
                .child(self.tier_badge(pal, tier, 34.0, 19.0))
                .child(div().flex_1().child(tier_name(&self.t(key))))
                .child(self.tier_pips(pal, tier))
        });
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(520.0))
            .self_start()
            .gap(px(14.0))
            .p(px(24.0))
            .rounded(px(16.0))
            .border_1()
            .border_color(rgb(pal.panel_edge))
            .bg(with_alpha(rgb(pal.panel).into(), 0.6))
            .child(
                div()
                    .text_size(px(24.0))
                    .font_weight(FontWeight::BOLD)
                    .child(self.t("discoveryHelpTitle")),
            )
            .child(
                div()
                    .text_size(px(18.0))
                    .text_color(rgb(pal.muted))
                    .child(self.t("discoverySetupTierNote")),
            )
            .children(rows)
            .into_any_element()
    }

    /// The Discovery open menu (A / Enter on the shelf): where the focused
    /// game opens in the browser. The shelf stays visible behind the overlay;
    /// `choice` is the highlighted target.
    pub(crate) fn discovery_open_dialog(
        &self,
        choice: usize,
        pal: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(game) = self.discovery.selected() else {
            return self.overlay(pal, div().into_any_element());
        };
        let targets = crate::discovery::open_targets(game);
        let choice = choice.min(targets.len().saturating_sub(1));
        let buttons: Vec<AnyElement> = targets
            .iter()
            .enumerate()
            .map(|(index, target)| {
                let target = *target;
                use crate::discovery::MenuTarget;
                use gspot_discovery::OpenTarget;
                let label = match target {
                    MenuTarget::Browser(OpenTarget::Store) => self.t("discoveryOpenStore"),
                    MenuTarget::Browser(OpenTarget::Appnetica) => {
                        self.t("discoverySearchAppnetica")
                    }
                    MenuTarget::Browser(OpenTarget::FitGirl) => self.t("discoverySearchFitgirl"),
                    MenuTarget::Download => self.t("discoveryDownload"),
                };
                self.dialog_button(
                    pal,
                    format!("discovery-open-{index}"),
                    label,
                    choice == index,
                    false,
                    false,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_screen(crate::Screen::Shelf, cx);
                    this.open_link(target, cx);
                }))
                .into_any_element()
            })
            .collect();
        let body = div()
            .flex()
            .flex_col()
            .gap(px(18.0))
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
                            .child(self.t("modeDiscovery")),
                    )
                    .child(
                        div()
                            .max_w(px(1000.0))
                            .text_size(px(34.0))
                            .line_height(px(42.0))
                            .font_weight(FontWeight::BLACK)
                            .line_clamp(2)
                            .child(game.title.clone()),
                    ),
            )
            .child(div().flex().gap(px(24.0)).children(buttons))
            .child(self.hint_line(pal, self.open_menu_hint()))
            .into_any_element();
        self.overlay(pal, body)
    }

    /// Footer hints while Discovery is showing.
    pub(crate) fn discovery_hints(&self, pal: &Palette) -> Vec<AnyElement> {
        let pad = self.pad.connected;
        if self.discovery.setup {
            let confirm = if pad {
                self.pad_button(pal, 0)
            } else {
                self.kbd(pal, "Enter")
            };
            let back = if pad {
                self.pad_button(pal, 1)
            } else {
                self.kbd(pal, "Esc")
            };
            return vec![
                self.hint(
                    self.kbd(pal, if pad { "D-pad" } else { "← → ↑ ↓" }),
                    self.t("move"),
                    pal,
                ),
                self.hint(confirm, self.t("discoverySetupSelect"), pal),
                self.hint(back, self.t("back"), pal),
            ];
        }
        let genres = if pad {
            self.pad_button(pal, 3)
        } else {
            self.kbd(pal, "G")
        };
        let open = if pad {
            self.pad_button(pal, 0)
        } else {
            self.kbd(pal, "Enter")
        };
        vec![
            self.hint(open, self.t("discoveryOpenLinks"), pal),
            self.hint(
                self.kbd(pal, if pad { "D-pad ← →" } else { "← →" }),
                self.t("browse"),
                pal,
            ),
            self.hint(genres, self.t("discoveryGenresButton"), pal),
            self.hint(
                self.kbd(pal, if pad { "LB" } else { "PgUp" }),
                self.t("modeLocal"),
                pal,
            ),
            self.hint(
                self.kbd(pal, if pad { "Start" } else { "," }),
                self.t("settings"),
                pal,
            ),
            self.hint(
                self.kbd(pal, if pad { "B" } else { "Esc" }),
                self.t("exit"),
                pal,
            ),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mark_left_centres_the_mark_and_clamps() {
        assert_eq!(mark_left(360.0, 0), -1.0);
        assert_eq!(mark_left(360.0, 500), 179.0);
        assert_eq!(mark_left(360.0, 1000), 359.0);
        assert_eq!(mark_left(360.0, 5000), 359.0);
    }

    #[test]
    fn every_label_key_exists_in_both_languages() {
        use crate::i18n::{Lang, t};
        let kinds = [
            CheckKind::Os,
            CheckKind::Cpu,
            CheckKind::Gpu,
            CheckKind::Ram,
        ];
        for lang in [Lang::En, Lang::Vi] {
            for kind in kinds {
                let key = check_label_key(kind);
                assert_ne!(t(lang, key), key, "{key} missing");
            }
            for level in [MatchLevel::Minimum, MatchLevel::Recommended] {
                for pill in [false, true] {
                    let key = level_key(level, pill);
                    assert_ne!(t(lang, key), key, "{key} missing");
                }
            }
        }
    }
}

/// Short tier name from a legend line such as "3 · Mainstream: GTX 960 ...".
fn tier_name(legend: &str) -> String {
    let rest = legend.split_once('·').map_or(legend, |(_, r)| r);
    rest.split(':').next().unwrap_or(rest).trim().to_string()
}

const TIER_KEYS: [&str; 6] = [
    "discoveryTierLegend1",
    "discoveryTierLegend2",
    "discoveryTierLegend3",
    "discoveryTierLegend4",
    "discoveryTierLegend5",
    "discoveryTierLegend6",
];

#[cfg(test)]
mod setup_tests {
    use super::*;

    #[test]
    fn tier_names_come_from_the_legend() {
        assert_eq!(tier_name("3 · Mainstream: GTX 960; Ryzen 5"), "Mainstream");
        assert_eq!(tier_name("1 · Nhập môn: đồ họa Intel"), "Nhập môn");
    }
}
