//! Decks from and to other programs, by mouse and keys in a window.
use std::fs;
use std::path::PathBuf;

use card::decks::Part;
use card::play::Library;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Entity, Modifiers, TestAppContext, VisualTestContext};

use super::tests::{draw, library, open, preview, settle, window};
use super::{CopyDeckList, UndoImport};
use crate::deck_view::tests::all_commits;
use crate::workspace::Workspace;

const LIGHTNING: &str = "\"Lightning Bolt\"";

/// ALP and BET, both with a Bolt, in one collection.
fn two_bolts() -> (tempfile::TempDir, Library) {
    let (dir, library) = library();
    let bolt = "name='Bolt'\nmana_cost='{1}{R}'\ntype_line='Sorcery'";
    fs::write(dir.path().join("Beta/card/bolt.toml"), bolt).unwrap();
    library.new_collection(&["ALP".into(), "BET".into()], Some("Mixed")).unwrap();
    (dir, library)
}

pub(super) fn click(cx: &mut VisualTestContext, selector: &str) {
    draw(cx);
    let name: &'static str = Box::leak(selector.to_owned().into_boxed_str());
    let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("{selector} isn't drawn")).center();
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
}

pub(super) fn paste(view: &Entity<Workspace>, folder: &str, text: &str, cx: &mut VisualTestContext) {
    view.update_in(cx, |this, window, cx| this.ask_paste_deck(folder, window, cx));
    settle(cx);
    let dialog = view.read_with(cx, |this, _| this.import_dialog().expect("the dialog is open"));
    dialog.update_in(cx, |dialog, window, cx| dialog.paste(text, window, cx));
    draw(cx);
}

pub(super) fn is_open(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> bool {
    view.read_with(cx, |this, _| this.import_dialog().is_some())
}

pub(super) fn notice(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> String {
    view.read_with(cx, |this, _| this.notice.clone().unwrap_or_default().to_string())
}

pub(super) fn keys(library: &Library) -> Vec<String> {
    library.all_deck_keys().into_iter().map(|(_, key)| key).collect()
}

pub(super) fn messages(library: &Library) -> Vec<String> {
    all_commits(library).into_iter().map(|commit| commit.entry.message).collect()
}

#[gpui_kit::test]
fn a_pasted_list_waits_for_the_choice_and_makes_one_deck_in_the_folder(cx: &mut TestAppContext) {
    let (_dir, library) = two_bolts();
    let (view, cx) = window(cx, &library);
    paste(&view, "Mixed/Aggro", "// Red\n\n4 Bolt\n2 Baer\n3 Lightning Bolt\n20 Mountain\n\n1 bolt", cx);
    let before = messages(&library).len();
    // Two sets have a Bolt: nothing is made until one is chosen.
    click(cx, "import-create");
    assert!(is_open(&view, cx) && keys(&library).is_empty());
    click(cx, "import-pick Beta");
    click(cx, "import-pick Bear (Alpha)");
    click(cx, "import-create");
    assert!(!is_open(&view, cx));
    let deck = library.deck("Mixed/Aggro/Red").unwrap();
    assert_eq!(deck.main, ["4 BET:bolt", "2 ALP:bear", "3 \"Lightning Bolt\""]);
    assert_eq!((deck.sideboard.as_slice(), deck.basics.mountain), (&["1 BET:bolt".to_owned()][..], 20));
    assert_eq!(messages(&library).len(), before + 1, "one step: {:?}", messages(&library));
    preview(&view, "Mixed/Aggro/Red", cx);

    // The same list again is another deck.
    paste(&view, "Mixed/Aggro", "// Red\n\n4 Owl", cx);
    click(cx, "import-create");
    assert_eq!(library.deck("Mixed/Aggro/Red 2").unwrap().main, ["4 BET:owl"]);
    assert_eq!(library.deck("Mixed/Aggro/Red").unwrap(), deck);
    // Undo Import takes back that one alone, once.
    cx.dispatch_action(UndoImport);
    settle(cx);
    assert_eq!(keys(&library), ["Mixed/Aggro/Red"]);
    cx.dispatch_action(UndoImport);
    settle(cx);
    assert_eq!(keys(&library), ["Mixed/Aggro/Red"]);
    assert_eq!(notice(&view, cx), "There is no import to undo.");
}

#[gpui_kit::test]
fn an_imported_lists_basic_lands_are_the_formats_own_where_a_set_has_them(cx: &mut TestAppContext) {
    let (dir, library) = two_bolts();
    let island = "name='Island'\ntype_line='Basic Land — Island'";
    fs::write(dir.path().join("Beta/card/island.toml"), island).unwrap();
    let (view, cx) = window(cx, &library);
    paste(&view, "Mixed", "// Blue\n\n4 Owl\n20 Island\n3 Swamp", cx);
    click(cx, "import-create");
    let deck = library.deck("Mixed/Blue").unwrap();
    assert_eq!(deck.main, ["4 BET:owl", "20 BET:island"]);
    assert_eq!((deck.basics.swamp, deck.basics.total()), (3, 3));
}

#[gpui_kit::test]
fn escape_closes_the_dialog_and_writes_nothing(cx: &mut TestAppContext) {
    let (_dir, library) = two_bolts();
    let (view, cx) = window(cx, &library);
    let before = messages(&library);
    paste(&view, "Mixed", "// Red\n\n4 Owl", cx);
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(!is_open(&view, cx));
    assert_eq!((keys(&library), messages(&library)), (Vec::<String>::new(), before));
}

#[gpui_kit::test]
fn a_file_is_imported_where_it_is_dropped_and_a_bad_one_says_why(cx: &mut TestAppContext) {
    let (dir, library) = two_bolts();
    library.new_deck_in("Mixed", "Aggro", "Old").unwrap();
    let (view, cx) = window(cx, &library);
    let file = dir.path().join("Birds.cod");
    let cod = r#"<?xml version="1.0"?><cockatrice_deck version="1"><deckname></deckname><comments>Fly.</comments>
        <zone name="main"><card number="4" name="Owl"/></zone><zone name="attic"/></cockatrice_deck>"#;
    fs::write(&file, cod).unwrap();
    let decks = library.collection_dir("Mixed").join("decks");
    let drop = |view: &Entity<Workspace>, row: PathBuf, files: Vec<PathBuf>, cx: &mut VisualTestContext| {
        view.update_in(cx, |this, window, cx| this.drop_files_on_row(&row, &files, window, cx));
        settle(cx);
    };
    // On a deck: into its folder. The file's name is the deck's.
    drop(&view, decks.join("Aggro/Old.toml"), vec![file.clone()], cx);
    click(cx, "import-create");
    let says = view.read_with(cx, |this, cx| this.import_dialog().map(|dialog| dialog.read(cx).says()));
    assert_eq!(says, None, "{:?}", keys(&library));
    let deck = library.deck("Mixed/Aggro/Birds").unwrap();
    assert_eq!((deck.main.as_slice(), deck.notes.as_str()), (&["4 BET:owl".to_owned()][..], "Fly."));
    assert!(notice(&view, cx).contains("zone \"attic\""), "{}", notice(&view, cx));
    drop(&view, decks.clone(), vec![file.clone()], cx);
    click(cx, "import-create");
    assert!(library.deck("Mixed/Birds").is_ok());

    fs::write(&file, "<cockatrice_deck><zone").unwrap();
    drop(&view, decks.clone(), vec![file], cx);
    assert!(!is_open(&view, cx));
    assert!(notice(&view, cx).contains("Can't import Birds.cod"), "{}", notice(&view, cx));
    drop(&view, decks, vec![dir.path().join("art.png")], cx);
    assert!(notice(&view, cx).contains("Only deck lists"), "{}", notice(&view, cx));
}

#[gpui_kit::test]
fn match_now_puts_a_card_the_collection_has_by_now_in_place_of_its_name(cx: &mut TestAppContext) {
    let (dir, library) = two_bolts();
    let deck = card::decks::DeckFile::parse("name = \"Red\"\nmain = ['3 \"Lightning Bolt\"', '2 \"Bolt\"']").unwrap();
    let (key, _) = library.new_deck_from("Mixed", "Red", &deck).unwrap();
    {
        let (view, cx) = window(cx, &library);
        view.update_in(cx, |this, window, cx| this.open_deck(&key, window, cx));
        settle(cx);
        draw(cx);
        let deck = preview(&view, &key, cx);
        // Nothing for a card no set has; two Bolts to choose between.
        assert_eq!(deck.read_with(cx, |deck, _| deck.match_offers().len()), 1);
        assert!(cx.debug_bounds("match-now Lightning Bolt 0").is_none());
        click(cx, "match-now Bolt 1");
        settle(cx);
        deck.update(cx, |deck, cx| deck.save_now(cx));
        assert_eq!(library.deck(&key).unwrap().main, ["2 BET:bolt", "3 \"Lightning Bolt\""]);
    }
    let file = dir.path().join("Alpha/card/lightning.toml");
    fs::write(file, "name='Lightning Bolt'\nmana_cost='{R}'\ntype_line='Instant'").unwrap();
    let (view, cx) = open(cx, &library);
    view.update_in(cx, |this, window, cx| this.open_deck(&key, window, cx));
    settle(cx);
    assert_eq!(library.deck(&key).unwrap().count_of(Part::Main, LIGHTNING), 3, "never replaced silently");
    click(cx, "match-now Lightning Bolt 0");
    preview(&view, &key, cx).update(cx, |deck, cx| deck.save_now(cx));
    assert_eq!(library.deck(&key).unwrap().count_of(Part::Main, "ALP:lightning"), 3);
}

#[gpui_kit::test]
fn a_deck_is_copied_as_a_list_that_pastes_back_as_it_was(cx: &mut TestAppContext) {
    let (_dir, library) = two_bolts();
    let text = "name = \"Red\"\nmain = ['4 ALP:bear', '3 \"Lightning Bolt\"']\nsideboard = ['2 BET:owl']\ninterest = ['1 ALP:bolt']\n[basics]\nmountain = 9";
    let deck = card::decks::DeckFile::parse(text).unwrap();
    let (key, _) = library.new_deck_from("Mixed", "Red", &deck).unwrap();
    let (view, cx) = window(cx, &library);
    view.update_in(cx, |this, window, cx| this.open_deck(&key, window, cx));
    settle(cx);
    cx.dispatch_action(CopyDeckList);
    settle(cx);
    assert!(notice(&view, cx).contains("cards of interest"), "{}", notice(&view, cx));
    let list = cx.read_from_clipboard().and_then(|item| item.text()).unwrap();
    assert_eq!(list, "Deck\n4 Bear (ALP) 2\n3 Lightning Bolt\n9 Mountain\n\nSideboard\n2 Owl\n");
    paste(&view, "Mixed", &list, cx);
    click(cx, "import-create");
    let back = library.deck("Mixed/Imported Deck").unwrap();
    assert_eq!((back.main, back.sideboard, back.basics), (deck.main, deck.sideboard, deck.basics));
}

#[gpui_kit::test]
fn copying_a_deck_says_which_cards_cockatrice_may_not_find(cx: &mut TestAppContext) {
    let (dir, library) = two_bolts();
    // One it finds by its letters, and one with no letter it compares.
    for (file, name) in [("andor", "And/Or"), ("water", "火/水")] {
        let card = format!("name='{name}'\nmana_cost='{{R}}'\ntype_line='Instant'");
        fs::write(dir.path().join(format!("Alpha/card/{file}.toml")), card).unwrap();
    }
    let deck = card::decks::DeckFile::parse("name = \"Red\"\nmain = ['4 ALP:andor', '1 ALP:water']").unwrap();
    let (key, _) = library.new_deck_from("Mixed", "Red", &deck).unwrap();
    let (view, cx) = window(cx, &library);
    view.update_in(cx, |this, window, cx| this.open_deck(&key, window, cx));
    settle(cx);
    cx.dispatch_action(CopyDeckList);
    settle(cx);
    let list = cx.read_from_clipboard().and_then(|item| item.text()).unwrap();
    assert!(list.starts_with("Deck\n4 And Or") && list.contains("\n1 火 水"), "{list}");
    let said = notice(&view, cx).to_string();
    assert!(said.contains("may not find these cards in a pasted list: 火/水. Export to Cockatrice (.cod)"), "{said}");
    paste(&view, "Mixed", &list, cx);
    click(cx, "import-create");
    assert_eq!(library.deck("Mixed/Imported Deck").unwrap().main, deck.main);
}

#[gpui_kit::test]
fn a_cod_names_printings_by_id_and_says_which_sets_to_export(cx: &mut TestAppContext) {
    let (dir, library) = two_bolts();
    for set in ["Alpha", "Beta"] {
        card::history::History::open(&dir.path().join(set)).unwrap().commit("Begin").unwrap();
    }
    card::cockatrice::export(&dir.path().join("Beta"), None).unwrap();
    let text = "name = \"Red\"\nmain = ['4 ALP:bolt', '2 BET:bolt']\n[basics]\nmountain = 9";
    let deck = card::decks::DeckFile::parse(text).unwrap();
    let (key, _) = library.new_deck_from("Mixed", "Red", &deck).unwrap();
    let (view, cx) = window(cx, &library);
    view.update_in(cx, |this, window, cx| this.open_deck(&key, window, cx));
    settle(cx);
    let file = dir.path().join("Red.cod");
    let export = |cx: &mut VisualTestContext| {
        draw(cx);
        cx.update(|window, cx| window.click("Export to Cockatrice (.cod)…", cx));
        settle(cx);
        cx.simulate_new_path_selection(|_| Some(file.clone()));
        settle(cx);
        (fs::read_to_string(&file).unwrap(), notice(&view, cx).to_string())
    };
    let (cod, said) = export(cx);
    assert!(said.contains("export Alpha to Cockatrice too"), "only the one not exported: {said}");
    assert_eq!(cod.matches(" uuid=\"").count(), 2, "{cod}");
    // The IDs are those of the sets' own exports.
    for (set, code) in [("Alpha", "ALP"), ("Beta", "BET")] {
        let (xml, _) = card::cockatrice::export(&dir.path().join(set), None).unwrap();
        let xml = fs::read_to_string(xml).unwrap();
        let line = cod.lines().find(|line| line.contains(code)).unwrap();
        let uuid = line.split_once(" uuid=\"").and_then(|(_, rest)| rest.split_once('"')).unwrap().0;
        assert!(xml.contains(&format!("uuid=\"{uuid}\">{code}</set>")), "{uuid}: {xml}");
    }
    let (again, said) = export(cx);
    assert_eq!(again, cod);
    assert!(!said.contains("right printings"), "{said}");
}
