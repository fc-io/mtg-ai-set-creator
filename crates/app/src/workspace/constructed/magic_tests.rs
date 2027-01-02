//! Cards no set of the format has, found in Magic sets from a made-up
//! Scryfall, in other sets here and on a made-up GitHub, by mouse.
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::Result;
use card::play::Library;
use gpui_kit::test::TestWindowExt as _;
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
    /// A collection of ALP named by hand, and a collection still named after it.
    fn new(cx: &mut TestAppContext) -> World {
        let (dir, library) = library();
        library.new_collection(&["ALP".into()], Some("Mixed")).unwrap();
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

    fn collection_sets(&self, folder: &str) -> Vec<String> {
        self.library.collection(folder).unwrap().format.sets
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
    let before = tree(&world.library.collection_dir("Mixed"));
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
    assert_eq!(world.collection_sets("Mixed"), ["ALP", "ICE"]);
    assert!(notice(&view, cx).contains("2 names are now its cards"), "{}", notice(&view, cx));

    // The open deck draws them at once: no set is missing to it.
    let view = preview(&view, &key, cx);
    let (missing, drawn) = view.read_with(cx, |deck, _| {
        (deck.missing_sets(), deck.slot_card(&card::decks::Slot::Card("ICE:brainstorm".into())).is_some())
    });
    assert_eq!((missing, drawn), (Vec::<String>::new(), true));

    // The set is one of its own, whole, in the sets folder; of the collection
    // only its format.toml and the deck changed.
    let root = world.sets().join("Ice Age");
    assert_eq!(card::project::card_files(&root).len(), 3);
    assert!(root.join("card art/brainstorm.jpg").is_file());
    let after = tree(&world.library.collection_dir("Mixed"));
    let names = |tree: &[(String, String)]| tree.iter().map(|(file, _)| file.clone()).collect::<Vec<_>>();
    assert_eq!(names(&after), names(&before));
    let changed: Vec<&str> =
        after.iter().zip(&before).filter(|(a, b)| a != b).map(|((file, _), _)| file.as_str()).collect();
    assert_eq!(changed, ["decks/Blue.toml", "format.toml"]);
}

#[gpui_kit::test]
fn one_set_serves_every_collection_and_outlives_them(cx: &mut TestAppContext) {
    let world = World::new(cx);
    let key = world.deck("'4 \"Brainstorm\"', '1 \"Dark Ritual\"'");
    let other = world.library.new_collection(&["BET".into()], Some("Other")).unwrap().folder;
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

    // The second collection gets the one that is here: no download.
    view.update_in(cx, |this, window, cx| this.close_magic_sets(window, cx));
    open_deck(&view, &second, cx);
    click(cx, "find-missing");
    // Dominaria Remastered is as good and newer; Ice Age is here already.
    click(cx, "magic-set dmr");
    click(cx, "magic-set ice");
    click(cx, "magic-add");
    settle(cx);
    assert_eq!((downloads(&world), world.collection_sets(&other)), (once, vec!["BET".to_owned(), "ICE".to_owned()]));
    assert_eq!(world.library.deck(&second).unwrap().main, ["3 ICE:brainstorm"]);

    // Taken off one collection, the other renamed and deleted: the set stays.
    view.update_in(cx, |this, window, cx| {
        this.close_magic_sets(window, cx);
        this.set_format_sets(&other, &["BET".to_owned()], window, cx).unwrap();
        this.rename_collection("Mixed", "Renamed", window, cx).unwrap();
        this.delete_collection("Renamed", window, cx).unwrap();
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
        all.into_iter().filter(|step| step.contains("deck") || step.contains("collection")).collect::<Vec<_>>()
    };
    let before = steps(&world);
    click(cx, "magic-add");
    settle(cx);
    view.update_in(cx, |this, window, cx| this.close_magic_sets(window, cx));
    // The collection gets the set with the deck, not before.
    assert_eq!((world.collection_sets("Mixed"), steps(&world)), (vec!["ALP".to_owned()], before));
    assert!(is_open(&view, cx) && !drawn(cx, "import-find Brainstorm"), "it isn't missing any more");
    assert_eq!(rows(&view, cx), Vec::<String>::new());
    click(cx, "import-create");
    assert_eq!(world.library.deck("Mixed/Blue").unwrap().main, ["4 DMR:brainstorm", "2 ALP:bear"]);
    assert_eq!(world.collection_sets("Mixed"), ["ALP", "DMR"]);
    cx.dispatch_action(UndoImport);
    settle(cx);
    assert_eq!((world.collection_sets("Mixed"), keys(&world.library)), (vec!["ALP".to_owned()], Vec::new()));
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
    assert_eq!((world.collection_sets("Mixed"), world.sets().exists()), (vec!["ALP".to_owned()], false));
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
    assert_eq!(world.collection_sets("Mixed"), ["ALP", "DSK2"], "into the collection it was opened from");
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
    assert_eq!(world.collection_sets("Mixed"), ["ALP", "BET", "TAL"]);
    assert!(world.scryfall.asked.lock().unwrap().is_empty());
    preview(&view, "Mixed/Zoo", cx);
}

#[gpui_kit::test]
fn a_collection_says_which_sets_are_magics_and_whoever_opens_it_can_add_them(cx: &mut TestAppContext) {
    let world = World::new(cx);
    let key = world.deck("'4 \"Brainstorm\"', '1 \"Dark Ritual\"'");
    let (view, cx) = window(cx, &world.library);
    open_deck(&view, &key, cx);
    click(cx, "find-missing");
    click(cx, "magic-add");
    settle(cx);
    let collection = world.library.collection("Mixed").unwrap();
    assert_eq!((collection.format.magic_set("ICE"), collection.format.magic_set("ALP")), (Some("ice"), None));
    // Sharing the collection says that set isn't uploaded; sharing one without
    // says nothing.
    let root = world.library.collection_dir("Mixed");
    assert_eq!(view.read_with(cx, |this, _| this.magic_sets_of(&root)), ["Ice Age"]);
    let other = world.library.new_collection(&["BET".into()], Some("Other")).unwrap().folder;
    view.update_in(cx, |this, _, cx| this.library_edited(cx));
    let other = world.library.collection_dir(&other);
    assert_eq!(view.read_with(cx, |this, _| this.magic_sets_of(&other)), Vec::<String>::new());
    // It is still shareable itself: nothing of the set is in it.
    assert!(card::magic_set::check_shareable(&root).is_ok());

    // On another computer the set is missing: its banner adds it, by the
    // code the collection's decks name.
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

/// Opens New Deck Collection's picker by its button.
fn picker(view: &Entity<Workspace>, cx: &mut VisualTestContext) {
    click(cx, "tree-new-collection");
    assert!(drawn(cx, "sets-dialog") && dialog_open(view, cx));
}

#[gpui_kit::test]
fn official_formats_are_offline_reviewable_and_optional(cx: &mut TestAppContext) {
    let world = World::new(cx);
    let (view, cx) = window(cx, &world.library);
    picker(&view, cx);
    click(cx, "your-set BET");
    click(cx, "part-formats");
    click(cx, "format-add modern");
    click(cx, "format-add standard");
    assert!(world.library.collection("Standard").is_err(), "only staged");
    click(cx, "format-list standard");
    click(cx, "format-later");
    click(cx, "magic-add");
    settle(cx);
    assert!(!dialog_open(&view, cx));
    let format = world.library.collection("Standard").unwrap().format;
    let standard = card::play::official::catalog().get("standard").unwrap();
    assert_eq!(format.preset().unwrap().id, "standard");
    assert_eq!(format.sets.len(), standard.sets.len() + 1);
    assert!(format.sets.contains(&"BET".to_string()));
    for code in &standard.sets {
        assert_eq!(format.magic_set(&code.to_uppercase()), Some(code.as_str()));
    }
    assert!(world.scryfall.asked.lock().unwrap().is_empty(), "not one download");
    view.update_in(cx, |this, window, cx| this.ask_format_sets("Standard", window, cx));
    settle(cx);
    click(cx, "format-detach");
    click(cx, "magic-add");
    settle(cx);
    let detached = world.library.collection("Standard").unwrap().format;
    assert!(detached.official.is_none());
    assert_eq!(detached.sets, format.sets);
}

#[gpui_kit::test]
fn an_official_set_never_replaces_a_custom_one_of_the_same_code(cx: &mut TestAppContext) {
    let world = World::new(cx);
    let own = world.dir.path().join("Custom");
    fs::create_dir_all(own.join("card")).unwrap();
    fs::write(own.join("set.toml"), "name = 'Custom'\ncode = 'ZEN'\n").unwrap();
    world.library.know_set(&own, "Custom", "ZEN").unwrap();
    let (view, cx) = window(cx, &world.library);
    picker(&view, cx);
    click(cx, "your-set ZEN");
    click(cx, "part-formats");
    click(cx, "format-add extended");
    click(cx, "format-later");
    click(cx, "magic-add");
    settle(cx);
    let saved = world.library.collection("Extended").unwrap().format;
    assert!(saved.sets.contains(&"ZEN".into()));
    assert_eq!(saved.magic_set("ZEN"), None);
    assert_eq!(saved.magic_set("ZEN2"), Some("zen"));
    assert_eq!(saved.set_name("ZEN2"), Some("Zendikar"));
    assert!(world.scryfall.asked.lock().unwrap().is_empty());
}

#[gpui_kit::test]
fn format_update_rotates_just_its_own_sets_and_keeps_decks(cx: &mut TestAppContext) {
    let world = World::new(cx);
    let key = world.deck("'1 ALP:bolt'");
    let before = world.library.deck(&key).unwrap();
    let mut format = world.library.collection("Mixed").unwrap().format;
    format.sets.push("OLD".into());
    format.expect_magic_set("OLD", "zen", "Zendikar");
    format.official = Some(card::play::official::Applied {
        id: "standard".into(),
        updated: "2011-01-01".into(),
        managed: vec!["zen".into()],
    });
    world.library.save_format("Mixed", &format).unwrap();
    let (view, cx) = window(cx, &world.library);
    view.update_in(cx, |this, window, cx| this.open_format_file("Mixed", window, cx));
    settle(cx);
    click(cx, "format-edit-sets");
    click(cx, "format-add standard");
    click(cx, "format-later");
    click(cx, "magic-add");
    settle(cx);
    let new = world.library.collection("Mixed").unwrap().format;
    assert!(!new.official.as_ref().unwrap().update_available());
    assert!(new.sets.contains(&"ALP".to_owned()));
    assert!(!new.sets.contains(&"OLD".to_owned()));
    assert_eq!(world.library.deck(&key).unwrap(), before);
    assert!(world.scryfall.asked.lock().unwrap().is_empty());
}

#[gpui_kit::test]
fn a_restricted_card_is_marked_even_when_one_copy_is_legal(cx: &mut TestAppContext) {
    let world = World::new(cx);
    fs::write(world.dir.path().join("Alpha/card/lotus.toml"), "name = 'Black Lotus'\ntype_line = 'Artifact'\n")
        .unwrap();
    let mut format = world.library.collection("Mixed").unwrap().format;
    format.official = Some(card::play::official::catalog().get("vintage").unwrap().applied(vec![]));
    world.library.save_format("Mixed", &format).unwrap();
    let key = world.deck("'1 ALP:lotus'");
    let (view, cx) = window(cx, &world.library);
    view.update_in(cx, |this, window, cx| this.open_format_cards("Mixed", window, cx));
    settle(cx);
    assert!(drawn(cx, "format-status Restricted · 1 copy"));
    open_deck(&view, &key, cx);
    let deck = preview(&view, &key, cx);
    assert!(deck.read_with(cx, |d, _| d.facts().unwrap().illegal.is_empty()));
}

#[gpui_kit::test]
fn a_collection_is_made_at_once_of_ones_own_sets_and_magics(cx: &mut TestAppContext) {
    let world = World::new(cx);
    let (view, cx) = window(cx, &world.library);
    picker(&view, cx);
    // One's own sets, with no network.
    click(cx, "your-set BET");
    assert!(world.scryfall.asked.lock().unwrap().is_empty());
    click(cx, "part-magic");
    settle(cx);
    assert!(drawn(cx, "magic-set ice") && !drawn(cx, "magic-set cmd"), "regular sets first");
    click(cx, "group Commander");
    assert!(drawn(cx, "magic-set cmd") && !drawn(cx, "magic-set ice"));
    click(cx, "group Regular");
    click(cx, "magic-set ice");
    click(cx, "magic-set dsk");
    // The chips: one taken off again.
    assert!(drawn(cx, "chip BET") && drawn(cx, "chip ice"));
    click(cx, "chip dsk");
    // Nothing comes yet: the collection is there with both sets at once.
    *world.scryfall.down.lock().unwrap() = Some("Scryfall can't be reached");
    click(cx, "magic-add");
    settle(cx);
    assert!(!dialog_open(&view, cx));
    assert_eq!(world.collection_sets("BET + ICE"), ["BET", "ICE"]);
    let collection = world.library.collection("BET + ICE").unwrap();
    assert_eq!((collection.format.magic_set("ICE"), collection.format.set_name("ICE")), (Some("ice"), Some("Ice Age")));
    // It lists the one that didn't come as not downloaded, to download.
    let yours = view.read_with(cx, |this, _| this.sets_to_pick(Some("BET + ICE")));
    let gone: Vec<&str> = yours.iter().filter(|set| !set.there).map(|set| set.name.as_str()).collect();
    assert_eq!(gone, ["Ice Age"]);
    *world.scryfall.down.lock().unwrap() = None;
    // The format's page has both as chips, and leads to the same picker.
    view.update_in(cx, |this, window, cx| this.open_format_file("BET + ICE", window, cx));
    settle(cx);
    assert!(drawn(cx, "format-chip BET") && drawn(cx, "format-chip ICE") && !drawn(cx, "format-chip ALP"));
    click(cx, "format-edit-sets");
    settle(cx);
    assert!(dialog_open(&view, cx));
    click(cx, "download-set");
    settle(cx);
    assert!(world.sets().join("Ice Age/set.toml").is_file(), "{}", notice(&view, cx));
    let yours = view.read_with(cx, |this, _| this.sets_to_pick(Some("BET + ICE")));
    assert!(yours.iter().all(|set| set.there));
    assert_eq!(world.collection_sets("BET + ICE"), ["BET", "ICE"], "its code is the one it was listed by");
}

#[gpui_kit::test]
fn several_sets_come_one_at_a_time_and_a_cancelled_one_goes_on(cx: &mut TestAppContext) {
    let world = World::new(cx);
    let (view, cx) = window(cx, &world.library);
    let jobs = cx.update(|_, cx| crate::magic_set::jobs::jobs(cx));
    let name = |code: &str, name: &str| (code.to_owned(), code.to_uppercase(), name.to_owned());
    view.update_in(cx, |this, window, cx| {
        this.download_magic_sets(
            vec![name("ice", "Ice Age"), name("dmr", "Dominaria"), name("dsk", "Duskmourn")],
            window,
            cx,
        );
        let status = crate::magic_set::jobs::status(cx).unwrap();
        assert!(status.starts_with("Ice Age: ") && status.ends_with(", 2 more waiting"), "{status}");
    });
    jobs.update(cx, |jobs, cx| jobs.stop("dsk", cx));
    settle(cx);
    let there = |world: &World| {
        let mut names: Vec<String> =
            fs::read_dir(world.sets()).unwrap().map(|dir| dir.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    };
    assert_eq!(there(&world), ["Dominaria Remastered", "Ice Age"], "named as Scryfall does");
    assert_eq!(jobs.read_with(cx, |jobs, _| jobs.status()), None);
    jobs.update(cx, |jobs, cx| jobs.again("dsk", cx));
    settle(cx);
    assert_eq!(there(&world).len(), 3);
    // Their year, on every card, though only the code was known.
    let set = card::project::load_set(&world.sets().join("Ice Age")).unwrap();
    assert_eq!(set.copyright, "™ & © 1995 Wizards of the Coast");
}

#[gpui_kit::test]
fn the_kept_list_shows_at_once_with_its_date_and_offline(cx: &mut TestAppContext) {
    let world = World::new(cx);
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(3 * 24 * 60 * 60);
    *world.scryfall.kept.lock().unwrap() = Some((world.scryfall.list(), old));
    *world.scryfall.down.lock().unwrap() = Some("Scryfall can't be reached");
    let (view, cx) = window(cx, &world.library);
    picker(&view, cx);
    click(cx, "part-magic");
    settle(cx);
    assert!(drawn(cx, "magic-set ice"));
    let said = view.read_with(cx, |this, cx| this.magic_dialog().unwrap().read(cx).age().unwrap());
    let day = crate::magic_set::day(old);
    assert_eq!(said, format!("As of {day}. Scryfall can't be reached"));
    // Online again: Refresh.
    *world.scryfall.down.lock().unwrap() = None;
    click(cx, "magic-refresh");
    settle(cx);
    let said = view.read_with(cx, |this, cx| this.magic_dialog().unwrap().read(cx).age().unwrap());
    assert_eq!(said, format!("As of {}", crate::magic_set::today()));
    // One's own sets are always there, and nothing was made.
    click(cx, "part-yours");
    assert!(drawn(cx, "your-set ALP"));
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert_eq!(world.library.collections().0.list.len(), 1);
}

#[gpui_kit::test]
fn the_pickers_buttons_stay_in_it_in_the_smallest_window(cx: &mut TestAppContext) {
    let world = World::new(cx);
    let (view, cx) = window(cx, &world.library);
    cx.simulate_resize(crate::workspace::drafts::placement::MIN);
    picker(&view, cx);
    click(cx, "part-magic");
    settle(cx);
    // The longest it says: sets to download, on a disk nearly full.
    let dialog = view.read_with(cx, |this, _| this.magic_dialog().unwrap());
    dialog.update_in(cx, |dialog, window, cx| {
        dialog.toggle("ice", window, cx);
        dialog.toggle("dsk", window, cx);
        dialog.set_room(5_000_000);
        cx.notify();
    });
    assert!(drawn(cx, "magic-add"));
    let bounds = |cx: &mut VisualTestContext, name: &'static str| cx.debug_bounds(name).unwrap();
    let (panel, add, list) = (bounds(cx, "sets-dialog"), bounds(cx, "magic-add"), bounds(cx, "magic-set ice"));
    let screen = cx.update(|window, _| window.viewport_size());
    assert!(add.right() < panel.right() && add.bottom() < panel.bottom(), "{add:?} in {panel:?}");
    assert!(panel.right() <= screen.width && panel.bottom() <= screen.height, "{panel:?} in {screen:?}");
    assert!(list.top() > panel.top());
}

#[gpui_kit::test]
fn a_set_on_its_way_offers_no_second_download(cx: &mut TestAppContext) {
    let world = World::new(cx);
    let (view, cx) = window(cx, &world.library);
    let folder = world.library.new_collection(&["ALP".into(), "ICE".into()], Some("Ice")).unwrap().folder;
    world.library.expect_magic_sets(&folder, &[("ICE".into(), "ice".into(), "Ice Age".into())]).unwrap();
    view.update_in(cx, |this, window, cx| {
        this.library_edited(cx);
        this.ask_format_sets(&folder, window, cx);
    });
    assert!(drawn(cx, "download-set"));
    let jobs = cx.update(|_, cx| crate::magic_set::jobs::jobs(cx));
    // Behind another, it waits.
    let set =
        |code: &str| card::magic_set::scryfall::SetInfo { code: code.into(), name: code.into(), ..Default::default() };
    cx.update(|window, cx| {
        jobs.update(cx, |jobs, cx| {
            jobs.add(set("dmr"), "DMR".into(), cx);
            jobs.add(set("ice"), "ICE".into(), cx);
        });
        window.render_frame(cx);
    });
    assert!(cx.debug_bounds("download-set").is_none() && cx.debug_bounds("your-set ICE").is_some());
    let way = |cx: &mut VisualTestContext, code: &str| cx.update(|_, cx| crate::magic_set::jobs::on_its_way(code, cx));
    assert_eq!((way(cx, "dmr"), way(cx, "ice"), way(cx, "dsk")), (Some("downloading"), Some("waiting"), None));
    settle(cx);
}

#[gpui_kit::test]
fn the_overview_shows_its_cards_and_the_status_bar_the_set_while_one_comes(cx: &mut TestAppContext) {
    let world = World::new(cx);
    let (view, cx) = window(cx, &world.library);
    view.update_in(cx, |this, window, cx| this.open_format_cards("Mixed", window, cx));
    settle(cx);
    let ice = card::magic_set::scryfall::SetInfo { code: "ice".into(), name: "Ice Age".into(), ..Default::default() };
    let jobs = cx.update(|_, cx| crate::magic_set::jobs::jobs(cx));
    view.update_in(cx, |this, window, cx| {
        this.download_magic_sets(vec![("dmr".into(), "DMR".into(), "Dominaria".into())], window, cx);
    });
    // Drawn as it stands, before anything of it has come.
    cx.update(|window, cx| {
        jobs.update(cx, |jobs, cx| jobs.add(ice, "ICE".into(), cx));
        window.render_frame(cx);
    });
    for selector in ["format-card ALP:bolt", "format-card ALP:bear", "magic-status"] {
        let bounds = cx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} isn't drawn"));
        assert!(
            bounds.size.width > gpui_kit::px(20.) && bounds.size.height > gpui_kit::px(8.),
            "{selector}: {bounds:?}"
        );
    }
    // One stopped goes on: both places say Resume.
    let word = |cx: &mut VisualTestContext, code: &str| {
        cx.update(|_, cx| crate::magic_set::jobs::download_word(code, cx).to_owned())
    };
    assert_eq!(word(cx, "ice"), "Download");
    jobs.update(cx, |jobs, cx| jobs.stop("ice", cx));
    assert_eq!(word(cx, "ice"), "Resume");
    settle(cx);
    // Whole now, art and all.
    assert_eq!(notice(&view, cx), "Added Dominaria Remastered.");
}

#[gpui_kit::test]
fn importing_sets_show_progress_instead_of_missing_folders(cx: &mut TestAppContext) {
    use crate::magic_set::jobs::{Job, State, jobs};
    let world = World::new(cx);
    let library = &world.library;
    library.new_collection(&["ICE".into(), "CMD".into()], Some("Legacy")).unwrap();
    fs::write(
        library.collection_dir("Legacy").join("format.toml"),
        "sets=['ICE','CMD']\n[magic_sets]\nICE='ice'\nCMD='cmd'\n",
    )
    .unwrap();
    let queue = cx.update(|cx| jobs(cx));
    queue.update(cx, |j, cx| {
        j.list = vec![
            Job::fixture("ice", State::Waiting),
            Job::fixture("cmd", State::Waiting),
            Job::fixture("dsk", State::Running),
        ];
        cx.notify();
    });
    let (view, cx) = window(cx, library);
    view.update_in(cx, |w, window, cx| w.open_format_cards("Legacy", window, cx));
    settle(cx);
    let grid = super::tests::overview(&view, "Legacy", cx);
    grid.read_with(cx, |g, _| assert!(!g.nothing_shown().contains("folders are missing"), "{}", g.nothing_shown()));
    assert!(drawn(cx, "format-import-0-of-2"));
    assert!(drawn(cx, "format-import-bar"));
    queue.update(cx, |j, cx| {
        j.list[0].state = State::AwaitingData("paused".into());
        j.list[1].state = State::Stopped;
        cx.notify();
    });
    settle(cx);
    assert!(drawn(cx, "format-import-paused"));
    assert!(!drawn(cx, "format-import-bar"), "an unrelated running job cannot keep this collection busy");
    queue.update(cx, |j, cx| {
        j.list.clear();
        cx.notify();
    });
    settle(cx);
    assert!(drawn(cx, "format-import-missing"));
    assert!(!drawn(cx, "format-import-bar"));
    assert!(world.scryfall.asked.lock().unwrap().is_empty());
}

#[gpui_kit::test]
fn importing_sets_publish_partial_cards_before_art_or_the_last_set_arrives(cx: &mut TestAppContext) {
    use crate::magic_set::jobs::{Added, Job, State, jobs};
    let world = World::new(cx);
    let library = &world.library;
    let mut format = card::play::Format::of(&["ICE2".into(), "CMD".into()]);
    format.expect_magic_set("ICE2", "ice", "Ice Age");
    format.expect_magic_set("CMD", "cmd", "Commander");
    library.new_collection_with_format(format, Some("Test Format")).unwrap();
    let queue = cx.update(|cx| jobs(cx));
    queue.update(cx, |j, cx| {
        j.list = vec![Job::fixture("ice", State::Running), Job::fixture("cmd", State::Waiting)];
        cx.notify();
    });
    let (view, cx) = window(cx, library);
    view.update_in(cx, |w, window, cx| w.open_format_cards("Test Format", window, cx));
    settle(cx);
    let grid = super::tests::overview(&view, "Test Format", cx);
    assert!(drawn(cx, "format-import-0-of-2"));
    for (i, (code, id, name)) in [("ICE", "ice", "Drift"), ("CMD", "cmd", "Wave")].into_iter().enumerate() {
        let root = world.sets().join(name);
        fs::create_dir_all(root.join("card")).unwrap();
        fs::write(root.join("set.toml"), format!("name='{name}'\ncode='{code}'\n[scryfall]\nset='{id}'\n")).unwrap();
        fs::write(root.join("card/sample.toml"), format!("name='{name}'\ntype_line='Instant'\nmana_cost='{{U}}'\n"))
            .unwrap();
        library.know_set(&root, name, code).unwrap();
        queue.update(cx, |j, cx| {
            j.list[i].state = State::Running;
            j.list[i].root = Some(root.clone());
            cx.emit(Added {
                root,
                name: name.into(),
                code: code.into(),
                scryfall: id.into(),
                update: false,
                notes: vec![],
            });
            cx.notify();
        });
        settle(cx);
        grid.read_with(cx, |g, _| {
            assert_eq!(g.shown_keys().len(), i + 1, "publish each arrival without reopening the overview");
            assert!(g.shown_keys().iter().any(|k| k == "ICE2:sample"), "resolve the collection's own code");
        });
        assert_eq!(drawn(cx, "format-import-1-of-2"), i == 0);
        assert_eq!(drawn(cx, "format-import-bar"), i == 0);
    }
    assert!(!drawn(cx, "format-import-missing"));
    assert!(world.scryfall.asked.lock().unwrap().is_empty());
}
