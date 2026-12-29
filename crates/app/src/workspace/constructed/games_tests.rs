//! Constructed's Game Lobby, Active Games and game tabs, on the library.
use super::super::games::GAMES;
use super::tests::{draw, library, open, window};
use super::{Library, TabItem, Workspace};
use crate::game_view::GameView;
use crate::workspace::pane_group::SplitDirection;
use card::play::ACTIVE_GAMES;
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
        ws.game_tabs.places[0].active.insert("example".into(), "Match".into());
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
    super::tests::click(cx, "rename-game-0".into());
    cx.simulate_input("Not this one");
    cx.simulate_keystrokes("escape");
    draw(cx);
    assert!(view.read_with(cx, |ws, _| ws.palette.is_none()));
    assert_eq!(library.game(&before.id).unwrap(), before);
    super::tests::click(cx, "rename-game-0".into());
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
    view.update(cx, |ws, cx| ws.rename_game(library.root(), &before.id, "", cx).unwrap());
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
