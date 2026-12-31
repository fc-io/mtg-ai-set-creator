//! A fuzzy picker over the window, as Zed's: the command palette (`⌘⇧P`,
//! every command in [`crate::commands`]) and "Go to File…" (`⌘P`, every
//! file of the set, `crate::workspace::finder`). It looks like the set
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
    /// ⌘↵ on it, in a picker that opens files in a split ([`Palette::with_split`]).
    ConfirmSplit(usize),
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

/// More for a row to show, for pickers that have it ([`Palette::with_extras`]).
#[derive(Clone, Debug, Default)]
pub struct RowExtra {
    /// Right after the label, dimmer: the name in the other language.
    pub note: String,
    /// A card's mana cost (`{2}{U}`), drawn as symbols before the keys.
    pub mana: String,
}

/// Ranks a picker's items for a query, in place of [`rank`].
type Ranker = Box<dyn Fn(&str) -> Vec<Ranked>>;

/// A row that matches the query, and where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ranked {
    pub index: usize,
    pub score: i32,
    /// The label's matched characters, if it was the label that matched.
    pub positions: Vec<usize>,
}

/// What a name that starts with the query (case and diacritics aside)
/// scores more; one that is the query, twice that.
const PREFIX: i32 = 40;

/// The items that match `query`, best first: by score plus boost, then
/// by the items' own order. With no query, by boost then order. A label or
/// alias the query starts or is scores up ([`PREFIX`]).
pub fn rank(items: &[PaletteItem], query: &str) -> Vec<Ranked> {
    let query_folded = fuzzy::folded(query.trim());
    let whole = |name: &str| -> i32 {
        if query_folded.is_empty() {
            return 0;
        }
        let name = fuzzy::folded(name);
        if name == query_folded {
            2 * PREFIX
        } else if name.starts_with(&query_folded) {
            PREFIX
        } else {
            0
        }
    };
    let mut ranked: Vec<Ranked> = items
        .iter()
        .enumerate()
        .filter_map(|(index, item)| {
            // Each name folded and compared whole once.
            let (label_whole, mut alias_whole) = (whole(&item.label), 0);
            let alias = item
                .aliases
                .iter()
                .filter_map(|alias| {
                    let whole = whole(alias);
                    alias_whole = alias_whole.max(whole);
                    Some(fuzzy::fuzzy_match(query, alias)?.score + whole)
                })
                .max();
            // The label's match is shown (highlighted) unless another name
            // the query starts or is beats it; the better score counts.
            let label = fuzzy::fuzzy_match(query, &item.label).map(|m| (m.score + label_whole, m));
            let (score, positions) = match (label, alias) {
                (Some((score, m)), alias) => {
                    let positions = if alias_whole > label_whole { Vec::new() } else { m.positions };
                    (score.max(alias.unwrap_or(i32::MIN)), positions)
                }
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
    /// Each item's [`RowExtra`], or none.
    extras: Vec<RowExtra>,
    /// Unavailable commands keep their place and explain how to enable them.
    hints: Vec<Option<&'static str>>,
    rows: Vec<Ranked>,
    selected: usize,
    scroll: UniformListScrollHandle,
    /// Shown when nothing matches; a prompt's hint.
    empty: &'static str,
    /// A prompt: no rows, Enter gives the text ([`Palette::prompt`]).
    prompt: bool,
    /// ⌘↵ opens the row in a split ([`Palette::with_split`]).
    split: bool,
    /// Ranks the items for a query instead of [`rank`] ([`Palette::with_ranker`]).
    ranker: Option<Ranker>,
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
            extras: Vec::new(),
            hints: Vec::new(),
            rows,
            selected: 0,
            scroll: UniformListScrollHandle::new(),
            empty,
            prompt: false,
            split: false,
            ranker: None,
            _subscription: subscription,
        }
    }

    /// Rows are files: the footer says "open", and ⌘↵ emits
    /// [`PaletteEvent::ConfirmSplit`].
    pub fn with_split(mut self) -> Self {
        self.split = true;
        self
    }

    /// Ranks with `ranker` (Go to File's stricter match) instead of [`rank`].
    pub fn with_ranker(mut self, ranker: impl Fn(&str) -> Vec<Ranked> + 'static) -> Self {
        self.rows = ranker("");
        self.ranker = Some(Box::new(ranker));
        self
    }

    /// Each item's other-language name and mana cost, in items' order.
    pub fn with_extras(mut self, extras: Vec<RowExtra>) -> Self {
        self.extras = extras;
        self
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

    pub fn with_hints(mut self, hints: Vec<Option<&'static str>>) -> Self {
        self.hints = hints;
        self
    }

    /// The text field, for tests that type into it.
    #[cfg(test)]
    pub fn query(&self) -> &Entity<InputState> {
        &self.query
    }

    /// The rows shown, best first: the items' labels, for tests.
    #[cfg(test)]
    pub fn shown(&self) -> Vec<String> {
        self.rows.iter().map(|row| self.items[row.index].label.clone()).collect()
    }

    /// The selected row's item, by its index.
    pub fn selected_item(&self) -> Option<usize> {
        self.rows.get(self.selected).map(|row| row.index)
    }

    /// Has these items and `ranker` from now on, for the text typed, with
    /// the item `on` selected if it still shows; still at the top if no
    /// other row was selected. Without [`RowExtra`]s.
    pub fn replace(
        &mut self,
        items: Vec<PaletteItem>,
        ranker: impl Fn(&str) -> Vec<Ranked> + 'static,
        on: Option<usize>,
        cx: &mut Context<Self>,
    ) {
        let on = on.filter(|_| self.selected > 0);
        self.items = items;
        self.extras = Vec::new();
        self.hints.clear();
        self.ranker = Some(Box::new(ranker));
        self.filter(cx);
        if let Some(row) = on.and_then(|on| self.rows.iter().position(|row| row.index == on)) {
            self.selected = row;
            self.scroll.scroll_to_item(row, ScrollStrategy::Nearest);
        }
    }

    fn filter(&mut self, cx: &mut Context<Self>) {
        let query = self.query.read(cx).value().to_string();
        self.rows = match &self.ranker {
            Some(ranker) => ranker(&query),
            None => rank(&self.items, &query),
        };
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
            "enter" if self.split && keys.modifiers.secondary() => {
                if let Some(row) = self.rows.get(self.selected) {
                    cx.emit(PaletteEvent::ConfirmSplit(row.index));
                }
            }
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
                let extra = self.extras.get(row.index).cloned().unwrap_or_default();
                let index = row.index;
                div()
                    .id(("palette-row", row_ix))
                    .when_some(self.hints.get(index).copied().flatten(), |el, hint| {
                        el.opacity(0.5).tooltip(move |window, cx| {
                            gpui_kit::component::tooltip::Tooltip::new(hint).build(window, cx)
                        })
                    })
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
                    .when(!extra.note.is_empty(), |el| {
                        el.child(div().flex_none().text_color(colors.text_muted).child(extra.note.clone()))
                    })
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
                    .when(!extra.mana.is_empty(), |el| {
                        el.child(
                            crate::agent::mana_text::line(&extra.mana, px(13.))
                                .flex_none()
                                .flex_nowrap()
                                .text_size(theme::TEXT_UI_SM_SIZE),
                        )
                    })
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

/// `text` with the characters at `positions` bold and colored.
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
                    } else if self.split {
                        let split = crate::keys::label("secondary-enter");
                        format!(
                            "↵ open · {split} open in split · ↑↓ choose · esc close · {count} of {}",
                            self.items.len()
                        )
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

    #[test]
    fn a_name_the_query_starts_beats_a_closer_fuzzy_one() {
        let items = [
            PaletteItem { label: "Gravecrawler".into(), ..Default::default() },
            PaletteItem { label: "Grave".into(), ..Default::default() },
            PaletteItem {
                label: "Gisela, the Broken Blade".into(),
                aliases: vec!["giant".into()],
                ..Default::default()
            },
        ];
        assert_eq!(labels(&items, "grave"), ["Grave", "Gravecrawler"]);
        assert_eq!(labels(&items, "giant")[0], "Gisela, the Broken Blade");
    }
}
