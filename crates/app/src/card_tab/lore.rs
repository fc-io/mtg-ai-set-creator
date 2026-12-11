//! The set's lore in a tab (`docs/lore.md`): a Markdown file opens on its
//! rendered Preview ([`super::markdown_view`]); a lore page's Preview has
//! a sidebar with the cards that reference it (linked in their `lore`
//! field or mentioning its names, [`card::lore::references`]) and the
//! agent's lore quick actions; a creature-type page's Preview lists the
//! cards of its type ([`card::lore::cards_of_type`]). A card's sidebar
//! lists the pages it links to and those about its creature types
//! ([`card::lore::by_type`]). What they show is read from disk in [`CardTab::refresh_lore`],
//! when the tab opens and when cards or lore change; a lore page's
//! references read every card, so in the background.

use std::path::PathBuf;

use card::lore::{self, Reference};
use gpui_kit::*;

use super::sidebar::{Row, section_header};
use super::{CardCommand, CardTab};
use crate::agent::lore::{CARD_PROMPTS, PAGE_PROMPTS};
use crate::theme;

/// The lore a tab shows, as last read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LoreState {
    /// A card's linked pages: title and file.
    pub linked: Vec<(String, PathBuf)>,
    /// A card's creature-type pages it doesn't link: title and file.
    pub by_type: Vec<(String, PathBuf)>,
    /// A card's lore lints ([`card::lore::lints`]).
    pub lints: Vec<card::lint::Lint>,
    /// A lore page's referencing cards: name, file and why.
    pub references: Vec<(String, PathBuf, Reference)>,
    /// A creature-type page's cards of its types: name, file and mana cost.
    pub of_type: Vec<(String, PathBuf, Option<String>)>,
}

/// A lore page's [`LoreState::references`] and [`LoreState::of_type`].
type PageCards = (Vec<(String, PathBuf, Reference)>, Vec<(String, PathBuf, Option<String>)>);

/// The cards of the set at `root` that reference the lore page at `path`
/// (its text `text`): name (as the app lists it, in `names`), file and
/// why; and the cards of its creature types (`dict`, the set's, reads
/// them), with their mana costs.
pub(super) fn page_cards(
    root: &std::path::Path,
    path: PathBuf,
    text: String,
    names: &card::lang::Locale,
    dict: &card::lang::Dictionary,
) -> PageCards {
    let pages = lore::pages(root);
    let cards: Vec<(PathBuf, card::Card)> = card::project::card_files(root)
        .into_iter()
        .filter_map(|path| {
            let text = std::fs::read_to_string(&path).ok()?;
            Some((path, card::Card::from_toml(&text).ok()?))
        })
        .collect();
    let id = lore::page_id(root, &path).unwrap_or_default();
    let page = lore::Page::new(path, id, text);
    let references = lore::references(&page, &pages, dict, &cards)
        .into_iter()
        .map(|(path, card, why)| (names.name(card).to_string(), path.to_path_buf(), why))
        .collect();
    let of_type = lore::cards_of_type(&page, dict, &cards)
        .into_iter()
        .map(|(path, card)| (names.full_name(card), path.to_path_buf(), card.mana_cost.clone()))
        .collect();
    (references, of_type)
}

impl CardTab {
    /// Whether the tab's file is Markdown (`.md`): it has a Preview.
    pub fn is_markdown(&self) -> bool {
        self.path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("md") || ext.eq_ignore_ascii_case("markdown"))
    }

    /// Whether the tab's file is a page of the set's `lore/`.
    pub fn is_lore(&self, cx: &App) -> bool {
        lore::is_page(&self.project.read(cx).root, &self.path)
    }

    /// Reads what the tab shows about lore again: a card's linked pages
    /// and lints, a lore page's referencing cards (in the background, the
    /// last asked for taking the place of one still reading).
    pub fn refresh_lore(&mut self, cx: &mut Context<Self>) {
        let pages = self.is_card().then(|| lore::pages(&self.project.read(cx).root));
        self.refresh_lore_with(pages.as_deref().unwrap_or_default(), cx);
    }

    /// Whether the tab's lore follows the set's cards, not only its own
    /// text and the lore pages: a lore page's references do.
    pub fn lore_follows_cards(&self, cx: &App) -> bool {
        !self.is_card() && self.is_lore(cx)
    }

    /// [`Self::refresh_lore`] with the set's lore pages ([`lore::pages`])
    /// read once for many tabs (a card's linked pages and lints are made
    /// from them; a lore page reads its own).
    pub fn refresh_lore_with(&mut self, pages: &[lore::Page], cx: &mut Context<Self>) {
        let root = self.project.read(cx).root.clone();
        self.lore_task = None;
        let mut state = LoreState::default();
        if self.is_card()
            && let Some(card) = &self.card
        {
            state.linked =
                lore::linked(card, pages).into_iter().map(|page| (page.title.clone(), page.path.clone())).collect();
            let dict = &self.project.read(cx).set.locale.dict;
            state.by_type = lore::by_type(card, pages, dict)
                .into_iter()
                .filter(|page| !state.linked.iter().any(|(_, path)| *path == page.path))
                .map(|page| (page.title.clone(), page.path.clone()))
                .collect();
            state.lints = lore::lints(&root, card, pages);
        } else if self.is_lore(cx) {
            let (path, text) = (self.path.clone(), self.text(cx));
            let set = &self.project.read(cx).set;
            let (names, dict) = (crate::card_names::locale(set).clone(), set.locale.dict.clone());
            let read = cx.background_spawn(async move { page_cards(&root, path, text, &names, &dict) });
            self.lore_task = Some(cx.spawn(async move |this, cx| {
                let (references, of_type) = read.await;
                this.update(cx, |this, cx| this.take_lore(LoreState { references, of_type, ..Default::default() }, cx))
                    .ok();
            }));
            return;
        }
        self.take_lore(state, cx);
    }

    /// A creature-type page's cards of its types, as last read: name,
    /// file and mana cost.
    #[cfg(test)]
    pub fn cards_of_type(&self) -> &[(String, PathBuf, Option<String>)] {
        &self.lore.of_type
    }

    /// A card's creature-type pages it doesn't link, as last read: title
    /// and file.
    #[cfg(test)]
    pub fn lore_by_type(&self) -> &[(String, PathBuf)] {
        &self.lore.by_type
    }

    fn take_lore(&mut self, state: LoreState, cx: &mut Context<Self>) {
        if state != self.lore {
            self.lore = state;
            cx.notify();
        }
    }

    /// The card sidebar's "Lore": the pages the card links to and those
    /// about its creature types ("by type"), and the agent's lore prompts.
    pub(super) fn render_card_lore(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut rows: Vec<Row> =
            self.lore
                .linked
                .iter()
                .map(|(title, path)| Row::new(format!("📜 {title}"), "", CardCommand::Open(path.clone())))
                .chain(
                    self.lore.by_type.iter().map(|(title, path)| {
                        Row::new(format!("📜 {title}"), "by type", CardCommand::Open(path.clone()))
                    }),
                )
                .collect();
        if rows.is_empty() {
            rows.push(Row::disabled(
                "No linked lore pages",
                "Add lore = [\"characters/…\"] to the card, or Link to lore",
            ));
        }
        rows.extend(CARD_PROMPTS.map(|(label, prompt)| Row::new(label, "", CardCommand::Ask(prompt))));
        self.section_rows("Lore", rows, cx)
    }

    /// Whether the open lore page has the `Agent: always` line.
    pub fn always_for_agent(&self, cx: &App) -> bool {
        lore::Page::new(self.path.clone(), String::new(), self.text(cx)).always_for_agent
    }

    /// Adds the lore page's `Agent: always` line, or removes it, through
    /// the tab's text (the rest of the page as it is).
    pub fn toggle_always_for_agent(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.text(cx);
        let on = !self.always_for_agent(cx);
        self.set_text(&lore::set_always(&text, on), window, cx);
    }

    /// A lore page's sidebar: the cards that reference it and the agent's
    /// page prompts.
    pub(super) fn render_lore_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let mut refs: Vec<Row> = self
            .lore
            .references
            .iter()
            .map(|(name, path, why)| {
                let keys = match why {
                    Reference::Linked => "linked",
                    Reference::ByType => "by type",
                    Reference::Mentioned => "mentions",
                };
                Row::new(name.clone(), keys, CardCommand::Open(path.clone()))
            })
            .collect();
        if refs.is_empty() {
            refs.push(Row::disabled("No card yet", "Cards reference a page with lore = [\"<id>\"] or by naming it"));
        }
        let count = self.lore.references.len();
        let mut agent: Vec<Row> =
            PAGE_PROMPTS.map(|(label, prompt)| Row::new(label, "", CardCommand::Ask(prompt))).into_iter().collect();
        let always = if self.always_for_agent(cx) { "on" } else { "off" };
        agent.push(Row::new("Always read by the agent", always, CardCommand::ToggleAlwaysForAgent));
        div()
            .id("lore-sidebar")
            .w(crate::workspace::resize::sidebar_width(cx))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .pb_2()
            .bg(colors.panel_background)
            .border_l_1()
            .border_color(colors.border)
            .child(div().px_1().child(section_header("Cards that reference this", cx)).child(
                div().px_2().pb_1().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_placeholder).child(
                    match count {
                        0 => "Linked in a card's lore field or named in its text".to_string(),
                        1 => "1 card".to_string(),
                        n => format!("{n} cards"),
                    },
                ),
            ))
            .child(self.section_rows("", refs, cx))
            .child(self.section_rows("Agent", agent, cx))
    }
}

impl CardTab {
    /// A creature-type page's Preview section "Cards of this type (n)":
    /// each card's name in the set's language and its mana cost, a click
    /// opening it.
    pub(super) fn render_cards_of_type(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let cards = &self.lore.of_type;
        let rows: Vec<AnyElement> = cards
            .iter()
            .enumerate()
            .map(|(ix, (name, path, cost))| {
                let path = path.clone();
                div()
                    .id(("type-card", ix))
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .py(px(2.))
                    .rounded(crate::zoom::pt(4.))
                    .cursor_pointer()
                    .hover(|el| el.bg(colors.ghost_element_hover))
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(CardCommand::Open(path.clone()))))
                    .child(div().text_color(colors.text_accent).child(name.clone()))
                    .children(
                        cost.as_deref()
                            .filter(|cost| !cost.trim().is_empty())
                            .map(|cost| crate::agent::mana_text::line(cost, px(13.))),
                    )
                    .into_any_element()
            })
            .collect();
        let empty = cards.is_empty().then(|| {
            div()
                .px_2()
                .text_color(colors.text_placeholder)
                .child("No card of this type yet (matched on the type line)")
        });
        div()
            .id("cards-of-type")
            .flex()
            .flex_col()
            .gap_1()
            .pt_2()
            .child(
                div()
                    .pb_1()
                    .text_size(rems(1.1))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(format!("Cards of this type ({})", cards.len())),
            )
            .children(rows)
            .children(empty)
            .into_any_element()
    }
}
