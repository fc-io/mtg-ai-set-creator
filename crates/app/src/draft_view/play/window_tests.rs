//! The deck builder's area in a window, worked with the mouse as a person
//! would: the sort buttons, drags within and between columns, to a new
//! column and to the sideboard, double-clicks, the basics' − and +.
use super::super::DraftView;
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
fn the_deck_area_sorts_takes_drags_and_basics_by_mouse(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (window, mut cx) = builder(cx, folder.path());
    let cx = &mut cx;
    // The sort buttons.
    click(cx, ("sort-main", 1usize));
    assert_eq!(draft(window, cx).layout.main.sort, Sort::Color);
    click(cx, ("sort-side", 1usize));
    assert_eq!(draft(window, cx).layout.side.sort, Sort::Color);
    click(cx, ("sort-main", 0usize));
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
    // The basics: − and +, a stack in the main deck that never goes to the
    // sideboard.
    click(cx, ("basic-plus-main", 1usize));
    click(cx, ("basic-plus-main", 1usize));
    click(cx, ("basic-plus-main", 4usize));
    click(cx, ("basic-minus-main", 4usize));
    let d = draft(window, cx);
    assert_eq!(d.working.basics, [0, 2, 0, 0, 0]);
    assert!(d.layout.main.columns.iter().flatten().any(|s| *s == Slot::Basic(1)));
    drag(cx, tile(true, Slot::Basic(1)), ("side-end", 0usize));
    let d = draft(window, cx);
    assert_eq!(d.layout.find(Slot::Basic(1)).map(|(main, ..)| main), Some(true), "basics stay in the main deck");
    drag(cx, tile(true, Slot::Basic(1)), ("main-end", 0usize));
    assert_eq!(draft(window, cx).layout.main.columns[0].last(), Some(&Slot::Basic(1)));
    // Suggest lands and Draw seven.
    click(cx, "suggest");
    let d = draft(window, cx);
    assert_eq!(d.working.main.len() + d.working.basics.iter().sum::<usize>(), 40);
    click(cx, "hand");
    assert_eq!(window.update(cx, |v, _, _| v.hand.len()).unwrap(), 7);
}
