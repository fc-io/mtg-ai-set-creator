//! The deck builder on Play Mode's Decks page: made with Play Mode's
//! library and mounted in its slot ([`DraftView::mount_deck_builder`]),
//! its events handled there. Edit Card opens the card in an editor as
//! the draft's does ([`DraftEvent::Open`]); Play This Deck opens the
//! constructed Games page's New Game with the deck in seat 1.
use super::{DeckEvent, DeckView};
use crate::draft_view::{DraftEvent, DraftView};
use gpui_kit::*;

impl DraftView {
    /// Makes the deck builder for Play Mode's library (none without one)
    /// and mounts it on the Decks page. It reads its cards only once the
    /// page shows.
    pub(crate) fn mount_decks(&mut self, cx: &mut Context<Self>) {
        let Some(library) = self.library().cloned() else { return };
        let decks = cx.new(|cx| DeckView::new(library, cx));
        cx.subscribe(&decks, |this, _, event: &DeckEvent, cx| match event {
            // Home reads the decks again as it opens; the window commits
            // the library's changes with the rest.
            DeckEvent::Changed => cx.notify(),
            DeckEvent::EditCard(path) => cx.emit(DraftEvent::Open(path.clone())),
            DeckEvent::Play(stem, told) => {
                this.open_constructed_games(cx);
                if let Some(games) = this.constructed_games().cloned() {
                    games.update(cx, |games, _| games.setup_with_deck(stem, told.clone()));
                }
            }
            DeckEvent::Show => this.open_decks(None, cx),
        })
        .detach();
        // The builder's answer when the window is asked to close.
        let builder = decks.downgrade();
        self.on_close_check(std::rc::Rc::new(move |_, cx| {
            builder.update(cx, |builder, cx| builder.may_close(cx)).unwrap_or(true)
        }));
        // Edits kept when Play Mode last closed: it opens on the Decks page,
        // which says so, once whatever else it opens on has.
        let tell = decks.read(cx).notice_unseen;
        self.mount_deck_builder(decks.into(), cx);
        if tell {
            let this = cx.weak_entity();
            cx.defer(move |cx| {
                this.update(cx, |this, cx| this.open_decks(None, cx)).ok();
            });
        }
    }

    /// A `deck:<command>` screenshot step: shows the Decks page and hands
    /// the command to the builder ([`DeckView::script`]).
    #[cfg(feature = "screenshot")]
    pub(crate) fn screenshot_deck(&mut self, command: &str, cx: &mut Context<Self>) {
        self.open_decks(None, cx);
        match self.deck_builder_view() {
            Some(builder) => builder.update(cx, |builder, cx| builder.script(command, cx)),
            None => eprintln!("screenshot: deck:{command}: Play Mode has no deck builder"),
        }
        cx.notify();
    }
}
