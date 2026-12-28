//! Play Mode's Constructed mode: the editor's workspace on the Play
//! library (`crate::workspace::constructed`), which Play Mode's window
//! shows whole on the **Decks** page, and the constructed games.
//! [`DraftView::open_constructed_mode`] is the way in; the workspace's
//! title bar and Play Mode menu lead back.
use super::*;
use crate::workspace::Workspace;
use crate::workspace::constructed::{ConstructedEvent, PlayPage};

impl DraftView {
    /// Makes Constructed for Play Mode's library (none without one) in
    /// Play Mode's window, its events handled here.
    pub(crate) fn mount_constructed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(library) = self.library().cloned() else { return };
        self.window = Some(window.window_handle());
        #[cfg(test)]
        let backend = std::sync::Arc::new(crate::agent::stub::StubBackend);
        #[cfg(not(test))]
        let backend = crate::agent::choose_backend();
        let view = cx.new(|cx| Workspace::constructed(library, backend, window, cx));
        cx.subscribe_in(&view, window, |this, _, event: &ConstructedEvent, window, cx| match event {
            ConstructedEvent::Open(path) => cx.emit(DraftEvent::Open(path.clone())),
            ConstructedEvent::Library => {
                // Home reads the decks again as it opens; the window
                // commits the library's changes with the rest.
                this.play.stale = true;
                cx.emit(DraftEvent::Library);
            }
            ConstructedEvent::Play(key, told) => {
                this.go(PlayPage::Games, window, cx);
                if let Some(games) = this.constructed_games().cloned() {
                    games.update(cx, |games, _| games.setup_with_deck(key, told.clone()));
                }
            }
            ConstructedEvent::Show => this.open_constructed_mode(cx),
            ConstructedEvent::Go(page) => this.go(*page, window, cx),
        })
        .detach();
        // Its answer when the window is asked to close: every open deck saved.
        let weak = view.downgrade();
        self.on_close_check(std::rc::Rc::new(move |_, cx| {
            weak.update(cx, |view, cx| view.may_close(cx)).unwrap_or(true)
        }));
        // Edits kept when Play Mode last closed: it opens on Constructed,
        // which says so.
        let tell = view.read(cx).has_notice();
        self.constructed_view = Some(view);
        if tell {
            let this = cx.weak_entity();
            cx.defer(move |cx| {
                this.update(cx, |this, cx| this.open_constructed_mode(cx)).ok();
            });
        }
    }

    /// From Constructed to another page, which takes the keys.
    fn go(&mut self, page: PlayPage, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(view) = self.constructed_view.clone() {
            view.update(cx, |view, cx| view.leave_expanded(cx));
        }
        match page {
            PlayPage::Start => self.open_start(cx),
            PlayPage::Limited => self.open_limited(cx),
            PlayPage::Games => self.open_constructed_games(cx),
        }
        self.keys.focus(window, cx);
        cx.notify();
    }

    /// Constructed's workspace, if Play Mode has a library.
    #[cfg(any(test, feature = "screenshot"))]
    pub(crate) fn constructed_view(&self) -> Option<&Entity<Workspace>> {
        self.constructed_view.as_ref()
    }

    /// Constructed's workspace while it shows: the window draws it in
    /// place of this view.
    pub(crate) fn shown_constructed(&self) -> Option<Entity<Workspace>> {
        self.constructed_view.clone().filter(|_| self.page == Page::Decks)
    }

    /// The Decks page without a workspace: why there is none.
    pub(super) fn decks_page(&self, cx: &Context<Self>) -> AnyElement {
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
}
