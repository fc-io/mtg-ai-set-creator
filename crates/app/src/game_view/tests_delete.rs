//! Deleting the Play library's games ([`super::deleting`]): from the
//! Games page and from Home, Undo and Recently Deleted, the open game
//! closed first with its bot's move dropped, a game deleted in another
//! window never saved again, and a file that doesn't read cleared.
use super::scripted::Scripted;
use super::tests_llm::{MODEL, PLAN, settle, until_asked};
use super::*;
use crate::draft_view::DraftView;
use gpui_kit::TestAppContext;
use std::rc::Rc;
// `super::*` brings in gpui's `test` macro; `#[test]` must stay the built-in one.
use std::prelude::v1::test;

/// A Play library with one constructed set and two decks of it, and
/// Play Mode on it; (Play Mode, its constructed table, the folders).
fn play_mode(cx: &mut TestAppContext) -> (Entity<DraftView>, Entity<GameView>, [tempfile::TempDir; 2]) {
    let (library_dir, set_dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let set = card::platform::canonical(set_dir.path()).unwrap();
    std::fs::write(set.join("set.toml"), "name = 'Test'\ncode = 'TST'\n").unwrap();
    std::fs::create_dir(set.join("card")).unwrap();
    std::fs::write(set.join("card/alpha.toml"), "name = 'Alpha'\ntype_line = 'Creature'\nmana_cost = '{G}'\n").unwrap();
    card::history::History::open(&set).unwrap().commit("Snapshot").unwrap();
    let candidate = card::play::Candidate { path: set.clone(), name: "Test".into(), code: "TST".into() };
    let play = crate::draft_view::Play::open(Some(library_dir.path().to_owned()), &[candidate], vec![]);
    let library = play.library.clone().unwrap();
    let format = library.new_format(&["TST".to_owned()], None).unwrap().folder;
    for name in ["Burn", "Green"] {
        let stem = library.new_deck(&format, name).unwrap();
        let mut deck = library.deck(&stem).unwrap();
        deck.set_count(card::decks::Part::Main, "TST:alpha", 40);
        deck.basics = card::decks::Basics::from_counts([0, 0, 0, 0, 20]);
        library.save_deck_and_commit(&stem, &deck).unwrap();
    }
    let view = cx.new(|cx| DraftView::play_mode(None, play, cx));
    view.update(cx, |v, cx| v.open_constructed_games(cx));
    let table = view.read_with(cx, |v, _| v.constructed_games().cloned()).unwrap();
    (view, table, [library_dir, set_dir])
}

/// A constructed game between two people, dealt and open; its ID.
fn new_game(table: &Entity<GameView>, cx: &mut TestAppContext) -> String {
    table.update(cx, |v, cx| {
        v.set_transport(Rc::new(Scripted::none()));
        v.refresh();
        v.setup.who = [Who::You, Who::Person];
        v.setup.first = Some(0);
        v.start(cx).unwrap();
    });
    settle(cx);
    table.update(cx, |v, _| v.game.as_ref().expect("dealt and open").id.clone())
}

fn listed(table: &Entity<GameView>, cx: &mut TestAppContext) -> Vec<String> {
    table.read_with(cx, |v, _| v.games.iter().map(|g| g.id.clone()).collect())
}

/// Delete on the Games page moves a game to the library's archive and
/// says so with Undo; a second delete while that notice shows takes the
/// notice over (Undo then brings the second back) and the first waits
/// under Recently Deleted, whose Restore brings it back too: the list as
/// before, nothing left deleted.
#[gpui_kit::test]
fn delete_and_undo_leave_the_games_as_they_were(cx: &mut TestAppContext) {
    let (_view, table, dirs) = play_mode(cx);
    let (first, second) = (new_game(&table, cx), new_game(&table, cx));
    table.update(cx, |v, _| v.show_home());
    let before = listed(&table, cx);
    assert_eq!(before.len(), 2);
    let file = |id: &str| dirs[0].path().join(file(id));

    table.update(cx, |v, cx| v.run(cx, |v, cx| v.delete_listed(&first, 1, cx)));
    assert!(table.read_with(cx, |v, _| v.error.is_none()));
    assert!(!file(&first).exists(), "moved to the archive");
    assert_eq!(listed(&table, cx), [second.clone()]);
    let (notice, undo) = table.read_with(cx, |v, _| (v.notice.clone(), v.undoable().cloned()));
    let undo = undo.expect("Undo offered");
    // Named as its row names it, with its decks and when it started.
    let named = table.read_with(cx, |v, _| {
        card::game::store::read(&dirs[0].path().join(".mtg/archive").join(&undo.entry).join("files"), &first)
            .map(|g| v.deleted_name(&g))
    });
    let named = named.expect("the archived game");
    assert!(named.contains(" vs ") && named.contains(" (Burn against Green, started "), "{named}");
    assert_eq!(notice, format!("Deleted {named}: Undo brings it back."));
    let recently =
        table.read_with(cx, |v, _| v.deleted.iter().map(|e| e.card.clone().unwrap_or_default()).collect::<Vec<_>>());
    assert_eq!(recently, [named.clone()], "the same under Recently Deleted");
    let first_entry = undo.entry;

    table.update(cx, |v, cx| {
        v.run(cx, |v, cx| {
            v.last_delete = None;
            v.delete_listed(&second, 1, cx)
        })
    });
    let undo = table.read_with(cx, |v, _| v.undoable().cloned()).expect("Undo of the second");
    assert_ne!(undo.entry, first_entry, "Undo is the second's");
    assert_eq!(table.read_with(cx, |v, _| v.deleted.len()), 2, "both under Recently Deleted");

    table.update(cx, |v, cx| v.run(cx, |v, cx| v.restore_listed(&undo.entry, cx)));
    assert_eq!(listed(&table, cx), [second.clone()]);
    assert!(table.read_with(cx, |v, _| v.notice.starts_with("Restored ") && v.notice.contains("(Burn against Green")));
    assert!(table.read_with(cx, |v, _| v.undoable().is_none()), "no Undo of a restore");
    table.update(cx, |v, cx| v.run(cx, |v, cx| v.restore_listed(&first_entry, cx)));
    assert_eq!(listed(&table, cx), before, "the list as before");
    assert!(table.read_with(cx, |v, _| v.deleted.is_empty()));
    assert!(file(&first).exists() && file(&second).exists());
}

/// Delete on Home of the game open at the constructed table, its LLM
/// opponent's move in flight: the game closes first (as a deck open in
/// the builder does), its file goes to the archive, and the move that
/// comes back afterwards is dropped: never saved, never a failure, nothing
/// more asked. Home's Undo brings it back.
#[gpui_kit::test]
fn deleting_the_open_game_closes_it_and_drops_its_bots_move(cx: &mut TestAppContext) {
    let (view, table, dirs) = play_mode(cx);
    let t = Rc::new(Scripted::new(MODEL));
    let held = t.hold();
    table.update(cx, |v, cx| {
        v.set_transport(t.clone());
        v.refresh();
        v.setup.who = [Who::You, Who::Llm];
        v.setup.first = Some(1);
        v.start(cx).unwrap();
    });
    until_asked(cx, &t, 1);
    let id = table.update(cx, |v, _| {
        assert!(v.busy && v.ai.thinking.is_some(), "its bot thinks");
        v.game.as_ref().unwrap().id.clone()
    });
    let file = dirs[0].path().join(file(&id));
    view.update(cx, |v, cx| v.delete_library_game(&id, 1, cx)).unwrap();
    table.read_with(cx, |v, _| {
        assert!(v.game.is_none() && !v.busy, "closed first");
        assert_eq!(v.page, Page::Home);
    });
    assert!(!file.exists());

    held.send(Ok(PLAN.into())).unwrap();
    settle(cx);
    assert!(!file.exists(), "the move that came back isn't saved");
    table.read_with(cx, |v, _| {
        assert_eq!((v.error.as_deref(), v.ai.failure.as_deref()), (None, None), "and isn't a failure");
    });
    assert_eq!(t.roles().len(), 1, "nothing more asked");

    let (notice, undo) = view.read_with(cx, |v, _| v.home_undo());
    let undo = undo.expect("Home's Undo");
    assert!(
        notice.ends_with(": Undo brings it back; later, Restore under Recently Deleted on the Games page does."),
        "{notice}"
    );
    view.update(cx, |v, cx| v.undo_library_game(&undo.entry, cx)).unwrap();
    cx.run_until_parked();
    assert!(file.exists(), "back");
    assert_eq!(view.read_with(cx, |v, _| v.home_games()).0, [id], "Home lists it again");
}

/// A game open in another window, deleted here: that window's next move
/// isn't saved (its file stays deleted) and its table says so. The save
/// wrote the file again.
#[gpui_kit::test]
fn a_game_deleted_in_another_window_is_never_saved_again(cx: &mut TestAppContext) {
    let (_view, table, dirs) = play_mode(cx);
    let id = new_game(&table, cx);
    let library = card::play::Library::open(dirs[0].path()).unwrap();
    let other = cx.new(|cx| GameView::constructed(library.clone(), cx));
    other.update(cx, |v, cx| v.open(store::read(dirs[0].path(), &id).unwrap(), cx)).unwrap();
    library.delete_game(&id).unwrap();
    let file = dirs[0].path().join(file(&id));
    let moved = other.update(cx, |v, cx| v.record(vec![Action::Say { text: "Still here?".into() }], cx));
    assert!(!file.exists(), "not written again");
    let err = format!("{:#}", moved.expect_err("the move is refused"));
    assert!(err.contains("deleted in another window") && err.contains("Recently Deleted"), "{err}");
    other.read_with(cx, |v, _| assert!(v.paused && v.gone));

    // The watcher's word of it, before any move, says the same.
    let restored = library.restore_game(&library.deleted_games()[0].id).unwrap();
    let watching = cx.new(|cx| GameView::constructed(library.clone(), cx));
    watching.update(cx, |v, cx| v.open(store::read(dirs[0].path(), &restored).unwrap(), cx)).unwrap();
    library.delete_game(&restored).unwrap();
    let paths = [dirs[0].path().join(store::DIR)].into_iter().collect();
    watching.update(cx, |v, cx| v.files_changed(&paths, None, cx));
    let error = watching.read_with(cx, |v, _| v.error.clone()).unwrap_or_default();
    assert!(error.contains("deleted in another window"), "{error}");
}

/// A file in the library's `games/` that doesn't read is listed apart,
/// with Delete, which clears it into the archive; Undo brings it back.
#[gpui_kit::test]
fn a_game_file_that_doesnt_read_can_be_cleared_and_brought_back(cx: &mut TestAppContext) {
    let (view, table, dirs) = play_mode(cx);
    let games = dirs[0].path().join(store::DIR);
    std::fs::create_dir_all(&games).unwrap();
    std::fs::write(games.join("broken.json"), "{ half a sync").unwrap();
    table.update(cx, |v, _| v.show_home());
    let broken = table.read_with(cx, |v, _| v.broken_games.clone());
    assert_eq!(broken.len(), 1);
    let id = broken_id(&broken[0].file).expect("a game file's name");
    table.update(cx, |v, cx| v.run(cx, |v, cx| v.delete_listed(&id, 1, cx)));
    assert!(table.read_with(cx, |v, _| v.broken_games.is_empty()), "cleared from the list");
    assert!(!games.join("broken.json").exists());
    let undo = table.read_with(cx, |v, _| v.undoable().cloned()).expect("Undo");
    assert_eq!(undo.label, "broken");
    table.update(cx, |v, cx| v.run(cx, |v, cx| v.restore_listed(&undo.entry, cx)));
    assert_eq!(table.read_with(cx, |v, _| v.broken_games.len()), 1, "back, as it was");
    assert_eq!(std::fs::read_to_string(games.join("broken.json")).unwrap(), "{ half a sync");

    // Home lists it with Delete too.
    view.update(cx, |v, cx| v.reload_home(cx));
    cx.run_until_parked();
    table.update(cx, |v, _| v.last_delete = None);
    view.update(cx, |v, cx| v.delete_library_game("broken", 1, cx)).unwrap();
    cx.run_until_parked();
    assert_eq!(view.read_with(cx, |v, _| v.home_games()).1, 0);
    assert!(!games.join("broken.json").exists());
}

#[test]
fn a_broken_files_game_id_is_its_name_in_games() {
    assert_eq!(broken_id("games/x1.json").as_deref(), Some("x1"));
    for not in ["games/.json", "games/a/b.json", "drafts/x.json", "games/x.toml"] {
        assert_eq!(broken_id(not), None, "{not}");
    }
}

/// A double-click on Delete deletes one game: its second click lands on
/// the row that moved up under the pointer, and deletes nothing; so does
/// a second single click a moment later; the notice and its Undo stay the
/// first's. On Home, whose list is read again in the background, a Delete
/// of the game already gone does nothing and keeps the notice. Both games
/// went, the notice naming only the second; Home's said "isn't a file".
#[gpui_kit::test]
fn a_double_click_on_delete_deletes_one_game(cx: &mut TestAppContext) {
    let (view, table, _dirs) = play_mode(cx);
    for _ in 0..3 {
        new_game(&table, cx);
    }
    table.update(cx, |v, _| v.show_home());
    let ids = listed(&table, cx);
    table.update(cx, |v, cx| v.delete_listed(&ids[0], 1, cx)).unwrap();
    let notice = table.read_with(cx, |v, _| v.notice.clone());
    table.update(cx, |v, cx| v.delete_listed(&ids[1], 2, cx)).unwrap();
    table.update(cx, |v, cx| v.delete_listed(&ids[1], 1, cx)).unwrap();
    assert_eq!(listed(&table, cx), ids[1..], "one game deleted");
    assert_eq!(table.read_with(cx, |v, _| (v.notice.clone(), v.undoable().is_some())), (notice, true));
    // After the moment, Delete deletes again.
    table.update(cx, |v, _| v.last_delete = Some(std::time::Instant::now() - std::time::Duration::from_secs(1)));
    table.update(cx, |v, cx| v.delete_listed(&ids[1], 1, cx)).unwrap();
    assert_eq!(listed(&table, cx), ids[2..]);

    // Home: its row of a game already deleted, its list not read again yet.
    view.update(cx, |v, cx| v.reload_home(cx));
    cx.run_until_parked();
    table.update(cx, |v, _| v.last_delete = None);
    view.update(cx, |v, cx| v.delete_library_game(&ids[2], 1, cx)).unwrap();
    let said = view.read_with(cx, |v, _| v.home_undo());
    assert!(said.1.is_some());
    table.update(cx, |v, _| v.last_delete = None);
    view.update(cx, |v, cx| v.delete_library_game(&ids[2], 1, cx)).expect("nothing, no error");
    assert_eq!(view.read_with(cx, |v, _| v.home_undo()), said, "the notice and its Undo kept");
}

/// A limited game whose file is gone (a sync, Finder): its table says the
/// Archive brings it back only if it went there, and Save as a new game
/// keeps it as it is, under a new ID. A file that can't be looked at
/// (here its folder unreadable) isn't taken for a deleted one.
#[cfg(unix)]
#[gpui_kit::test]
fn a_limited_game_whose_file_is_gone_can_be_saved_as_a_new_game(cx: &mut TestAppContext) {
    use std::os::unix::fs::PermissionsExt as _;
    let set = super::tests::sample_copy();
    let view = super::tests_llm::game_with(cx, set.path(), [Who::You, Who::Person], 0, &Rc::new(Scripted::none()));
    let id = view.read_with(cx, |v, _| v.game.as_ref().unwrap().id.clone());
    let games = set.path().join(store::DIR);
    let paths = [games.clone()].into_iter().collect();

    std::fs::set_permissions(&games, std::fs::Permissions::from_mode(0o000)).unwrap();
    view.update(cx, |v, cx| v.files_changed(&paths, None, cx));
    std::fs::set_permissions(&games, std::fs::Permissions::from_mode(0o755)).unwrap();
    let (error, gone) = view.read_with(cx, |v, _| (v.error.clone().unwrap_or_default(), v.gone));
    assert!(!gone && error.contains("changed outside this window"), "{error}");

    view.update(cx, |v, cx| v.open(store::read(set.path(), &id).unwrap(), cx)).unwrap();
    std::fs::remove_file(set.path().join(file(&id))).unwrap();
    view.update(cx, |v, cx| v.files_changed(&paths, None, cx));
    let error = view.read_with(cx, |v, _| v.error.clone().unwrap_or_default());
    assert!(error.contains("If it was moved to the set’s Archive") && error.contains("Save as a new game"), "{error}");
    view.update(cx, |v, cx| v.save_as_new(cx)).unwrap();
    let (new, gone, error) = view.read_with(cx, |v, _| (v.game.as_ref().unwrap().id.clone(), v.gone, v.error.clone()));
    assert!(new != id && !gone && error.is_none());
    assert!(set.path().join(file(&new)).exists() && !set.path().join(file(&id)).exists());
    view.update(cx, |v, cx| v.record(vec![Action::Say { text: "Here again.".into() }], cx))
        .expect("it saves as it goes");
}
