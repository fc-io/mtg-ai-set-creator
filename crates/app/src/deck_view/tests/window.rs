//! The deck's sections in a window, worked with the mouse as a person
//! would: the Sort dropdowns, drags within a section, to a new column and
//! between sections, a double-click, the land icons
//! and their menu, a free section, Suggest Lands and Draw Seven.
use super::*;
use crate::deck_sections::test_row::{main_row, pick_free, pick_layout, pick_sort};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{SharedString, VisualTestContext, WindowHandle, point, px, size};

pub(super) fn deck_window(
    cx: &mut TestAppContext,
    fixture: &Fixture,
    key: &str,
) -> (WindowHandle<DeckView>, VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
        crate::workspace::bind_keys(cx);
    });
    let library = fixture.library.clone();
    let window = cx.add_window(|_, cx| DeckView::new(library, key, cx));
    let mut vcx = VisualTestContext::from_window(window.into(), cx);
    vcx.simulate_resize(size(px(1600.), px(4000.)));
    draw(&mut vcx);
    (window, vcx)
}

pub(super) fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
}

pub(super) fn open(window: WindowHandle<DeckView>, cx: &mut VisualTestContext) -> DeckFile {
    window.update(cx, |v, _, _| v.open.as_ref().unwrap().deck.clone()).unwrap()
}

pub(super) fn tile(part: &str, key: &str) -> SharedString {
    format!("deck-tile-{part}-{key}").into()
}

/// Each column's cards, copies lying together as "4 ALP:bolt".
pub(super) fn keys(columns: &[Vec<Slot>]) -> Vec<Vec<String>> {
    let name = |pile: &[Slot]| match &pile[0] {
        Slot::Card(key) => format!("{} {key}", pile.len()),
        Slot::Basic(index) => format!("{} {}", pile.len(), decks::basic_name(*index)),
    };
    columns.iter().map(|col| col.chunk_by(|a, b| a == b).map(name).collect()).collect()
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
fn the_sections_sort_take_drags_and_counts_by_mouse(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let key = fixture.library.new_deck("Mixed", "Burn").unwrap();
    let (window, mut cx) = deck_window(cx, &fixture, &key);
    let cx = &mut cx;
    window
        .update(cx, |v, _, cx| {
            for (card, n) in [("ALP:bolt", 4), ("ALP:bear", 2), ("ALP:giant", 1), ("ALP:peak", 2)] {
                for _ in 0..n {
                    v.add_card(card, Part::Main, cx).unwrap();
                }
            }
        })
        .unwrap();
    draw(cx);
    let pool = window.update(cx, |v, _, _| v.pool.clone()).unwrap();
    let shown = |cx: &mut VisualTestContext| open(window, cx).shown_layout(&pool.cards);
    // The Sort dropdown: mana value, color, custom.
    for (i, sort) in [(1usize, Sort::Color), (2, Sort::Custom), (0, Sort::Cost)] {
        pick_sort(cx, "main", i);
        assert_eq!(open(window, cx).layout.main.sort, sort);
    }
    let main = |cx: &mut VisualTestContext| keys(&shown(cx).main.columns);
    assert_eq!(main(cx), [vec!["4 ALP:bolt"], vec!["2 ALP:bear"], vec!["1 ALP:giant"], vec!["2 ALP:peak"]]);
    // A copy dragged onto another card lands before it; the section is
    // Custom.
    drag(cx, tile("main", "ALP:bolt"), tile("main", "ALP:bear"));
    assert_eq!(open(window, cx).layout.main.sort, Sort::Custom);
    let want = [vec!["3 ALP:bolt"], vec!["1 ALP:bolt", "2 ALP:bear"], vec!["1 ALP:giant"], vec!["2 ALP:peak"]];
    assert_eq!(main(cx), want);
    // Under a column's last card; to a new column; an emptied column stays.
    drag(cx, tile("main", "ALP:bolt"), ("main-end", 2usize));
    drag(cx, tile("main", "ALP:giant"), "main-new");
    let want = [
        vec!["2 ALP:bolt"],
        vec!["1 ALP:bolt", "2 ALP:bear"],
        vec!["1 ALP:bolt"],
        vec!["2 ALP:peak"],
        vec!["1 ALP:giant"],
    ];
    assert_eq!(main(cx), want);
    // To another section; a double-click moves it back.
    drag(cx, tile("main", "ALP:bear"), "side-new");
    let deck = open(window, cx);
    assert_eq!((deck.count_of(Part::Main, "ALP:bear"), deck.count_of(Part::Sideboard, "ALP:bear")), (1, 1));
    cx.update(|window, cx| window.double_click(tile("side", "ALP:bear"), cx));
    draw(cx);
    let deck = open(window, cx);
    assert_eq!((deck.count_of(Part::Main, "ALP:bear"), deck.count_of(Part::Sideboard, "ALP:bear")), (2, 0));
    // To the cards of interest, then free: a stack goes where it is dropped.
    drag(cx, tile("main", "ALP:bolt"), "interest-new");
    assert_eq!(open(window, cx).count_of(Part::Interest, "ALP:bolt"), 1);
    pick_free(cx, "interest");
    let from = cx.update(|window, _| window.find(tile("interest", "ALP:bolt")).bounds().center());
    cx.update(|window, cx| window.drag(from, from + point(px(200.), px(60.)), cx));
    draw(cx);
    let (x, y) = shown(cx).interest.place_of(&Slot::Card("ALP:bolt".into())).unwrap();
    assert!((150. ..=200.).contains(&x) && y > 40., "dropped 200 to the right of where it was taken: {x} {y}");
    // Suggest Lands fills the main deck to 60; Draw Seven draws.
    click(cx, "suggest-lands");
    assert_eq!(open(window, cx).part_count(Part::Main), 60);
    window
        .update(cx, |v, _, cx| {
            v.draw_seven();
            cx.notify();
        })
        .unwrap();
    assert_eq!(window.update(cx, |v, _, _| v.hand.len()).unwrap(), 7);
    // What shows is what is saved, and what a new preview reads.
    cx.executor().advance_clock(SAVE_DELAY + Duration::from_millis(10));
    cx.run_until_parked();
    // (A free place is written to the point.)
    let saved = fixture.deck_file(&key);
    assert_eq!(saved.to_toml(), open(window, cx).to_toml());
    assert_eq!(keys(&saved.shown_layout(&pool.cards).main.columns), keys(&shown(cx).main.columns));
}

fn double_click(cx: &mut VisualTestContext, id: impl Into<gpui_kit::ElementId>) {
    let id = id.into();
    cx.update(|window, cx| window.double_click(id, cx));
    draw(cx);
}

/// Item `item` of the right-click menu of land icon `icon`: Add 1, 5, 10
/// and 20, a separator, Remove One, Remove All.
pub(super) fn menu(cx: &mut VisualTestContext, icon: usize, item: usize) {
    cx.update(|window, cx| window.right_click(("land-icon", icon), cx));
    draw(cx);
    cx.update(|window, cx| window.within("popup-menu").click(item, cx));
    draw(cx);
}

#[gpui_kit::test]
fn land_icons_add_by_double_click_drag_and_menu(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let key = fixture.library.new_deck("Mixed", "Burn").unwrap();
    let (window, mut cx) = deck_window(cx, &fixture, &key);
    let cx = &mut cx;
    window.update(cx, |v, _, cx| v.add_card("ALP:bolt", Part::Main, cx).unwrap()).unwrap();
    draw(cx);
    let added = |cx: &mut VisualTestContext| Part::ALL.map(|part| open(window, cx).basics_of(part).counts());
    let none = [0; 5];
    // Icons only, in the main deck only: no − and +.
    let area = |cx: &mut VisualTestContext, id: &'static str| cx.update(|window, _| window.find(id).bounds());
    let (main, side, interest) = (area(cx, "main-area"), area(cx, "side-area"), area(cx, "interest-area"));
    for i in 0..5usize {
        let icon = cx.update(|window, _| window.find(("land-icon", i)).bounds()).center();
        assert!(main.contains(&icon) && !side.contains(&icon) && !interest.contains(&icon));
        assert!(cx.update(|window, _| window.try_find(("basic-plus-main", i)).is_none()));
    }
    // A single click adds nothing; a double-click one.
    click(cx, ("land-icon", 3usize));
    assert_eq!(added(cx), [none; 3]);
    double_click(cx, ("land-icon", 3usize));
    double_click(cx, ("land-icon", 3usize));
    assert_eq!(added(cx), [[0, 0, 0, 2, 0], none, none]);
    // Dragged to a column of the main deck, the sideboard and the cards of
    // interest.
    drag(cx, ("land-icon", 3usize), ("main-end", 0usize));
    let pool = window.update(cx, |v, _, _| v.pool.clone()).unwrap();
    let shown = open(window, cx).shown_layout(&pool.cards);
    assert_eq!(shown.main.columns[0], [Slot::Card("ALP:bolt".into()), Slot::Basic(3)]);
    drag(cx, ("land-icon", 0usize), "side-new");
    drag(cx, ("land-icon", 1usize), "interest-new");
    assert_eq!(added(cx), [[0, 0, 0, 3, 0], [1, 0, 0, 0, 0], [0, 1, 0, 0, 0]]);
    // To a free section, where it is let go.
    pick_free(cx, "interest");
    let field = area(cx, "interest-free");
    let from = cx.update(|window, _| window.find(("land-icon", 4usize)).bounds().center());
    let to = field.origin + point(px(400.), px(60.));
    cx.update(|window, cx| window.drag(from, to, cx));
    draw(cx);
    assert_eq!(added(cx)[2], [0, 1, 0, 0, 1]);
    let (x, y) = open(window, cx).shown_layout(&pool.cards).interest.place_of(&Slot::Basic(4)).unwrap();
    assert!((250. ..400.).contains(&x) && (40. ..60.).contains(&y), "held by its middle top: {x} {y}");
    // Let go over the icons, it adds nothing.
    let before = added(cx);
    drag(cx, ("land-icon", 0usize), ("land-icon", 2usize));
    assert_eq!(added(cx), before);
    // The menu, on the main deck.
    for (item, n) in [(0, 1), (1, 6), (2, 16), (3, 36), (5, 35)] {
        menu(cx, 0, item);
        assert_eq!(added(cx)[0], [n, 0, 0, 3, 0]);
    }
    menu(cx, 0, 6);
    assert_eq!(added(cx), [[0, 0, 0, 3, 0], [1, 0, 0, 0, 0], [0, 1, 0, 0, 1]], "the main deck's Plains alone");
    menu(cx, 1, 6);
    assert_eq!(added(cx)[2], [0, 1, 0, 0, 1], "nothing to remove from the main deck: disabled");
    // Saved, each section's own.
    cx.executor().advance_clock(SAVE_DELAY + Duration::from_millis(10));
    cx.run_until_parked();
    let saved = fixture.deck_file(&key);
    assert_eq!(Part::ALL.map(|part| saved.basics_of(part).counts()), added(cx));
}

#[gpui_kit::test]
fn each_section_keeps_its_own_sort_in_the_file(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let key = fixture.library.new_deck("Mixed", "Burn").unwrap();
    let (window, mut cx) = deck_window(cx, &fixture, &key);
    let cx = &mut cx;
    for (part, item) in [("main", 1), ("side", 0), ("interest", 2)] {
        pick_sort(cx, part, item);
    }
    pick_layout(cx, "side", 1);
    pick_layout(cx, "interest", 1);
    let sorts = |deck: &DeckFile| Part::ALL.map(|part| (deck.layout.area(part).sort, deck.layout.area(part).spread));
    let want = [(Sort::Color, Spread::Columns), (Sort::Cost, Spread::Free), (Sort::Custom, Spread::Free)];
    assert_eq!(sorts(&open(window, cx)), want);
    cx.executor().advance_clock(SAVE_DELAY + Duration::from_millis(10));
    cx.run_until_parked();
    assert_eq!(sorts(&fixture.deck_file(&key)), want);
}

#[gpui_kit::test]
fn the_main_decks_top_row_gives_way_before_it_wraps(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let key = fixture.library.new_deck("Mixed", "Burn").unwrap();
    let (_, mut cx) = deck_window(cx, &fixture, &key);
    let cx = &mut cx;
    let mut at = |width: f32| {
        cx.simulate_resize(size(px(width), px(2000.)));
        // The view learns its width by drawing once.
        draw(cx);
        main_row(cx)
    };
    let full = at(1400.);
    assert!(full.one_line && full.suggest.size.width > px(60.), "Suggest Lands in words");
    let pane = at(465.);
    assert!(pane.one_line && pane.height <= px(32.), "one compact line: {:?}", pane.height);
    assert!(pane.sort.size.width < full.sort.size.width, "no more \"Sort:\"");
    assert!(pane.suggest.size.width < px(40.), "an icon");
    // Every width in between; none overlaps or is cut off (`main_row`).
    let mut lines = Vec::new();
    for width in (240..1000).step_by(20) {
        let row = at(width as f32);
        assert!(row.icon.size.width >= px(18.));
        lines.push((width, row.one_line));
    }
    let first = lines.iter().find(|(_, one)| *one).unwrap().0;
    assert!(first <= 360, "one line from {first} up");
    assert!(lines.iter().all(|&(width, one)| one == (width >= first)), "{lines:?}");
}
