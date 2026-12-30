//! The collection's comparison tabs work without an open Cards grid,
//! and never borrow the editor's cards or another collection's results.
use std::path::Path;

use card::compare::Selection;
use gpui_kit::{Entity, TestAppContext, VisualTestContext};

use super::tests::{active, click, library, open, overview, settle, window};
use crate::compare_view::{CompareView, Kind};
use crate::filters::cache::{Hit, Matches};
use crate::workspace::{TabItem, Workspace};

fn chart(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> Entity<CompareView> {
    settle(cx);
    view.read_with(cx, |w, _| match w.active_item() {
        Some(TabItem::Compare(chart)) => chart.clone(),
        _ => panic!("expected a collection comparison tab"),
    })
}

fn matches(keys: &[&str]) -> Matches {
    let paths = keys
        .iter()
        .map(|&key| {
            let hit = Hit { name: key.into(), why: "test".into(), creature: !key.ends_with(":bolt") };
            (key.into(), hit)
        })
        .collect();
    Matches { replace: false, query: "custom result".into(), portions: vec![], stale: vec![], paths }
}

#[gpui_kit::test]
fn comparison_tabs_use_the_active_collections_whole_pool_and_exact_results(cx: &mut TestAppContext) {
    let (_dir, library) = library();
    library.new_collection(&["ALP".into(), "BET".into()], Some("Both")).unwrap();
    library.new_collection(&["ALP".into()], Some("Other")).unwrap();
    let (view, cx) = window(cx, &library);
    view.update_in(cx, |w, window, cx| w.open_collection_compare(Path::new("Both"), Kind::ManaCosts, window, cx));
    let mana = chart(&view, cx);
    assert_eq!(active(&view, cx), "Both/.mtg/mana-costs");
    assert_eq!(view.read_with(cx, |w, cx| w.active_collection(cx)).as_deref(), Some("Both"));
    mana.read_with(cx, |m, _| {
        assert_eq!(m.title(), "Both · Mana cost overview");
        assert_eq!(m.counts(), (3, 3), "two sets, no token");
    });
    let opened = std::rc::Rc::new(std::cell::RefCell::new(None));
    let log = opened.clone();
    cx.update(|_, cx| {
        cx.subscribe(&view, move |_, event: &super::ConstructedEvent, _| {
            if let super::ConstructedEvent::Open(path) = event {
                log.replace(Some(path.clone()));
            }
        })
        .detach()
    });
    mana.update(cx, |m, cx| m.select(Selection::ManaValue(2), cx));
    settle(cx);
    click(cx, "compare-card-0".into());
    assert!(opened.borrow().as_ref().is_some_and(|p| p.ends_with("Alpha/card/bear.toml")));
    let filters = view.update(cx, |w, cx| w.collection_filters("Both", cx).unwrap());
    filters.update(cx, |s, cx| s.activate(matches(&["ALP:bolt", "BET:owl"]), cx));
    view.update_in(cx, |w, window, cx| {
        w.open_collection_compare(&library.collection_dir("Both"), Kind::Creatures, window, cx)
    });
    let creatures = chart(&view, cx);
    assert_eq!(active(&view, cx), "Both/.mtg/creatures");
    assert_eq!(mana.read_with(cx, |m, _| m.counts()), (2, 3));
    creatures.update(cx, |c, cx| {
        assert_eq!(c.title(), "Both · Creature overview");
        assert_eq!(c.counts(), (1, 3));
        assert!(c.comparison().unwrap().ours.iter().all(|s| s.is_creature()));
        c.select(Selection::CreatureMv(2), cx);
        assert_eq!(c.listed_names(), ["Owl"]);
    });
    assert_eq!(filters.read_with(cx, |s, _| s.counts()), (2, 3), "subset does not overwrite shared counts");
    filters.update(cx, |s, cx| s.change(|f| f.toggle_set("ALP"), cx));
    settle(cx);
    assert_eq!(mana.read_with(cx, |m, _| m.counts()), (1, 3));
    assert_eq!(creatures.read_with(cx, |c, _| c.counts()), (0, 3));
    filters.update(cx, |s, cx| s.activate(matches(&[]), cx));
    settle(cx);
    for chart in [&mana, &creatures] {
        chart.read_with(cx, |c, _| {
            assert_eq!(c.counts(), (0, 3));
            assert!(c.comparison().unwrap().ours.is_empty());
        });
    }
    view.update_in(cx, |w, window, cx| w.open_collection_compare(Path::new("Other"), Kind::Creatures, window, cx));
    let other = chart(&view, cx);
    assert_ne!(other, creatures);
    assert_eq!(other.read_with(cx, |c, _| c.counts()), (1, 2));
    assert_eq!(view.read_with(cx, |w, cx| w.active_collection(cx)).as_deref(), Some("Other"));
}

#[gpui_kit::test]
fn cards_links_follow_search_format_rename_and_restore(cx: &mut TestAppContext) {
    let (_dir, library) = library();
    library.new_collection(&["ALP".into(), "BET".into()], Some("Both")).unwrap();
    let (view, vcx) = window(cx, &library);
    view.update_in(vcx, |w, window, cx| w.open_format_cards("Both", window, cx));
    settle(vcx);
    let cards = overview(&view, "Both", vcx);
    let filters = cards.read_with(vcx, |c, _| c.filters.clone());
    click(vcx, "format-creatures".into());
    let creatures = chart(&view, vcx);
    view.update_in(vcx, |w, window, cx| w.open_format_cards("Both", window, cx));
    settle(vcx);
    click(vcx, "format-mana-costs".into());
    let mana = chart(&view, vcx);
    filters.update(vcx, |s, cx| s.set_search("Bear".into(), false, cx));
    settle(vcx);
    assert_eq!(mana.read_with(vcx, |m, _| m.counts()), (1, 3));
    assert_eq!(creatures.read_with(vcx, |c, _| c.counts()), (1, 3));
    filters.update(vcx, |s, cx| s.set_search(String::new(), false, cx));
    let format = library.collection_dir("Both").join("format.toml");
    std::fs::write(&format, "sets = ['BET']\n").unwrap();
    view.update(vcx, |w, cx| w.library_edited(cx));
    settle(vcx);
    assert_eq!(mana.read_with(vcx, |m, _| m.counts()), (1, 1));
    assert_eq!(creatures.read_with(vcx, |c, _| c.counts()), (1, 1));
    view.update_in(vcx, |w, window, cx| w.rename_collection("Both", "Birds", window, cx).unwrap());
    settle(vcx);
    assert_eq!(active(&view, vcx), "Birds/.mtg/mana-costs");
    assert_eq!(creatures.read_with(vcx, |c, _| c.title()), "Birds · Creature overview");
    let (restored, vcx) = open(cx, &library);
    let tab = chart(&restored, vcx);
    assert_eq!(tab.read_with(vcx, |m, _| m.title()), "Birds · Mana cost overview");
    std::fs::write(library.collection_dir("Birds").join("format.toml"), "sets = []\n").unwrap();
    restored.update(vcx, |w, cx| w.library_edited(cx));
    settle(vcx);
    assert_eq!(tab.read_with(vcx, |m, _| m.counts()), (0, 0));
}
