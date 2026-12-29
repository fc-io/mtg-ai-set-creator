//! Constructed's file tabs (`workspace/constructed/`): a deck and a
//! collection's `format.toml`, each with a Preview of its own under the same
//! row of views, TOML editor and History as every file tab.
//!
//! A deck's file is its preview's ([`DeckView`]), which saves it as it
//! goes, never over another window's save. So its tabs don't write it:
//! text typed in the TOML editor that reads as a deck is the deck from
//! then on, text that doesn't is left in the editor with why, and the
//! deck stays as it was; an edit in the preview (or the file changed
//! elsewhere) puts the deck's text in the editor again. A `format.toml`
//! saves itself as any file does.

use card::decks::DeckFile;
use gpui_kit::*;

use super::{CardTab, CardView, SaveState, resize, sidebar};
use crate::constructed_view::{CollectionPage, FormatPage};
use crate::deck_view::DeckView;

/// What a file tab in Constructed previews.
#[derive(Clone)]
pub enum PlayTab {
    Deck(Entity<DeckView>),
    Collection(Entity<CollectionPage>),
    Format(Entity<FormatPage>),
}

/// What a deck's or collection's tab keeps beside its file.
pub(super) struct PlayState {
    pub(super) tab: PlayTab,
    /// The deck's text as the tab last showed it or made the deck from:
    /// another text is a change made elsewhere.
    text: String,
}

impl PlayState {
    pub(super) fn new(tab: PlayTab, cx: &App) -> PlayState {
        let text = match &tab {
            PlayTab::Deck(deck) => deck.read(cx).text().unwrap_or_default(),
            PlayTab::Collection(_) | PlayTab::Format(_) => String::new(),
        };
        PlayState { tab, text }
    }
}

impl CardTab {
    /// What a tab in Constructed previews; none for a set's file.
    pub fn play_tab(&self) -> Option<&PlayTab> {
        self.play.as_ref().map(|play| &play.tab)
    }

    /// The deck, on a deck's tab.
    pub fn deck(&self) -> Option<&Entity<DeckView>> {
        match self.play_tab()? {
            PlayTab::Deck(deck) => Some(deck),
            PlayTab::Collection(_) | PlayTab::Format(_) => None,
        }
    }

    /// Follows the deck: its text, and whether it is saved.
    pub(super) fn follow_play(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.play_tab().cloned() {
            Some(PlayTab::Deck(deck)) => {
                self._subscriptions
                    .push(cx.observe_in(&deck, window, |this, _, window, cx| this.deck_changed(window, cx)))
            }
            Some(PlayTab::Collection(page)) => self._subscriptions.push(cx.observe(&page, |_, _, cx| cx.notify())),
            Some(PlayTab::Format(page)) => self._subscriptions.push(cx.observe(&page, |_, _, cx| cx.notify())),
            None => {}
        }
    }

    fn deck_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(deck) = self.deck().cloned() else { return };
        let (text, state) = (deck.read(cx).text(), deck.read(cx).save_state());
        if self.save == SaveState::Pending && state == SaveState::Saved {
            self.wrote = true;
            // Not a version yet: the History tab's "•" until the commit.
            self.history.uncommitted = true;
        }
        self.save = state;
        if let (Some(play), Some(text)) = (self.play.as_mut(), text)
            && play.text != text
        {
            play.text = text.clone();
            self.parse_error = None;
            // Setting the caret takes the keys: only when the editor has
            // them (not while the deck is edited in its Preview).
            let focused = self.editor.read(cx).focus_handle(cx).is_focused(window);
            self.editor.update(cx, |editor, cx| {
                let cursor = editor.cursor_position();
                editor.set_value(text, window, cx);
                if focused {
                    editor.set_cursor_position(cursor, window, cx);
                }
            });
        }
        cx.notify();
    }

    /// The deck's text was typed (or a version restored): the deck from now
    /// on, if it reads as one.
    pub(crate) fn deck_typed(&mut self, text: &str, cx: &mut Context<Self>) {
        let Some(deck) = self.deck().cloned() else { return };
        let Ok(file) = DeckFile::parse(text) else { return };
        let result = deck.update(cx, |deck, cx| deck.typed(file, cx));
        if let Err(err) = result {
            self.parse_error = Some(format!("{err:#}"));
        }
        let now = deck.read(cx).text().unwrap_or_default();
        if let Some(play) = self.play.as_mut() {
            play.text = now;
        }
    }

    pub(super) fn render_play_preview(&mut self, cx: &mut Context<Self>) -> AnyElement {
        match self.play_tab().cloned() {
            Some(PlayTab::Deck(deck)) => {
                // Laid out for this tab's room: a deck may show in two panes.
                let side = self.shows_sidebar(cx);
                let width = self.width() - if side { resize::sidebar_width(cx) } else { px(0.) };
                deck.update(cx, |deck, _| deck.lay_out(f32::from(width), side));
                div().size_full().child(deck).into_any_element()
            }
            Some(PlayTab::Collection(page)) => div().size_full().child(page).into_any_element(),
            Some(PlayTab::Format(page)) => div().size_full().child(page).into_any_element(),
            None => div().into_any_element(),
        }
    }

    /// A deck's sidebar, where a card has its commands: the card last
    /// hovered ([`DeckView::render_side_card`]), the deck's flag as a
    /// card's ([`CardTab::render_flag`]), then its checks and
    /// commands ([`DeckView::render_side`]).
    pub(super) fn render_deck_sidebar(
        &self,
        deck: &Entity<DeckView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let width = resize::sidebar_width(cx);
        let (card, content) =
            deck.update(cx, |deck, cx| (deck.render_side_card(f32::from(width), window, cx), deck.render_side(cx)));
        sidebar::frame("deck-sidebar", cx)
            .children(card)
            .children(self.render_flag(cx))
            .child(content)
            .test_support()
            .into_any_element()
    }

    /// Whether the tab's Preview has a sidebar, when open: a card's, a
    /// lore page's, a deck's.
    pub(super) fn has_sidebar(&self, cx: &App) -> bool {
        matches!(self.view, CardView::Preview | CardView::Original)
            && (self.is_card() || self.is_lore(cx) || self.deck().is_some())
    }
}
