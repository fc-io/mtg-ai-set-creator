//! The deck's sections in a window, worked with the mouse as a person
//! would: the sort buttons, drags within a section, to a new column and
//! between sections, a double-click, the count's − and +, the basics, a
//! free section, Suggest Lands and Draw Seven.
use super::*;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{SharedString, VisualTestContext, WindowHandle, point, px, size};

fn deck_window(cx: &mut TestAppContext, fixture: &Fixture, key: &str) -> (WindowHandle<DeckView>, VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
    });
    let library = fixture.library.clone();
    let window = cx.add_window(|_, cx| DeckView::new(library, key, cx));
    let mut vcx = VisualTestContext::from_window(window.into(), cx);
    vcx.simulate_resize(size(px(1600.), px(4000.)));
    draw(&mut vcx);
    (window, vcx)
}

fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
}

fn open(window: WindowHandle<DeckView>, cx: &mut VisualTestContext) -> DeckFile {
    window.update(cx, |v, _, _| v.open.as_ref().unwrap().deck.clone()).unwrap()
}

fn tile(part: &str, key: &str) -> SharedString {
    format!("deck-tile-{part}-{key}").into()
}

/// Each column's stacks as keys.
fn keys(columns: &[Vec<Slot>]) -> Vec<Vec<String>> {
    let name = |slot: &Slot| match slot {
        Slot::Card(key) => key.clone(),
        Slot::Basic(index) => decks::basic_name(*index).to_owned(),
    };
    columns.iter().map(|col| col.iter().map(name).collect()).collect()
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
fn the_sections_sort_take_drags_counts_and_basics_by_mouse(cx: &mut TestAppContext) {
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
    // The sort buttons: mana value, color, free, columns.
    for (i, sort) in [(1usize, Sort::Color), (3, Sort::Free), (2, Sort::Custom), (0, Sort::Cost)] {
        click(cx, ("sort-main", i));
        assert_eq!(open(window, cx).layout.main.sort, sort);
    }
    let main = |cx: &mut VisualTestContext| keys(&shown(cx).main.columns);
    assert_eq!(main(cx), [vec!["ALP:bolt"], vec!["ALP:bear"], vec!["ALP:giant"], vec!["ALP:peak"]]);
    // A stack dragged onto another lands before it; the section is Columns.
    drag(cx, tile("main", "ALP:bolt"), tile("main", "ALP:bear"));
    assert_eq!(open(window, cx).layout.main.sort, Sort::Custom);
    let empty: Vec<String> = Vec::new();
    assert_eq!(
        main(cx),
        [empty.clone(), vec!["ALP:bolt".into(), "ALP:bear".into()], vec!["ALP:giant".into()], vec!["ALP:peak".into()]]
    );
    // Under a column's last card; to a new column; an emptied column stays.
    drag(cx, tile("main", "ALP:bolt"), ("main-end", 2usize));
    drag(cx, tile("main", "ALP:giant"), "main-new");
    let want: Vec<Vec<String>> = [&[][..], &["ALP:bear"], &["ALP:bolt"], &["ALP:peak"], &["ALP:giant"]]
        .iter()
        .map(|col| col.iter().map(|key| key.to_string()).collect())
        .collect();
    assert_eq!(main(cx), want);
    // To another section, one copy moves; a double-click moves it back.
    drag(cx, tile("main", "ALP:bear"), "side-new");
    let deck = open(window, cx);
    assert_eq!((deck.count_of(Part::Main, "ALP:bear"), deck.count_of(Part::Sideboard, "ALP:bear")), (1, 1));
    cx.update(|window, cx| window.double_click(tile("side", "ALP:bear"), cx));
    draw(cx);
    let deck = open(window, cx);
    assert_eq!((deck.count_of(Part::Main, "ALP:bear"), deck.count_of(Part::Sideboard, "ALP:bear")), (2, 0));
    // The count's − and +.
    cx.update(|window, cx| window.within(tile("main", "ALP:bolt")).click("plus", cx));
    draw(cx);
    assert_eq!(open(window, cx).count_of(Part::Main, "ALP:bolt"), 5);
    cx.update(|window, cx| window.within(tile("main", "ALP:bolt")).click("minus", cx));
    draw(cx);
    assert_eq!(open(window, cx).count_of(Part::Main, "ALP:bolt"), 4);
    // Basics in the main deck and the sideboard; none for the cards of interest.
    click(cx, ("basic-plus-main", 3usize));
    click(cx, ("basic-plus-main", 3usize));
    click(cx, ("basic-minus-main", 3usize));
    click(cx, ("basic-plus-side", 0usize));
    let deck = open(window, cx);
    assert_eq!((deck.basics.mountain, deck.side_basics.plains), (1, 1));
    assert!(cx.update(|window, _| window.try_find(("basic-plus-interest", 0usize)).is_none()));
    // To the cards of interest, then free: a stack goes where it is dropped.
    drag(cx, tile("main", "ALP:bolt"), "interest-new");
    assert_eq!(open(window, cx).count_of(Part::Interest, "ALP:bolt"), 1);
    click(cx, ("sort-interest", 3usize));
    let from = cx.update(|window, _| window.find(tile("interest", "ALP:bolt")).bounds().center());
    cx.update(|window, cx| window.drag(from, from + point(px(200.), px(60.)), cx));
    draw(cx);
    let (x, y) = shown(cx).interest.place_of(&Slot::Card("ALP:bolt".into())).unwrap();
    assert!((190. ..210.).contains(&x) && y > 40., "held by its middle top, dropped 200 to the right: {x} {y}");
    // Suggest Lands fills the main deck to 60; Draw Seven draws.
    click(cx, "suggest-lands");
    assert_eq!(open(window, cx).part_count(Part::Main), 60);
    click(cx, "draw-seven");
    assert_eq!(window.update(cx, |v, _, _| v.hand.len()).unwrap(), 7);
    // What shows is what is saved, and what a new preview reads.
    cx.executor().advance_clock(SAVE_DELAY + Duration::from_millis(10));
    cx.run_until_parked();
    // (A free place is written to the point.)
    let saved = fixture.deck_file(&key);
    assert_eq!(saved.to_toml(), open(window, cx).to_toml());
    assert_eq!(keys(&saved.shown_layout(&pool.cards).main.columns), keys(&shown(cx).main.columns));
}
