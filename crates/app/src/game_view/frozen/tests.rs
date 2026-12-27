use super::super::{DeckChoice, GameView, Who};
use card::draft::{Build, Draft, Format, Source};
use card::game::{Game, store};
use gpui_kit::{AppContext as _, Entity, TestAppContext};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn read(root: &Path, rel: &str) -> String {
    fs::read_to_string(root.join(rel)).unwrap()
}

/// A set with a bear and its art and a goblin token, recorded.
fn new_set(root: &Path) {
    write(root, "set.toml", "name = 'Test'\ncode = 'TST'\n");
    write(root, "card/bear.toml", "name = 'Bear'\ntype_line = 'Creature — Bear'\nmana_cost = '{1}{G}'\n");
    write(root, "card/goblin.toml", "name = 'Goblin'\ntype_line = 'Token Creature — Goblin'\n");
    write(root, "card art/Bear.png", "old bear");
    card::history::History::open(root).unwrap().commit("Snapshot").unwrap();
}

fn view(cx: &mut TestAppContext, root: &Path) -> Entity<GameView> {
    cx.new(|cx| GameView::new(root.to_owned(), cx))
}

fn snapshot(root: &Path, commit: &str) -> PathBuf {
    root.join(card::frozen::snapshot::DIR).join(commit)
}

#[gpui_kit::test]
fn a_new_game_is_pinned_and_keeps_its_art_when_the_file_changes(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    new_set(root);
    write(root, "card art/Bear.png", "painted bear");
    let view = view(cx, root);
    let commit = view.update(cx, |v, cx| {
        v.setup.who = [Who::You, Who::You];
        v.setup.first = Some(0);
        v.start(cx).unwrap();
        assert_eq!(v.card_root_of("bear"), root, "drawn from the set until its version is read");
        v.game.as_ref().unwrap().commit.clone().expect("pinned when it starts")
    });
    let history = card::history::History::open(root).unwrap();
    assert_eq!(history.file_at(&commit, "card art/Bear.png").unwrap().unwrap(), b"painted bear");
    cx.run_until_parked();
    view.update(cx, |v, _| {
        assert_eq!(v.card_root_of("bear"), root, "nothing changed: drawn from the set");
        assert_eq!(v.frozen_note(), None);
    });
    write(root, "card art/Bear.png", "new bear");
    view.update(cx, |v, cx| v.files_changed(&[root.join("card art/Bear.png")].into(), None, cx));
    cx.run_until_parked();
    view.update(cx, |v, _| {
        assert_eq!(v.card_root_of("bear"), snapshot(root, &commit));
        assert_eq!(read(v.card_root_of("bear"), "card art/Bear.png"), "painted bear");
        assert_eq!(v.card_root_of("~basic/forest"), snapshot(root, &commit), "the game's own set");
    });
}

#[gpui_kit::test]
fn a_new_game_is_made_in_the_background_and_starts_once(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    new_set(root);
    let view = view(cx, root);
    view.update(cx, |v, cx| {
        v.frozen.background = true;
        v.setup.who = [Who::You, Who::You];
        v.start(cx).unwrap();
        assert!(v.dealing() && v.game.is_none());
        assert_eq!(v.notice, "Dealing…");
        v.start(cx).unwrap();
    });
    cx.run_until_parked();
    view.update(cx, |v, _| {
        assert!(!v.dealing() && v.notice.is_empty());
        assert!(v.game.as_ref().is_some_and(|g| g.commit.is_some()));
    });
    assert_eq!(store::load(root).unwrap().len(), 1, "a second Start did nothing");
}

#[gpui_kit::test]
fn an_old_unpinned_game_says_so_at_the_table(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    new_set(root);
    let view = view(cx, root);
    let game = view.update(cx, |v, cx| {
        v.setup.who = [Who::You, Who::You];
        v.start(cx).unwrap();
        v.game.clone().unwrap()
    });
    // As a game from before games were pinned.
    let old = Game { id: card::game::store::new_id(), commit: None, ..game };
    store::save(root, &old).unwrap();
    view.update(cx, |v, cx| v.open(old, cx).unwrap());
    cx.run_until_parked();
    view.update(cx, |v, _| {
        assert!(v.frozen_note().is_some_and(|note| note.starts_with(card::frozen::NOT_PINNED)));
        assert_eq!(v.card_root_of("bear"), root);
    });
}

/// A finished sealed draft of the set's bear in which seats 1 and 2 saved
/// builds, pinned as the app pins one (`pinned`), and saved.
fn sealed_draft(root: &Path, pinned: bool) -> Draft {
    let mut d = Draft { id: card::draft::store::new_id(), model: "Test".into(), ..Default::default() };
    d.deal.format = Format::Sealed;
    let bear = card::Card::from_toml(&read(root, "card/bear.toml")).unwrap();
    d.deal.cards.insert("bear".into(), bear);
    d.deal.copies = vec!["bear".into(); 48];
    d.deal.packs = (0..48).map(|i| vec![i]).collect();
    d.deal.keywords = BTreeMap::from([("Flying".into(), "Flies, as dealt.".into())]);
    for seat in 0..2 {
        let source = if seat == 0 { Source::Human } else { Source::Llm("Test".into()) };
        let (assessment, strategy_review) = ("Bears.".into(), "Bears.".into());
        let main = d.pool(seat);
        let (basics, side_basics) = ([0, 0, 0, 0, 34], [0; 5]);
        d.builds.push(Build { seat, source, main, basics, side_basics, assessment, strategy_review });
    }
    if pinned {
        d.deal.commit = card::frozen::pin(root, &d.deal.cards).commit();
        assert!(d.deal.commit.is_some());
    }
    card::draft::store::save(root, &d).unwrap();
    d
}

/// After the draft: the bear repainted, the goblin given haste, all
/// recorded. Then a game of the draft's two builds.
fn game_of(cx: &mut TestAppContext, root: &Path, d: &Draft) -> (Entity<GameView>, Game) {
    write(root, "card art/Bear.png", "new bear");
    write(root, "card/goblin.toml", "name = 'Goblin'\ntype_line = 'Token Creature — Goblin'\nrules_text = 'Haste'\n");
    card::history::History::open(root).unwrap().commit("Edit 2 files").unwrap().unwrap();
    let view = view(cx, root);
    let game = view.update(cx, |v, cx| {
        v.refresh();
        v.setup.decks = [0, 1].map(|seat| DeckChoice::Build { draft: d.id.clone(), seat });
        v.setup.who = [Who::You, Who::You];
        v.start(cx).unwrap();
        v.game.clone().unwrap()
    });
    cx.run_until_parked();
    (view, game)
}

#[gpui_kit::test]
fn a_game_of_one_pinned_drafts_decks_is_that_drafts_version(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    new_set(root);
    let d = sealed_draft(root, true);
    let (view, game) = game_of(cx, root, &d);
    let commit = d.deal.commit.clone().unwrap();
    assert_eq!(game.commit.as_ref(), Some(&commit));
    assert_eq!(game.keywords, d.deal.keywords, "the keywords as dealt");
    assert_eq!(game.cards["goblin"].rules_text, None, "the token as of the draft");
    view.update(cx, |v, _| {
        assert_eq!(read(v.card_root_of("bear"), "card art/Bear.png"), "old bear", "the art as of the draft");
        assert_eq!(v.card_root_of("bear"), snapshot(root, &commit));
    });
}

#[gpui_kit::test]
fn a_game_of_an_unpinned_drafts_decks_is_pinned_when_it_starts(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    new_set(root);
    let d = sealed_draft(root, false);
    let (view, game) = game_of(cx, root, &d);
    let history = card::history::History::open(root).unwrap();
    assert_eq!(game.commit, Some(history.log(0, 1).unwrap()[0].entry.id.clone()), "the set now");
    assert_eq!(game.cards["goblin"].rules_text.as_deref(), Some("Haste"));
    view.update(cx, |v, _| assert_eq!(read(v.card_root_of("bear"), "card art/Bear.png"), "new bear"));
}

#[gpui_kit::test]
fn a_constructed_game_draws_each_card_from_its_own_sets_version(cx: &mut TestAppContext) {
    let (library_dir, set_dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    // As the library stores a set's folder: `C:\…` on Windows, not the
    // `\\?\C:\…` of `Path::canonicalize`, which git refuses.
    let set = card::platform::canonical(set_dir.path()).unwrap();
    write(&set, "set.toml", "name = 'Test'\ncode = 'TST'\n");
    write(&set, "card/alpha.toml", "name = 'Alpha'\ntype_line = 'Creature'\nmana_cost = '{G}'\n");
    write(&set, "card art/Alpha.png", "old alpha");
    card::history::History::open(&set).unwrap().commit("Snapshot").unwrap();
    let library = card::play::Library::open(library_dir.path()).unwrap();
    let candidate = card::play::Candidate { path: set.clone(), name: "Test".into(), code: "TST".into() };
    library.register(&[candidate]).unwrap();
    let format = library.new_collection(&["TST".to_owned()], None).unwrap().folder;
    for name in ["Ann", "Bo"] {
        let stem = library.new_deck(&format, name).unwrap();
        let mut deck = library.deck(&stem).unwrap();
        deck.set_count(card::decks::Part::Main, "TST:alpha", 40);
        deck.basics = card::decks::Basics::from_counts([0, 0, 0, 0, 20]);
        library.save_deck_and_commit(&stem, &deck).unwrap();
    }
    let root = library.root().to_path_buf();
    let view = cx.new(|cx| GameView::constructed(library, cx));
    let game = view.update(cx, |v, cx| {
        v.refresh();
        v.setup.who = [Who::You, Who::You];
        v.start(cx).unwrap();
        assert_eq!(v.card_root_of("~set/TST/alpha"), set, "its set's folder until its version is read");
        v.game.clone().unwrap()
    });
    let commit = game.set_commits.get("TST").cloned().expect("pinned to its set");
    cx.run_until_parked();
    view.update(cx, |v, _| {
        assert_eq!(v.card_root_of("~set/TST/alpha"), set);
        assert_eq!(v.card_root_of("~basic/forest"), root, "an added basic: the game's folder");
        assert_eq!(v.frozen_note(), None);
    });
    write(&set, "card art/Alpha.png", "new alpha");
    view.update(cx, |v, cx| v.open(game, cx).unwrap());
    cx.run_until_parked();
    view.update(cx, |v, _| {
        assert_eq!(v.card_root_of("~set/TST/alpha"), snapshot(&set, &commit));
        assert_eq!(read(v.card_root_of("~set/TST/alpha"), "card art/Alpha.png"), "old alpha");
    });
}

#[gpui_kit::test]
fn a_change_while_the_games_version_is_read_starts_no_second_read(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    new_set(root);
    let view = view(cx, root);
    view.update(cx, |v, cx| {
        v.setup.who = [Who::You, Who::You];
        v.setup.first = Some(0);
        v.start(cx).unwrap();
        let reads = v.frozen.generation;
        let commit = v.game.as_ref().unwrap().commit.clone().unwrap();
        // A move saves the game's file, and the art is painted, while its
        // version is read.
        write(root, "card art/Bear.png", "new bear");
        let file = root.join(format!("games/{}.json", v.game.as_ref().unwrap().id));
        v.files_changed(&[file, root.join("card art/Bear.png")].into(), None, cx);
        assert_eq!(v.frozen.generation, reads, "no second read while one runs");
        assert!(!commit.is_empty());
    });
    cx.run_until_parked();
    view.update(cx, |v, _| {
        let commit = v.game.as_ref().unwrap().commit.clone().unwrap();
        assert_eq!(v.card_root_of("bear"), snapshot(root, &commit));
        assert_eq!(read(v.card_root_of("bear"), "card art/Bear.png"), "old bear");
    });
}
