//! Library-wide rows and tabs, after the collections. The project rows
//! compose the file list with these live views for both mouse and keys.
use super::*;
use crate::game_view::{GameEvent, GameView, RenameGame, ResumeGame};
use card::play::ACTIVE_GAMES;
use std::borrow::Cow;

pub(in crate::workspace) const GAMES: &str = ".mtg/Games";
const LOBBY_LABEL: &str = "Game Lobby";

pub(super) fn resume_id(path: &Path) -> Option<&str> {
    path.file_name()?.to_str()?.strip_suffix(".resume")
}

impl Workspace {
    pub(in crate::workspace) fn project_rows(
        &self,
        query: Option<&tree_filter::Query>,
    ) -> (Cow<'_, [Entry]>, Option<usize>) {
        let (mut rows, mut count) = self.visible_entries(query);
        let Some(c) = &self.constructed else { return (rows, count) };
        let root = c.library.root();
        let hits = |name: &str| query.is_none_or(|q| q.matches_game(name));
        let dir = root.join(ACTIVE_GAMES);
        let all = hits("Active Games");
        let matches = || c.active_games.iter().rev().filter(|(_, name)| all || hits(name));
        if all || matches().next().is_some() {
            rows.to_mut().push(Entry { path: dir.clone(), depth: 0, is_dir: true });
            if query.is_some() || self.expanded.contains(&dir) {
                for (id, _) in matches() {
                    let path = dir.join(format!("{id}.resume"));
                    rows.to_mut().push(Entry { path, depth: 1, is_dir: false });
                    if let Some(n) = &mut count {
                        *n += 1;
                    }
                }
            }
        }
        if hits(LOBBY_LABEL) || hits("Games") {
            rows.to_mut().push(Entry { path: root.join(GAMES), depth: 0, is_dir: false });
            if let Some(n) = &mut count {
                *n += 1;
            }
        }
        (rows, count)
    }

    pub(super) fn game_row(&self, path: &Path, open: bool) -> Option<(String, &'static str)> {
        let c = self.constructed.as_ref()?;
        let root = c.library.root();
        if path == root.join(GAMES) {
            Some((LOBBY_LABEL.into(), "⚔︎"))
        } else if path == root.join(ACTIVE_GAMES) {
            Some((format!("Active Games ({})", c.active_games.len()), if open { "▾" } else { "▸" }))
        } else if path.parent()? == root.join(ACTIVE_GAMES) {
            let id = resume_id(path)?;
            Some((GameView::timed_label(id, c.active_games.get(id)?), "▷"))
        } else {
            None
        }
    }

    pub(in crate::workspace) fn is_game_path(&self, path: &Path) -> bool {
        let Some(root) = self.library().map(Library::root) else { return false };
        path == root.join(GAMES)
            || path.parent().is_some_and(|dir| {
                dir == root.join(".mtg/game-tabs") || (dir == root.join(ACTIVE_GAMES) && resume_id(path).is_some())
            })
    }

    pub(in crate::workspace) fn game_tree_path(&self, path: &Path) -> PathBuf {
        if self.game_row(path, false).is_some() { path.to_owned() } else { self.library().unwrap().root().join(GAMES) }
    }

    pub(crate) fn open_games_tab(&mut self, view: Entity<GameView>, window: &mut Window, cx: &mut Context<Self>) {
        self.leave_expanded(cx);
        self.follow_games(&view, window, cx);
        self.add_tab(TabItem::Games(view), window, cx);
    }

    pub(in crate::workspace) fn new_games_item(
        &mut self,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<TabItem> {
        let library = self.library()?.clone();
        let game = if let Some(id) = resume_id(path) {
            if let Some(existing) = self.game_views().find(|view| view.read(cx).tab_path() == path) {
                return Some(TabItem::Games(existing));
            }
            Some(library.game(id).ok()?)
        } else {
            None
        };
        let view = cx.new(|cx| GameView::constructed(library, cx));
        self.follow_games(&view, window, cx);
        if let Some(game) = game {
            view.update(cx, |view, cx| view.open(game, cx)).ok()?;
        }
        Some(TabItem::Games(view))
    }

    pub(in crate::workspace) fn split_games(
        &mut self,
        view: &Entity<GameView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<TabItem> {
        let path = view.read(cx).tab_path().to_owned();
        self.new_games_item(&path, window, cx)
    }

    fn game_views(&self) -> impl Iterator<Item = Entity<GameView>> + '_ {
        let mut seen = HashSet::new();
        self.all_items().filter_map(move |item| match item {
            TabItem::Games(view) if seen.insert(view.entity_id()) => Some(view.clone()),
            _ => None,
        })
    }

    /// Leaving Constructed hides all its panes until the mode is shown again.
    pub(crate) fn sync_game_visibility(&mut self, showing: bool, cx: &mut Context<Self>) {
        if let Some(c) = self.constructed.as_mut() {
            c.games_suspended = !showing;
            self.update_game_panes(showing, cx);
        }
    }

    pub(in crate::workspace) fn update_game_panes(&mut self, showing: bool, cx: &mut Context<Self>) {
        let Some(c) = self.constructed.as_mut() else { return };
        let showing = showing && !c.games_suspended;
        let visible: Vec<_> = self
            .panes
            .iter()
            .filter_map(|pane| match pane.active_item() {
                Some(TabItem::Games(view)) if showing => Some(view),
                _ => None,
            })
            .collect();
        c.shown_games.retain(|weak| {
            let Some(view) = weak.upgrade() else { return false };
            if visible.contains(&&view) {
                return true;
            }
            view.update(cx, |view, cx| view.show_tab(false, cx));
            false
        });
        for view in visible {
            if view.read(cx).tab_hidden() {
                view.update(cx, |view, cx| view.show_tab(true, cx));
                c.shown_games.push(view.downgrade());
            }
        }
    }

    fn follow_games(&mut self, view: &Entity<GameView>, window: &mut Window, cx: &mut Context<Self>) {
        view.update(cx, |v, _| v.as_tab());
        let mut path = view.read(cx).tab_path().to_owned();
        cx.observe(view, move |this, view, cx| {
            if path != view.read(cx).tab_path() {
                path = view.read(cx).tab_path().to_owned();
                this.save_session(cx);
                cx.notify();
            }
        })
        .detach();
        cx.subscribe_in(view, window, |this, _, event: &RenameGame, window, cx| {
            let result = this.ask_rename_game(&event.0, window, cx);
            this.say_error(result, cx);
        })
        .detach();
        cx.subscribe_in(view, window, |this, from, event: &ResumeGame, window, cx| {
            let path = this.root(cx).join(ACTIVE_GAMES).join(format!("{}.resume", event.0));
            if !this.show_existing(|tab, cx| tab.path(cx) == path, window, cx)
                && let Some(library) = this.library()
            {
                let game = library.game(&event.0);
                from.update(cx, |v, cx| v.run(cx, |v, cx| v.open(game?, cx)));
            }
        })
        .detach();
        cx.subscribe_in(view, window, |this, from, event: &GameEvent, window, cx| match event {
            GameEvent::Changed(file) => {
                let paths = HashSet::from([this.root(cx).join(file)]);
                this.games_changed(&paths, Some(from), cx);
                this.save_session(cx);
                cx.emit(ConstructedEvent::Library);
            }
            GameEvent::Open(path) => cx.emit(ConstructedEvent::Open(path.clone())),
            GameEvent::Editor(task) => cx.emit(ConstructedEvent::Editor(task.clone())),
            GameEvent::Decks => {
                if let Some(folder) = this.collections().first().map(|c| c.folder.clone()) {
                    this.open_decks_overview(&folder, window, cx);
                } else {
                    this.ask_new_collection(window, cx);
                }
            }
        })
        .detach();
    }

    pub(super) fn games_changed(
        &mut self,
        paths: &HashSet<PathBuf>,
        from: Option<&Entity<GameView>>,
        cx: &mut Context<Self>,
    ) {
        let Some(c) = self.constructed.as_mut() else { return };
        let dir = c.library.root().join(card::game::store::DIR);
        let mut changed = false;
        for path in paths {
            if dir.starts_with(path) {
                c.active_games = c.library.active_games();
                changed = true;
                break;
            }
            if path.parent() == Some(dir.as_path())
                && let Some(id) = path.file_name().and_then(|n| n.to_str()).and_then(|s| s.strip_suffix(".json"))
            {
                match c.library.update_active_game(id) {
                    Some(name) => {
                        c.active_games.insert(id.to_owned(), name);
                    }
                    None => {
                        c.active_games.remove(id);
                    }
                }
                changed = true;
            }
        }
        for view in self.game_views() {
            if Some(&view) != from {
                view.update(cx, |v, cx| {
                    v.files_changed(paths, None, cx);
                    if !changed {
                        v.decks_changed(cx);
                    }
                });
            }
        }
        if changed {
            self.redraw_tree(cx);
            cx.notify();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{draw, library, open, window};
    use super::{ACTIVE_GAMES, GAMES, GameView, Library, TabItem, Workspace};
    use crate::workspace::pane_group::SplitDirection;
    use gpui_kit::{Entity, TestAppContext, VisualTestContext};

    fn active(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> Entity<GameView> {
        view.read_with(cx, |ws, _| match ws.active_item() {
            Some(TabItem::Games(g)) => g.clone(),
            _ => panic!("expected a Games tab"),
        })
    }

    fn two_decks(library: &Library) {
        let collection = library.new_collection(&["ALP".into()], None).unwrap();
        for (name, card) in [("Burn", "bolt"), ("Forest", "bear")] {
            let key = library.new_deck(&collection.folder, name).unwrap();
            let mut deck = library.deck(&key).unwrap();
            deck.main = vec![format!("20 ALP:{card}")];
            library.save_deck(&key, &deck).unwrap();
        }
    }

    #[gpui_kit::test]
    fn game_lobby_follows_the_entire_active_games_folder_and_is_searchable(cx: &mut TestAppContext) {
        let (_dir, library) = library();
        let (view, cx) = window(cx, &library);
        let lobby = library.root().join(GAMES);
        let folder = library.root().join(ACTIVE_GAMES);
        let saved = folder.join("example.resume");
        view.update(cx, |ws, _| {
            ws.constructed.as_mut().unwrap().active_games.insert("example".into(), "Match".into());
            assert_eq!(ws.game_row(&lobby, false), Some(("Game Lobby".into(), "⚔︎")));
            for expanded in [true, false] {
                if expanded {
                    ws.expanded.insert(folder.clone());
                } else {
                    ws.expanded.remove(&folder);
                }
                let (rows, _) = ws.project_rows(None);
                let mut end = rows.iter().rev().map(|e| (&e.path, e.depth, e.is_dir));
                assert_eq!(end.next(), Some((&lobby, 0, false)));
                if expanded {
                    assert_eq!(end.next(), Some((&saved, 1, false)));
                }
                assert_eq!(end.next(), Some((&folder, 0, true)));
            }
            for term in ["lobby", "games"] {
                let query = crate::workspace::tree_filter::Query::parse(term).unwrap();
                let (rows, _) = ws.project_rows(Some(&query));
                assert_eq!(rows.last().unwrap().path, lobby);
            }
        });
    }

    #[gpui_kit::test]
    fn rename_in_the_lobby_updates_an_open_game_without_interrupting_it(cx: &mut TestAppContext) {
        let (_dir, library) = library();
        two_decks(&library);
        let (view, cx) = window(cx, &library);
        let lobby = library.root().join(GAMES);
        view.update_in(cx, |ws, window, cx| ws.open_path(lobby.clone(), window, cx));
        draw(cx);
        let table = active(&view, cx);
        let before = table.update(cx, |v, cx| {
            v.start(cx).unwrap();
            v.current().unwrap().clone()
        });
        draw(cx);
        let path = table.read_with(cx, |v, _| v.tab_path().to_owned());
        view.update_in(cx, |ws, window, cx| ws.open_path(lobby, window, cx));
        draw(cx);
        super::super::tests::click(cx, "rename-game-0".into());
        cx.simulate_input("Not this one");
        cx.simulate_keystrokes("escape");
        draw(cx);
        assert!(view.read_with(cx, |ws, _| ws.palette.is_none()));
        assert_eq!(library.game(&before.id).unwrap(), before);
        super::super::tests::click(cx, "rename-game-0".into());
        cx.simulate_input("Friday Finals");
        cx.simulate_keystrokes("enter");
        draw(cx);
        let mut named = before.clone();
        named.custom_name = Some("Friday Finals".into());
        assert_eq!(library.game(&before.id).unwrap(), named);
        assert_eq!(table.read_with(cx, |v, _| v.current().cloned()), Some(named));
        assert!(table.read_with(cx, |v, _| v.tab_title().contains("Friday Finals")));
        view.update_in(cx, |ws, window, cx| {
            let query = crate::workspace::tree_filter::Query::parse("friday").unwrap();
            assert!(ws.project_rows(Some(&query)).0.iter().any(|e| e.path == path));
            assert!(ws.game_row(&path, false).unwrap().0.contains("Friday Finals"));
            ws.open_path(path.clone(), window, cx);
        });
        draw(cx);
        assert_eq!(active(&view, cx), table);
        table.update(cx, |v, cx| v.act(card::game::Action::Life { seat: 0, delta: -1 }, cx).unwrap());
        draw(cx);
        let played = library.game(&before.id).unwrap();
        assert_eq!(played.log.len(), before.log.len() + 1);
        assert_eq!(played.custom_name.as_deref(), Some("Friday Finals"));
        view.update(cx, |ws, cx| ws.rename_game(&before.id, "", cx).unwrap());
        draw(cx);
        assert_eq!(table.read_with(cx, |v, _| v.current().unwrap().custom_name.clone()), None);
        assert_eq!(library.game(&before.id).unwrap().log, played.log);
    }

    #[gpui_kit::test]
    fn only_a_visible_resume_row_has_a_square_play_icon(cx: &mut TestAppContext) {
        let (_dir, library) = library();
        two_decks(&library);
        let (view, cx) = window(cx, &library);
        let folder = library.root().join(ACTIVE_GAMES);
        view.update_in(cx, |ws, window, cx| ws.open_path(library.root().join(GAMES), window, cx));
        draw(cx);
        assert!(cx.debug_bounds("resume-game-icon").is_none());
        active(&view, cx).update(cx, |v, cx| v.start(cx).unwrap());
        draw(cx);
        let icon = cx.debug_bounds("resume-game-icon").unwrap();
        assert_eq!(icon.size, gpui_kit::size(gpui_kit::px(16.), gpui_kit::px(16.)));
        view.update_in(cx, |ws, window, cx| ws.click_row(folder, true, 1, window, cx));
        draw(cx);
        assert!(cx.debug_bounds("resume-game-icon").is_none());
    }

    #[gpui_kit::test]
    fn new_tabs_below_collections_keep_separate_setups_and_pause_when_hidden(cx: &mut TestAppContext) {
        let (_dir, library) = library();
        two_decks(&library);
        let (view, cx) = window(cx, &library);
        let games = library.root().join(GAMES);
        let folder = library.root().join(ACTIVE_GAMES);
        view.update_in(cx, |ws, window, cx| {
            let (rows, _) = ws.project_rows(None);
            let root: Vec<_> = rows.iter().filter(|e| e.depth == 0).map(|e| e.path.clone()).collect();
            assert_eq!(root, [library.collection_dir("ALP"), folder, games.clone()]);
            ws.click_row(games.clone(), false, 1, window, cx);
        });
        draw(cx);
        let first = active(&view, cx);
        first.update(cx, |v, _| v.setup_with_deck("ALP/Forest", None));
        view.update_in(cx, |ws, window, cx| ws.open_path(games, window, cx));
        draw(cx);
        let second = active(&view, cx);
        assert_ne!(first, second);
        assert!(first.read_with(cx, |v, _| v.tab_hidden()));
        assert!(!second.read_with(cx, |v, _| v.tab_hidden()));
        second.update(cx, |v, _| v.setup_with_deck("ALP/Burn", None));
        assert_eq!(first.read_with(cx, |v, _| v.new_game_says().1.unwrap().to_owned()), "ALP/Forest");
        view.update_in(cx, |ws, window, cx| ws.split(SplitDirection::Right, window, cx));
        draw(cx);
        let third = active(&view, cx);
        assert_ne!(second, third);
        assert!(!second.read_with(cx, |v, _| v.tab_hidden()));
        assert!(!third.read_with(cx, |v, _| v.tab_hidden()));
        view.update(cx, |ws, cx| ws.sync_game_visibility(false, cx));
        assert!(second.read_with(cx, |v, _| v.tab_hidden()));
        assert!(third.read_with(cx, |v, _| v.tab_hidden()));
    }

    #[gpui_kit::test]
    fn keyboard_shortcuts_open_at_gameplay_only_from_a_games_tab(cx: &mut TestAppContext) {
        use crate::{shortcuts::Part, workspace::OpenShortcuts};
        let (_dir, library) = library();
        two_decks(&library);
        let (view, cx) = window(cx, &library);
        let part = |cx: &mut VisualTestContext| {
            draw(cx);
            cx.dispatch_action(OpenShortcuts);
            cx.run_until_parked();
            cx.update(|_, cx| crate::shortcuts::shown_at(cx))
        };
        view.update_in(cx, |ws, window, cx| ws.open_decks_overview("ALP", window, cx));
        assert_eq!(part(cx), Some(Part::Constructed));
        let games = library.root().join(GAMES);
        view.update_in(cx, |ws, window, cx| ws.open_path(games, window, cx));
        assert_eq!(part(cx), Some(Part::Gameplay));
        view.update_in(cx, |ws, window, cx| ws.open_decks_overview("ALP", window, cx));
        assert_eq!(part(cx), Some(Part::Constructed), "the game's tab is still open, behind");
    }

    #[gpui_kit::test]
    fn resume_after_tab_close_and_restart_keeps_one_live_table_and_its_log(cx: &mut TestAppContext) {
        let (_dir, library) = library();
        two_decks(&library);
        let games = library.root().join(GAMES);
        let path;
        let saved;
        {
            let (view, cx) = window(cx, &library);
            view.update_in(cx, |ws, window, cx| ws.open_path(games.clone(), window, cx));
            draw(cx);
            let tab = active(&view, cx);
            saved = tab.update(cx, |v, cx| {
                v.start(cx).unwrap();
                v.current().unwrap().clone()
            });
            draw(cx);
            path = library.root().join(ACTIVE_GAMES).join(format!("{}.resume", saved.id));
            assert!(path.is_file());
            view.update_in(cx, |ws, window, cx| {
                assert!(ws.project_rows(None).0.iter().any(|e| e.path == path));
                ws.close_tab(0, window, cx);
            });
            draw(cx);
            assert_eq!(library.game(&saved.id).unwrap(), saved);
            view.update_in(cx, |ws, window, cx| ws.open_path(path.clone(), window, cx));
            draw(cx);
            let reopened = active(&view, cx);
            assert_ne!(tab, reopened);
            assert_eq!(reopened.read_with(cx, |v, _| v.current().cloned()), Some(saved.clone()));
            view.update_in(cx, |ws, window, cx| {
                ws.open_path(games, window, cx);
                ws.open_path(path.clone(), window, cx);
                assert_eq!(ws.all_items().count(), 2);
                ws.split(SplitDirection::Right, window, cx);
            });
            draw(cx);
            assert_eq!(active(&view, cx), reopened);
            assert!(view.update(cx, |ws, cx| ws.may_close(cx)));
            cx.update(|window, _| window.remove_window());
            cx.run_until_parked();
        }
        let (view, cx) = open(cx, &library);
        draw(cx);
        view.read_with(cx, |ws, _| {
            assert_eq!(ws.panes.len(), 2);
            assert_eq!(ws.all_items().count(), 3);
            assert_eq!(ws.game_views().count(), 2);
        });
        let restored = active(&view, cx);
        assert_eq!(restored.read_with(cx, |v, _| v.current().cloned()), Some(saved.clone()));
        restored.update(cx, |v, cx| v.close_game(&saved.id, cx).unwrap());
        draw(cx);
        assert!(!path.exists());
        restored.update(cx, |v, cx| v.reopen_game(&saved.id, cx).unwrap());
        draw(cx);
        assert!(path.exists());
    }
}
