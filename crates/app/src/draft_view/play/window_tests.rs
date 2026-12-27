//! The deck builder's area in a window, worked with the mouse as a person
//! would: the Sort dropdowns, drags within and between columns, to a new
//! column and to the sideboard, double-clicks, the land icons and their
//! menu.
use super::super::DraftView;
use crate::deck_sections::test_row::{main_row, pick_sort};
use card::draft::layout::{Slot, Sort};
use card::draft::{self, Draft};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{SharedString, TestAppContext, VisualTestContext, WindowHandle, px, size};
use std::path::Path;

/// A Sealed pool of the sample set in a window, its first 23 cards the deck.
fn builder(cx: &mut TestAppContext, root: &Path) -> (WindowHandle<DraftView>, VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
    });
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sample-set");
    let deal = draft::supply::sealed(&sample, "draft-night", true, Some(91), 15).unwrap();
    let root = root.to_owned();
    let window = cx.add_window(|_, cx| DraftView::new(root, cx));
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

fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
}

fn draft(window: WindowHandle<DraftView>, cx: &mut VisualTestContext) -> Draft {
    window.update(cx, |v, _, _| v.current.clone().unwrap()).unwrap()
}

fn tile(main: bool, slot: Slot) -> SharedString {
    let name = match slot {
        Slot::Card(id) => id.to_string(),
        Slot::Basic(i) => format!("~basic/{i}"),
    };
    format!("deck-tile-{}-{name}", if main { "main" } else { "side" }).into()
}

fn click(cx: &mut VisualTestContext, id: impl Into<gpui_kit::ElementId>) {
    let id = id.into();
    cx.update(|window, cx| window.click(id, cx));
    draw(cx);
}

fn drag(cx: &mut VisualTestContext, from: impl Into<gpui_kit::ElementId>, to: impl Into<gpui_kit::ElementId>) {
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
    assert_eq!(d.layout.main.columns[n], [], "an emptied column stays");
    // A double-click moves it back.
    cx.update(|window, cx| window.double_click(tile(false, last), cx));
    draw(cx);
    assert!(draft(window, cx).working.main.contains(&id));
    // Suggest Lands and Draw seven.
    click(cx, "suggest-lands");
    let d = draft(window, cx);
    assert_eq!(d.working.main.len() + d.working.basics.iter().sum::<usize>(), 40);
    click(cx, "hand");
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
    // A stack drags on to the other section, one land at a time.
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
