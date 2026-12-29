//! Games in a workspace's panes, the library's or a set's
//! (`workspace/games.rs`): the same view as the old Limited window's page.
//! Each setup gets a fresh identity. Once dealt, its saved game identifies
//! the tab, so reopening a match can focus it rather than fork its log.
use super::*;
use std::path::Path;

/// The folder that names tabs with no game yet, each its own.
pub(crate) const TABS: &str = ".mtg/game-tabs";

pub(super) struct Tab {
    home: PathBuf,
    path: PathBuf,
    shown: bool,
    room: Option<Size<Pixels>>,
    measured: std::rc::Rc<std::cell::Cell<Option<Size<Pixels>>>>,
}

pub(crate) struct ResumeGame(pub String);
impl EventEmitter<ResumeGame> for GameView {}

pub(crate) struct RenameGame(pub String);
impl EventEmitter<RenameGame> for GameView {}

impl GameView {
    pub(crate) fn as_tab(&mut self) {
        let home = self.root.join(TABS).join(store::new_id());
        self.tab = Some(Tab { path: home.clone(), home, shown: false, room: None, measured: Default::default() });
    }

    pub(super) fn update_tab_path(&mut self) {
        if let Some(tab) = &mut self.tab {
            tab.path = match &self.game {
                Some(g) => self.root.join(card::play::ACTIVE_GAMES).join(format!("{}.resume", g.id)),
                None => tab.home.clone(),
            };
        }
    }

    pub(crate) fn tab_path(&self) -> &Path {
        &self.tab.as_ref().expect("a Games tab").path
    }

    /// The folder of the set or library whose games these are.
    pub(crate) fn games_root(&self) -> &Path {
        &self.root
    }

    /// Whether these are a set's games, not the library's.
    pub(crate) fn is_of_set(&self) -> bool {
        self.library.is_none()
    }

    /// The events whose saved builds a new game offers, one per build.
    #[cfg(test)]
    pub(crate) fn offered_events(&self) -> Vec<&str> {
        self.builds.iter().map(|build| build.draft.as_str()).collect()
    }

    pub(crate) fn tab_title(&self) -> String {
        match &self.game {
            Some(g) => Self::timed_label(&g.id, &g.display_name()),
            // Several sets' lobbies can be open side by side.
            None if self.is_of_set() && !self.set.code.is_empty() => format!("{} · Game Lobby", self.set.code),
            None if self.is_of_set() => "Game Lobby".into(),
            None => "Games".into(),
        }
    }

    /// Same decks, even the same turn: distinguish tables using the
    /// start time already shown in Saved games.
    pub(crate) fn timed_label(id: &str, name: &str) -> String {
        match pages::stamp(id).rsplit_once("  ") {
            Some((_, time)) => format!("{time} · {name}"),
            None => name.to_owned(),
        }
    }

    pub(crate) fn tab_hidden(&self) -> bool {
        self.tab.as_ref().is_some_and(|tab| !tab.shown)
    }

    pub(crate) fn show_tab(&mut self, shown: bool, cx: &mut Context<Self>) {
        let Some(tab) = &mut self.tab else { return };
        if tab.shown == shown {
            return;
        }
        tab.shown = shown;
        if shown {
            self.drive(cx);
        } else {
            // Cancel an opponent, not a deal: the deal may still finish and
            // save, but drive() will not play an unseen turn.
            if self.game.is_some() {
                self.stop();
            }
        }
        cx.notify();
    }

    pub(crate) fn decks_changed(&mut self, cx: &mut Context<Self>) {
        if self.page == Page::Home {
            self.refresh_saved_decks();
            cx.notify();
        }
    }
}

impl GameView {
    /// Cards must fit the tab, not the space behind the docks. When a
    /// table is mirrored in two panes, fit the smaller of the two.
    pub(super) fn game_room(&self, window: &Window, cx: &App) -> (f32, f32) {
        let size = self.tab.as_ref().and_then(|t| t.room).unwrap_or_else(|| window.viewport_size());
        let z = crate::zoom::get(cx);
        (f32::from(size.width) / z, f32::from(size.height) / z)
    }

    pub(super) fn in_pane(&self, body: AnyElement, cx: &mut Context<Self>) -> AnyElement {
        let Some(tab) = self.tab.as_ref().filter(|_| matches!(self.page, Page::Table | Page::Replay)) else {
            return body;
        };
        let (this, measured) = (cx.weak_entity(), tab.measured.clone());
        let measure = move |bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App| {
            let room = bounds.size;
            if let Some(other) = measured.get() {
                measured.set(Some(size(other.width.min(room.width), other.height.min(room.height))));
                return;
            }
            measured.set(Some(room));
            let (this, measured) = (this.clone(), measured.clone());
            window.defer(cx, move |_, cx| {
                let room = measured.take();
                this.update(cx, |v, cx| {
                    if let Some(tab) = &mut v.tab
                        && tab.room != room
                    {
                        tab.room = room;
                        cx.notify();
                    }
                })
                .ok();
            });
        };
        div()
            .id("table-pane")
            .size_full()
            .min_h_0()
            .min_w_0()
            .overflow_scroll()
            .child(
                div()
                    .relative()
                    .size_full()
                    .min_w(pt(890.))
                    .min_h(pt(660.))
                    .child(canvas(measure, |_, _, _, _| {}).absolute().top_0().left_0().size_full())
                    .child(body),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use crate::game_view::{
        Who,
        scripted::Scripted,
        tests::sample_copy,
        tests_llm::{MODEL, PLAN, game_with, settle, until_asked},
    };
    use gpui_kit::TestAppContext;
    use std::rc::Rc;

    #[gpui_kit::test]
    fn hiding_a_table_cancels_the_opponent_and_showing_it_again_waits_for_resume(cx: &mut TestAppContext) {
        let dir = sample_copy();
        let bot = Rc::new(Scripted::new(MODEL));
        let reply = bot.hold();
        let view = game_with(cx, dir.path(), [Who::You, Who::Llm], 1, &bot);
        view.update(cx, |v, cx| {
            v.as_tab();
            v.show_tab(true, cx);
        });
        until_asked(cx, &bot, 1);
        let before = view.update(cx, |v, cx| {
            assert!(v.busy && v.ai.thinking.is_some());
            v.show_tab(false, cx);
            assert!(!v.busy && v.ai.thinking.is_none());
            v.current().unwrap().clone()
        });
        reply.send(Ok(PLAN.into())).ok();
        settle(cx);
        view.update(cx, |v, cx| v.show_tab(true, cx));
        settle(cx);
        view.update(cx, |v, _| {
            assert_eq!(v.current(), Some(&before));
            assert!(v.ai.held);
            assert_eq!(bot.roles().len(), 1);
        });
    }
}
