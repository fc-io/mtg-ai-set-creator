//! The set overview tab: the set's name and description, its numbers
//! (colours, rarities, mana curve, creatures) and every card as a small
//! preview in collector-number order. Clicking a card opens its tab. It
//! reads the cards again whenever the workspace sees files change.

use std::path::{Path, PathBuf};

use card::stats::{self, ColorGroup, SetStats};
use card::{Card, Rarity, project as files};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::project::Project;
use crate::theme;

/// How wide each card is drawn in the grid.
const CARD_WIDTH: Pixels = px(176.);
/// The overview's tab path: no file, a name of its own beside `set.toml`.
const TAB_FILE: &str = ".set-overview";

pub enum OverviewEvent {
    /// Open this card's tab.
    Open(PathBuf),
    /// Open `set.toml` in the TOML editor.
    EditSet,
    /// Number the set's cards again, by colour.
    Renumber,
}

pub struct SetOverview {
    project: Entity<Project>,
    path: PathBuf,
    /// The cards that parse, in collector-number order.
    cards: Vec<(PathBuf, Card)>,
    _subscription: Subscription,
}

impl EventEmitter<OverviewEvent> for SetOverview {}

impl SetOverview {
    pub fn new(project: Entity<Project>, cx: &mut Context<Self>) -> Self {
        let path = project.read(cx).root.join(TAB_FILE);
        let subscription = cx.observe(&project, |_, _, cx| cx.notify());
        let mut overview = Self {
            project,
            path,
            cards: Vec::new(),
            _subscription: subscription,
        };
        overview.reload(cx);
        overview
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The set's cards that parse, in collector-number order.
    pub fn read_cards(root: &Path) -> Vec<(PathBuf, Card)> {
        let mut cards: Vec<(PathBuf, Card)> = files::card_files(root)
            .into_iter()
            .filter_map(|path| {
                let text = std::fs::read_to_string(&path).ok()?;
                Some((path, Card::from_toml(&text).ok()?))
            })
            .collect();
        cards.sort_by_cached_key(|(_, card)| stats::collector_key(card));
        cards
    }

    /// Reads the cards from disk again.
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        self.cards = Self::read_cards(&self.project.read(cx).root);
        cx.notify();
    }
}

fn hex(rgb: u32) -> Hsla {
    rgba(rgb << 8 | 0xff).into()
}

fn group_color(group: ColorGroup) -> Hsla {
    hex(match group {
        ColorGroup::White => 0xf3eccb,
        ColorGroup::Blue => 0x3d8fd6,
        ColorGroup::Black => 0x6b5f5b,
        ColorGroup::Red => 0xd6532f,
        ColorGroup::Green => 0x3f9a57,
        ColorGroup::Multicolor => 0xd4b25b,
        ColorGroup::Colorless => 0xa9aeb3,
    })
}

fn rarity_label(rarity: Rarity) -> &'static str {
    match rarity {
        Rarity::Common => "Common",
        Rarity::Uncommon => "Uncommon",
        Rarity::Rare => "Rare",
        Rarity::Mythic => "Mythic",
        Rarity::Special => "Special",
    }
}

fn rarity_dot(rarity: Rarity) -> Hsla {
    hex(match rarity {
        Rarity::Common => 0x9a9a9a,
        Rarity::Uncommon => 0x9fb4c2,
        Rarity::Rare => 0xd4b25b,
        Rarity::Mythic => 0xe0612c,
        Rarity::Special => 0x8d5ab8,
    })
}

/// A labelled block of the stats row.
fn stat_block(title: &'static str, colors: &theme::ThemeColors) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_1p5()
        .p_3()
        .rounded(px(6.))
        .bg(colors.panel_background)
        .border_1()
        .border_color(colors.border_variant)
        .child(
            div()
                .text_size(theme::TEXT_UI_SM_SIZE)
                .text_color(colors.text_placeholder)
                .child(title),
        )
}

impl SetOverview {
    fn render_header(&self, stats: &SetStats, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let project = self.project.read(cx);
        let name = project.display_name();
        let code = project.set.code.clone();
        let description = project.set.description.clone();
        let button = |id: &'static str, label: &'static str| {
            div()
                .id(id)
                .px_2()
                .py_0p5()
                .rounded(px(4.))
                .border_1()
                .border_color(colors.border)
                .bg(colors.element_background)
                .text_size(theme::TEXT_UI_SM_SIZE)
                .text_color(colors.text)
                .hover(|el| el.bg(colors.ghost_element_hover))
                .cursor_pointer()
                .child(label)
        };

        // Colour distribution: one bar, a segment per group.
        let total = stats.cards.max(1) as f32;
        let color_bar = div()
            .flex()
            .flex_row()
            .w(px(220.))
            .h(px(12.))
            .rounded(px(3.))
            .overflow_hidden()
            .bg(colors.element_background)
            .children(ColorGroup::ALL.iter().zip(stats.colors).filter(|(_, n)| *n > 0).map(
                |(group, n)| {
                    div()
                        .h_full()
                        .w(relative(n as f32 / total))
                        .bg(group_color(*group))
                },
            ));
        let color_legend = div()
            .flex()
            .flex_row()
            .gap_2()
            .text_size(theme::TEXT_UI_SM_SIZE)
            .text_color(colors.text_muted)
            .children(ColorGroup::ALL.iter().zip(stats.colors).map(|(group, n)| {
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_0p5()
                    .child(div().size(px(8.)).rounded_full().bg(group_color(*group)))
                    .child(format!("{}{n}", group.letter()))
            }));

        let rarities = div().flex().flex_col().gap_0p5().children(
            stats::RARITIES
                .iter()
                .zip(stats.rarities)
                .filter(|(rarity, n)| *n > 0 || **rarity != Rarity::Special)
                .map(|(rarity, n)| {
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1p5()
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .child(div().size(px(8.)).rounded_full().bg(rarity_dot(*rarity)))
                        .child(div().w(px(64.)).text_color(colors.text_muted).child(rarity_label(*rarity)))
                        .child(n.to_string())
                }),
        );

        // Mana curve: a column per mana value, scaled to the tallest.
        let tallest = stats.curve.iter().copied().max().unwrap_or(0).max(1) as f32;
        let curve = div()
            .flex()
            .flex_row()
            .items_end()
            .gap_1()
            .children(stats.curve.iter().enumerate().map(|(value, n)| {
                let label = if value == stats::CURVE_MAX {
                    format!("{value}+")
                } else {
                    value.to_string()
                };
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_0p5()
                    .w(px(20.))
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .child(div().text_color(colors.text_muted).child(n.to_string()))
                    .child(
                        div()
                            .w(px(14.))
                            .h(px(2. + 48. * *n as f32 / tallest))
                            .rounded_t(px(2.))
                            .bg(colors.border_focused),
                    )
                    .child(div().text_color(colors.text_placeholder).child(label))
            }));

        let creature_share = stats.creatures as f32 / total;
        let creatures = div()
            .flex()
            .flex_col()
            .gap_1()
            .text_size(theme::TEXT_UI_SM_SIZE)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .w(px(140.))
                    .h(px(12.))
                    .rounded(px(3.))
                    .overflow_hidden()
                    .bg(colors.element_background)
                    .child(div().h_full().w(relative(creature_share)).bg(hex(0x3f9a57))),
            )
            .child(format!("Creatures {}", stats.creatures))
            .child(
                div()
                    .text_color(colors.text_muted)
                    .child(format!("Non-creatures {}", stats.non_creatures)),
            );

        div()
            .flex()
            .flex_col()
            .gap_3()
            .px_6()
            .pt_5()
            .pb_4()
            .border_b_1()
            .border_color(colors.border_variant)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .text_size(px(22.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(colors.text)
                            .child(name),
                    )
                    .when(!code.is_empty(), |el| {
                        el.child(
                            div()
                                .px_1p5()
                                .rounded(px(4.))
                                .bg(colors.element_background)
                                .text_size(theme::TEXT_UI_SM_SIZE)
                                .text_color(colors.text_muted)
                                .child(code),
                        )
                    })
                    .child(div().flex_1())
                    .child(button("overview-renumber", "Renumber cards").on_click(cx.listener(
                        |_, _, _, cx| cx.emit(OverviewEvent::Renumber),
                    )))
                    .child(button("overview-edit-set", "Edit set.toml").on_click(cx.listener(
                        |_, _, _, cx| cx.emit(OverviewEvent::EditSet),
                    ))),
            )
            .when(!description.is_empty(), |el| {
                el.child(
                    div()
                        .text_size(theme::TEXT_UI_SIZE)
                        .text_color(colors.text_muted)
                        .child(description),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap_3()
                    .text_color(colors.text)
                    .child(
                        stat_block("CARDS", &colors).child(
                            div()
                                .text_size(px(28.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(stats.cards.to_string()),
                        ),
                    )
                    .child(stat_block("COLOURS", &colors).child(color_bar).child(color_legend))
                    .child(stat_block("RARITY", &colors).child(rarities))
                    .child(stat_block("MANA CURVE", &colors).child(curve))
                    .child(stat_block("TYPES", &colors).child(creatures)),
            )
    }
}

impl Render for SetOverview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let stats = SetStats::of(self.cards.iter().map(|(_, card)| card));
        let header = self.render_header(&stats, cx);
        let (set, root) = {
            let project = self.project.read(cx);
            (project.set.clone(), project.root.clone())
        };
        let cards: Vec<_> = self
            .cards
            .iter()
            .enumerate()
            .map(|(ix, (path, card))| {
                let slot = format!("overview:{}", path.display());
                let image = crate::card_image::view(card, &set, &root, CARD_WIDTH, slot, window, cx);
                let path = path.clone();
                div()
                    .id(("overview-card", ix))
                    .p_1()
                    .rounded(px(10.))
                    .hover(|el| el.bg(colors.ghost_element_hover))
                    .cursor_pointer()
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(OverviewEvent::Open(path.clone()))
                    }))
                    .child(image)
            })
            .collect();
        let empty = cards.is_empty();
        div()
            .id("set-overview")
            .size_full()
            .overflow_y_scroll()
            .bg(colors.editor_background)
            .child(header)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap_3()
                    .p_6()
                    .children(cards)
                    .when(empty, |el| {
                        el.text_color(colors.text_placeholder)
                            .child("No cards yet — ⌘N makes one.")
                    }),
            )
    }
}
