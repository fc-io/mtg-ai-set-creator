//! Play Mode's Constructed mode: the editor's workspace on the Play
//! library (`crate::workspace::constructed`), which the window shows whole.
//! Its title bar and Play Mode menu lead to Limited. Without a library there
//! is no Constructed: Limited shows in its place, and says why.
use super::*;
use crate::game_view::GameView;
use crate::workspace::constructed::{ConstructedEvent, PlayPage};

impl PlayMode {
    /// Makes Constructed for Play Mode's library (none without one), its
    /// events handled here.
    pub(super) fn mount_constructed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(library) = self.library.clone() else { return };
        #[cfg(test)]
        let backend = std::sync::Arc::new(crate::agent::stub::StubBackend);
        #[cfg(not(test))]
        let backend = crate::agent::choose_backend();
        let view = cx.new(|cx| Workspace::constructed(library, backend, window, cx));
        cx.subscribe_in(&view, window, |this, _, event: &ConstructedEvent, _, cx| match event {
            ConstructedEvent::Open(path) => this.open_card(path.clone(), cx),
            ConstructedEvent::Editor(task) => this.editor_task(None, task.clone(), cx),
            ConstructedEvent::Library => this.library_changed(cx),
            ConstructedEvent::Play(key, told) => {
                if let Some(games) = this.open_constructed_games(cx) {
                    games.update(cx, |games, _| games.setup_with_deck(key, told.clone()));
                }
            }
            ConstructedEvent::Show => this.show_constructed(cx),
            ConstructedEvent::Go(PlayPage::Limited) => {
                this.leave_expanded(cx);
                limited::show(Workspace::show_some_tab, cx);
            }
            ConstructedEvent::Go(PlayPage::Games) => drop(this.open_constructed_games(cx)),
        })
        .detach();
        self.kept_edits = view.read(cx).kept_edits();
        self.constructed = Some(view);
    }

    fn leave_expanded(&mut self, cx: &mut Context<Self>) {
        if let Some(view) = &self.constructed {
            view.update(cx, |view, cx| view.leave_expanded(cx));
        }
    }

    /// Constructed, which takes the keys; without a library, Limited, saying
    /// why.
    pub(crate) fn show_constructed(&mut self, cx: &mut Context<Self>) {
        let Some(constructed) = self.constructed.clone() else {
            return limited::show(|limited, _, cx| limited.say_no_constructed(cx), cx);
        };
        if self.mode == Mode::Constructed {
            return;
        }
        if let Some(kept) = self.kept_edits.take() {
            // Whatever it had to say since, out of sight.
            constructed.update(cx, |constructed, _| constructed.notice = Some(kept));
            if let Some(library) = &self.library {
                crate::deck_view::notices_told(library);
            }
            if let Some(limited) = &self.limited {
                limited.update(cx, |limited, cx| limited.tell_kept_edits(None, cx));
            }
        }
        self.go(Mode::Constructed, cx);
        let (this, window) = (cx.weak_entity(), self.window);
        // A menu may be updating the window now.
        cx.defer(move |cx| {
            window
                .update(cx, |_, window, cx| {
                    let this = this.upgrade().filter(|this| this.read(cx).mode == Mode::Constructed);
                    if let Some(this) = this {
                        this.focus_handle(cx).focus(window, cx);
                    }
                })
                .ok();
        });
    }

    /// Constructed's workspace, if Play Mode has a library.
    pub(crate) fn constructed_workspace(&self) -> Option<&Entity<Workspace>> {
        self.constructed.as_ref()
    }

    /// A new Game Lobby of the library's, in a tab of Constructed.
    pub(crate) fn open_constructed_games(&mut self, cx: &mut Context<Self>) -> Option<Entity<GameView>> {
        let (view, library) = (self.constructed.clone()?, self.library.clone()?);
        self.leave_expanded(cx);
        self.show_constructed(cx);
        let games = cx.new(|cx| GameView::constructed(library, cx));
        let (window, tab) = (self.window, games.clone());
        // A menu or deck action may already be updating the window.
        cx.defer(move |cx| {
            window.update(cx, |_, window, cx| view.update(cx, |view, cx| view.open_games_tab(tab, window, cx))).ok();
        });
        Some(games)
    }

    /// Files of the library changed (a deck saved, a game played, a hand
    /// edit): the sidebar follows the formats and decks; open decks and
    /// games look for themselves.
    pub(super) fn constructed_library_changed(
        &mut self,
        paths: std::collections::HashSet<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        let Some(view) = self.constructed.clone() else { return };
        let window = self.window;
        cx.defer(move |cx| {
            window
                .update(cx, |_, window, cx| view.update(cx, |view, cx| view.library_changed(&paths, window, cx)))
                .ok();
        });
    }
}
