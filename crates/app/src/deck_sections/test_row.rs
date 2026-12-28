//! What both builders' window tests check of a section's top row.
use super::header::{SORT_ICON, SUGGEST_ICON};
use gpui_kit::assets::IconName;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AssetSource as _, Bounds, ElementId, Pixels, SharedString, VisualTestContext, px};

fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
}

fn dropdown(part: &str) -> ElementId {
    SharedString::from(format!("sort-{part}")).into()
}

/// Picks item `item` of the Sort dropdown of section `part`, by mouse.
pub(crate) fn pick_sort(cx: &mut VisualTestContext, part: &str, item: usize) {
    cx.update(|window, cx| window.click(dropdown(part), cx));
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
    let mut parts = vec![find("main-title".into()), find(dropdown("main"))];
    parts.extend((0..5usize).map(|i| find(("land-icon", i).into())));
    parts.push(find("suggest-lands".into()));
    // Quick add, in a constructed deck.
    parts.extend(cx.update(|window, _| window.try_find("quick-place-main").map(|place| place.bounds())));
    let what = |i: usize| ["title", "sort", "W", "U", "B", "R", "G", "suggest", "quick add"][i];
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
    assert_not_blank("suggest-icon", &parts[7], SUGGEST_ICON, cx);
    let middle = |part: &Bounds<Pixels>| f32::from(part.center().y);
    let one_line = parts.iter().all(|part| (middle(part) - middle(&parts[0])).abs() <= 1.)
        && parts.windows(2).all(|two| two[0].right() <= two[1].left());
    Row { sort: parts[1], icon: parts[2], suggest: parts[7], height: row.size.height, one_line }
}
