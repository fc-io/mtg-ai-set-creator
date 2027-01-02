//! A collection's Cards overview of sets that reprint cards: one printing
//! per card (the newest set's, the first by collector number there) or
//! every printing, the count saying both, the choice kept; filtering once
//! per change off the UI thread, waiting while the search box is typed in;
//! and the view kept on the card first in it when cards above it go.
use std::fs;

use card::decks::{DeckFile, Part};
use card::play::{Candidate, Library};
use gpui_kit::{Entity, Modifiers, TestAppContext, VisualTestContext, px, size};

use super::super::Workspace;
use super::tests::{at, open, overview, settle, window};
use crate::constructed_view::{CollectionCards, FormatCards};

const BOLT: &str = "name='Lightning Bolt'\nmana_cost='{R}'\ntype_line='Instant'\n\
                    rules_text='Lightning Bolt deals 3 damage to any target.'";

/// A set `name` with the code `code`, a Magic set out on `released` or one
/// of a person's own, of `cards` (its id and file).
fn set(dir: &std::path::Path, name: &str, code: &str, released: Option<&str>, cards: &[(&str, String)]) -> Candidate {
    let root = dir.join(name);
    fs::create_dir_all(root.join("card")).unwrap();
    let mark = released.map(|day| format!("[scryfall]\nset = '{}'\nreleased = '{day}'\n", code.to_lowercase()));
    fs::write(root.join("set.toml"), format!("name = '{name}'\ncode = '{code}'\n{}", mark.unwrap_or_default()))
        .unwrap();
    for (id, text) in cards {
        fs::write(root.join(format!("card/{id}.toml")), text).unwrap();
    }
    Candidate { path: root, name: name.into(), code: code.into() }
}

/// Old (1993, in Swedish) and New (2020), Magic sets that both have
/// Lightning Bolt (New twice), and Brew, a person's own; the collection
/// Mixed of them, in that order, with an empty deck, Burn.
fn reprints() -> (tempfile::TempDir, Library) {
    let dir = tempfile::tempdir().unwrap();
    let old = set(
        dir.path(),
        "Old",
        "OLD",
        Some("1993-08-05"),
        &[
            ("bolt", format!("{BOLT}\ncollector_number='161'\nrarity='common'")),
            (
                "shock",
                "name='Shock'\nmana_cost='{R}'\ntype_line='Instant'\ncollector_number='170'\n[lang.sv]\nname='Stöt'"
                    .into(),
            ),
        ],
    );
    // In Swedish, as an import in Swedish leaves it: its cards keep their
    // Swedish names in the collection.
    let meta = old.path.join("set.toml");
    let text = fs::read_to_string(&meta).unwrap().replacen("code = 'OLD'\n", "code = 'OLD'\nlanguage = 'sv'\n", 1);
    fs::write(&meta, text).unwrap();
    let new = set(
        dir.path(),
        "New",
        "NEW",
        Some("2020-01-24"),
        &[
            ("bolt", format!("{BOLT}\ncollector_number='12'\nrarity='uncommon'")),
            ("bolt2", format!("{BOLT}\ncollector_number='300'\nrarity='rare'")),
        ],
    );
    let brew =
        set(dir.path(), "Brew", "BRW", None, &[("fizz", "name='Fizz'\ntype_line='Instant'\nmana_cost='{U}'".into())]);
    let library = Library::open(&dir.path().join("play")).unwrap();
    library.register(&[old, new, brew]).unwrap();
    library.new_collection(&["OLD".into(), "NEW".into(), "BRW".into()], Some("Mixed")).unwrap();
    library.new_deck_from_in("Mixed", "", "Burn", &DeckFile::default()).unwrap();
    (dir, library)
}

fn opened(
    view: &Entity<Workspace>,
    folder: &str,
    cx: &mut VisualTestContext,
) -> (Entity<FormatCards>, Entity<CollectionCards>) {
    view.update_in(cx, |w, window, cx| w.open_format_cards(folder, window, cx));
    settle(cx);
    let cards = overview(view, folder, cx);
    let source = cards.read_with(cx, |o, _| o.source());
    (cards, source)
}

fn shown(cards: &Entity<FormatCards>, cx: &mut VisualTestContext) -> Vec<String> {
    cards.read_with(cx, |o, _| o.shown_keys())
}

fn count(source: &Entity<CollectionCards>, cx: &mut VisualTestContext) -> String {
    source.read_with(cx, |s, _| s.overview_counts().text())
}

fn search(cards: &Entity<FormatCards>, text: &str, typed: bool, cx: &mut VisualTestContext) {
    cards.update(cx, |o, cx| {
        if typed {
            o.source().update(cx, |source, _| source.typed());
        }
        o.filters.update(cx, |f, cx| f.set_search(text.into(), false, cx));
    });
    settle(cx);
}

#[gpui_kit::test]
fn one_printing_per_card_is_the_newest_sets_or_every_printing(cx: &mut TestAppContext) {
    let (_dir, library) = reprints();
    let (view, vcx) = window(cx, &library);
    let (cards, source) = opened(&view, "Mixed", vcx);
    // On at first: Bolt in New, the newest set, its first by number; each
    // card where its set is in the format.
    assert_eq!(shown(&cards, vcx), ["OLD:shock", "NEW:bolt", "BRW:fizz"]);
    assert_eq!(count(&source, vcx), "3 cards · 5 printings");
    // Of the printings the filter lets through.
    let rare = |f: &mut card::filter::CardFilter| f.rarities = vec!["rare".into()];
    cards.update(vcx, |o, cx| o.filters.update(cx, |f, cx| f.change(rare, cx)));
    settle(vcx);
    assert_eq!(shown(&cards, vcx), ["NEW:bolt2"]);
    assert_eq!(count(&source, vcx), "1 of 3 cards · 1 printing");
    // Adding a card takes the printing shown.
    let add = at(vcx, "format-card NEW:bolt2".into());
    vcx.simulate_click(add, Modifiers::default());
    settle(vcx);
    cards.update(vcx, |o, cx| o.choose_deck("Mixed/Burn", Part::Main, 1, cx));
    settle(vcx);
    assert_eq!(library.deck("Mixed/Burn").unwrap().count_of(Part::Main, "NEW:bolt2"), 1);
    cards.update(vcx, |o, cx| o.filters.update(cx, |f, cx| f.clear(cx)));
    settle(vcx);
    // Off: every printing, in the format's order and by collector number.
    let scans = source.read_with(vcx, |s, _| s.scans());
    let toggle = at(vcx, "format-one-printing".into());
    vcx.simulate_click(toggle, Modifiers::default());
    settle(vcx);
    assert_eq!(shown(&cards, vcx), ["OLD:bolt", "OLD:shock", "NEW:bolt", "NEW:bolt2", "BRW:fizz"]);
    assert_eq!(count(&source, vcx), "5 of 5 cards");
    assert_eq!(source.read_with(vcx, |s, _| s.scans()), scans, "the toggle filters nothing again");
    // Kept for the collection, for the next session.
    assert_eq!(crate::workspace::load_one_printing(&library.collection_dir("Mixed")), Some(false));
    let (restored, vcx) = open(cx, &library);
    let (cards, _) = opened(&restored, "Mixed", vcx);
    assert_eq!(shown(&cards, vcx).len(), 5);
}

#[gpui_kit::test]
fn the_cards_are_filtered_once_per_change_and_a_typed_search_waits_for_a_pause(cx: &mut TestAppContext) {
    let (_dir, library) = reprints();
    let (view, vcx) = window(cx, &library);
    let (cards, source) = opened(&view, "Mixed", vcx);
    let scans = |vcx: &mut VisualTestContext| source.read_with(vcx, |s, _| s.scans());
    let first = scans(vcx);
    assert_eq!(first, 1, "once for the pool read, though the filter told of the sets and counts");
    // Notices that change nothing shown filter nothing.
    cards.update(vcx, |o, cx| o.filters.update(cx, |f, cx| f.set_more_open(true, cx)));
    settle(vcx);
    assert_eq!(scans(vcx), first);
    search(&cards, "bolt", false, vcx);
    assert_eq!(shown(&cards, vcx), ["NEW:bolt"]);
    assert_eq!(scans(vcx), first + 1, "once, though it set the counts");
    search(&cards, "bolt", false, vcx);
    assert_eq!(scans(vcx), first + 1);
    search(&cards, "", false, vcx);
    // Typed: the first key after a pause at once, the next ones once the
    // keys pause.
    search(&cards, "sh", true, vcx);
    assert_eq!(shown(&cards, vcx), ["OLD:shock"]);
    search(&cards, "sho", true, vcx);
    search(&cards, "shx", true, vcx);
    assert_eq!(shown(&cards, vcx), ["OLD:shock"], "waiting for the keys to pause");
    vcx.executor().advance_clock(crate::constructed_view::TYPING);
    settle(vcx);
    assert!(shown(&cards, vcx).is_empty(), "{:?}", shown(&cards, vcx));
    // A Swedish name finds the card, as in the set editor.
    search(&cards, "stot", false, vcx);
    assert_eq!(shown(&cards, vcx), ["OLD:shock"]);
}

#[gpui_kit::test]
fn the_view_stays_on_its_first_card_when_cards_above_it_go(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let cards: Vec<(String, String)> = (1..=200)
        .map(|n| {
            let rarity = if n <= 60 { "rare" } else { "common" };
            let text = format!("name='Card {n}'\ntype_line='Instant'\ncollector_number='{n}'\nrarity='{rarity}'");
            (format!("c{n}"), text)
        })
        .collect();
    let cards: Vec<(&str, String)> = cards.iter().map(|(id, text)| (id.as_str(), text.clone())).collect();
    let many = set(dir.path(), "Many", "MNY", None, &cards);
    let library = Library::open(&dir.path().join("play")).unwrap();
    library.register(&[many]).unwrap();
    library.new_collection(&["MNY".into()], None).unwrap();
    let (view, vcx) = window(cx, &library);
    vcx.simulate_resize(size(px(1200.), px(700.)));
    let (grid, _) = opened(&view, "MNY", vcx);
    grid.update(vcx, |o, _| o.scroll_to_place(100));
    settle(vcx);
    let top = grid.read_with(vcx, |o, _| o.top_key()).expect("scrolled into the cards");
    let number = |key: &str| key.trim_start_matches("MNY:c").parse::<usize>().unwrap();
    assert!(number(&top) > 60, "{top}");
    // The 60 rare cards above it go.
    let common = |f: &mut card::filter::CardFilter| f.rarities = vec!["common".into()];
    grid.update(vcx, |o, cx| o.filters.update(cx, |f, cx| f.change(common, cx)));
    settle(vcx);
    assert_eq!(grid.read_with(vcx, |o, _| o.top_key()), Some(top.clone()), "the same card first in view");
    // And come back.
    grid.update(vcx, |o, cx| o.filters.update(cx, |f, cx| f.clear(cx)));
    settle(vcx);
    assert_eq!(grid.read_with(vcx, |o, _| o.top_key()), Some(top));
}

#[gpui_kit::test]
fn the_mana_cost_overview_counts_as_the_cards_overview_shows(cx: &mut TestAppContext) {
    let (_dir, library) = reprints();
    let brew = library.sets().0.get("BRW").unwrap().path.clone();
    fs::write(brew.join("card/bear.toml"), "name='Bear'\nmana_cost='{1}{G}'\ntype_line='Creature — Bear'").unwrap();
    let (view, vcx) = window(cx, &library);
    let (cards, source) = opened(&view, "Mixed", vcx);
    view.update_in(vcx, |w, window, cx| {
        w.open_collection_compare(std::path::Path::new("Mixed"), crate::compare_view::Kind::ManaCosts, window, cx)
    });
    settle(vcx);
    let chart = view.read_with(vcx, |w, _| match w.active_item() {
        Some(crate::workspace::TabItem::Compare(chart)) => chart.clone(),
        _ => panic!("the Mana cost overview is open"),
    });
    let instants = |f: &mut card::filter::CardFilter| f.types = vec!["instant".into()];
    cards.update(vcx, |o, cx| o.filters.update(cx, |f, cx| f.change(instants, cx)));
    settle(vcx);
    // Bolt once, Shock and Fizz, of four cards; the summary out of them.
    let read = |vcx: &mut VisualTestContext| {
        chart.read_with(vcx, |c, _| {
            let summary = c.type_summary_shown().unwrap();
            (c.one_printing(), c.counts(), summary.count.ours, summary.share.ours)
        })
    };
    assert_eq!(read(vcx), (Some(true), (3, 4), 3., 0.75));
    assert!(at_all(vcx, "compare-printings One printing per card"));
    assert_eq!(cards.read_with(vcx, |o, cx| o.filters.read(cx).counts()), (3, 4), "the Filters tab's count too");
    source.update(vcx, |s, cx| s.set_one_printing(false, cx));
    settle(vcx);
    // Every printing: three bolts, of six.
    assert_eq!(read(vcx), (Some(false), (5, 6), 5., 5. / 6.));
    assert!(at_all(vcx, "compare-printings Every printing"));
}

/// Whether `selector` is drawn.
fn at_all(vcx: &mut VisualTestContext, selector: &'static str) -> bool {
    vcx.debug_bounds(selector).is_some()
}
