//! Undo and redo in a deck's preview, by the keys: every change of its
//! cards is a step, what isn't of its cards none, and no step brings back
//! what was there before someone else's change.
use super::window::{click, deck_window, drag, draw, open, tile};
use super::*;
use crate::deck_sections::test_row::pick_sort;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Focusable as _, VisualTestContext, WindowHandle};

fn burn(cx: &mut TestAppContext, fixture: &Fixture) -> (WindowHandle<DeckView>, VisualTestContext, String) {
    let key = fixture.library.new_deck("Mixed", "Burn").unwrap();
    let mut deck = fixture.deck_file(&key);
    deck.main = vec!["2 ALP:bear".into(), "4 ALP:bolt".into(), "4 \"Lightning Bolt\"".into()];
    deck.sideboard = vec!["1 ALP:giant".into()];
    fixture.library.save_deck(&key, &deck).unwrap();
    let (window, mut vcx) = deck_window(cx, fixture, &key);
    window.update(&mut vcx, |v, window, cx| v.focus_handle(cx).focus(window, cx)).unwrap();
    draw(&mut vcx);
    (window, vcx, key)
}

fn press(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    draw(cx);
}

fn save(cx: &mut VisualTestContext) {
    cx.executor().advance_clock(SAVE_DELAY + Duration::from_millis(10));
    cx.run_until_parked();
}

#[gpui_kit::test]
fn every_change_is_a_step_back_and_forth(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, key) = burn(cx, &fixture);
    let cx = &mut cx;
    let first = open(window, cx);
    let mut seen = vec![first.clone()];
    let mut did = |cx: &mut VisualTestContext, what: &str| {
        let now = open(window, cx);
        assert!(now.cards() != seen.last().unwrap().cards(), "{what} changed nothing");
        seen.push(now);
    };
    drag(cx, tile("main", "ALP:bolt"), tile("main", "ALP:bear"));
    did(cx, "a drag");
    cx.update(|window, cx| window.double_click(tile("main", "\"Lightning Bolt\""), cx));
    draw(cx);
    did(cx, "a double-click");
    click(cx, "suggest-lands");
    did(cx, "Suggest Lands");
    pick_sort(cx, "main", 1);
    did(cx, "a sort");
    drag(cx, ("land-icon", 0usize), "side-new");
    did(cx, "a land icon");
    window
        .update(cx, |v, _, cx| {
            let bears = Target { part: Part::Main, slot: Slot::Card("ALP:bear".into()), nth: 0 };
            v.act(&bears, CardAction::MoveAll(Part::Interest), cx).unwrap();
        })
        .unwrap();
    draw(cx);
    did(cx, "Move All");
    for n in (0..seen.len() - 1).rev() {
        press(cx, "secondary-z");
        assert!(open(window, cx).cards() == seen[n].cards(), "undo {n}");
    }
    // Nothing more to take back; saved, the file is as it was, line by line.
    press(cx, "secondary-z");
    save(cx);
    assert_eq!(fixture.deck_file(&key).to_toml(), first.to_toml());
    for (n, step) in seen.iter().enumerate().skip(1) {
        press(cx, "secondary-shift-z");
        assert!(open(window, cx).cards() == step.cards(), "redo {n}");
    }
    press(cx, "secondary-shift-z");
    save(cx);
    assert_eq!(fixture.deck_file(&key).to_toml(), seen.last().unwrap().to_toml());
    // A new change after an undo: nothing to redo.
    press(cx, "secondary-z");
    drag(cx, tile("main", "ALP:bolt"), "side-new");
    let now = open(window, cx);
    press(cx, "secondary-shift-z");
    assert_eq!(open(window, cx), now);
}

#[gpui_kit::test]
fn someone_elses_change_is_never_undone(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, key) = burn(cx, &fixture);
    let cx = &mut cx;
    click(cx, "suggest-lands");
    let done = open(window, cx);
    save(cx);
    // Renamed and flagged elsewhere: the steps still fit, and only the cards
    // go back.
    let mut other = fixture.deck_file(&key);
    (other.name, other.flag) = ("Red".into(), Some("look".into()));
    std::thread::sleep(Duration::from_millis(15));
    fixture.library.save_deck(&key, &other).unwrap();
    press(cx, "secondary-z");
    let now = open(window, cx);
    assert_eq!((now.basics.total(), now.name.as_str(), now.is_flagged()), (0, "Red", true));
    press(cx, "secondary-shift-z");
    assert!(open(window, cx).cards() == done.cards());
    save(cx);
    // A card changed elsewhere, not even noticed here yet: the undo takes
    // that in and does nothing.
    let mut other = fixture.deck_file(&key);
    other.set_count(Part::Main, "ALP:peak", 3);
    std::thread::sleep(Duration::from_millis(15));
    fixture.library.save_deck(&key, &other).unwrap();
    for keys in ["secondary-z", "secondary-shift-z"] {
        press(cx, keys);
        assert_eq!(open(window, cx).count_of(Part::Main, "ALP:peak"), 3);
        assert_eq!(open(window, cx).basics, done.basics);
    }
    save(cx);
    assert_eq!(fixture.deck_file(&key).to_toml(), other.to_toml());
    assert_eq!(fixture.library.all_deck_keys().len(), 1, "no deck of its own either");
    // Steps from there on work.
    drag(cx, tile("main", "ALP:bolt"), "side-new");
    press(cx, "secondary-z");
    assert_eq!(open(window, cx).count_of(Part::Main, "ALP:bolt"), 4);
}
