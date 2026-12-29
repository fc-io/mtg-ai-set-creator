//! A collection's Collection overview: a row per deck with what is counted
//! of it, in every folder, the unreadable ones too, opening a deck from it,
//! following edits; that the deck's sidebar has no Facts; and the page it is
//! also opened from, `collection.toml`'s.
use std::fs;
use std::time::Duration;

use card::decks::Part;
use gpui_kit::{Entity, TestAppContext, VisualTestContext};

use super::super::{TabItem, Workspace};
use super::tests::{active, at, click, library, open, preview, rows, settle, window};
use crate::card_tab::CardView;
use crate::constructed_view::DecksOverview;

fn decks(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> Entity<DecksOverview> {
    view.read_with(cx, |this, _| {
        let shown = this.all_items().find_map(|item| match item {
            TabItem::Decks(view) => Some(view.clone()),
            _ => None,
        });
        shown.expect("the overview is open")
    })
}

/// Each row: its key, its folder and `main sideboard lands creatures`, or
/// "unreadable".
fn table(overview: &Entity<DecksOverview>, cx: &mut VisualTestContext) -> Vec<(String, String, String)> {
    overview.read_with(cx, |overview, _| {
        let rows = overview.shown().into_iter().map(|row| {
            let counts = match &row.facts {
                Ok(f) => format!("{} {} {} {}", f.main, f.sideboard, f.lands, f.creatures),
                Err(_) => "unreadable".to_owned(),
            };
            (row.key, row.folder, counts)
        });
        rows.collect()
    })
}

fn row(key: &str, folder: &str, counts: &str) -> (String, String, String) {
    (key.into(), folder.into(), counts.into())
}

#[gpui_kit::test]
fn the_overview_has_every_deck_and_follows_their_edits(cx: &mut TestAppContext) {
    let (_dir, library) = library();
    library.new_collection(&["ALP".into()], None).unwrap();
    library.new_deck("ALP", "Burn").unwrap();
    let mut deck = library.deck("ALP/Burn").unwrap();
    deck.basics.mountain = 40;
    deck.main = vec!["18 ALP:bolt".into(), "4 ALP:bear".into()];
    deck.sideboard = vec!["2 ALP:bear".into()];
    library.save_deck("ALP/Burn", &deck).unwrap();
    library.new_deck_in("ALP", "Old/Tried", "Bears").unwrap();
    let decks_dir = library.collection_dir("ALP").join("decks");
    fs::write(decks_dir.join("Broken.toml"), "name = [").unwrap();
    let (view, cx) = window(cx, &library);
    // From its row in the tree.
    let at_row = rows(&view, cx).iter().position(|row| row == "ALP/.mtg/decks-overview").unwrap();
    assert_eq!(at_row, 2, "under the Cards overview");
    cx.simulate_keystrokes("secondary-shift-o");
    settle(cx);
    assert_eq!(active(&view, cx), "ALP/.mtg/decks-overview");
    let overview = decks(&view, cx);
    assert_eq!(
        table(&overview, cx),
        [
            row("ALP/Old/Tried/Bears", "Old/Tried", "0 0 0 0"),
            row("ALP/Broken", "", "unreadable"),
            row("ALP/Burn", "", "62 2 40 4"),
        ]
    );
    overview.read_with(cx, |overview, _| {
        assert_eq!(overview.summary(), "3 decks · 1 under 60 cards · 1 can't be read");
        let shown = overview.shown();
        let burn = shown[2].facts.as_ref().unwrap();
        assert_eq!((burn.curve, burn.colors), ([0, 18, 4, 0, 0, 0, 0], [0, 0, 0, 18, 4, 0]));
        assert_eq!(shown[2].checks(), ["2 to check"], "18 Bolts, 6 Bears");
        assert_eq!(shown[0].checks(), ["60 cards short"]);
        assert!(!shown[1].facts.as_ref().unwrap_err().is_empty(), "why it doesn't read");
    });
    // As drawn; a heading sorts, again turns it, again puts it back.
    at(cx, "overview-deck ALP/Broken".to_owned());
    let first = |cx: &mut VisualTestContext| table(&overview, cx)[0].0.clone();
    click(cx, "decks-heading Main deck".to_owned());
    assert_eq!(first(cx), "ALP/Burn");
    let (burn, bears) = (at(cx, "overview-deck ALP/Burn".into()), at(cx, "overview-deck ALP/Old/Tried/Bears".into()));
    assert!(burn.y < bears.y);
    click(cx, "decks-heading Main deck".to_owned());
    assert_eq!(first(cx), "ALP/Old/Tried/Bears");
    click(cx, "decks-heading Main deck".to_owned());
    click(cx, "decks-heading Deck".to_owned());
    assert_eq!(first(cx), "ALP/Old/Tried/Bears", "by name: Bears, Broken, Burn");
    // A click opens the deck; an edit there shows here.
    click(cx, "overview-deck ALP/Old/Tried/Bears".to_owned());
    settle(cx);
    assert_eq!(active(&view, cx), "ALP/decks/Old/Tried/Bears.toml");
    // Whose sidebar has its checks and commands, and no Facts.
    at(cx, "deck-side Deck".to_owned());
    at(cx, "deck-side Checks".to_owned());
    assert!(cx.debug_bounds("deck-side Facts").is_none());
    let bears = preview(&view, "ALP/Old/Tried/Bears", cx);
    bears.update(cx, |deck, cx| deck.add_card("ALP:bear", Part::Main, cx).unwrap());
    cx.executor().advance_clock(Duration::from_secs(1));
    settle(cx);
    assert!(table(&overview, cx).contains(&row("ALP/Old/Tried/Bears", "Old/Tried", "1 0 0 1")));
    // So does one made elsewhere, which the watcher tells of.
    fs::write(decks_dir.join("Broken.toml"), "name = 'Mended'\nmain = ['3 ALP:bolt']\n").unwrap();
    let changed = [decks_dir.join("Broken.toml")].into_iter().collect();
    view.update_in(cx, |this, window, cx| this.library_changed(&changed, window, cx));
    settle(cx);
    assert!(table(&overview, cx).contains(&row("ALP/Broken", "", "3 0 0 0")));
    // And a new deck.
    view.update_in(cx, |this, window, cx| this.new_deck("ALP", "Fresh", window, cx).unwrap());
    settle(cx);
    assert_eq!(table(&overview, cx).len(), 4);
}

#[gpui_kit::test]
fn an_empty_collections_overview_says_so_and_comes_back_with_the_session(cx: &mut TestAppContext) {
    let (_dir, library) = library();
    library.new_collection(&["ALP".into()], None).unwrap();
    let (view, vcx) = window(cx, &library);
    // From the collection's page.
    click(vcx, "library-row ALP/collection.toml".to_owned());
    settle(vcx);
    click(vcx, "collection-page-overview".to_owned());
    settle(vcx);
    assert_eq!(active(&view, vcx), "ALP/.mtg/decks-overview");
    let overview = decks(&view, vcx);
    assert_eq!(overview.read_with(vcx, |overview, _| overview.summary()), "0 decks");
    assert!(table(&overview, vcx).is_empty());
    // It follows the collection's name, and its folder.
    view.update_in(vcx, |this, window, cx| this.rename_collection("ALP", "Reds", window, cx).unwrap());
    settle(vcx);
    assert_eq!(active(&view, vcx), "Reds/.mtg/decks-overview");
    assert_eq!(overview.read_with(vcx, |overview, _| overview.collection_name().to_owned()), "Reds");
    view.update(vcx, |this, cx| this.save_session(cx));
    vcx.run_until_parked();
    let (again, vcx) = open(cx, &library);
    assert_eq!(active(&again, vcx), "Reds/.mtg/decks-overview");
    // Its tab goes with the collection.
    again.update_in(vcx, |this, window, cx| this.delete_collection("Reds", window, cx).unwrap());
    settle(vcx);
    assert!(again.read_with(vcx, |this, _| this.all_items().next().is_none()));
}

#[gpui_kit::test]
fn a_collection_file_is_a_page_whose_name_renames_the_folder(cx: &mut TestAppContext) {
    let (_dir, library) = library();
    library.new_collection(&["ALP".into()], None).unwrap();
    library.new_deck("ALP", "Burn").unwrap();
    let (view, cx) = window(cx, &library);
    // From its row in the sidebar, above format.toml.
    let listed = rows(&view, cx);
    assert_eq!(
        listed[..6],
        ["ALP", "ALP/.mtg/cards", "ALP/.mtg/decks-overview", "ALP/collection.toml", "ALP/format.toml", "ALP/decks"]
    );
    click(cx, "library-row ALP/collection.toml".to_owned());
    settle(cx);
    let tab = view.read_with(cx, |this, _| this.active_card_tab().cloned().unwrap());
    assert_eq!(tab.read_with(cx, |tab, cx| tab.title(cx).to_string()), "ALP · collection.toml");
    assert_eq!(tab.read_with(cx, |tab, _| tab.view()), CardView::Preview);
    // Typed over, and Enter.
    click(cx, "collection-page-name".to_owned());
    cx.simulate_keystrokes("secondary-a");
    cx.simulate_input("Mono Red");
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert_eq!(active(&view, cx), "Mono Red/collection.toml");
    assert_eq!(library.collection("Mono Red").unwrap().name, "Mono Red");
    assert!(library.deck("Mono Red/Burn").is_ok() && library.collection("ALP").is_err());
    let text = tab.read_with(cx, |tab, cx| tab.shown_text(cx));
    assert!(text.contains("name = \"Mono Red\"") && !text.contains("sets ="), "{text}");
    // What its TOML has beside the name stays through a rename.
    let own = text.replace("name =", "theme = \"dark\"\nname =");
    tab.update_in(cx, |tab, window, cx| tab.set_text(&own, window, cx));
    cx.executor().advance_clock(std::time::Duration::from_secs(1));
    settle(cx);
    view.update_in(cx, |this, window, cx| this.rename_collection("Mono Red", "Red", window, cx).unwrap());
    settle(cx);
    let kept = std::fs::read_to_string(library.collection_dir("Red").join("collection.toml")).unwrap();
    assert!(kept.contains("theme = \"dark\"") && kept.contains("name = \"Red\""), "{kept}");
    // To a name another has: numbered, and said.
    library.new_collection(&["BET".into()], Some("Blue")).unwrap();
    view.update_in(cx, |this, window, cx| this.rename_collection("Red", "Blue", window, cx).unwrap());
    settle(cx);
    assert_eq!(library.collection("Blue 2").unwrap().name, "Blue 2");
    assert_eq!(super::import_tests::notice(&view, cx), "Another collection is called Blue, so this one is Blue 2");
}
