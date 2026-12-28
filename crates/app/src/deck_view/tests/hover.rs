//! The card under the pointer: its popup beside the pointer, its − and +,
//! and that all of it is always a card still drawn there, however the deck
//! changed.
use super::copies::{BOLT, burn, copy, save};
use super::select::{bounds, press, pull, release};
use super::window::{draw, open};
use super::*;
use crate::deck_sections::test_row::pick_free;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    Bounds, Focusable as _, Modifiers, MouseButton, MouseExitEvent, Pixels, Point, SharedString, VisualTestContext,
    WindowHandle, point, px, size,
};

const BEAR: &str = "ALP:bear";

fn popup(cx: &mut VisualTestContext) -> Option<Bounds<Pixels>> {
    // What one frame finds the next one shows.
    draw(cx);
    draw(cx);
    cx.debug_bounds("card-popup")
}

/// Points at the part of the card `id` that shows.
fn point_at(cx: &mut VisualTestContext, id: SharedString) -> Point<Pixels> {
    let at = bounds(cx, id).origin + point(px(20.), px(3.));
    cx.simulate_mouse_move(at, None, Modifiers::default());
    at
}

/// The agent, another window or a sync wrote the deck's file: it has `main`.
fn written(window: WindowHandle<DeckView>, cx: &mut VisualTestContext, fixture: &Fixture, key: &str, main: &[&str]) {
    let mut deck = open(window, cx);
    deck.main = main.iter().map(|line| line.to_string()).collect();
    (deck.basics, deck.side_basics) = Default::default();
    (deck.sideboard, deck.interest) = Default::default();
    fixture.library.save_deck(key, &deck).unwrap();
    window.update(cx, |v, _, cx| v.reread(cx)).unwrap();
}

/// The copy pointed at, as the view has it.
fn pointed(window: WindowHandle<DeckView>, cx: &mut VisualTestContext) -> Option<String> {
    draw(cx);
    draw(cx);
    let copy = window.update(cx, |v, _, _| v.pointed.copy()).unwrap();
    copy.map(|(part, slot, nth)| match slot {
        Slot::Card(key) => format!("{} {key} {nth}", part.key()),
        Slot::Basic(index) => format!("{} {} {nth}", part.key(), decks::basic_name(index)),
    })
}

#[gpui_kit::test]
fn the_popup_goes_when_the_agent_empties_the_deck(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, key) = burn(cx, &fixture);
    let cx = &mut cx;
    save(cx);
    point_at(cx, copy("main", BOLT, 1));
    assert!(popup(cx).is_some() && window.update(cx, |v, _, _| v.last_hovered().is_some()).unwrap());
    written(window, cx, &fixture, &key, &[]);
    assert_eq!(popup(cx), None, "without the pointer moving");
    assert_eq!(pointed(window, cx), None);
    assert!(window.update(cx, |v, _, _| v.last_hovered().is_none()).unwrap(), "nor in the sidebar");
    // Undone elsewhere, the card is there again, under the still pointer.
    written(window, cx, &fixture, &key, &["4 ALP:bolt"]);
    assert!(popup(cx).is_some());
}

#[gpui_kit::test]
fn what_is_pointed_at_is_what_is_drawn_there(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    let none = Modifiers::default();
    window.update(cx, |v, window, cx| v.focus_handle(cx).focus(window, cx)).unwrap();
    // Delete under a still pointer: the next copy comes under it, and at
    // last none.
    let bolt = point_at(cx, copy("main", BOLT, 0));
    for left in (0..4).rev() {
        assert!(pointed(window, cx).unwrap().starts_with("main ALP:bolt"), "{left} left");
        press(cx, "delete");
        assert_eq!(open(window, cx).count_of(Part::Main, BOLT), left);
    }
    // The Bears come to where the Bolts were.
    assert_eq!(pointed(window, cx).as_deref(), Some("main ALP:bear 0"));
    // Undo and redo.
    press(cx, "secondary-z");
    assert_eq!(pointed(window, cx).as_deref(), Some("main ALP:bolt 0"));
    press(cx, "secondary-shift-z");
    assert_eq!(pointed(window, cx).as_deref(), Some("main ALP:bear 0"));
    for _ in 0..4 {
        press(cx, "secondary-z");
    }
    // Sorted by color, the Bears (green) come after the Bolts (red); the
    // first column stays.
    window.update(cx, |v, _, cx| v.arrange(Part::Main, Some(Sort::Color), None, cx).unwrap()).unwrap();
    assert_eq!(pointed(window, cx).as_deref(), Some("main ALP:bolt 0"));
    // A card moved away with nothing in its place.
    let giant = point_at(cx, copy("interest", "ALP:giant", 0));
    assert_eq!(pointed(window, cx).as_deref(), Some("interest ALP:giant 0"));
    window
        .update(cx, |v, _, cx| {
            let giant = Target { part: Part::Interest, slot: Slot::Card("ALP:giant".into()), nth: 0 };
            v.act(&giant, CardAction::MoveOne(Part::Sideboard), cx).unwrap();
        })
        .unwrap();
    assert_ne!(pointed(window, cx).as_deref(), Some("interest ALP:giant 0"));
    press(cx, "secondary-z");
    cx.simulate_mouse_move(giant, None, none);
    // Scrolled away under a still pointer.
    cx.simulate_mouse_move(bolt, None, none);
    assert!(popup(cx).is_some());
    cx.simulate_resize(size(px(1600.), px(500.)));
    draw(cx);
    cx.simulate_mouse_move(bolt, None, none);
    let was = pointed(window, cx);
    window
        .update(cx, |v, _, cx| {
            v.deck_scroll.set_offset(point(px(0.), px(-150.)));
            cx.notify();
        })
        .unwrap();
    assert_ne!(pointed(window, cx), was);
    window
        .update(cx, |v, _, cx| {
            v.deck_scroll.set_offset(point(px(0.), px(0.)));
            cx.notify();
        })
        .unwrap();
    // The pointer leaves the window, and comes back.
    cx.simulate_mouse_move(bolt, None, none);
    assert!(popup(cx).is_some());
    cx.simulate_event(MouseExitEvent { position: bolt, pressed_button: None, modifiers: none });
    assert_eq!((popup(cx), pointed(window, cx)), (None, None));
    cx.simulate_mouse_move(bolt, None, none);
    assert!(popup(cx).is_some());
}

#[gpui_kit::test]
fn the_popup_follows_the_pointer_and_makes_way(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    cx.simulate_resize(size(px(1600.), px(900.)));
    draw(cx);
    let none = Modifiers::default();
    // Beside the pointer, larger than the card, on whichever copy it is.
    let first = point_at(cx, copy("main", BOLT, 0));
    let drawn = bounds(cx, copy("main", BOLT, 0)).size.width;
    let shown = popup(cx).unwrap();
    assert_eq!(shown.left(), first.x + px(18.));
    assert!(shown.size.width >= px(300.) && shown.size.width >= drawn * 1.6, "{shown:?} of {drawn:?}");
    let moved = first + point(px(13.), px(2.));
    cx.simulate_mouse_move(moved, None, none);
    assert_eq!(popup(cx).unwrap().left(), moved.x + px(18.));
    // From copy to copy it never goes.
    for nth in 0..4 {
        point_at(cx, copy("main", BOLT, nth));
        cx.update(|window, cx| window.render_frame(cx));
        assert!(cx.debug_bounds("card-popup").is_some(), "copy {nth}");
    }
    // On − and + it is still the card's; they take their clicks.
    let at = point_at(cx, copy("main", BOLT, 1));
    draw(cx);
    draw(cx);
    let plus = cx.update(|window, _| window.within(copy("main", BOLT, 1)).find("plus").bounds()).center();
    cx.simulate_mouse_move(plus, None, none);
    assert!(popup(cx).is_some());
    cx.simulate_click(plus, none);
    draw(cx);
    assert_eq!(open(window, cx).count_of(Part::Main, BOLT), 5);
    // Off the cards.
    cx.simulate_mouse_move(point(px(4.), px(4.)), None, none);
    assert_eq!((popup(cx), pointed(window, cx)), (None, None));
    // Not while a card is dragged, nor a box, nor over a menu.
    pull(cx, at, at + point(px(60.), px(40.)), none);
    assert_eq!(popup(cx), None);
    release(cx, at, none);
    let empty = bounds(cx, ("main-end", 0usize)).center();
    pull(cx, empty, at, none);
    assert_eq!(popup(cx), None);
    release(cx, at, none);
    let at = point_at(cx, copy("main", BEAR, 0));
    assert!(popup(cx).is_some());
    cx.simulate_mouse_down(at, MouseButton::Right, none);
    cx.simulate_mouse_up(at, MouseButton::Right, none);
    assert_eq!(popup(cx), None, "the menu alone");
    press(cx, "escape");
    assert!(popup(cx).is_some(), "back with the menu closed");
    // Nor with the sidebar, which shows the card.
    window
        .update(cx, |v, _, cx| {
            v.lay_out(1300., true);
            cx.notify();
        })
        .unwrap();
    assert_eq!(popup(cx), None);
}

#[gpui_kit::test]
fn a_hand_and_a_free_section_have_it_too(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    // The top card of a free section's.
    pick_free(cx, "main");
    let top = bounds(cx, copy("main", BOLT, 3)).center();
    cx.simulate_mouse_move(top, None, Modifiers::default());
    assert_eq!(pointed(window, cx).as_deref(), Some("main ALP:bolt 3"));
    window
        .update(cx, |v, _, cx| {
            v.draw_seven();
            cx.notify();
        })
        .unwrap();
    draw(cx);
    let hand = cx.update(|window, _| window.find(("hand-card", 2usize)).bounds()).center();
    cx.simulate_mouse_move(hand, None, Modifiers::default());
    assert!(popup(cx).is_some());
    assert_eq!(pointed(window, cx), None, "it has no − and +");
    window
        .update(cx, |v, _, cx| {
            v.hand.clear();
            cx.notify();
        })
        .unwrap();
    assert!(popup(cx).is_none() || pointed(window, cx).is_some(), "not the hand's card");
}
