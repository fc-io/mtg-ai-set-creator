//! Every copy as a card of its own, worked with the mouse: as many cards
//! drawn as the deck has, one of four dragged, copies apart in columns and
//! in a free section, − and + on the card under the pointer, the menu, and
//! what the file keeps.
use super::window::{click, deck_window, drag, draw, keys, open, tile};
use super::*;
use crate::deck_sections::test_row::pick_free;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{SharedString, VisualTestContext, WindowHandle, point, px};

pub(super) const BOLT: &str = "ALP:bolt";
pub(super) const MOUNTAIN: &str = "~basic/3";

/// The id of copy `nth` (from 0) of `key`.
pub(super) fn copy(part: &str, key: &str, nth: usize) -> SharedString {
    if nth == 0 { tile(part, key) } else { tile(part, &format!("{key}#{}", nth + 1)) }
}

/// How many copies of `key` a section draws.
fn drawn(cx: &mut VisualTestContext, part: &str, key: &str) -> usize {
    (0..).take_while(|&nth| cx.update(|window, _| window.try_find(copy(part, key, nth)).is_some())).count()
}

/// Four Bolts, two Bears, three Peaks and 14 Mountains; a Bolt and two
/// Mountains in the sideboard; a Giant of interest.
pub(super) fn burn(cx: &mut TestAppContext, fixture: &Fixture) -> (WindowHandle<DeckView>, VisualTestContext, String) {
    let key = fixture.library.new_deck("Mixed", "Burn").unwrap();
    let mut deck = fixture.deck_file(&key);
    deck.main = vec!["4 ALP:bolt".into(), "2 ALP:bear".into(), "3 ALP:peak".into()];
    deck.sideboard = vec!["1 ALP:bolt".into()];
    deck.interest = vec!["1 ALP:giant".into()];
    (deck.basics.mountain, deck.side_basics.mountain) = (14, 2);
    fixture.library.save_deck(&key, &deck).unwrap();
    let (window, mut vcx) = deck_window(cx, fixture, &key);
    draw(&mut vcx);
    (window, vcx, key)
}

pub(super) fn columns(window: WindowHandle<DeckView>, cx: &mut VisualTestContext, part: Part) -> Vec<Vec<String>> {
    let pool = window.update(cx, |v, _, _| v.pool.clone()).unwrap();
    keys(&open(window, cx).shown_layout(&pool.cards).area(part).columns)
}

fn hover(cx: &mut VisualTestContext, id: SharedString) {
    // A covered card shows its top.
    let at = cx.update(|window, _| window.find(id).bounds());
    cx.simulate_mouse_move(at.origin + point(px(20.), px(3.)), None, gpui_kit::Modifiers::default());
    draw(cx);
}

pub(super) fn save(cx: &mut VisualTestContext) {
    cx.executor().advance_clock(SAVE_DELAY + Duration::from_millis(10));
    cx.run_until_parked();
}

#[gpui_kit::test]
fn every_section_draws_as_many_cards_as_the_deck_has(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    let deck = open(window, cx);
    for (part, id) in [(Part::Main, "main"), (Part::Sideboard, "side"), (Part::Interest, "interest")] {
        let cards: usize =
            [BOLT, "ALP:bear", "ALP:peak", "ALP:giant", MOUNTAIN].map(|key| drawn(cx, id, key)).iter().sum();
        assert_eq!(cards, deck.part_count(part), "{id}");
    }
    assert_eq!((drawn(cx, "main", BOLT), drawn(cx, "main", MOUNTAIN)), (4, 14));
    // On top of each other, the last whole; in a tall pile as far apart.
    let at = |cx: &mut VisualTestContext, key: &str, nth: usize| {
        cx.update(|window, _| window.find(copy("main", key, nth)).bounds())
    };
    let bolts: Vec<_> = (0..4).map(|nth| at(cx, BOLT, nth)).collect();
    assert!(bolts.windows(2).all(|two| two[0].bottom() == two[1].top() && two[0].left() == two[1].left()));
    let line = bolts[0].size.height;
    assert!(bolts[1].size.height == line && bolts[3].size.height > line * 4.);
    assert_eq!(at(cx, MOUNTAIN, 0).size.height, line, "its name shows whole");
    assert_eq!(at(cx, MOUNTAIN, 5).size.height, line, "and so does every copy's");
    // The three sections of a deck of 1000 cards still draw.
    window
        .update(cx, |v, _, cx| {
            v.edit(cx, |deck, _| {
                deck.main = (0..4).map(|n| format!("250 GONE:c{n}")).collect();
                Ok(())
            })
        })
        .unwrap()
        .unwrap();
    draw(cx);
    let some = drawn(cx, "main", "GONE:c0");
    assert!((50..=100).contains(&some), "{some}");
}

#[gpui_kit::test]
fn one_of_four_is_dragged_and_the_file_remembers_where(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, key) = burn(cx, &fixture);
    let cx = &mut cx;
    drag(cx, copy("main", BOLT, 1), ("main-end", 1usize));
    let want = [
        vec!["3 ALP:bolt"],
        vec!["2 ALP:bear", "1 ALP:bolt"],
        vec!["3 ALP:peak"],
        vec!["8 Mountain"],
        vec!["6 Mountain"],
    ];
    assert_eq!(columns(window, cx, Part::Main), want);
    // Another one, and a Mountain, to columns of their own.
    drag(cx, copy("main", BOLT, 0), "main-new");
    drag(cx, copy("main", MOUNTAIN, 9), "main-new");
    let want = [
        vec!["2 ALP:bolt"],
        vec!["2 ALP:bear", "1 ALP:bolt"],
        vec!["3 ALP:peak"],
        vec!["8 Mountain"],
        vec!["5 Mountain"],
        vec!["1 ALP:bolt"],
        vec!["1 Mountain"],
    ];
    assert_eq!(columns(window, cx, Part::Main), want);
    assert_eq!((drawn(cx, "main", BOLT), drawn(cx, "main", MOUNTAIN)), (4, 14));
    // To the sideboard: that one, the others stay where they are.
    drag(cx, copy("main", BOLT, 2), "side-new");
    let want = [["2 ALP:bolt"], ["2 ALP:bear"], ["3 ALP:peak"], ["8 Mountain"], ["5 Mountain"], ["1 ALP:bolt"]];
    assert_eq!(columns(window, cx, Part::Main)[..6], want);
    assert_eq!(open(window, cx).count_of(Part::Sideboard, BOLT), 2);
    // Saved with one line for each card, and read back.
    save(cx);
    let file = fixture.deck_file(&key);
    assert!(file.main.contains(&"3 ALP:bolt".to_owned()), "{:?}", file.main);
    let pool = window.update(cx, |v, _, _| v.pool.clone()).unwrap();
    assert_eq!(keys(&file.shown_layout(&pool.cards).main.columns), columns(window, cx, Part::Main));
    // A count changed in the file: the new copies join the largest pile.
    let mut other = file.clone();
    other.main.iter_mut().for_each(|line| *line = line.replace("3 ALP:bolt", "5 ALP:bolt"));
    fixture.library.save_deck(&key, &other).unwrap();
    assert_eq!(keys(&fixture.deck_file(&key).shown_layout(&pool.cards).main.columns)[0], ["4 ALP:bolt"]);
}

#[gpui_kit::test]
fn copies_lie_anywhere_in_a_free_section(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, key) = burn(cx, &fixture);
    let cx = &mut cx;
    pick_free(cx, "main");
    assert_eq!((drawn(cx, "main", BOLT), drawn(cx, "main", MOUNTAIN)), (4, 14));
    let from = cx.update(|window, _| window.find(copy("main", BOLT, 0)).bounds().origin) + point(px(20.), px(5.));
    let field = cx.update(|window, _| window.find("main-free").bounds());
    let to = field.origin + point(px(900.), px(250.));
    cx.update(|window, cx| window.drag(from, to, cx));
    draw(cx);
    let pool = window.update(cx, |v, _, _| v.pool.clone()).unwrap();
    let bolts = |deck: &DeckFile| -> Vec<(f32, f32)> {
        let shown = deck.shown_layout(&pool.cards);
        let bolt = Slot::Card(BOLT.into());
        shown.main.places.iter().filter(|(slot, ..)| *slot == bolt).map(|(_, x, y)| (x.round(), y.round())).collect()
    };
    let now = bolts(&open(window, cx));
    assert_eq!(now[..3], [(0., 48.), (0., 72.), (0., 96.)], "the other three stay");
    assert!(now[3].0 > 750. && now[3].1 > 200., "{now:?}");
    save(cx);
    assert_eq!(bolts(&fixture.deck_file(&key)), now);
    // Dropped on another card of the section, it lies there too.
    let onto = cx.update(|window, _| window.find(copy("main", "ALP:bear", 1)).bounds().center());
    let from = cx.update(|window, _| window.find(copy("main", BOLT, 3)).bounds().center());
    cx.update(|window, cx| window.drag(from, onto, cx));
    draw(cx);
    assert!(open(window, cx).layout.main.keeps_places());
    assert_ne!(bolts(&open(window, cx))[3], now[3]);
}

#[gpui_kit::test]
fn the_card_under_the_pointer_has_minus_and_plus(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    let steps = |cx: &mut VisualTestContext, id: SharedString| {
        cx.update(|window, _| window.within(id).try_find("plus").is_some())
    };
    for nth in 0..4 {
        assert!(!steps(cx, copy("main", BOLT, nth)), "none before the pointer comes");
    }
    // A Bolt apart from the others: it, and no other, takes the clicks.
    drag(cx, copy("main", BOLT, 3), "main-new");
    hover(cx, copy("main", BOLT, 3));
    assert!(steps(cx, copy("main", BOLT, 3)) && !steps(cx, copy("main", BOLT, 0)));
    cx.update(|window, cx| window.within(copy("main", BOLT, 3)).click("plus", cx));
    draw(cx);
    assert_eq!(columns(window, cx, Part::Main).last().unwrap(), &["2 ALP:bolt"]);
    // A covered card shows enough for the buttons, and they stay while the
    // pointer is on them.
    hover(cx, copy("main", MOUNTAIN, 4));
    let minus = cx.update(|window, _| window.within(copy("main", MOUNTAIN, 4)).find("minus").bounds());
    let card = cx.update(|window, _| window.find(copy("main", MOUNTAIN, 4)).bounds());
    assert!(minus.bottom() <= card.bottom(), "{minus:?} {card:?}");
    let low = point(minus.center().x, minus.bottom() - px(2.));
    cx.simulate_mouse_move(low, None, gpui_kit::Modifiers::default());
    draw(cx);
    assert!(steps(cx, copy("main", MOUNTAIN, 4)), "still that card's");
    for left in [13, 12] {
        cx.simulate_click(low, gpui_kit::Modifiers::default());
        draw(cx);
        assert_eq!(open(window, cx).basics.mountain, left);
    }
    // Delete takes the one under the pointer.
    hover(cx, copy("main", BOLT, 3));
    window.update(cx, |v, window, cx| v.keys.focus(window, cx)).unwrap();
    cx.simulate_keystrokes("delete");
    draw(cx);
    assert_eq!(columns(window, cx, Part::Main).last().unwrap(), &["1 ALP:bolt"]);
    assert_eq!(open(window, cx).count_of(Part::Main, BOLT), 4);
    // Away from the cards there are none.
    cx.simulate_mouse_move(point(px(2.), px(2.)), None, gpui_kit::Modifiers::default());
    draw(cx);
    assert!((0..4).all(|nth| !steps(cx, copy("main", BOLT, nth))));
}

#[gpui_kit::test]
fn the_menu_and_a_double_click_act_on_that_copy(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    // Add Copy, Add up to 4 copies, Remove This Copy, Remove All Copies.
    let menu = |cx: &mut VisualTestContext, id: SharedString, item: usize| {
        cx.update(|window, cx| window.right_click(id, cx));
        draw(cx);
        cx.update(|window, cx| window.within("popup-menu").click(item, cx));
        draw(cx);
    };
    drag(cx, copy("main", BOLT, 0), "main-new");
    menu(cx, copy("main", BOLT, 3), 2);
    assert_eq!(columns(window, cx, Part::Main).last().unwrap(), &["2 ALP:bolt"]);
    menu(cx, copy("main", BOLT, 0), 4);
    assert_eq!(columns(window, cx, Part::Main)[0], ["2 ALP:bolt"]);
    cx.update(|window, cx| window.double_click(copy("main", BOLT, 3), cx));
    draw(cx);
    assert_eq!(columns(window, cx, Part::Main).last().unwrap(), &["1 ALP:bolt"]);
    assert_eq!(open(window, cx).count_of(Part::Sideboard, BOLT), 2);
    // A basic land goes across too, one of them.
    cx.update(|window, cx| window.double_click(copy("side", MOUNTAIN, 1), cx));
    draw(cx);
    let deck = open(window, cx);
    assert_eq!((deck.basics.mountain, deck.side_basics.mountain), (15, 1));
    menu(cx, copy("main", MOUNTAIN, 0), 5);
    assert_eq!((open(window, cx).basics.mountain, drawn(cx, "main", MOUNTAIN)), (0, 0));
    // A click on its own changes nothing.
    let before = open(window, cx);
    click(cx, copy("main", BOLT, 0));
    assert_eq!(open(window, cx), before);
}

#[gpui_kit::test]
fn a_deck_file_from_before_opens_with_its_copies_together(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let key = fixture.library.new_deck("Mixed", "Old").unwrap();
    let path = crate::deck_view::deck_path(fixture.library.root(), &key);
    let old = "name = \"Old\"\nmain = [\"4 ALP:bolt\", \"2 ALP:bear\"]\n\n[basics]\nmountain = 14\n\n[layout.main]\nsort = \
               \"custom\"\ncolumns = [[\"ALP:bear\", { basic = \"Mountain\" }], [], [\"ALP:bolt\"]]\n";
    std::fs::write(&path, old).unwrap();
    let (window, mut cx) = deck_window(cx, &fixture, &key);
    let cx = &mut cx;
    draw(cx);
    let want = [vec!["2 ALP:bear", "14 Mountain"], vec![], vec!["4 ALP:bolt"]];
    assert_eq!(columns(window, cx, Part::Main), want);
    assert_eq!((drawn(cx, "main", BOLT), drawn(cx, "main", MOUNTAIN)), (4, 14));
    // Edited without splitting them up, each is still named once.
    window.update(cx, |v, _, cx| v.add_card("ALP:bear", Part::Main, cx).unwrap()).unwrap();
    save(cx);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("3 ALP:bear") && text.matches("ALP:bolt").count() == 2, "{text}");
    assert_eq!(text.matches("Mountain").count(), 1, "{text}");
}
