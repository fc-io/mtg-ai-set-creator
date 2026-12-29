//! Limited's games: each set its own Active Games and Game Lobby, by the
//! same tabs as Constructed's (`constructed/games_tests.rs`).

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use card::draft::{Build, Draft, Format, Source};
use card::game::{Action, Game, store};
use card::play::ACTIVE_GAMES;
use gpui_kit::{AppContext as _, Entity, TestAppContext, VisualTestContext};

use super::super::kind::WorkspaceKind;
use super::super::pane_group::SplitDirection;
use super::super::{TabItem, Workspace, tree_filter};
use super::{GAMES, LimitedEvent, game_icon_color, resume_path};
use crate::game_view::GameView;
use crate::workspace::constructed::tests::{click, draw};

/// A set in `dir` with one event in which two seats saved a deck of bears:
/// its folder and the event's ID.
fn set(dir: &Path, name: &str, code: &str) -> (PathBuf, String) {
    let root = dir.join(name);
    fs::create_dir_all(root.join("card")).unwrap();
    fs::write(root.join("set.toml"), format!("name = '{name}'\ncode = '{code}'\n")).unwrap();
    let bear = "name = 'Bear'\nmana_cost = '{1}{G}'\ntype_line = 'Creature — Bear'\n";
    fs::write(root.join("card/bear.toml"), bear).unwrap();
    let root = card::platform::canonical_or_same(&root);
    let event = event(&root);
    (root, event)
}

fn event(root: &Path) -> String {
    let mut d = Draft { id: card::draft::store::new_id(), model: "Test".into(), ..Default::default() };
    d.deal.format = Format::Sealed;
    let bear = card::Card::from_toml(&fs::read_to_string(root.join("card/bear.toml")).unwrap()).unwrap();
    d.deal.cards.insert("bear".into(), bear);
    d.deal.copies = vec!["bear".into(); 48];
    d.deal.packs = (0..48).map(|i| vec![i]).collect();
    for seat in 0..2 {
        let source = if seat == 0 { Source::Human } else { Source::Local };
        let (assessment, strategy_review) = ("Bears.".into(), "Bears.".into());
        let main = d.pool(seat);
        let (basics, side_basics) = ([0, 0, 0, 0, 34], [0; 5]);
        d.builds.push(Build { seat, source, main, basics, side_basics, assessment, strategy_review });
    }
    card::draft::store::save(root, &d).unwrap();
    d.id
}

/// Two sets, and the folder Limited keeps its own state in.
struct Sets {
    _dir: tempfile::TempDir,
    home: PathBuf,
    first: (PathBuf, String),
    second: (PathBuf, String),
}

impl Sets {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("play/.mtg/limited");
        fs::create_dir_all(&home).unwrap();
        let (first, second) = (set(dir.path(), "First", "FST"), set(dir.path(), "Second", "SND"));
        Self { home: card::platform::canonical_or_same(&home), first, second, _dir: dir }
    }

    /// Limited on both sets in a window, as at a start: last time's tabs.
    fn open<'a>(&self, cx: &'a mut TestAppContext) -> (Entity<Workspace>, &'a mut VisualTestContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::init(cx);
            crate::workspace::bind_keys(cx);
        });
        let (home, sets) = (self.home.clone(), [self.first.0.clone(), self.second.0.clone()]);
        let mut workspace = None;
        let window = cx.add_window(|window, cx| {
            let view = cx.new(|cx| {
                let backend = Arc::new(crate::agent::stub::StubBackend);
                let mut this = Workspace::build(home, backend, WorkspaceKind::Limited, None, window, cx);
                this.lock.opened_library();
                // No file watcher: its thread would wake the test's scheduler.
                this._watcher = None;
                this._watch_task = None;
                this.expanded.clear();
                this.show_games_of(&sets, cx);
                if let Some(expanded) = super::super::session::saved_expanded(&this.root(cx)) {
                    this.expanded = expanded;
                }
                this.restore_session(window, cx);
                this
            });
            workspace = Some(view.clone());
            gpui_kit::base::Root::new(view, window, cx)
        });
        let cx = VisualTestContext::from_window(window.into(), cx).into_mut();
        cx.simulate_resize(gpui_kit::size(gpui_kit::px(1600.), gpui_kit::px(1000.)));
        draw(cx);
        (workspace.unwrap(), cx)
    }
}

fn active(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> Entity<GameView> {
    view.read_with(cx, |ws, _| match ws.active_item() {
        Some(TabItem::Games(view)) => view.clone(),
        _ => panic!("expected a game's tab"),
    })
}

fn show(view: &Entity<Workspace>, path: PathBuf, cx: &mut VisualTestContext) -> Entity<GameView> {
    view.update_in(cx, |ws, window, cx| ws.open_path(path, window, cx));
    draw(cx);
    active(view, cx)
}

/// A game of the set's event, dealt in a lobby of its own.
fn deal(view: &Entity<Workspace>, set: &(PathBuf, String), cx: &mut VisualTestContext) -> (Entity<GameView>, Game) {
    view.update_in(cx, |ws, window, cx| ws.open_set_lobby(&set.0, Some(&set.1), window, cx).unwrap());
    draw(cx);
    let table = active(view, cx);
    table.update(cx, |v, cx| v.start(cx).unwrap());
    cx.run_until_parked();
    draw(cx);
    let game = table.read_with(cx, |v, _| v.current().unwrap().clone());
    assert_eq!(game.origin.as_ref().map(|from| from.draft.as_str()), Some(set.1.as_str()), "its event's decks");
    (table, game)
}

/// The tree's rows, by the names they show, and how deep they are.
fn rows(view: &Entity<Workspace>, search: &str, cx: &mut VisualTestContext) -> Vec<(usize, String)> {
    let query = tree_filter::Query::parse(search);
    view.read_with(cx, |ws, _| {
        let (rows, _) = ws.project_rows(query.as_ref());
        rows.iter().map(|row| (row.depth, ws.game_row(&row.path, false).unwrap().0)).collect()
    })
}

fn row(depth: usize, name: &str) -> (usize, String) {
    (depth, name.to_owned())
}

#[test]
fn only_the_lobby_has_a_red_game_icon() {
    let colors = crate::theme::ThemeColors::one_dark();
    let root = Path::new("library");
    let active = root.join(ACTIVE_GAMES);
    assert_eq!(game_icon_color(&root.join(GAMES), colors), colors.error);
    assert_eq!(game_icon_color(&active, colors), colors.icon_muted);
    assert_eq!(game_icon_color(&resume_path(root, "example"), colors), colors.icon_muted);
}

/// Each set's lobby offers its own events' builds and no other's, nor the
/// library's decks, and follows them.
#[gpui_kit::test]
fn a_sets_lobby_offers_only_its_own_events_decks(cx: &mut TestAppContext) {
    let sets = Sets::new();
    let (view, cx) = sets.open(cx);
    let first = show(&view, sets.first.0.join(GAMES), cx);
    let second = show(&view, sets.second.0.join(GAMES), cx);
    assert_ne!(first, second);
    let says = |lobby: &Entity<GameView>, cx: &mut VisualTestContext| {
        lobby.read_with(cx, |v, _| {
            assert!(v.deck_labels().is_empty(), "no deck of the library");
            let events: Vec<String> = v.offered_events().into_iter().map(str::to_owned).collect();
            (v.tab_title(), v.games_title(), events)
        })
    };
    let (one, two) = (sets.first.1.clone(), sets.second.1.clone());
    let expected = ("FST · Game Lobby".to_owned(), "First".to_owned(), vec![one.clone(); 2]);
    assert_eq!(says(&first, cx), expected);
    let expected = ("SND · Game Lobby".to_owned(), "Second".to_owned(), vec![two; 2]);
    assert_eq!(says(&second, cx), expected);
    // Another event of the first: its lobby only.
    let new = event(&sets.first.0);
    let file = sets.first.0.join(format!("drafts/{new}.json"));
    view.update(cx, |ws, cx| ws.games_changed(&[file].into(), None, cx));
    assert_eq!(says(&second, cx), expected);
    let mut events = says(&first, cx).2;
    events.dedup();
    events.sort();
    let mut both = vec![one, new];
    both.sort();
    assert_eq!(events, both);
}

#[gpui_kit::test]
fn each_set_has_its_own_active_games_and_lobby_in_its_folder(cx: &mut TestAppContext) {
    let sets = Sets::new();
    let (view, cx) = sets.open(cx);
    assert_eq!(rows(&view, "", cx), [row(0, "First"), row(0, "Second")]);
    // Its folder opens by a click, as any.
    let first = sets.first.0.clone();
    view.update_in(cx, |ws, window, cx| ws.click_row(first.clone(), true, 1, window, cx));
    let closed = [row(0, "First"), row(1, "Active Games (0)"), row(1, "Game Lobby"), row(0, "Second")];
    assert_eq!(rows(&view, "", cx), closed);
    let (table, game) = deal(&view, &sets.first, cx);
    // Its tab's row is shown, in the folders it is in.
    let name = table.read_with(cx, |v, _| v.tab_title());
    let open = rows(&view, "", cx);
    assert_eq!(open.len(), 5, "{open:?}");
    assert_eq!(open[1], row(1, "Active Games (1)"));
    assert!(open[2].0 == 2 && open[2].1.starts_with(&name), "{open:?}");
    assert!(cx.debug_bounds("resume-game-icon").is_some(), "drawn as Constructed's");
    let path = resume_path(&sets.first.0, &game.id);
    assert_eq!(view.read_with(cx, |ws, cx| ws.active_tree_path(cx)), Some(path.clone()));
    // A click on the row shows the same table.
    let lobby = show(&view, sets.second.0.join(GAMES), cx);
    assert_ne!(lobby, table);
    let second = rows(&view, "", cx);
    assert!(second.ends_with(&[row(0, "Second"), row(1, "Active Games (0)"), row(1, "Game Lobby")]), "{second:?}");
    view.update_in(cx, |ws, window, cx| ws.click_row(path, false, 1, window, cx));
    draw(cx);
    assert_eq!(active(&view, cx), table);
    // Search: a set by name with its rows, both lobbies by theirs.
    let second = [row(0, "Second"), row(1, "Active Games (0)"), row(1, "Game Lobby")];
    assert_eq!(rows(&view, "second", cx), second);
    let lobbies = [row(0, "First"), row(1, "Game Lobby"), row(0, "Second"), row(1, "Game Lobby")];
    assert_eq!(rows(&view, "lobby", cx), lobbies);
    assert_eq!(rows(&view, "nothing here", cx), []);
}

#[gpui_kit::test]
fn a_sets_game_resumes_after_its_tab_closes_and_after_a_restart(cx: &mut TestAppContext) {
    let sets = Sets::new();
    let root = sets.first.0.clone();
    let (saved, path);
    {
        let (view, cx) = sets.open(cx);
        let (table, game) = deal(&view, &sets.first, cx);
        path = resume_path(&root, &game.id);
        view.update_in(cx, |ws, window, cx| ws.close_tab(0, window, cx));
        draw(cx);
        let reopened = show(&view, path.clone(), cx);
        assert_ne!(reopened, table);
        assert_eq!(reopened.read_with(cx, |v, _| v.current().cloned()), Some(game));
        reopened.update(cx, |v, cx| v.act(Action::Life { seat: 0, delta: -1 }, cx).unwrap());
        // Resume in the set's lobby shows the table that is open.
        show(&view, root.join(GAMES), cx);
        click(cx, "resume-game-0".into());
        assert_eq!(active(&view, cx), reopened);
        // Two panes share one table, so its log never forks.
        view.update_in(cx, |ws, window, cx| ws.split(SplitDirection::Right, window, cx));
        draw(cx);
        assert_eq!(active(&view, cx), reopened);
        saved = reopened.read_with(cx, |v, _| v.current().unwrap().clone());
        assert_eq!(store::read(&root, &saved.id).unwrap(), saved);
        cx.update(|window, _| window.remove_window());
        cx.run_until_parked();
    }
    let (view, cx) = sets.open(cx);
    view.read_with(cx, |ws, _| {
        assert_eq!((ws.panes.len(), ws.all_items().count(), ws.game_views().count()), (2, 3, 2));
        assert!(ws.expanded.contains(&root), "the set's folder is open as it was");
    });
    let restored = active(&view, cx);
    assert_eq!(restored.read_with(cx, |v, _| (v.tab_path().to_owned(), v.current().cloned())), (path, Some(saved)));
    // The set got its game and nothing else to keep.
    assert!(!root.join(ACTIVE_GAMES).exists() && !root.join(GAMES).exists());
}

/// A game the old Limited window saved is there, and leaves Active Games
/// when closed or decided.
#[gpui_kit::test]
fn an_old_limited_game_is_active_until_it_is_closed(cx: &mut TestAppContext) {
    let sets = Sets::new();
    let root = sets.first.0.clone();
    let event = card::draft::store::read(&root, &sets.first.1).unwrap();
    let old = cx.new(|cx| GameView::new(root.clone(), cx));
    let game = old.update(cx, |v, cx| {
        v.setup_from_draft(&event);
        v.start(cx).unwrap();
        v.current().unwrap().clone()
    });
    let (view, cx) = sets.open(cx);
    let listed = |cx: &mut VisualTestContext| rows(&view, "active games", cx)[1].1.clone();
    assert_eq!(listed(cx), "Active Games (1)");
    let table = show(&view, resume_path(&root, &game.id), cx);
    assert_eq!(table.read_with(cx, |v, _| v.current().cloned()), Some(game.clone()));
    table.update(cx, |v, cx| v.close_game(&game.id, cx).unwrap());
    draw(cx);
    assert_eq!(listed(cx), "Active Games (0)");
    table.update(cx, |v, cx| v.reopen_game(&game.id, cx).unwrap());
    draw(cx);
    assert_eq!(listed(cx), "Active Games (1)");
    // Its file gone from outside.
    let file = root.join(crate::game_view::file(&game.id));
    fs::remove_file(&file).unwrap();
    view.update(cx, |ws, cx| ws.games_changed(&[file].into(), None, cx));
    assert_eq!(listed(cx), "Active Games (0)");
}

#[gpui_kit::test]
fn a_sets_game_is_renamed_from_its_lobby_and_only_its_set_told(cx: &mut TestAppContext) {
    let sets = Sets::new();
    let root = sets.first.0.clone();
    let (view, cx) = sets.open(cx);
    let (table, game) = deal(&view, &sets.first, cx);
    let told = Rc::new(RefCell::new(Vec::new()));
    let seen = told.clone();
    let _told =
        cx.update(|_, cx| cx.subscribe(&view, move |_, event: &LimitedEvent, _| seen.borrow_mut().push(event.clone())));
    let changed = LimitedEvent::Changed(root.clone(), crate::game_view::file(&game.id));
    show(&view, root.join(GAMES), cx);
    click(cx, "rename-game-0".into());
    cx.simulate_input("Not this one");
    cx.simulate_keystrokes("escape");
    draw(cx);
    assert_eq!(store::read(&root, &game.id).unwrap(), game);
    assert!(told.borrow().is_empty());
    click(cx, "rename-game-0".into());
    cx.simulate_input("Friday Finals");
    cx.simulate_keystrokes("enter");
    draw(cx);
    let mut named = game.clone();
    named.custom_name = Some("Friday Finals".into());
    assert_eq!(store::read(&root, &game.id).unwrap(), named);
    assert_eq!(told.borrow().as_slice(), std::slice::from_ref(&changed));
    assert!(table.read_with(cx, |v, _| v.tab_title().contains("Friday Finals")));
    assert!(rows(&view, "friday", cx).iter().any(|(depth, name)| *depth == 2 && name.contains("Friday Finals")));
    // The open table goes on, its name kept.
    table.update(cx, |v, cx| v.act(Action::Life { seat: 0, delta: -1 }, cx).unwrap());
    let played = store::read(&root, &game.id).unwrap();
    assert_eq!((played.log.len(), played.custom_name.as_deref()), (game.log.len() + 1, Some("Friday Finals")));
    view.update(cx, |ws, cx| ws.rename_game(&root, &game.id, "", cx).unwrap());
    draw(cx);
    assert_eq!(store::read(&root, &game.id).unwrap().custom_name, None);
    assert!(told.borrow().iter().all(|event| *event == changed));
    assert!(!sets.second.0.join("games").exists());
}

#[gpui_kit::test]
fn a_sets_tables_are_hidden_with_their_tabs_and_with_limited(cx: &mut TestAppContext) {
    let sets = Sets::new();
    let (view, cx) = sets.open(cx);
    let (first, _) = deal(&view, &sets.first, cx);
    assert!(!first.read_with(cx, |v, _| v.tab_hidden()));
    let (second, _) = deal(&view, &sets.second, cx);
    let hidden = |cx: &mut VisualTestContext| [&first, &second].map(|view| view.read_with(cx, |v, _| v.tab_hidden()));
    assert_eq!(hidden(cx), [true, false]);
    view.update(cx, |ws, cx| ws.sync_game_visibility(false, cx));
    assert_eq!(hidden(cx), [true, true]);
    draw(cx);
    assert_eq!(hidden(cx), [true, true], "still, while Play Mode shows something else");
    view.update(cx, |ws, cx| ws.sync_game_visibility(true, cx));
    assert_eq!(hidden(cx), [true, false]);
}

/// A set taken out of Limited takes its rows along; the others' games stay.
#[gpui_kit::test]
fn removing_a_set_leaves_the_others_games(cx: &mut TestAppContext) {
    let sets = Sets::new();
    let (view, cx) = sets.open(cx);
    let (gone, _) = deal(&view, &sets.first, cx);
    let (_, kept) = deal(&view, &sets.second, cx);
    view.update(cx, |ws, cx| ws.show_games_of(std::slice::from_ref(&sets.second.0), cx));
    draw(cx);
    let left = rows(&view, "", cx);
    assert_eq!(left[..2], [row(0, "Second"), row(1, "Active Games (1)")]);
    // A tab still open on it keeps saving there.
    gone.update(cx, |v, cx| v.act(Action::Life { seat: 0, delta: -1 }, cx).unwrap());
    draw(cx);
    assert!(store::read(&sets.second.0, &kept.id).is_ok());
}
