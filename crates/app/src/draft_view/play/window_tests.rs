//! The deck builder's area in a window, worked with the mouse as a person
//! would: the Sort dropdowns, drags within and between columns, to a new
//! column and to the sideboard, double-clicks, the land icons and their
//! menu.
use super::super::DraftView;
use crate::deck_sections::select;
use crate::deck_sections::test_row::{main_row, pick_sort};
use card::draft::layout::{Slot, Sort};
use card::draft::{self, Draft};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Modifiers, SharedString, TestAppContext, VisualTestContext, WindowHandle, point, px, size};
use std::path::Path;

/// A Sealed pool of the sample set in a window, its first 23 cards the deck.
pub(super) fn builder(cx: &mut TestAppContext, root: &Path) -> (WindowHandle<DraftView>, VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
        crate::workspace::bind_keys(cx);
    });
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sample-set");
    let deal = draft::supply::sealed(&sample, "draft-night", true, Some(91), 15).unwrap();
    let root = root.to_owned();
    let window = cx.add_window(|_, cx| DraftView::in_pane(crate::draft_view::Part::Lobby, root, None, cx));
    let mut vcx = VisualTestContext::from_window(window.into(), cx);
    vcx.simulate_resize(size(px(1500.), px(4000.)));
    window
        .update(&mut vcx, |v, _, cx| {
            v.preview = Some(deal);
            v.local = true;
            v.start(cx).unwrap();
            let pool = v.current.as_ref().unwrap().pool(0);
            v.edit_deck(cx, |b| b.main = pool[..23].to_vec()).unwrap();
        })
        .unwrap();
    draw(&mut vcx);
    (window, vcx)
}

pub(super) fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
}

pub(super) fn draft(window: WindowHandle<DraftView>, cx: &mut VisualTestContext) -> Draft {
    window.update(cx, |v, _, _| v.current.clone().unwrap()).unwrap()
}

pub(super) fn tile(main: bool, slot: Slot) -> SharedString {
    let name = match slot {
        Slot::Card(id) => id.to_string(),
        Slot::Basic(i) => format!("~basic/{i}"),
    };
    format!("deck-tile-{}-{name}", if main { "main" } else { "side" }).into()
}

pub(super) fn click(cx: &mut VisualTestContext, id: impl Into<gpui_kit::ElementId>) {
    let id = id.into();
    cx.update(|window, cx| window.click(id, cx));
    draw(cx);
}

pub(super) fn drag(
    cx: &mut VisualTestContext,
    from: impl Into<gpui_kit::ElementId>,
    to: impl Into<gpui_kit::ElementId>,
) {
    let (from, to) = (from.into(), to.into());
    cx.update(|window, cx| window.drag_to(from, to, cx));
    draw(cx);
}

#[gpui_kit::test]
fn the_deck_area_sorts_and_takes_drags_by_mouse(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (window, mut cx) = builder(cx, folder.path());
    let cx = &mut cx;
    // The Sort dropdowns.
    pick_sort(cx, "main", 1);
    assert_eq!(draft(window, cx).layout.main.sort, Sort::Color);
    pick_sort(cx, "side", 1);
    assert_eq!(draft(window, cx).layout.side.sort, Sort::Color);
    pick_sort(cx, "main", 0);
    let d = draft(window, cx);
    assert_eq!(d.layout.main.sort, Sort::Cost);
    // A card dragged onto another lands before it; the area is custom.
    let columns = d.layout.main.columns.clone();
    let (moved, onto) = (columns[1][0], columns[0][0]);
    drag(cx, tile(true, moved), tile(true, onto));
    let d = draft(window, cx);
    assert_eq!(d.layout.main.sort, Sort::Custom);
    assert_eq!(d.layout.main.columns[0][..2], [moved, onto]);
    assert_eq!(d.working.main, d.layout.main_cards(), "the deck follows the columns");
    // Under a column's last card; to a new column.
    let last = *d.layout.main.columns[0].last().unwrap();
    drag(cx, tile(true, moved), ("main-end", 0usize));
    assert_eq!(draft(window, cx).layout.main.columns[0].last(), Some(&moved));
    let n = draft(window, cx).layout.main.columns.len();
    drag(cx, tile(true, last), "main-new");
    let d = draft(window, cx);
    assert_eq!(d.layout.main.columns.len(), n + 1);
    assert_eq!(d.layout.main.columns[n], [last]);
    // To the sideboard, where it is a card of the pool, no longer the deck's.
    let Slot::Card(id) = last else { panic!() };
    drag(cx, tile(true, last), ("side-end", 0usize));
    let d = draft(window, cx);
    assert!(!d.working.main.contains(&id) && d.layout.side.columns[0].contains(&last));
    assert_eq!(d.layout.side.sort, Sort::Custom);
    assert_eq!(d.layout.main.columns.len(), n, "the last one emptied is an empty place again");
    // A double-click moves it back.
    cx.update(|window, cx| window.double_click(tile(false, last), cx));
    draw(cx);
    assert!(draft(window, cx).working.main.contains(&id));
    // Suggest Lands and Draw seven.
    click(cx, "suggest-lands");
    let d = draft(window, cx);
    assert_eq!(d.working.main.len() + d.working.basics.iter().sum::<usize>(), 40);
    click(cx, gpui_kit::SharedString::from("Draw Seven"));
    assert_eq!(window.update(cx, |v, _, _| v.hand.len()).unwrap(), 7);
}

fn double_click(cx: &mut VisualTestContext, id: impl Into<gpui_kit::ElementId>) {
    let id = id.into();
    cx.update(|window, cx| window.double_click(id, cx));
    draw(cx);
}

/// Item `item` of the right-click menu of land icon `icon`: Add 1, 5, 10
/// and 20, a separator, Remove One, Remove All.
fn menu(cx: &mut VisualTestContext, icon: usize, item: usize) {
    cx.update(|window, cx| window.right_click(("land-icon", icon), cx));
    draw(cx);
    cx.update(|window, cx| window.within("popup-menu").click(item, cx));
    draw(cx);
}

#[gpui_kit::test]
fn land_icons_add_by_double_click_drag_and_menu(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (window, mut cx) = builder(cx, folder.path());
    let cx = &mut cx;
    let added = |cx: &mut VisualTestContext| {
        let d = draft(window, cx);
        (d.working.basics, d.working.side_basics)
    };
    // Icons only, in the main deck only: no − and +.
    let main = cx.update(|window, _| window.find("main-area").bounds());
    let side = cx.update(|window, _| window.find("side-area").bounds());
    for i in 0..5usize {
        let icon = cx.update(|window, _| window.find(("land-icon", i)).bounds());
        assert!(main.contains(&icon.center()) && !side.contains(&icon.center()));
        assert!(cx.update(|window, _| window.try_find(("basic-plus-main", i)).is_none()));
    }
    // A single click adds nothing; a double-click one.
    click(cx, ("land-icon", 1usize));
    assert_eq!(added(cx).0, [0; 5]);
    double_click(cx, ("land-icon", 1usize));
    double_click(cx, ("land-icon", 1usize));
    assert_eq!(added(cx).0, [0, 2, 0, 0, 0]);
    assert!(draft(window, cx).layout.main.columns.iter().flatten().any(|s| *s == Slot::Basic(1)));
    // Dragged to a column of the main deck, and to the sideboard.
    drag(cx, ("land-icon", 1usize), ("main-end", 0usize));
    let d = draft(window, cx);
    assert_eq!((d.working.basics[1], d.layout.main.columns[0].last()), (3, Some(&Slot::Basic(1))));
    drag(cx, ("land-icon", 4usize), "side-new");
    let d = draft(window, cx);
    assert_eq!((d.working.side_basics, d.working.basics[4]), ([0, 0, 0, 0, 1], 0));
    assert_eq!(*d.layout.side.columns.last().unwrap(), [Slot::Basic(4)]);
    // Let go over the icons, it adds nothing.
    drag(cx, ("land-icon", 0usize), ("land-icon", 2usize));
    assert_eq!(added(cx), ([0, 3, 0, 0, 0], [0, 0, 0, 0, 1]));
    // A land drags on to the other section.
    drag(cx, tile(true, Slot::Basic(1)), ("side-end", 0usize));
    assert_eq!(added(cx), ([0, 2, 0, 0, 0], [0, 1, 0, 0, 1]));
    drag(cx, tile(false, Slot::Basic(1)), ("main-end", 0usize));
    // The menu, on the main deck.
    for (item, n) in [(0, 1), (1, 6), (2, 16), (3, 36), (5, 35)] {
        menu(cx, 0, item);
        assert_eq!(added(cx).0, [n, 3, 0, 0, 0]);
    }
    menu(cx, 0, 6);
    assert_eq!(added(cx), ([0, 3, 0, 0, 0], [0, 0, 0, 0, 1]), "all Plains, no other land");
    // Nothing to remove: the item is disabled.
    menu(cx, 4, 6);
    assert_eq!(added(cx), ([0, 3, 0, 0, 0], [0, 0, 0, 0, 1]), "the sideboard's Forest stays");
    // Saved, and read back.
    let d = draft(window, cx);
    assert_eq!(draft::store::read(folder.path(), &d.id).unwrap(), d);
}

#[gpui_kit::test]
fn the_main_decks_top_row_is_one_line_at_any_window(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (window, mut cx) = builder(cx, folder.path());
    let cx = &mut cx;
    let mut at = |width: f32| {
        cx.simulate_resize(size(px(width), px(4000.)));
        main_row(cx)
    };
    for width in [1900., 1440., 1000.] {
        let row = at(width);
        assert!(row.one_line && row.height <= px(32.), "{width}: {:?}", row.height);
        assert!(row.suggest.size.width > px(60.), "Suggest Lands in words");
    }
    let sort = at(1440.).sort.size.width;
    // Arranged by hand, the dropdown says so, wider than "Mana value".
    let columns = draft(window, cx).layout.main.columns;
    drag(cx, tile(true, columns[1][0]), tile(true, columns[0][0]));
    assert_eq!(draft(window, cx).layout.main.sort, Sort::Custom);
    assert!(main_row(cx).sort.size.width > sort);
    // Narrower than the window goes: it gives way, still on one line.
    for width in [700., 600., 500., 420.] {
        cx.simulate_resize(size(px(width), px(4000.)));
        assert!(main_row(cx).one_line, "{width}");
    }
}

/// How many added basics of kind `i` an area draws.
fn drawn(cx: &mut VisualTestContext, main: bool, i: usize) -> usize {
    (0..).take_while(|&nth| cx.update(|window, _| window.try_find(basic(main, i, nth)).is_some())).count()
}

fn basic(main: bool, i: usize, nth: usize) -> SharedString {
    let first = tile(main, Slot::Basic(i));
    if nth == 0 { first } else { format!("{first}#{}", nth + 1).into() }
}

#[gpui_kit::test]
fn every_added_basic_is_a_card_of_its_own(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (window, mut cx) = builder(cx, folder.path());
    let cx = &mut cx;
    window
        .update(cx, |v, _, cx| {
            v.edit_deck(cx, |b| (b.basics, b.side_basics) = ([0, 7, 0, 4, 0], [0, 2, 0, 0, 0])).unwrap()
        })
        .unwrap();
    draw(cx);
    assert_eq!((drawn(cx, true, 1), drawn(cx, true, 3), drawn(cx, false, 1)), (7, 4, 2));
    // Together, one is written for all of them, as before.
    let islands = |d: &Draft| d.layout.main.columns.iter().flatten().filter(|s| **s == Slot::Basic(1)).count();
    drag(cx, basic(true, 3, 0), ("main-end", 0usize));
    assert_eq!(islands(&draft(window, cx)), 1);
    // One of seven to a column of its own; the others stay.
    drag(cx, basic(true, 1, 4), "main-new");
    let d = draft(window, cx);
    assert_eq!(*d.layout.main.columns.last().unwrap(), [Slot::Basic(1)]);
    assert_eq!((islands(&d), d.working.basics[1], drawn(cx, true, 1)), (7, 7, 7));
    // − and + on the one under the pointer; none on a drafted card.
    let hover = |cx: &mut VisualTestContext, id: SharedString| {
        let at = cx.update(|window, _| window.find(id).bounds());
        cx.simulate_mouse_move(at.origin + gpui_kit::point(px(20.), px(3.)), None, gpui_kit::Modifiers::default());
        draw(cx);
    };
    hover(cx, basic(true, 1, 6));
    cx.update(|window, cx| window.within(basic(true, 1, 6)).click("plus", cx));
    draw(cx);
    let d = draft(window, cx);
    assert_eq!((d.layout.main.columns.last().unwrap().len(), d.working.basics[1]), (2, 8));
    cx.update(|window, cx| window.within(basic(true, 1, 6)).click("minus", cx));
    draw(cx);
    assert_eq!(draft(window, cx).working.basics[1], 7);
    let card = d.layout.side.columns.iter().flatten().find(|slot| matches!(slot, Slot::Card(_))).unwrap();
    hover(cx, tile(false, *card));
    assert!(cx.update(|window, _| window.within(tile(false, *card)).try_find("plus").is_none()));
    // A double-click moves one across.
    cx.update(|window, cx| window.double_click(basic(false, 1, 1), cx));
    draw(cx);
    let d = draft(window, cx);
    assert_eq!((d.working.basics[1], d.working.side_basics[1]), (8, 1));
    // The menu: Remove This Copy, Remove All Copies.
    for (item, left) in [(4usize, 7), (5, 0)] {
        cx.update(|window, cx| window.right_click(basic(true, 1, 0), cx));
        draw(cx);
        cx.update(|window, cx| window.within("popup-menu").click(item, cx));
        draw(cx);
        assert_eq!(draft(window, cx).working.basics[1], left);
    }
    let d = draft(window, cx);
    assert_eq!(draft::store::read(folder.path(), &d.id).unwrap(), d);
}

#[gpui_kit::test]
fn undo_takes_back_the_deck_areas_steps_and_never_a_pick(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (window, mut cx) = builder(cx, folder.path());
    let cx = &mut cx;
    let press = |cx: &mut VisualTestContext, keys: &str| {
        cx.simulate_keystrokes(keys);
        draw(cx);
    };
    window.update(cx, |v, window, cx| v.keys.focus(window, cx)).unwrap();
    let first = draft(window, cx);
    pick_sort(cx, "main", 1);
    let card = draft(window, cx).layout.main.columns[0][0];
    drag(cx, tile(true, card), "side-new");
    click(cx, "suggest-lands");
    let last = draft(window, cx);
    for _ in 0..3 {
        press(cx, "secondary-z");
    }
    assert_eq!(draft(window, cx), first);
    for _ in 0..4 {
        press(cx, "secondary-shift-z");
    }
    assert_eq!(draft(window, cx), last);
    // Saved, and there when the draft is opened again.
    assert_eq!(draft::store::read(folder.path(), &last.id).unwrap(), last);
    window.update(cx, |v, _, cx| v.back_to_lobby(cx)).unwrap();
    window
        .update(cx, |v, window, cx| {
            v.open_saved(&last.id, cx).unwrap();
            v.keys.focus(window, cx);
            cx.notify();
        })
        .unwrap();
    draw(cx);
    press(cx, "secondary-z");
    let d = draft(window, cx);
    assert_eq!((d.working.basics, d.working.main.len()), ([0; 5], 22));
    // A build saved meanwhile stays, and is no step.
    press(cx, "secondary-shift-z");
    window.update(cx, |v, _, cx| v.finish(cx).unwrap()).unwrap();
    press(cx, "secondary-z");
    press(cx, "secondary-z");
    let d = draft(window, cx);
    assert_eq!((d.builds.len(), d.working.main.len()), (1, 23));
}

#[gpui_kit::test]
fn a_card_picked_since_stays_in_the_deck_at_every_step(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (window, mut cx) = builder(cx, folder.path());
    let cx = &mut cx;
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sample-set");
    let deal = draft::supply::deal(&sample, "draft-night", true, Some(7), 15).unwrap();
    window
        .update(cx, |v, window, cx| {
            v.navigate(super::super::Page::Lobby);
            v.preview = Some(deal);
            v.start(cx).unwrap();
            v.keys.focus(window, cx);
        })
        .unwrap();
    draw(cx);
    let pick = |cx: &mut VisualTestContext| {
        let id = draft(window, cx).turn(0).unwrap().offered[0];
        window.update(cx, |v, _, cx| v.choose(id, true, cx).unwrap()).unwrap();
        draw(cx);
        id
    };
    let (a, b) = (pick(cx), pick(cx));
    drag(cx, tile(true, Slot::Card(a)), "side-new");
    let c = pick(cx);
    assert_eq!(draft(window, cx).working.main.len(), 2);
    cx.simulate_keystrokes("secondary-z");
    draw(cx);
    let d = draft(window, cx);
    assert!([a, b, c].iter().all(|id| d.working.main.contains(id)), "{:?}", d.working.main);
    assert_eq!(d.pool(0).len(), 3);
    cx.simulate_keystrokes("secondary-shift-z");
    draw(cx);
    let d = draft(window, cx);
    assert!(!d.working.main.contains(&a) && d.working.main.contains(&c) && d.working.main.len() == 2);
    // Nothing before the picks: they stay.
    for _ in 0..3 {
        cx.simulate_keystrokes("secondary-z");
        draw(cx);
    }
    assert_eq!(draft(window, cx).pool(0).len(), 3);
}

/// The pool's cards, wherever they lie, and the added basics.
fn owned(d: &Draft) -> (Vec<Slot>, usize) {
    let all = [d.copies_shown(true), d.copies_shown(false)].concat();
    let mut cards: Vec<Slot> = all.iter().map(|copy| copy.1).filter(|slot| matches!(slot, Slot::Card(_))).collect();
    cards.sort_by_key(|slot| if let Slot::Card(id) = slot { *id } else { 0 });
    (cards, d.working.basics.iter().chain(&d.working.side_basics).sum())
}

fn click_held(cx: &mut VisualTestContext, id: SharedString, held: Modifiers) {
    let at = cx.update(|window, _| window.find(id).bounds()).origin + point(px(20.), px(3.));
    cx.simulate_click(at, held);
    draw(cx);
}

#[gpui_kit::test]
fn several_cards_move_together_and_the_pool_stays_whole(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (window, mut cx) = builder(cx, folder.path());
    let cx = &mut cx;
    let (none, add) = (Modifiers::default(), Modifiers::secondary_key());
    window
        .update(cx, |v, window, cx| {
            v.edit_deck(cx, |b| b.basics = [0, 4, 0, 3, 0]).unwrap();
            v.keys.focus(window, cx);
        })
        .unwrap();
    draw(cx);
    let first = draft(window, cx);
    let whole = owned(&first);
    let group = |cx: &mut VisualTestContext| window.update(cx, |v, _, _| select::group(v)).unwrap();
    // Two of the deck, an Island and one of the sideboard, to a new column.
    let columns = |d: &Draft, main: bool| d.layout.shown(d).area(main).columns.clone();
    let (a, b) = (columns(&first, true)[0][0], columns(&first, true)[2][0]);
    let c = columns(&first, false)[1][0];
    click_held(cx, tile(true, a), none);
    click_held(cx, tile(true, b), add);
    click_held(cx, basic(true, 1, 2), add);
    click_held(cx, tile(false, c), add);
    assert_eq!(group(cx).len(), 4);
    drag(cx, tile(true, b), "main-new");
    let d = draft(window, cx);
    assert_eq!(*columns(&d, true).last().unwrap(), [a, b, Slot::Basic(1), c]);
    assert_eq!((owned(&d), d.working.main.len()), (whole.clone(), 24));
    assert_eq!(group(cx).len(), 4, "still selected");
    // The menu: Move 4 Cards to Sideboard.
    cx.update(|window, cx| window.right_click(tile(true, a), cx));
    draw(cx);
    cx.update(|window, cx| window.within("popup-menu").click(2usize, cx));
    draw(cx);
    let d = draft(window, cx);
    assert_eq!((owned(&d), d.working.main.len(), d.working.side_basics[1]), (whole.clone(), 21, 1));
    // All of a section, across and deleted: basics go, cards stay in the
    // pool.
    click_held(cx, tile(false, a), none);
    cx.simulate_keystrokes("secondary-a");
    draw(cx);
    assert_eq!(group(cx).len(), draft(window, cx).copies_shown(false).len());
    drag(cx, tile(false, a), ("main-end", 0usize));
    let d = draft(window, cx);
    assert_eq!((owned(&d), d.copies_shown(false).len()), (whole.clone(), 0));
    cx.simulate_keystrokes("delete");
    draw(cx);
    let d = draft(window, cx);
    assert_eq!((owned(&d).0, owned(&d).1), (whole.0.clone(), 6));
    assert_eq!(d.working.main.len(), 21, "back in the sideboard");
    // Copied, they are a deck list; nothing pastes into a pool.
    click_held(cx, tile(true, columns(&d, true)[1][0]), none);
    cx.simulate_keystrokes("secondary-c");
    let text = cx.read_from_clipboard().unwrap().text().unwrap();
    assert!(text.starts_with("Deck\n1 "), "{text}");
    cx.simulate_keystrokes("secondary-v");
    cx.simulate_keystrokes("secondary-x");
    draw(cx);
    assert_eq!(draft(window, cx), d);
    // Each was one step.
    for _ in 0..4 {
        cx.simulate_keystrokes("secondary-z");
        draw(cx);
    }
    assert_eq!(draft(window, cx), first);
    assert_eq!(draft::store::read(folder.path(), &first.id).unwrap(), first);
}

#[gpui_kit::test]
fn a_box_selects_in_the_deck_area_and_not_over_the_buttons(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (window, mut cx) = builder(cx, folder.path());
    let cx = &mut cx;
    let count = |cx: &mut VisualTestContext| window.update(cx, |v, _, _| v.selecting.len()).unwrap();
    let area = cx.update(|window, _| window.find("main-area").bounds());
    let above = point(area.left() + px(30.), area.top() - px(30.));
    cx.update(|window, cx| window.drag(above, area.center(), cx));
    draw(cx);
    assert_eq!(count(cx), 0, "not from above the sections");
    let last = cx.update(|window, _| window.find(("main-end", 0usize)).bounds()).center();
    cx.update(|window, cx| window.drag(last, area.origin + point(px(20.), px(60.)), cx));
    draw(cx);
    let column = draft(window, cx).layout.main.columns[0].len();
    assert_eq!(count(cx), column);
    cx.simulate_keystrokes("escape");
}

#[gpui_kit::test]
fn the_count_to_forty_comes_when_the_picks_are_done(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (window, mut cx) = builder(cx, folder.path());
    let cx = &mut cx;
    assert!(cx.debug_bounds("deck-count").is_some(), "in Sealed");
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sample-set");
    let deal = draft::supply::deal(&sample, "draft-night", true, Some(10), 15).unwrap();
    window
        .update(cx, |v, _, cx| {
            v.preview = Some(deal);
            v.local = true;
            v.start(cx).unwrap();
        })
        .unwrap();
    draw(cx);
    let mut picks = 0;
    loop {
        let done = draft(window, cx).complete();
        assert_eq!(cx.debug_bounds("deck-count").is_some(), done, "after {picks} picks");
        assert_eq!(
            window.update(cx, |v, _, _| v.can(crate::draft_view::EventCommand::DrawSeven).is_ok()).unwrap(),
            done
        );
        if done {
            break;
        }
        let next = draft(window, cx).turn(0).unwrap().offered[0];
        window.update(cx, |v, _, cx| v.choose(next, true, cx).unwrap()).unwrap();
        draw(cx);
        picks += 1;
        assert!(picks < 60, "it ends");
    }
    assert!(picks > 20, "{picks}");
}

#[gpui_kit::test]
fn splitting_the_tallest_draft_stack_keeps_the_section_height(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (window, mut cx) = builder(cx, folder.path());
    let cx = &mut cx;
    let frame = |cx: &mut VisualTestContext| cx.update(|window, _| window.find("main-frame").bounds());
    // Make a single tallest column even if the deal had tied stacks.
    let d = draft(window, cx);
    let piles = &d.layout.main.columns;
    let (at, stack) = piles.iter().enumerate().max_by_key(|(_, pile)| pile.len()).unwrap();
    let card = piles.iter().enumerate().find(|(i, pile)| *i != at && !pile.is_empty()).unwrap().1[0];
    drag(cx, tile(true, card), tile(true, stack[0]));
    let before = frame(cx);
    drag(cx, tile(true, card), "main-new");
    assert_eq!(draft(window, cx).layout.main.columns.last().unwrap(), &[card]);
    assert_eq!(frame(cx), before);
    for redo in [false, true] {
        window.update(cx, |v, _, cx| v.step_back(redo, cx)).unwrap();
        draw(cx);
        assert_eq!(frame(cx), before);
    }
}

#[gpui_kit::test]
fn a_drafts_sections_have_ready_columns_and_a_row(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (window, mut cx) = builder(cx, folder.path());
    let cx = &mut cx;
    draw(cx);
    let empty =
        |part: &str, row: usize, column: usize| -> SharedString { format!("{part}-empty-{row}-{column}").into() };
    let card = draft(window, cx).copies_shown(true)[0].1;
    drag(cx, tile(true, card), empty("main", 1, 2));
    let d = draft(window, cx);
    let area = d.layout.shown(&d).main;
    let rows = area.rows.clone().unwrap();
    assert_eq!((rows.len(), rows[1], area.columns.last().unwrap().clone()), (2, 3, vec![card]));
    // To the sideboard's row, and there it is when the draft is read again.
    drag(cx, tile(true, card), empty("side", 1, 0));
    let d = draft(window, cx);
    let area = d.layout.shown(&d).side;
    assert_eq!((area.rows.clone().unwrap()[1], area.columns.last().unwrap().clone()), (1, vec![card]));
    assert_eq!(draft::store::read(folder.path(), &d.id).unwrap(), d);
}

#[gpui_kit::test]
fn a_drafts_cards_go_left_of_and_above_the_others(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (window, mut cx) = builder(cx, folder.path());
    let cx = &mut cx;
    for main in [true, false] {
        let part = if main { "main" } else { "side" };
        window
            .update(cx, |v, window, cx| {
                v.eyes.set(main, crate::deck_sections::eye::Eye { pan: (380., 330.), zoom: 1. });
                v.keys.clone().focus(window, cx);
                cx.notify();
            })
            .unwrap();
        draw(cx);
        draw(cx);
        // Where every other card in the frame is.
        let places = |cx: &mut VisualTestContext, but: Slot| {
            let copies = draft(window, cx).copies_shown(main);
            let others = copies.into_iter().map(|copy| copy.1).filter(|slot| *slot != but);
            let at = |slot| Some((slot, cx.update(|window, _| window.try_find(tile(main, slot)))?.bounds().origin));
            let mut at: Vec<_> = others.filter_map(at).collect();
            at.sort_by_key(|(slot, _)| format!("{slot:?}"));
            at
        };
        // The last card of the shortest column: it shows.
        let d = draft(window, cx);
        let columns = d.layout.shown(&d).area(main).columns.clone();
        let shortest = columns.iter().skip(1).filter(|column| !column.is_empty()).min_by_key(|column| column.len());
        let last = *shortest.unwrap().last().unwrap();
        let before = places(cx, last);
        let to: SharedString = format!("{part}-empty--1--2").into();
        let there = cx.update(|window, _| window.find(to.clone()).bounds());
        drag(cx, tile(main, last), to);
        draw(cx);
        let d = draft(window, cx);
        let area = d.layout.shown(&d).area(main).clone();
        assert_eq!((area.sort, area.columns[0].clone(), area.rows.unwrap()[0]), (Sort::Custom, vec![last], 1));
        assert_eq!(draft::store::read(folder.path(), &d.id).unwrap(), d);
        let now = cx.update(|window, _| window.find(tile(main, last)).bounds());
        assert!((now.left() - there.left()).abs() < px(2.), "{part}: {now:?} in {there:?}");
        let still = |cx: &mut VisualTestContext, what: &str| {
            let after = places(cx, last);
            assert_eq!(after.len(), before.len(), "{part} {what}");
            for (was, is) in before.iter().zip(&after) {
                let by = is.1 - was.1;
                assert!(was.0 == is.0 && by.x.abs() < px(2.) && by.y.abs() < px(2.), "{part} {what}: {was:?} {is:?}");
            }
        };
        still(cx, "dropped");
        for (redo, what) in [(false, "undone"), (true, "again")] {
            window.update(cx, |v, _, cx| v.step_back(redo, cx)).unwrap();
            draw(cx);
            draw(cx);
            still(cx, what);
        }
    }
}

#[gpui_kit::test]
fn a_drafts_section_zooms_and_pans(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (window, mut cx) = builder(cx, folder.path());
    let cx = &mut cx;
    draw(cx);
    let card = draft(window, cx).copies_shown(true)[0].1;
    let at = |cx: &mut VisualTestContext| cx.update(|window, _| window.find(tile(true, card)).bounds());
    let was = at(cx);
    click(cx, SharedString::from("main-out"));
    click(cx, SharedString::from("main-out"));
    let small = at(cx);
    assert!((small.size.width - was.size.width * 0.8).abs() < px(1.));
    // The middle button drags it along; a card still goes where it is let
    // go.
    let button = gpui_kit::MouseButton::Middle;
    cx.simulate_mouse_down(small.center(), button, Modifiers::default());
    cx.simulate_mouse_move(small.center() + point(px(30.), px(20.)), Some(button), Modifiers::default());
    cx.simulate_mouse_up(small.center() + point(px(30.), px(20.)), button, Modifiers::default());
    draw(cx);
    assert!((at(cx).left() - small.left() - px(30.)).abs() < px(1.));
    drag(cx, tile(true, card), "side-new");
    let d = draft(window, cx);
    assert_eq!(d.layout.shown(&d).side.columns.last().unwrap(), &[card]);
}

/// Twenty Islands go in piles of eight, sorted and arranged by hand, all of
/// it one step; the drafted cards stay where they lie.
#[gpui_kit::test]
fn lands_added_at_once_are_piles_of_eight(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (window, mut cx) = builder(cx, folder.path());
    let cx = &mut cx;
    let islands = |cx: &mut VisualTestContext| -> Vec<usize> {
        let d = draft(window, cx);
        let shown = d.layout.shown(&d).main.columns;
        let of = |column: &Vec<Slot>| column.iter().filter(|slot| **slot == Slot::Basic(1)).count();
        shown.iter().map(of).filter(|&n| n > 0).collect()
    };
    menu(cx, 1, 3);
    let sorted = islands(cx);
    assert!(sorted.iter().sum::<usize>() == 20 && sorted.iter().all(|&n| n <= 8), "{sorted:?}");
    menu(cx, 1, 6);
    assert!(islands(cx).is_empty());
    // By hand: the first card to a column of its own.
    let d = draft(window, cx);
    let first = d.layout.shown(&d).main.columns[0][0];
    drag(cx, tile(true, first), "main-new");
    let before = draft(window, cx);
    assert_eq!(before.layout.main.sort, Sort::Custom);
    menu(cx, 1, 3);
    assert_eq!(islands(cx), [8, 8, 4]);
    let after = draft(window, cx);
    let there = before.layout.main.columns.len().min(after.layout.main.columns.len());
    let was = before.layout.shown(&before).main.columns;
    let now = after.layout.shown(&after).main.columns;
    assert!(was[..there].iter().all(|column| column.is_empty() || now.contains(column)), "nothing there moved");
    // Read again, the same.
    let read = draft::store::read(folder.path(), &after.id).unwrap();
    assert_eq!(read.layout.shown(&read).main, after.layout.shown(&after).main);
    window.update(cx, |v, window, cx| v.keys.focus(window, cx)).unwrap();
    cx.simulate_keystrokes("secondary-z");
    draw(cx);
    assert_eq!(draft(window, cx), before);
}

#[gpui_kit::test]
fn added_lands_are_duplicated_and_the_pools_cards_never(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (window, mut cx) = builder(cx, folder.path());
    let cx = &mut cx;
    window
        .update(cx, |v, window, cx| {
            v.edit_deck(cx, |b| b.basics = [0, 3, 0, 0, 0]).unwrap();
            v.keys.focus(window, cx);
        })
        .unwrap();
    draw(cx);
    let first = draft(window, cx);
    let card = first.layout.shown(&first).main.columns[0][0];
    let press = |cx: &mut VisualTestContext, keys: &str| {
        cx.simulate_keystrokes(keys);
        draw(cx);
    };
    // A drafted card: it says why not.
    click_held(cx, tile(true, card), Modifiers::default());
    press(cx, "secondary-d");
    assert_eq!(draft(window, cx), first);
    let error = window.update(cx, |v, _, _| v.error.clone()).unwrap().unwrap();
    assert!(error.starts_with("Only added basic lands can be duplicated"), "{error}");
    // With two Islands: those alone, again and again.
    click_held(cx, basic(true, 1, 0), Modifiers::secondary_key());
    click_held(cx, basic(true, 1, 1), Modifiers::secondary_key());
    press(cx, "secondary-d");
    let group = window.update(cx, |v, _, _| select::group(v)).unwrap();
    assert_eq!(group, [(true, Slot::Basic(1), 2), (true, Slot::Basic(1), 3)]);
    press(cx, "secondary-d");
    let d = draft(window, cx);
    assert_eq!((d.working.basics[1], owned(&d).0), (7, owned(&first).0));
    press(cx, "secondary-z");
    press(cx, "secondary-z");
    assert_eq!(draft(window, cx), first, "each one step");
}

#[gpui_kit::test]
fn an_added_land_is_the_sets_own_where_it_has_one(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let (window, mut cx) = builder(cx, dir.path());
    let cx = &mut cx;
    for land in [0usize, 1] {
        cx.update(|window, cx| window.double_click(("land-icon", land), cx));
        draw(cx);
    }
    let dealt = draft(window, cx);
    assert_eq!(dealt.working.basics, [1, 1, 0, 0, 0]);
    // The same with no Island in any pack: the set's is beside the cards.
    let mut none = dealt.clone();
    let (stem, island) = dealt.deal.basic(1).map(|(stem, card)| (stem.clone(), card.clone())).unwrap();
    none.deal.cards.remove(&stem);
    none.deal.basics.insert(stem, island);
    window
        .update(cx, |v, _, _| {
            for d in [&dealt, &none] {
                assert!(v.basic_card(d, 1).art.is_some(), "the sample set's Island");
                assert!(v.basic_card(d, 0).art.is_none(), "it has no Plains");
            }
        })
        .unwrap();
}
