//! What both builders' window tests check of a section's top row.
use super::header::{LAYOUT_ICON, SORT_ICON, SUGGEST_ICON};
use gpui_kit::assets::IconName;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AssetSource as _, Bounds, ElementId, Pixels, SharedString, VisualTestContext, px};

fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
}

fn dropdown(what: &str, part: &str) -> ElementId {
    SharedString::from(format!("{what}-{part}")).into()
}

/// Picks item `item` of the Sort dropdown of section `part`, by mouse: mana
/// value, color or custom.
pub(crate) fn pick_sort(cx: &mut VisualTestContext, part: &str, item: usize) {
    pick(cx, dropdown("sort", part), item);
}

/// Picks item `item` of its Layout dropdown: columns or free.
pub(crate) fn pick_layout(cx: &mut VisualTestContext, part: &str, item: usize) {
    pick(cx, dropdown("layout", part), item);
}

/// Arranges `part` by hand and freely, with both dropdowns.
pub(crate) fn pick_free(cx: &mut VisualTestContext, part: &str) {
    pick_sort(cx, part, 2);
    pick_layout(cx, part, 1);
}

fn pick(cx: &mut VisualTestContext, dropdown: ElementId, item: usize) {
    cx.update(|window, cx| window.click(dropdown, cx));
    draw(cx);
    cx.update(|window, cx| window.within("popup-menu").click(item, cx));
    draw(cx);
    assert!(cx.update(|window, _| window.try_find("popup-menu").is_none()), "closed once picked");
}

/// The main deck's top row as drawn.
pub(crate) struct Row {
    pub sort: Bounds<Pixels>,
    pub icon: Bounds<Pixels>,
    pub suggest: Bounds<Pixels>,
    pub height: Pixels,
    pub one_line: bool,
}

/// A control is never blank: it has its words, or an icon inside it that
/// the app ships.
fn assert_not_blank(id: &'static str, control: &Bounds<Pixels>, icon: IconName, cx: &mut VisualTestContext) {
    let path = icon.path();
    match cx.debug_bounds(id) {
        Some(drawn) if control.contains(&drawn.center()) => {
            assert!(drawn.size.width >= px(10.) && drawn.size.height >= px(10.), "{id}: {drawn:?}");
            assert!(
                crate::icons::Assets.load(&path).unwrap().is_some_and(|svg| !svg.is_empty()),
                "{path} isn't shipped"
            );
        }
        _ => assert!(control.size.width >= px(60.), "{id}: neither words nor an icon: {control:?}"),
    }
}

/// Measures the main deck's top row. However narrow it is, its parts are
/// in order, inside the section, none overlaps another and none is blank.
pub(crate) fn main_row(cx: &mut VisualTestContext) -> Row {
    draw(cx);
    let mut find = |id: ElementId| cx.update(|window, _| window.find(id).bounds());
    let area = find("main-area".into());
    let row = find("main-header".into());
    let mut parts = vec![find("main-title".into()), find(dropdown("sort", "main"))];
    parts.extend((0..5usize).map(|i| find(("land-icon", i).into())));
    parts.push(find("suggest-lands".into()));
    // Quick add and Layout, in a constructed deck.
    parts.extend(cx.update(|window, _| window.try_find("quick-place-main").map(|place| place.bounds())));
    let layout = cx.update(|window, _| window.try_find(dropdown("layout", "main")).map(|it| it.bounds()));
    parts.extend(layout);
    let what = |i: usize| ["title", "sort", "W", "U", "B", "R", "G", "suggest", "quick add", "layout"][i];
    for (i, part) in parts.iter().enumerate() {
        let inside = part.left() >= row.left()
            && part.right() <= row.right().min(area.right() - px(12.))
            && part.top() >= row.top() - px(0.5)
            && part.bottom() <= row.bottom() + px(0.5);
        assert!(inside, "{} is cut off: {part:?} in {row:?}", what(i));
        for (j, other) in parts.iter().enumerate().skip(i + 1) {
            assert!(!part.intersects(other), "{} overlaps {}: {part:?} {other:?}", what(i), what(j));
        }
    }
    assert_not_blank("sort-button-main-icon", &parts[1], SORT_ICON, cx);
    if let Some(layout) = &layout {
        assert_not_blank("layout-button-main-icon", layout, LAYOUT_ICON, cx);
        // After Sort in the row, where that is one.
        parts.pop();
        parts.insert(2, *layout);
    }
    let suggest = parts[7 + usize::from(layout.is_some())];
    assert_not_blank("suggest-icon", &suggest, SUGGEST_ICON, cx);
    let middle = |part: &Bounds<Pixels>| f32::from(part.center().y);
    let one_line = parts.iter().all(|part| (middle(part) - middle(&parts[0])).abs() <= 1.)
        && parts.windows(2).all(|two| two[0].right() <= two[1].left());
    Row { sort: parts[1], icon: parts[2 + usize::from(layout.is_some())], suggest, height: row.size.height, one_line }
}
