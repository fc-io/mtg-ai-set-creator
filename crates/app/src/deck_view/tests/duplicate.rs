//! `⌘D`: one more of each card selected, or of the one under the pointer,
//! by the keys and the menu, in columns and in a free section.
use super::copies::{BOLT, MOUNTAIN, burn, copy, save};
use super::select::{bounds, press, select, selected};
use super::window::{draw, open};
use super::*;
use crate::deck_sections::test_row::pick_free;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Focusable as _, Modifiers, VisualTestContext, WindowHandle, point, px};

const BEAR: &str = "ALP:bear";

fn counts(window: WindowHandle<DeckView>, cx: &mut VisualTestContext) -> [usize; 3] {
    let deck = open(window, cx);
    Part::ALL.map(|part| deck.part_count(part))
}

/// The main deck's cards in a free section, and where each lies.
fn places(window: WindowHandle<DeckView>, cx: &mut VisualTestContext) -> Vec<(Slot, f32, f32)> {
    let pool = window.update(cx, |v, _, _| v.pool.clone()).unwrap();
    open(window, cx).shown_layout(&pool.cards).area(Part::Main).places.clone()
}

fn focus(window: WindowHandle<DeckView>, cx: &mut VisualTestContext) {
    window.update(cx, |v, window, cx| v.focus_handle(cx).focus(window, cx)).unwrap();
    draw(cx);
}

#[gpui_kit::test]
fn one_card_is_duplicated_again_and_again(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, key) = burn(cx, &fixture);
    let cx = &mut cx;
    let first = open(window, cx);
    assert_eq!(counts(window, cx), [23, 3, 1]);
    select(cx, &[copy("main", BEAR, 0)]);
    press(cx, "secondary-d");
    assert_eq!(selected(window, cx), ["main ALP:bear 1"], "the new one, below it");
    press(cx, "secondary-d");
    assert_eq!(counts(window, cx), [25, 3, 1]);
    assert_eq!(open(window, cx).count_of(Part::Main, BEAR), 4);
    save(cx);
    assert_eq!(fixture.deck_file(&key).count_of(Part::Main, BEAR), 4, "in the file");
    // Each its own step.
    press(cx, "secondary-z");
    assert_eq!(open(window, cx).count_of(Part::Main, BEAR), 3);
    press(cx, "secondary-z");
    assert_eq!(open(window, cx), first);
}

#[gpui_kit::test]
fn a_selection_is_duplicated_each_in_its_section_in_one_step(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    let first = open(window, cx);
    let group = [
        copy("main", BOLT, 0),
        copy("main", BOLT, 1),
        copy("main", BEAR, 1),
        copy("side", MOUNTAIN, 0),
        copy("interest", "ALP:giant", 0),
    ];
    select(cx, &group);
    press(cx, "secondary-d");
    assert_eq!(counts(window, cx), [26, 4, 2]);
    let new = ["main ALP:bolt 2", "main ALP:bolt 3", "main ALP:bear 2", "sideboard Mountain 1", "interest ALP:giant 1"];
    assert_eq!(selected(window, cx), new);
    press(cx, "secondary-d");
    assert_eq!(counts(window, cx), [29, 5, 3]);
    press(cx, "secondary-z");
    assert_eq!(counts(window, cx), [26, 4, 2]);
    press(cx, "secondary-z");
    assert_eq!(open(window, cx), first, "each time one step");
    press(cx, "secondary-shift-z");
    assert_eq!(counts(window, cx), [26, 4, 2]);
}

#[gpui_kit::test]
fn none_selected_the_card_under_the_pointer_is(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    focus(window, cx);
    let first = open(window, cx);
    let away = bounds(cx, "main-title").center();
    cx.simulate_mouse_move(away, None, Modifiers::default());
    draw(cx);
    press(cx, "secondary-d");
    assert_eq!(open(window, cx), first, "no card there");
    let at = bounds(cx, copy("side", BOLT, 0)).origin + point(px(20.), px(3.));
    cx.simulate_mouse_move(at, None, Modifiers::default());
    draw(cx);
    press(cx, "secondary-d");
    assert_eq!(counts(window, cx), [23, 4, 1]);
    assert_eq!(selected(window, cx), ["sideboard ALP:bolt 1"]);
}

#[gpui_kit::test]
fn in_a_free_section_the_copies_lie_below(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    pick_free(cx, "main");
    window.update(cx, |v, _, cx| v.arrange(Part::Main, Some(Sort::Custom), None, cx)).unwrap().unwrap();
    draw(cx);
    let first = open(window, cx);
    let before = places(window, cx);
    assert!(!before.is_empty(), "arranged by hand");
    select(cx, &[copy("main", BOLT, 1), copy("main", BEAR, 0)]);
    press(cx, "secondary-d");
    let now = places(window, cx);
    assert_eq!((&now[..before.len()], now.len()), (&before[..], before.len() + 2), "those there stay");
    assert_eq!(selected(window, cx).len(), 2);
    let last = |key: &str| {
        let of = |place: &&(Slot, f32, f32)| place.0 == Slot::Card(key.into());
        before.iter().filter(of).map(|place| (place.1, place.2)).max_by(|a, b| a.1.total_cmp(&b.1)).unwrap()
    };
    for (slot, x, y) in &now[before.len()..] {
        let Slot::Card(key) = slot else { panic!("{slot:?}") };
        assert_eq!((*x, *y), (last(key).0, last(key).1 + 24.), "{key}");
    }
    press(cx, "secondary-z");
    assert_eq!(open(window, cx), first);
}

#[gpui_kit::test]
fn the_menu_does_it_too_and_typing_never(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    cx.update(|window, cx| window.right_click(copy("main", BEAR, 0), cx));
    draw(cx);
    // Edit Card, a separator, Add Copy.
    cx.update(|window, cx| window.within("popup-menu").click(2usize, cx));
    draw(cx);
    assert_eq!(selected(window, cx), ["main ALP:bear 1"], "as its key");
    select(cx, &[copy("main", BOLT, 0), copy("main", BEAR, 0)]);
    let group = window.update(cx, |v, _, _| v.group_items()[1].clone()).unwrap();
    let labels: Vec<_> = group.iter().map(|item| item.0.as_str()).collect();
    assert_eq!(labels, ["Duplicate 2 Cards", "Copy", "Cut", "Remove 2 Cards"]);
    window.update(cx, |v, _, cx| v.act_on_group(group[0].1, cx)).unwrap().unwrap();
    draw(cx);
    assert_eq!(counts(window, cx), [26, 3, 1]);
    // In Quick add the key is none of the cards'.
    window.update(cx, |v, window, cx| v.go_to_quick_add(window, cx)).unwrap();
    draw(cx);
    press(cx, "secondary-d");
    assert_eq!(counts(window, cx), [26, 3, 1]);
}

#[gpui_kit::test]
fn the_menu_adds_only_whats_missing_in_that_section_in_one_step(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, key) = burn(cx, &fixture);
    let cx = &mut cx;
    let before = open(window, cx);
    let top_up = |cx: &mut VisualTestContext, id| {
        cx.update(|window, cx| window.right_click(id, cx));
        draw(cx);
        // Edit Card, separator, Add Copy, Add up to 4 copies.
        cx.update(|window, cx| window.within("popup-menu").click(3usize, cx));
        draw(cx);
    };
    // Four Bolts are already in the main deck, but only one in the sideboard.
    top_up(cx, copy("side", BOLT, 0));
    let deck = open(window, cx);
    assert_eq!(Part::ALL.map(|part| deck.count_of(part, BOLT)), [4, 4, 0]);
    assert_eq!(selected(window, cx).len(), 3);
    save(cx);
    assert_eq!(fixture.deck_file(&key).count_of(Part::Sideboard, BOLT), 4);
    press(cx, "secondary-z");
    assert_eq!(open(window, cx), before);

    // At or above four the disabled menu item changes nothing.
    for id in [copy("main", BOLT, 0), copy("main", MOUNTAIN, 0)] {
        top_up(cx, id);
        assert_eq!(open(window, cx), before);
        press(cx, "escape");
    }

    // Two, three and one, including a free section and Cards of Interest.
    pick_free(cx, "main");
    for (part, key) in [(Part::Main, BEAR), (Part::Main, "ALP:peak"), (Part::Interest, "ALP:giant")] {
        let target = Target { part, slot: Slot::Card(key.into()), nth: 0 };
        let old = open(window, cx);
        window.update(cx, |v, _, cx| v.act(&target, CardAction::AddToFour, cx)).unwrap().unwrap();
        draw(cx);
        assert_eq!(open(window, cx).count_of(part, key), 4);
        // If a second click was already queued, don't create an extra undo step.
        window.update(cx, |v, _, cx| v.act(&target, CardAction::AddToFour, cx)).unwrap().unwrap();
        press(cx, "secondary-z");
        assert_eq!(open(window, cx), old);
    }
}

#[gpui_kit::test]
fn top_up_in_a_group_only_affects_the_clicked_card(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    select(cx, &[copy("main", BEAR, 0), copy("side", BOLT, 0)]);
    cx.update(|window, cx| window.right_click(copy("main", BEAR, 0), cx));
    draw(cx);
    cx.update(|window, cx| window.within("popup-menu").click(1usize, cx));
    draw(cx);
    let deck = open(window, cx);
    assert_eq!(deck.count_of(Part::Main, BEAR), 4);
    assert_eq!(deck.count_of(Part::Sideboard, BOLT), 1);
}
