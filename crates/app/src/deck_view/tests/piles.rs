//! Even spacing in every column, and piles of eight for what the program
//! adds: beside the cards, never between them, wherever it was added from;
//! what a person puts together stays together.
use super::copies::{BOLT, MOUNTAIN, burn, copy, save};
use super::select::{bounds, click_held, press, selected};
use super::window::{click, drag, draw, menu, open};
use super::*;
use crate::deck_sections::test_row::pick_sort;
use card::play::{DeckOp, PlayChange};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{ElementId, Modifiers, SharedString, VisualTestContext, WindowHandle, px, size};

const ISLAND: usize = 1;
const ISLANDS: &str = "~basic/1";
/// Items of the Sort dropdown.
const COLUMNS: usize = 2;
const FREE: usize = 3;
/// Items of a land icon's menu.
const ADD_FIVE: usize = 1;
const ADD_TWENTY: usize = 3;

/// A section's rows, each column as "4 bolt + 2 bear".
fn rows(window: WindowHandle<DeckView>, cx: &mut VisualTestContext, part: Part) -> Vec<Vec<String>> {
    let pool = window.update(cx, |v, _, _| v.pool.clone()).unwrap();
    rows_of(&open(window, cx), &pool.cards, part)
}

fn rows_of(deck: &DeckFile, cards: &std::collections::BTreeMap<String, card::Card>, part: Part) -> Vec<Vec<String>> {
    let shown = deck.shown_layout(cards);
    let area = shown.area(part);
    let columns = super::window::keys(&area.columns).into_iter();
    let mut columns = columns.map(|column| column.join(" + ").replace("ALP:", ""));
    let rows = area.rows.clone().unwrap_or(vec![area.columns.len()]);
    rows.iter().map(|&n| columns.by_ref().take(n).collect()).collect()
}

fn resize(cx: &mut VisualTestContext, width: f32) {
    cx.simulate_resize(size(px(width), px(4000.)));
    draw(cx);
    draw(cx);
}

/// How much each covered copy of `key` shows in its column, in points.
fn showing(cx: &mut VisualTestContext, part: &str, key: &str, n: usize) -> Vec<f32> {
    let tops: Vec<_> = (0..n).map(|nth| bounds(cx, copy(part, key, nth))).collect();
    let beside = tops.windows(2).filter(|two| two[0].left() == two[1].left());
    beside.map(|two| (two[1].top() - two[0].top()).into()).collect()
}

fn undo(window: WindowHandle<DeckView>, cx: &mut VisualTestContext) {
    window.update(cx, |v, window, cx| gpui_kit::Focusable::focus_handle(v, cx).focus(window, cx)).unwrap();
    press(cx, "secondary-z");
}

/// The Bolts, Bears, Peaks and 14 Mountains in columns of their own, and the
/// lands' piles together by hand.
fn by_hand(window: WindowHandle<DeckView>, cx: &mut VisualTestContext) {
    pick_sort(cx, "main", COLUMNS);
    assert_eq!(rows(window, cx, Part::Main), [["4 bolt", "2 bear", "3 peak", "8 Mountain", "6 Mountain"]]);
    for _ in 0..6 {
        drag(cx, copy("main", MOUNTAIN, 13), ("main-end", 3usize));
    }
    assert_eq!(rows(window, cx, Part::Main), [["4 bolt", "2 bear", "3 peak", "14 Mountain"]]);
}

#[gpui_kit::test]
fn every_covered_card_shows_as_much_however_many_there_are(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    by_hand(window, cx);
    for width in [1600., 1000.] {
        resize(cx, width);
        let line = showing(cx, "main", BOLT, 4)[0];
        assert!(line >= 15., "a name's line: {line}");
        for (key, n) in [(BOLT, 4), (MOUNTAIN, 14)] {
            let shows = showing(cx, "main", key, n);
            assert_eq!(shows.len(), n - 1);
            assert!(shows.iter().all(|strip| (strip - line).abs() < 0.6), "{width}: {shows:?}, not {line}");
        }
        // The section is as high as that makes it.
        assert!(bounds(cx, copy("main", MOUNTAIN, 13)).bottom() < bounds(cx, "main-frame").bottom());
    }
    // Filling the window too.
    resize(cx, 1600.);
    window.update(cx, |v, _, _| v.eyes.expand(Part::Main)).unwrap();
    draw(cx);
    draw(cx);
    let shows = showing(cx, "main", MOUNTAIN, 14);
    assert!(shows.iter().all(|strip| (strip - shows[0]).abs() < 0.6), "{shows:?}");
}

#[gpui_kit::test]
fn twenty_from_a_land_icon_are_piles_to_the_right_and_one_step(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, key) = burn(cx, &fixture);
    let cx = &mut cx;
    by_hand(window, cx);
    let before = open(window, cx);
    let mountain = bounds(cx, copy("main", MOUNTAIN, 13)).top();
    menu(cx, ISLAND, ADD_TWENTY);
    let want = [["4 bolt", "2 bear", "3 peak", "14 Mountain", "8 Island", "8 Island", "4 Island"]];
    assert_eq!(rows(window, cx, Part::Main), want);
    assert!(bounds(cx, copy("main", ISLANDS, 0)).left() > bounds(cx, copy("main", MOUNTAIN, 0)).right());
    assert_eq!(bounds(cx, copy("main", MOUNTAIN, 13)).top(), mountain, "nothing there moved");
    // Read again, the same: the pile of 14 isn't split.
    save(cx);
    let pool = window.update(cx, |v, _, _| v.pool.clone()).unwrap();
    assert_eq!(rows_of(&fixture.deck_file(&key), &pool.cards, Part::Main), want);
    // Five more fill the last pile, then begin one.
    menu(cx, ISLAND, ADD_FIVE);
    assert_eq!(rows(window, cx, Part::Main)[0][4..], ["8 Island", "8 Island", "8 Island", "1 Island"]);
    undo(window, cx);
    undo(window, cx);
    assert!(open(window, cx).cards() == before.cards(), "an add is one step");
    press(cx, "secondary-shift-z");
    assert_eq!(rows(window, cx, Part::Main), want);
}

#[gpui_kit::test]
fn a_gap_left_alone_stays_and_the_next_row_or_the_left_takes_them(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    by_hand(window, cx);
    // Beyond a gap of three.
    for nth in (0..4).rev() {
        let to: ElementId = if nth == 3 { "main-empty-0-7".into() } else { ("main-end", 7usize).into() };
        drag(cx, copy("main", BOLT, 0), to);
    }
    let gap = ["", "2 bear", "3 peak", "14 Mountain", "", "", "", "4 bolt"];
    assert_eq!(rows(window, cx, Part::Main), [gap]);
    let columns = window.update(cx, |v, _, _| v.drawn(Part::Main).unwrap().columns).unwrap();
    assert!((8..11).contains(&columns), "{columns}");
    menu(cx, ISLAND, ADD_TWENTY);
    assert_eq!(rows(window, cx, Part::Main), [gap.to_vec(), vec!["8 Island", "8 Island", "4 Island"]]);
    undo(window, cx);
    // Narrow: under them, in piles as many as show.
    resize(cx, 330.);
    let columns = window.update(cx, |v, _, _| v.drawn(Part::Main).unwrap().columns).unwrap();
    assert_eq!(columns, 2);
    menu(cx, ISLAND, ADD_TWENTY);
    assert_eq!(rows(window, cx, Part::Main)[1..], [vec!["8 Island", "8 Island"], vec!["4 Island"]]);
}

#[gpui_kit::test]
fn with_room_only_to_the_left_they_go_there(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    pick_sort(cx, "side", COLUMNS);
    let columns = window.update(cx, |v, _, _| v.drawn(Part::Sideboard).unwrap().columns).unwrap();
    let last = SharedString::from(format!("side-empty-0-{}", columns - 1));
    drag(cx, copy("side", BOLT, 0), last);
    for _ in 0..2 {
        drag(cx, copy("side", MOUNTAIN, 0), ("side-end", columns - 1));
    }
    let slots = vec![Slot::Basic(1); 20];
    window
        .update(cx, |v, _, cx| {
            let to = To::Own(v.drawn(Part::Sideboard));
            v.add_group(&slots, Part::Sideboard, to, cx).unwrap()
        })
        .unwrap();
    draw(cx);
    let row = &rows(window, cx, Part::Sideboard)[0];
    assert_eq!(row[columns - 4..], ["8 Island", "8 Island", "4 Island", "1 bolt + 2 Mountain"]);
    assert!(row[..columns - 4].iter().all(String::is_empty));
    let selected = window.update(cx, |v, _, _| v.group().len()).unwrap();
    assert_eq!(selected, 20, "those added are selected");
}

#[gpui_kit::test]
fn quick_add_takes_a_number_and_one_at_a_time_begins_a_new_pile(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    pick_sort(cx, "main", COLUMNS);
    let field: SharedString = "quick-add-main".into();
    click(cx, field.clone());
    cx.simulate_input("12 island");
    draw(cx);
    press(cx, "enter");
    assert_eq!(rows(window, cx, Part::Main)[0][5..], ["8 Island", "4 Island"]);
    cx.simulate_input("island");
    draw(cx);
    for _ in 0..5 {
        press(cx, "enter");
    }
    assert_eq!(rows(window, cx, Part::Main)[0][5..], ["8 Island", "8 Island", "1 Island"]);
}

#[gpui_kit::test]
fn a_persons_plus_and_drag_make_a_pile_taller_and_split_into_piles_is_asked_for(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    by_hand(window, cx);
    // + on a card adds in its pile.
    window
        .update(cx, |v, _, cx| {
            crate::deck_sections::Sections::step(v, Part::Main, &Slot::Basic(3), 0, true, cx).unwrap()
        })
        .unwrap();
    draw(cx);
    let tall = ["4 bolt", "2 bear", "3 peak", "15 Mountain"];
    assert_eq!(rows(window, cx, Part::Main), [tall]);
    // Another card added leaves it so, and so does reading it again.
    menu(cx, ISLAND, ADD_FIVE);
    let with = ["4 bolt", "2 bear", "3 peak", "15 Mountain", "5 Island"];
    assert_eq!(rows(window, cx, Part::Main), [with]);
    save(cx);
    window.update(cx, |v, _, cx| v.reread(cx)).unwrap();
    draw(cx);
    assert_eq!(rows(window, cx, Part::Main), [with]);
    let before = open(window, cx);
    // The column's menu: Select Column, and here Split into Piles.
    let of = |cx: &mut VisualTestContext, column: usize, item: usize| {
        cx.update(|window, cx| window.right_click(("main-heading", column), cx));
        draw(cx);
        let there = cx.update(|window, _| window.within("popup-menu").try_find(item).is_some());
        if there {
            cx.update(|window, cx| window.within("popup-menu").click(item, cx));
        } else {
            cx.simulate_keystrokes("escape");
        }
        draw(cx);
        there
    };
    assert!(!of(cx, 0, 1) && !of(cx, 4, 1), "nothing to split");
    assert!(of(cx, 3, 1));
    assert_eq!(rows(window, cx, Part::Main), [["4 bolt", "2 bear", "3 peak", "8 Mountain", "5 Island", "7 Mountain"]]);
    undo(window, cx);
    assert!(open(window, cx).cards() == before.cards(), "one step");
}

#[gpui_kit::test]
fn a_sorted_section_shows_its_lands_in_piles_under_one_heading(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, key) = burn(cx, &fixture);
    let cx = &mut cx;
    let text = fixture.deck_file(&key).to_toml();
    let piles = [["4 bolt", "2 bear", "3 peak", "8 Mountain", "6 Mountain"]];
    assert_eq!(rows(window, cx, Part::Main), piles);
    let (bears, first, second) = (
        bounds(cx, copy("main", "ALP:bear", 0)),
        bounds(cx, copy("main", MOUNTAIN, 0)),
        bounds(cx, copy("main", MOUNTAIN, 8)),
    );
    assert!(bears.right() < first.left() && first.right() < second.left() && first.top() == second.top());
    save(cx);
    assert_eq!(fixture.deck_file(&key).to_toml(), text, "the file isn't written for it");
    // In a narrow window they go on in the next row.
    resize(cx, 330.);
    assert!(bounds(cx, copy("main", MOUNTAIN, 8)).top() > bounds(cx, copy("main", MOUNTAIN, 7)).top());
}

#[gpui_kit::test]
fn suggest_lands_and_a_paste_make_piles_that_go_together(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    by_hand(window, cx);
    click(cx, "suggest-lands");
    let deck = open(window, cx);
    assert_eq!(deck.main_count(), 60);
    let all = rows(window, cx, Part::Main);
    // The 14 Mountains stay together, the new ones are piles.
    let new: Vec<&String> =
        all.iter().flatten().filter(|column| column.contains("Mountain") || column.contains("Forest")).collect();
    assert_eq!(new[0], "14 Mountain");
    assert!(new[1..].iter().all(|pile| pile.split(' ').next().unwrap().parse::<usize>().unwrap() <= 8), "{all:?}");
    undo(window, cx);
    cx.update(|_, cx| cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("20 Island\n4 Giant\n".into())));
    window.update(cx, |v, _, cx| v.paste(cx)).unwrap();
    draw(cx);
    let now = rows(window, cx, Part::Main);
    assert_eq!(now, [["4 bolt", "2 bear + 4 giant", "3 peak", "14 Mountain", "8 Island", "8 Island", "4 Island"]]);
}

#[gpui_kit::test]
fn in_a_free_section_they_lie_beside_the_cards(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (_, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    pick_sort(cx, "main", FREE);
    let was: Vec<_> = (0..4).map(|nth| bounds(cx, copy("main", BOLT, nth))).collect();
    let step = was[1].top() - was[0].top();
    assert!(step >= px(18.), "{step:?}");
    menu(cx, ISLAND, ADD_TWENTY);
    let islands: Vec<_> = (0..20).map(|nth| bounds(cx, copy("main", ISLANDS, nth))).collect();
    for (key, n) in [(BOLT, 4), ("ALP:bear", 2), ("ALP:peak", 3), (MOUNTAIN, 14)] {
        for nth in 0..n {
            let card = bounds(cx, copy("main", key, nth));
            assert!(islands.iter().all(|island| !island.intersects(&card)), "{key} {nth}: {card:?}");
        }
    }
    assert_eq!((0..4).map(|nth| bounds(cx, copy("main", BOLT, nth))).collect::<Vec<_>>(), was);
    let mut lefts: Vec<i32> = islands.iter().map(|island| f32::from(island.left()) as i32).collect();
    lefts.dedup();
    assert_eq!(lefts.len(), 3, "three piles: {lefts:?}");
}

#[gpui_kit::test]
fn a_section_filling_the_window_takes_them_where_it_shows(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    by_hand(window, cx);
    window.update(cx, |v, _, _| v.eyes.expand(Part::Main)).unwrap();
    draw(cx);
    draw(cx);
    menu(cx, ISLAND, ADD_TWENTY);
    assert_eq!(rows(window, cx, Part::Main)[0][4..], ["8 Island", "8 Island", "4 Island"]);
    let frame = bounds(cx, "main-frame");
    let last = bounds(cx, copy("main", ISLANDS, 19));
    assert!(last.right() <= frame.right() && last.top() < frame.bottom(), "{last:?} in {frame:?}");
}

/// Lands in piles under one heading are one column to Select Column, and lie
/// in reading order to a Shift-click.
#[gpui_kit::test]
fn select_column_and_a_range_take_the_piles_of_a_sorted_section(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, _) = burn(cx, &fixture);
    let cx = &mut cx;
    let peaks = |all: &[String]| all.iter().filter(|card| card.contains("peak")).count();
    // Three Peaks, then 8 and 6 Mountains: from any of their headings.
    for column in [2usize, 3, 4] {
        cx.update(|window, cx| window.right_click(("main-heading", column), cx));
        draw(cx);
        assert!(cx.update(|window, _| window.within("popup-menu").try_find(1usize).is_none()), "nothing to split");
        cx.update(|window, cx| window.within("popup-menu").click(0usize, cx));
        draw(cx);
        let all = selected(window, cx);
        assert_eq!((all.len(), peaks(&all)), (17, 3), "{column}: {all:?}");
    }
    // From the sixth Mountain to the tenth, over to the next pile.
    click_held(cx, copy("main", MOUNTAIN, 5), Modifiers::default());
    click_held(cx, copy("main", MOUNTAIN, 9), Modifiers::shift());
    let want: Vec<String> = (5..10).map(|nth| format!("main Mountain {nth}")).collect();
    assert_eq!(selected(window, cx), want);
    // Arranged by hand each pile is its own.
    pick_sort(cx, "main", COLUMNS);
    cx.update(|window, cx| window.right_click(("main-heading", 3usize), cx));
    draw(cx);
    cx.update(|window, cx| window.within("popup-menu").click(0usize, cx));
    draw(cx);
    assert_eq!(selected(window, cx).len(), 8);
}

/// A pile of eleven a person made stays one: read again, with Suggest Lands,
/// and when the agent changes something else.
#[gpui_kit::test]
fn a_pile_made_by_dragging_is_never_split_by_itself(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let (window, mut cx, key) = burn(cx, &fixture);
    let cx = &mut cx;
    pick_sort(cx, "main", COLUMNS);
    for nth in [8, 9, 10] {
        drag(cx, copy("main", MOUNTAIN, nth), ("main-end", 3usize));
    }
    let dragged = ["4 bolt", "2 bear", "3 peak", "11 Mountain", "3 Mountain"];
    assert_eq!(rows(window, cx, Part::Main), [dragged]);
    let read = |cx: &mut VisualTestContext| {
        window.update(cx, |v, _, cx| v.reread(cx)).unwrap();
        draw(cx);
    };
    save(cx);
    read(cx);
    assert_eq!(rows(window, cx, Part::Main), [dragged]);
    // The agent, elsewhere: another card, another section, more Mountains.
    let answer = |cx: &mut VisualTestContext, op: DeckOp| {
        let ops = vec![DeckOp::Drawn { part: Part::Main, columns: 9, points: 1500 }, op];
        fixture.library.apply(&[PlayChange::EditDeck { key: key.clone(), rename: None, ops }]).unwrap();
        read(cx);
    };
    answer(cx, DeckOp::Add { part: Part::Main, card: "ALP:bear".into(), count: 2 });
    answer(cx, DeckOp::Remove { part: Part::Sideboard, card: BOLT.into(), count: None });
    let with = ["4 bolt", "4 bear", "3 peak", "11 Mountain", "3 Mountain"];
    assert_eq!(rows(window, cx, Part::Main), [with]);
    answer(cx, DeckOp::Set { part: Part::Main, card: "Mountain".into(), count: 16 });
    assert_eq!(rows(window, cx, Part::Main)[0][3..], ["11 Mountain", "5 Mountain"]);
    click(cx, "suggest-lands");
    assert_eq!(open(window, cx).main_count(), 60);
    let all = rows(window, cx, Part::Main);
    assert!(all[0][3] == "11 Mountain" && all.iter().flatten().filter(|pile| pile.starts_with("11 ")).count() == 1);
    save(cx);
    read(cx);
    assert_eq!(rows(window, cx, Part::Main), all);
}
