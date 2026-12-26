//! Play Mode's Constructed mode: the Constructed view
//! (`crate::constructed_view`, the Play library's formats and decks) on the
//! **Decks** page. Its top menu (`start.rs`) is **← Home** (back to Play
//! Mode's start), **Decks** and **Games** (the constructed games, the
//! library's); [`DraftView::open_constructed_mode`] is the way in.
use super::*;
use crate::constructed_view::{ConstructedEvent, ConstructedView};

impl DraftView {
    /// Makes the Constructed view for Play Mode's library (none without
    /// one), its events handled here.
    pub(crate) fn mount_constructed(&mut self, cx: &mut Context<Self>) {
        let Some(library) = self.library().cloned() else { return };
        let view = cx.new(|cx| ConstructedView::new(library, cx));
        cx.subscribe(&view, |this, _, event: &ConstructedEvent, cx| match event {
            ConstructedEvent::Open(path) => cx.emit(DraftEvent::Open(path.clone())),
            ConstructedEvent::Library => {
                // Home reads the decks again as it opens; the window
                // commits the library's changes with the rest.
                this.play.stale = true;
                cx.emit(DraftEvent::Library);
            }
            ConstructedEvent::Play(key, told) => {
                this.open_constructed_games(cx);
                if let Some(games) = this.constructed_games().cloned() {
                    games.update(cx, |games, _| games.setup_with_deck(key, told.clone()));
                }
            }
            ConstructedEvent::Show => this.open_constructed_mode(cx),
        })
        .detach();
        // Its answer when the window is asked to close: every open deck saved.
        let weak = view.downgrade();
        self.on_close_check(std::rc::Rc::new(move |_, cx| {
            weak.update(cx, |view, cx| view.may_close(cx)).unwrap_or(true)
        }));
        // Edits kept when Play Mode last closed: it opens on Constructed,
        // which says so.
        let tell = view.read(cx).notice.is_some();
        self.constructed_view = Some(view);
        if tell {
            let this = cx.weak_entity();
            cx.defer(move |cx| {
                this.update(cx, |this, cx| this.open_constructed_mode(cx)).ok();
            });
        }
    }

    /// The Constructed view, if Play Mode has a library.
    #[cfg(test)]
    pub(crate) fn constructed_view(&self) -> Option<&Entity<ConstructedView>> {
        self.constructed_view.as_ref()
    }

    /// The Decks page: the Constructed view, or why there is none.
    pub(super) fn decks_page(&self, cx: &Context<Self>) -> AnyElement {
        if let Some(view) = &self.constructed_view {
            return view.clone().into_any_element();
        }
        let folder = crate::play_library::dir().map(|dir| dir.display().to_string()).unwrap_or_default(); // slash-ok: a real folder, to find
        let why = self.play.error.clone().unwrap_or_else(|| "There is no Play library.".into());
        pages::stack()
            .p_4()
            .child(pages::heading("Constructed"))
            .child(pages::note(
                format!(
                    "{why} Constructed decks and games are files in the Play library, {folder}. Make sure it can be \
                     written, or point MTG_PLAY_DIR at another folder, and open Play Mode again."
                ),
                cx,
            ))
            .into_any_element()
    }

    /// A `deck:<command>` screenshot step: Constructed shows, and the
    /// command goes to the deck in its active tab
    /// (`crate::deck_view::DeckView::script`), or (`deck:c:<command>`) to
    /// the view (`ConstructedView::script`).
    #[cfg(feature = "screenshot")]
    pub(crate) fn screenshot_deck(&mut self, command: &str, cx: &mut Context<Self>) {
        self.open_constructed_mode(cx);
        match &self.constructed_view {
            Some(view) => view.update(cx, |view, cx| view.script(command, cx)),
            None => eprintln!("screenshot: deck:{command}: Play Mode has no Play library"),
        }
        cx.notify();
    }
}
