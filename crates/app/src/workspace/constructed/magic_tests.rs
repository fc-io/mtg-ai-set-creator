//! Cards no set of the format has, found in Magic sets from a made-up
//! Scryfall, in other sets here and on a made-up GitHub, by mouse.
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::Result;
use card::play::Library;
use gpui_kit::{App, Entity, TestAppContext, VisualTestContext};

use super::import_tests::{click, is_open, keys, messages, notice, paste};
use super::tests::{draw, library, preview, settle, window};
use super::{AddMagicSet, UndoImport};
use crate::deck_import::{Shared, SharedSet, set_shared};
use crate::magic_set::jobs::set_source;
use crate::magic_set::tests::Fake;
use crate::workspace::Workspace;

/// Brainstorm in many sets, a card in one, two that share one.
fn scryfall() -> Fake {
    Fake::new(&[
        ("cmd", "Commander Decks", "commander", "2026-02-01", &["Brainstorm"]),
        ("pro", "Promos", "promo", "2026-01-01", &["Brainstorm"]),
        ("dsk", "Duskmourn", "expansion", "2024-09-27", &["Opt"]),
        ("dmr", "Dominaria Remastered", "masters", "2023-01-13", &["Brainstorm", "Counterspell"]),
        ("ice", "Ice Age", "expansion", "1995-06-03", &["Brainstorm", "Dark Ritual", "Giant Growth"]),
    ])
}

struct World {
    dir: tempfile::TempDir,
    library: Library,
    scryfall: Arc<Fake>,
}

impl World {
    /// A format of ALP named by hand, and a format still named after it.
    fn new(cx: &mut TestAppContext) -> World {
        let (dir, library) = library();
        library.new_format(&["ALP".into()], Some("Mixed")).unwrap();
        let scryfall = Arc::new(scryfall());
        let (source, sets) = (scryfall.clone(), dir.path().join("sets"));
        cx.update(|cx: &mut App| set_source(source, sets, cx));
        World { dir, library, scryfall }
    }

    fn sets(&self) -> PathBuf {
        self.dir.path().join("sets")
    }

    fn deck(&self, main: &str) -> String {
        let deck = card::decks::DeckFile::parse(&format!("name = 'Blue'\nmain = [{main}]")).unwrap();
        self.library.new_deck_from("Mixed", "Blue", &deck).unwrap().0
    }

    fn format_sets(&self, folder: &str) -> Vec<String> {
        self.library.format(folder).unwrap().sets
    }
}

/// Every file of a folder but its histories, with its text.
fn tree(dir: &Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name().into_string().unwrap();
        if name == ".mtg" || name == ".git" {
            continue;
        }
        match entry.path().is_dir() {
            true => out.extend(tree(&entry.path()).into_iter().map(|(file, text)| (format!("{name}/{file}"), text))),
            false => out.push((name, String::from_utf8_lossy(&fs::read(entry.path()).unwrap()).into_owned())),
        }
    }
    out.sort();
    out
}

fn dialog_open(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> bool {
    view.read_with(cx, |this, _| this.magic_dialog().is_some())
}

fn drawn(cx: &mut VisualTestContext, selector: &str) -> bool {
    draw(cx);
    cx.debug_bounds(Box::leak(selector.to_owned().into_boxed_str())).is_some()
}

fn open_deck(view: &Entity<Workspace>, key: &str, cx: &mut VisualTestContext) {
    view.update_in(cx, |this, window, cx| this.open_deck(key, window, cx));
    settle(cx);
    draw(cx);
}

#[gpui_kit::test]
fn a_decks_missing_cards_are_found_ranked_and_linked_when_their_set_comes(cx: &mut TestAppContext) {
    let world = World::new(cx);
    let key = world.deck("'4 \"Brainstorm\"', '2 \"Dark Ritual\"', '1 \"Nope\"', '4 ALP:bear'");
    let (view, cx) = window(cx, &world.library);
    open_deck(&view, &key, cx);
    assert!(world.scryfall.asked.lock().unwrap().is_empty(), "nothing is asked before the click");
    let before = tree(&world.library.format_dir("Mixed"));
    click(cx, "find-missing");
    assert!(dialog_open(&view, cx));
    // One set has both: ticked. The odd kinds are tucked away.
    assert!(drawn(cx, "magic-set ice") && drawn(cx, "magic-set dmr"));
    assert!(!drawn(cx, "magic-set cmd") && !drawn(cx, "magic-set dsk"));
    click(cx, "magic-more");
    assert!(drawn(cx, "magic-set cmd") && drawn(cx, "magic-set pro"));
    click(cx, "magic-add");
    settle(cx);
    let deck = world.library.deck(&key).unwrap();
    assert_eq!(deck.count_of(card::decks::Part::Main, "ICE:brainstorm"), 4, "{:?}", deck.main);
    assert_eq!(deck.count_of(card::decks::Part::Main, "ICE:dark_ritual"), 2);
    assert_eq!(deck.name_only(), ["\"Nope\""]);
    assert_eq!(world.format_sets("Mixed"), ["ALP", "ICE"]);
    assert!(notice(&view, cx).contains("2 names are now its cards"), "{}", notice(&view, cx));

    // The open deck draws them at once: no set is missing to it.
    let view = preview(&view, &key, cx);
    let (missing, drawn) = view.read_with(cx, |deck, _| {
        (deck.missing_sets(), deck.slot_card(&card::decks::Slot::Card("ICE:brainstorm".into())).is_some())
    });
    assert_eq!((missing, drawn), (Vec::<String>::new(), true));

    // The set is one of its own, whole, in the sets folder; of the format
    // only its format.toml and the deck changed.
    let root = world.sets().join("Ice Age");
    assert_eq!(card::project::card_files(&root).len(), 3);
    assert!(root.join("card art/brainstorm.jpg").is_file());
    let after = tree(&world.library.format_dir("Mixed"));
    let names = |tree: &[(String, String)]| tree.iter().map(|(file, _)| file.clone()).collect::<Vec<_>>();
    assert_eq!(names(&after), names(&before));
    let changed: Vec<&str> =
        after.iter().zip(&before).filter(|(a, b)| a != b).map(|((file, _), _)| file.as_str()).collect();
    assert_eq!(changed, ["decks/Blue.toml", "format.toml"]);
}

#[gpui_kit::test]
fn one_set_serves_every_format_and_outlives_them(cx: &mut TestAppContext) {
    let world = World::new(cx);
    let key = world.deck("'4 \"Brainstorm\"', '1 \"Dark Ritual\"'");
    let other = world.library.new_format(&["BET".into()], Some("Other")).unwrap().folder;
    let deck = card::decks::DeckFile::parse("name = 'Second'\nmain = ['3 \"Brainstorm\"']").unwrap();
    let (second, _) = world.library.new_deck_from(&other, "Second", &deck).unwrap();
    let (view, cx) = window(cx, &world.library);
    open_deck(&view, &key, cx);
    click(cx, "find-missing");
    click(cx, "magic-add");
    settle(cx);
    let set = tree(&world.sets());
    let downloads = |world: &World| world.scryfall.searches().iter().filter(|url| url.contains("q=e%3A")).count();
    let once = downloads(&world);

    // The second format gets the one that is here: no download.
    view.update_in(cx, |this, window, cx| this.close_magic_sets(window, cx));
    open_deck(&view, &second, cx);
    click(cx, "find-missing");
    // Dominaria Remastered is as good and newer; Ice Age is here already.
    click(cx, "magic-set dmr");
    click(cx, "magic-set ice");
    click(cx, "magic-add");
    settle(cx);
    assert_eq!((downloads(&world), world.format_sets(&other)), (once, vec!["BET".to_owned(), "ICE".to_owned()]));
    assert_eq!(world.library.deck(&second).unwrap().main, ["3 ICE:brainstorm"]);

    // Taken off one format, the other renamed and deleted: the set stays.
    view.update_in(cx, |this, window, cx| {
        this.close_magic_sets(window, cx);
        this.set_format_sets(&other, &["BET".to_owned()], window, cx).unwrap();
        this.rename_format("Mixed", "Renamed", window, cx).unwrap();
        this.delete_format("Renamed", window, cx).unwrap();
    });
    settle(cx);
    assert_eq!(tree(&world.sets()), set);
    let (sets, _) = world.library.sets();
    assert!(!sets.get("ICE").unwrap().is_missing());
    // Gone from the computer, the deck keeps its cards.
    fs::remove_dir_all(world.sets().join("Ice Age")).unwrap();
    assert_eq!(world.library.deck(&second).unwrap().main, ["3 ICE:brainstorm"]);
}

#[gpui_kit::test]
fn an_import_finds_its_missing_cards_and_undo_takes_the_set_off_again(cx: &mut TestAppContext) {
    let world = World::new(cx);
    let (view, cx) = window(cx, &world.library);
    // Duskmourn is a real set without a Brainstorm.
    paste(&view, "Mixed", "// Blue\n\n4 Brainstorm (DSK) 12\n2 Bear", cx);
    assert!(world.scryfall.asked.lock().unwrap().is_empty());
    click(cx, "import-find Brainstorm");
    let said = view.read_with(cx, |this, cx| this.magic_dialog().unwrap().read(cx).said_of_cards());
    assert_eq!(said, ["Duskmourn has no Brainstorm; other sets do."]);
    // The row in the import says it too, while the card is missing.
    let rows = |view: &Entity<Workspace>, cx: &mut VisualTestContext| {
        view.read_with(cx, |this, cx| this.import_dialog().unwrap().read(cx).rows_say())
    };
    assert_eq!(rows(&view, cx), said);
    let steps = |world: &World| {
        let all = messages(&world.library);
        all.into_iter().filter(|step| step.contains("deck") || step.contains("format")).collect::<Vec<_>>()
    };
    let before = steps(&world);
    click(cx, "magic-add");
    settle(cx);
    view.update_in(cx, |this, window, cx| this.close_magic_sets(window, cx));
    // The format gets the set with the deck, not before.
    assert_eq!((world.format_sets("Mixed"), steps(&world)), (vec!["ALP".to_owned()], before));
    assert!(is_open(&view, cx) && !drawn(cx, "import-find Brainstorm"), "it isn't missing any more");
    assert_eq!(rows(&view, cx), Vec::<String>::new());
    click(cx, "import-create");
    assert_eq!(world.library.deck("Mixed/Blue").unwrap().main, ["4 DMR:brainstorm", "2 ALP:bear"]);
    assert_eq!(world.format_sets("Mixed"), ["ALP", "DMR"]);
    cx.dispatch_action(UndoImport);
    settle(cx);
    assert_eq!((world.format_sets("Mixed"), keys(&world.library)), (vec!["ALP".to_owned()], Vec::new()));
    assert!(world.sets().join("Dominaria Remastered").is_dir(), "the set stays");
}

#[gpui_kit::test]
fn declined_or_offline_the_card_stays_a_name(cx: &mut TestAppContext) {
    let world = World::new(cx);
    let key = world.deck("'4 \"Brainstorm\"'");
    let (view, cx) = window(cx, &world.library);
    open_deck(&view, &key, cx);
    *world.scryfall.down.lock().unwrap() = Some("Scryfall can't be reached");
    click(cx, "find-missing");
    let error = view.read_with(cx, |this, cx| this.magic_dialog().unwrap().read(cx).error().map(str::to_owned));
    assert_eq!(error.as_deref(), Some("Scryfall can't be reached"));
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(!dialog_open(&view, cx));
    assert_eq!(world.library.deck(&key).unwrap().main, ["4 \"Brainstorm\""]);
    assert_eq!((world.format_sets("Mixed"), world.sets().exists()), (vec!["ALP".to_owned()], false));
}

#[gpui_kit::test]
fn a_set_of_ones_own_with_the_code_is_kept_apart(cx: &mut TestAppContext) {
    let world = World::new(cx);
    let mine = world.dir.path().join("Mine");
    fs::create_dir_all(mine.join("card")).unwrap();
    fs::write(mine.join("set.toml"), "name = 'Mine'\ncode = 'DSK'").unwrap();
    world.library.know_set(&mine, "Mine", "DSK").unwrap();
    let before = tree(&mine);
    let (view, cx) = window(cx, &world.library);
    cx.dispatch_action(AddMagicSet);
    settle(cx);
    assert!(drawn(cx, "magic-set dsk") && drawn(cx, "magic-set ice"), "every set is listed");
    click(cx, "magic-set dsk");
    click(cx, "magic-add");
    settle(cx);
    let added = card::project::load_set(&world.sets().join("Duskmourn")).unwrap();
    assert_eq!((added.code.as_str(), tree(&mine)), ("DSK2", before));
    assert_eq!(world.format_sets("Mixed"), ["ALP", "DSK2"], "into the format it was opened from");
    let _ = view;
}

#[gpui_kit::test]
fn a_card_in_another_set_here_or_on_github_is_offered_with_it(cx: &mut TestAppContext) {
    /// GitHub with one set, which it copies from `from`.
    struct One(PathBuf);
    impl Shared for One {
        fn list(&self) -> Result<Vec<SharedSet>> {
            let set = |name: &str, code: &str| SharedSet {
                owner: "anna".into(),
                name: name.into(),
                set_name: "Tales".into(),
                code: code.into(),
            };
            Ok(vec![set("tales", "TAL"), set("else", "ELS")])
        }

        fn fetch(&self, set: &SharedSet, _: &Path) -> Result<PathBuf> {
            assert_eq!(set.name, "tales");
            Ok(self.0.clone())
        }
    }
    let world = World::new(cx);
    let tales = world.dir.path().join("Tales");
    fs::create_dir_all(tales.join("card")).unwrap();
    fs::write(tales.join("set.toml"), "name = 'Tales'\ncode = 'TAL'").unwrap();
    fs::write(tales.join("card/fox.toml"), "name = 'Fox'").unwrap();
    let github = Arc::new(One(tales));
    cx.update(|cx| set_shared(github, cx));
    let (view, cx) = window(cx, &world.library);
    paste(&view, "Mixed", "// Zoo\n\n4 Owl\n2 Fox (TAL) 3", cx);
    // Beta, on this computer, has the Owl.
    click(cx, "import-add-set BET");
    assert!(!drawn(cx, "import-github"), "GitHub isn't asked by itself");
    click(cx, "import-look-github");
    click(cx, "import-github");
    settle(cx);
    click(cx, "import-create");
    let deck = world.library.deck("Mixed/Zoo").unwrap();
    assert_eq!(deck.main, ["4 BET:owl", "2 TAL:fox"], "{}", notice(&view, cx));
    assert_eq!(world.format_sets("Mixed"), ["ALP", "BET", "TAL"]);
    assert!(world.scryfall.asked.lock().unwrap().is_empty());
    preview(&view, "Mixed/Zoo", cx);
}

#[gpui_kit::test]
fn a_format_says_which_sets_are_magics_and_whoever_opens_it_can_add_them(cx: &mut TestAppContext) {
    let world = World::new(cx);
    let key = world.deck("'4 \"Brainstorm\"', '1 \"Dark Ritual\"'");
    let (view, cx) = window(cx, &world.library);
    open_deck(&view, &key, cx);
    click(cx, "find-missing");
    click(cx, "magic-add");
    settle(cx);
    let format = world.library.format("Mixed").unwrap();
    assert_eq!((format.magic_set("ICE"), format.magic_set("ALP")), (Some("ice"), None));
    // Sharing the format says that set isn't uploaded; sharing one without
    // says nothing.
    let root = world.library.format_dir("Mixed");
    assert_eq!(view.read_with(cx, |this, _| this.magic_sets_of(&root)), ["Ice Age"]);
    let other = world.library.new_format(&["BET".into()], Some("Other")).unwrap().folder;
    view.update_in(cx, |this, _, cx| this.library_edited(cx));
    let other = world.library.format_dir(&other);
    assert_eq!(view.read_with(cx, |this, _| this.magic_sets_of(&other)), Vec::<String>::new());
    // It is still shareable itself: nothing of the set is in it.
    assert!(card::magic_set::check_shareable(&root).is_ok());

    // On another computer the set is missing: its banner adds it, by the
    // code the format's decks name.
    fs::remove_dir_all(world.sets().join("Ice Age")).unwrap();
    view.update_in(cx, |this, window, cx| {
        this.close_magic_sets(window, cx);
        this.library_edited(cx);
    });
    let deck = preview(&view, &key, cx);
    deck.update(cx, |deck, cx| deck.load_pool(cx));
    settle(cx);
    click(cx, "add-magic-set");
    click(cx, "magic-add");
    settle(cx);
    assert!(world.sets().join("Ice Age/set.toml").is_file(), "{}", notice(&view, cx));
    assert_eq!(world.library.deck(&key).unwrap().main, ["4 ICE:brainstorm", "1 ICE:dark_ritual"]);
}
