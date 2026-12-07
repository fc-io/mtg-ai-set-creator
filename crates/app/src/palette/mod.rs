//! A fuzzy picker over the window, as Zed's: the command palette (`⌘⇧P`,
//! every command in [`crate::commands`]) and "Go to File or Card" (`⌘T`,
//! every card, art image and other file of the set). It looks like the set
//! switcher ([`crate::set_switcher`]): a query, the rows that match
//! ([`fuzzy`]) with the matched letters bold, ↑/↓ to choose, Enter to run
//! and Escape to close. The workspace fills it ([`PaletteItem`]) and
//! carries out what it emits ([`PaletteEvent`]); only the visible rows are
//! drawn, so a few thousand files stay quick. As a prompt
//! ([`Palette::prompt`]) it has no rows: Enter gives back what was typed
//! (the note Flag for Review… asks for).

pub mod fuzzy;

use std::ops::Range;

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::theme;

pub enum PaletteEvent {
    /// Run the item at this index of the items given.
    Confirm(usize),
    /// A prompt's text, as typed (Enter).
    Text(String),
    Dismiss,
}

/// A row the picker can show.
#[derive(Clone, Debug, Default)]
pub struct PaletteItem {
    /// What the row says, matched first and highlighted.
    pub label: String,
    /// Beside the label, dimmer: a card's type, a file's folder.
    pub detail: String,
    /// Right-aligned: the command's shortcut, or a file kind.
    pub keys: String,
    /// Also matched, if the label isn't: a card's rules text, a path.
    pub extra: String,
    /// Higher floats up: recently used commands, cards before files.
    pub boost: i32,
    /// Other names matched as the label is, if it isn't (not highlighted):
    /// a card's English name beside the translated one shown
    /// ([`crate::card_names`]).
    pub aliases: Vec<String>,
}

/// A row that matches the query, and where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ranked {
    pub index: usize,
    pub score: i32,
    /// The label's matched characters, if it was the label that matched.
    pub positions: Vec<usize>,
}

/// The items that match `query`, best first: by score plus boost, then
/// by the items' own order. With no query, by boost then order.
pub fn rank(items: &[PaletteItem], query: &str) -> Vec<Ranked> {
    let mut ranked: Vec<Ranked> = items
        .iter()
        .enumerate()
        .filter_map(|(index, item)| {
            let alias =
                || item.aliases.iter().filter_map(|alias| fuzzy::fuzzy_match(query, alias)).map(|m| m.score).max();
            let (score, positions) = match (fuzzy::fuzzy_match(query, &item.label), alias()) {
                (Some(m), _) => (m.score, m.positions),
                // Another of its names: as the label, nothing to highlight.
                (None, Some(score)) => (score, Vec::new()),
                // Matched only by the detail or extra text: below label matches.
                (None, None) => {
                    let text = format!("{} {} {}", item.label, item.detail, item.extra);
                    (fuzzy::fuzzy_match(query, &text)?.score / 2, Vec::new())
                }
            };
            Some(Ranked { index, score: score + item.boost, positions })
        })
        .collect();
    ranked.sort_by(|a, b| b.score.cmp(&a.score).then(a.index.cmp(&b.index)));
    ranked
}

pub struct Palette {
    query: Entity<InputState>,
    items: Vec<PaletteItem>,
    rows: Vec<Ranked>,
    selected: usize,
    scroll: UniformListScrollHandle,
    /// Shown when nothing matches; a prompt's hint.
    empty: &'static str,
    /// A prompt: no rows, Enter gives the text ([`Palette::prompt`]).
    prompt: bool,
    _subscription: Subscription,
}

impl EventEmitter<PaletteEvent> for Palette {}

/// How tall a row is; rows are uniform, so only the visible ones draw.
const ROW_HEIGHT: Pixels = px(28.);
const MAX_ROWS: usize = 14;

impl Palette {
    pub fn new(
        placeholder: impl Into<SharedString>,
        empty: &'static str,
        items: Vec<PaletteItem>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let query = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder.into()));
        let subscription = cx.subscribe_in(&query, window, |this, _, event: &InputEvent, _, cx| match event {
            InputEvent::Change => this.filter(cx),
            InputEvent::PressEnter { .. } => this.confirm(cx),
            _ => {}
        });
        query.update(cx, |query, cx| query.focus(window, cx));
        let rows = rank(&items, "");
        Self {
            query,
            items,
            rows,
            selected: 0,
            scroll: UniformListScrollHandle::new(),
            empty,
            prompt: false,
            _subscription: subscription,
        }
    }

    /// A prompt for one line of text, starting as `value` to edit, with
    /// `hint` under it; Enter emits [`PaletteEvent::Text`].
    pub fn prompt(
        placeholder: impl Into<SharedString>,
        value: &str,
        hint: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut palette = Self::new(placeholder, hint, Vec::new(), window, cx);
        palette.prompt = true;
        let value = value.to_string();
        palette.query.update(cx, |query, cx| query.set_value(value, window, cx));
        palette
    }

    /// The text field, for tests that type into it.
    #[cfg(test)]
    pub fn query(&self) -> &Entity<InputState> {
        &self.query
    }

    fn filter(&mut self, cx: &mut Context<Self>) {
        let query = self.query.read(cx).value().to_string();
        self.rows = rank(&self.items, &query);
        self.selected = 0;
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        cx.notify();
    }

    fn select(&mut self, delta: isize, cx: &mut Context<Self>) {
        if self.rows.is_empty() {
            return;
        }
        let len = self.rows.len() as isize;
        self.selected = (self.selected as isize + delta).rem_euclid(len) as usize;
        self.scroll.scroll_to_item(self.selected, ScrollStrategy::Nearest);
        cx.notify();
    }

    fn confirm(&mut self, cx: &mut Context<Self>) {
        if self.prompt {
            let text = self.query.read(cx).value().to_string();
            cx.emit(PaletteEvent::Text(text));
            return;
        }
        if let Some(row) = self.rows.get(self.selected) {
            cx.emit(PaletteEvent::Confirm(row.index));
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let keys = &event.keystroke;
        match keys.key.as_str() {
            "up" => self.select(-1, cx),
            "down" => self.select(1, cx),
            "pageup" => self.select(-(MAX_ROWS as isize), cx),
            "pagedown" => self.select(MAX_ROWS as isize, cx),
            "n" | "j" if keys.modifiers.control => self.select(1, cx),
            "p" | "k" if keys.modifiers.control => self.select(-1, cx),
            "escape" => cx.emit(PaletteEvent::Dismiss),
            _ => return,
        }
        cx.stop_propagation();
    }

    fn render_rows(&mut self, range: Range<usize>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let colors = theme::colors(cx);
        range
            .map(|row_ix| {
                let row = &self.rows[row_ix];
                let item = &self.items[row.index];
                let index = row.index;
                div()
                    .id(("palette-row", row_ix))
                    .w_full()
                    .h(ROW_HEIGHT)
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .rounded(px(4.))
                    .when(row_ix == self.selected, |el| el.bg(colors.ghost_element_selected))
                    .hover(|el| el.bg(colors.ghost_element_hover))
                    .cursor_pointer()
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(PaletteEvent::Confirm(index))))
                    .child(div().flex_none().text_color(colors.text).child(highlighted(
                        &item.label,
                        &row.positions,
                        colors.text_accent,
                    )))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_size(theme::TEXT_UI_SM_SIZE)
                            .text_color(colors.text_placeholder)
                            .child(item.detail.clone()),
                    )
                    .when(!item.keys.is_empty(), |el| {
                        el.child(
                            div()
                                .flex_none()
                                .px_1p5()
                                .rounded(px(4.))
                                .bg(colors.element_background)
                                .text_size(theme::TEXT_UI_SM_SIZE)
                                .text_color(colors.text_muted)
                                .child(item.keys.clone()),
                        )
                    })
                    .into_any_element()
            })
            .collect()
    }
}

/// `text` with the characters at `positions` bold and coloured.
fn highlighted(text: &str, positions: &[usize], color: Hsla) -> StyledText {
    let mut highlights = Vec::new();
    let mut offsets = text.char_indices().map(|(offset, c)| (offset, offset + c.len_utf8()));
    let mut at = 0;
    for &position in positions {
        let Some((start, end)) = offsets.nth(position - at) else { break };
        at = position + 1;
        let style = HighlightStyle { color: Some(color), font_weight: Some(FontWeight::BOLD), ..Default::default() };
        highlights.push((start..end, style));
    }
    StyledText::new(text.to_string()).with_highlights(highlights)
}

impl Focusable for Palette {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.query.read(cx).focus_handle(cx)
    }
}

impl Render for Palette {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let count = self.rows.len();
        let height = ROW_HEIGHT * count.clamp(1, MAX_ROWS) as f32 + px(8.);
        div()
            .id("palette")
            .key_context("Palette")
            .capture_key_down(cx.listener(Self::on_key))
            .w(px(600.))
            .flex()
            .flex_col()
            .bg(colors.panel_background)
            .border_1()
            .border_color(colors.border)
            .rounded(px(8.))
            .shadow_lg()
            .overflow_hidden()
            .text_size(theme::TEXT_UI_SIZE)
            .child(div().p_2().border_b_1().border_color(colors.border_variant).child(Input::new(&self.query)))
            .child(div().h(height).p_1().child(if count == 0 {
                div()
                    .px_3()
                    .py_1()
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .text_color(colors.text_placeholder)
                    .child(self.empty)
                    .into_any_element()
            } else {
                uniform_list("palette-rows", count, cx.processor(|this, range, _, cx| this.render_rows(range, cx)))
                    .track_scroll(&self.scroll)
                    .size_full()
                    .into_any_element()
            }))
            .child(
                div()
                    .px_3()
                    .py_1()
                    .border_t_1()
                    .border_color(colors.border_variant)
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .text_color(colors.text_placeholder)
                    .child(if self.prompt {
                        "↵ done · esc cancel".to_string()
                    } else {
                        format!("↵ run · ↑↓ choose · esc close · {count} of {}", self.items.len())
                    }),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{PaletteItem, rank};

    fn item(label: &str, boost: i32) -> PaletteItem {
        PaletteItem { label: label.into(), boost, ..Default::default() }
    }

    fn labels(items: &[PaletteItem], query: &str) -> Vec<String> {
        rank(items, query).into_iter().map(|row| items[row.index].label.clone()).collect()
    }

    #[test]
    fn no_query_lists_by_boost_then_order() {
        let items = [item("A", 0), item("B", 3), item("C", 0), item("D", 1)];
        assert_eq!(labels(&items, ""), ["B", "D", "A", "C"]);
    }

    #[test]
    fn recent_items_float_up_among_close_matches() {
        let items = [item("View: Zoom In", 0), item("View: Zoom Out", 0)];
        assert_eq!(labels(&items, "zoom"), ["View: Zoom In", "View: Zoom Out"]);
        let items = [item("View: Zoom In", 0), item("View: Zoom Out", 12)];
        assert_eq!(labels(&items, "zoom"), ["View: Zoom Out", "View: Zoom In"]);
        // A boost doesn't rescue a poor match.
        let items = [item("Card: Duplicate", 0), item("Agent: Write Flavor Text", 12)];
        assert_eq!(labels(&items, "dup"), ["Card: Duplicate"]);
    }

    #[test]
    fn detail_and_extra_match_below_labels() {
        let items = [
            PaletteItem { label: "Serra Angel".into(), detail: "Creature — Angel".into(), ..Default::default() },
            PaletteItem { label: "Angelic Gift".into(), detail: "Enchantment — Aura".into(), ..Default::default() },
        ];
        assert_eq!(labels(&items, "angel"), ["Angelic Gift", "Serra Angel"]);
        assert_eq!(labels(&items, "enchant"), ["Angelic Gift"]);
        assert!(rank(&items, "enchant")[0].positions.is_empty());
    }

    #[test]
    fn another_name_matches_as_the_label_does() {
        // A card listed by its Swedish name, beside art named in English.
        let items = [
            PaletteItem { label: "serra_angel.png".into(), boost: 10, ..Default::default() },
            PaletteItem {
                label: "Serras ängel".into(),
                aliases: vec!["Serra Angel".into()],
                extra: "card/serra_angel.toml".into(),
                boost: 20,
                ..Default::default()
            },
        ];
        assert_eq!(labels(&items, "serra angel"), ["Serras ängel", "serra_angel.png"]);
        assert!(rank(&items, "serra angel")[0].positions.is_empty());
        assert_eq!(rank(&items, "ängel")[0].positions, [7, 8, 9, 10, 11]);
    }
}
