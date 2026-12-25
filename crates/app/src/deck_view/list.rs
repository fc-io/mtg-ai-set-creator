//! The Constructed Decks page: the library's decks with their counts,
//! colors and first hint (a deck that doesn't read with its error), New
//! Deck, each deck's right-click menu (Open, Play This Deck, Rename…,
//! Duplicate, Delete), and the decks deleted lately, to restore. Every change is
//! committed to the library's history by `card::play::Library` itself.
use super::*;
use card::stats::ColorGroup;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::input::Input;
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenuItem};
use gpui_kit::prelude::FluentBuilder as _;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DeckAction {
    Open,
    Play,
    Rename,
    Duplicate,
    Delete,
}

/// A deck's right-click menu: label and action, `None` a separator.
pub(crate) fn deck_menu() -> Vec<Option<(&'static str, DeckAction)>> {
    use DeckAction::*;
    vec![
        Some(("Open", Open)),
        Some(("Play This Deck", Play)),
        None,
        Some(("Rename…", Rename)),
        Some(("Duplicate", Duplicate)),
        None,
        Some(("Delete", Delete)),
    ]
}

fn dot(color: card::mana::ManaColor) -> Div {
    use card::mana::ManaColor;
    let group = match color {
        ManaColor::White => ColorGroup::White,
        ManaColor::Blue => ColorGroup::Blue,
        ManaColor::Black => ColorGroup::Black,
        ManaColor::Red => ColorGroup::Red,
        ManaColor::Green => ColorGroup::Green,
    };
    crate::set_overview::group_dot(group)
}

/// What a deck's row says of its colors beside their dots: "Colorless" for
/// a deck whose spells have no color; nothing for one with colors (the dots
/// say them), with no spells (empty, or lands alone) or that doesn't read.
pub(crate) fn color_note(deck: &DeckSummary) -> Option<&'static str> {
    (deck.error.is_none() && deck.colors.is_empty() && deck.spells > 0).then_some("Colorless")
}

impl DeckView {
    /// The deck's name as listed.
    fn deck_name(&self, stem: &str) -> String {
        self.decks.iter().find(|deck| deck.stem == stem).map_or_else(|| stem.to_owned(), |deck| deck.name.clone())
    }

    /// Starts typing a name: for a new deck, or a deck's new name.
    pub(crate) fn start_naming(&mut self, naming: Naming) {
        self.naming_text = Some(match &naming {
            Naming::New => String::new(),
            Naming::Rename(stem) => self.deck_name(stem),
        });
        self.naming = Some(naming);
        self.focus_naming = true;
    }

    /// The name typed: a new deck, or a deck renamed.
    pub(crate) fn finish_naming(&mut self, name: &str, cx: &mut Context<Self>) -> Result<()> {
        match self.naming.clone() {
            Some(Naming::New) => self.new_deck(name, cx),
            Some(Naming::Rename(stem)) => {
                self.library.rename_deck(&stem, name)?;
                self.naming = None;
                self.refresh_decks();
                cx.emit(DeckEvent::Changed);
                Ok(())
            }
            None => Ok(()),
        }
    }

    pub(crate) fn deck_action(&mut self, stem: &str, action: DeckAction, cx: &mut Context<Self>) -> Result<()> {
        self.clear_notice();
        match action {
            DeckAction::Open => self.open_deck(stem, cx),
            DeckAction::Play => {
                self.save_now(cx);
                cx.emit(DeckEvent::Play(stem.to_owned()));
                Ok(())
            }
            DeckAction::Rename => {
                self.start_naming(Naming::Rename(stem.to_owned()));
                Ok(())
            }
            DeckAction::Duplicate => {
                let copy = self.library.duplicate_deck(stem, &format!("{} copy", self.deck_name(stem)))?;
                self.refresh_decks();
                cx.emit(DeckEvent::Changed);
                // Name the copy right away.
                self.start_naming(Naming::Rename(copy));
                Ok(())
            }
            DeckAction::Delete => {
                if self.open.as_ref().is_some_and(|open| open.stem == stem) {
                    self.save_now(cx);
                    self.open = None;
                }
                let name = self.deck_name(stem);
                self.library.delete_deck(stem)?;
                self.refresh_decks();
                self.say(format!("Deleted {name}: Restore brings it back."));
                cx.emit(DeckEvent::Changed);
                Ok(())
            }
        }
    }

    /// Puts a deleted deck back.
    pub(crate) fn restore(&mut self, id: &str, cx: &mut Context<Self>) -> Result<()> {
        let stem = self.library.restore_deck(id)?;
        self.refresh_decks();
        let restored = format!("Restored {}.", self.deck_name(&stem));
        self.say(restored);
        cx.emit(DeckEvent::Changed);
        Ok(())
    }

    /// The name box with Create (or Rename) and Cancel.
    fn naming_row(&self, label: &'static str, cx: &Context<Self>) -> Div {
        let Some(inputs) = &self.inputs else { return div() };
        row()
            .child(div().w(pt(280.)).child(Input::new(&inputs.naming).small()))
            .child(button(cx, "naming-done", label, true, |v, cx| {
                let name = v.inputs.as_ref().map(|i| i.naming.read(cx).value().to_string()).unwrap_or_default();
                v.finish_naming(&name, cx)
            }))
            .child(button(cx, "naming-cancel", "Cancel", false, |v, _| {
                v.naming = None;
                Ok(())
            }))
    }

    fn deck_row(&self, index: usize, deck: &DeckSummary, cx: &Context<Self>) -> AnyElement {
        let c = theme::colors(cx);
        if self.naming == Some(Naming::Rename(deck.stem.clone())) {
            return panel(cx).child(self.naming_row("Rename", cx)).into_any_element();
        }
        let mut facts = row().gap_3().child(note(
            match deck.sideboard {
                0 => ui::count(deck.main, "card", "cards"),
                side => format!("{} · {side} in the sideboard", ui::count(deck.main, "card", "cards")),
            },
            cx,
        ));
        let mut dots = row().gap_1();
        for &color in &deck.colors {
            dots = dots.child(dot(color));
        }
        dots = dots.children(color_note(deck).map(|label| note(label, cx)));
        facts = facts.child(dots);
        let mut tile = panel(cx)
            .gap_1()
            .id(("deck-row", index))
            .cursor_pointer()
            .hover(|el| el.border_color(c.border_focused))
            .child(row().justify_between().child(heading(deck.name.clone())).child(facts));
        if let Some(error) = &deck.error {
            tile = tile.child(div().text_size(theme::TEXT_UI_SM_SIZE).text_color(c.error).child(error.clone()));
        } else if let Some(hint) = deck.hints.first() {
            let more = deck.hints.len() - 1;
            let text = if more > 0 { format!("{hint}  (+{more} more)") } else { hint.clone() };
            tile = tile.child(note(text, cx));
        }
        let stem = deck.stem.clone();
        let this = cx.entity().downgrade();
        tile.on_click(cx.listener(move |v, _, _, cx| {
            if let Err(err) = v.open_deck(&stem, cx) {
                v.error = Some(format!("{err:#}"));
            }
            cx.notify();
        }))
        .context_menu({
            let stem = deck.stem.clone();
            move |mut menu, _, _| {
                for item in deck_menu() {
                    menu = match item {
                        None => menu.item(PopupMenuItem::separator()),
                        Some((label, action)) => {
                            let (this, stem) = (this.clone(), stem.clone());
                            menu.item(PopupMenuItem::new(label).on_click(move |_, _, cx| {
                                this.update(cx, |v, cx| {
                                    if let Err(err) = v.deck_action(&stem, action, cx) {
                                        v.error = Some(format!("{err:#}"));
                                    }
                                    cx.notify();
                                })
                                .ok();
                            }))
                        }
                    };
                }
                menu
            }
        })
        .into_any_element()
    }

    pub(super) fn decks_page(&self, cx: &Context<Self>) -> Stateful<Div> {
        let c = theme::colors(cx);
        let mut page = stack().p_4().gap_3().child(
            ui::page_heading(crate::draft_view::DECKS_TAB, "In the Play library", cx).child(button(
                cx,
                "new-deck",
                "New Deck",
                true,
                |v, _| {
                    v.start_naming(Naming::New);
                    Ok(())
                },
            )),
        );
        if self.naming == Some(Naming::New) {
            page = page.child(self.naming_row("Create", cx));
        }
        if let Some(error) = &self.error {
            page = page.child(div().text_color(c.error).child(error.clone()));
        }
        if let Some(notice) = &self.notice {
            page = page.child(div().text_color(c.text_accent).child(notice.clone()));
        }
        if self.pool_loaded && self.sets.pool_sets().is_empty() {
            page = page.child(note(
                "No set is used for constructed yet: pick the sets under Constructed on Play Mode's Home page. \
                 Their cards are what decks are built from.",
                cx,
            ));
        }
        if !self.pool_loaded {
            return div().id("deck-list").flex_1().child(page.child(note("Reading the decks…", cx)));
        }
        if self.decks.is_empty() {
            page = page.child(note("No decks yet. New Deck makes one.", cx));
        }
        let mut list = stack().gap_2();
        for (index, deck) in self.decks.iter().enumerate() {
            list = list.child(self.deck_row(index, deck, cx));
        }
        page =
            page.child(list.when(!self.decks.is_empty(), |el| {
                el.child(note("Click a deck to build it · Right-click for more", cx))
            }));
        if !self.deleted.is_empty() {
            let mut deleted = stack().gap_1().child(heading("Recently Deleted"));
            for (index, entry) in self.deleted.iter().take(12).enumerate() {
                let name = entry.card.clone().unwrap_or_else(|| entry.original.clone());
                let when = chrono::DateTime::from_timestamp(entry.deleted_at, 0)
                    .map(|at| at.with_timezone(&chrono::Local).format("%b %e, %H:%M").to_string())
                    .unwrap_or_default();
                let id = entry.id.clone();
                deleted = deleted.child(
                    row()
                        .child(button(cx, ("restore", index), "Restore", false, move |v, cx| v.restore(&id, cx)))
                        .child(name)
                        .child(note(format!("deleted {when}"), cx)),
                );
            }
            page = page.child(deleted);
        }
        div().id("deck-list").flex_1().min_h_0().overflow_y_scroll().child(page)
    }
}
