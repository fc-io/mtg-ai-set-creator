//! Imported card comparisons in a real workspace. Synthetic images only.
use crate::card_tab::{CardTab, CardView};
use crate::workspace::{
    Workspace,
    set_views_tests::{open_on, set_folder},
};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Entity, TestAppContext, VisualTestContext, px, size};
use std::fs;

const FIRST: &str = "name = 'First'\ncard_image = 'source.png'\ntype_line = 'Creature'\n";
const SECOND: &str = "name = 'Second'\ncard_image = 'other.png'\n";

fn open(ws: &Entity<Workspace>, name: &str, cx: &mut VisualTestContext) -> Entity<CardTab> {
    let tab = ws.update_in(cx, |ws, window, cx| {
        ws.open_path(ws.root(cx).join(format!("card/{name}.toml")), window, cx);
        ws.active_card_tab().unwrap().clone()
    });
    cx.run_until_parked();
    tab
}

fn view(tab: &Entity<CardTab>, cx: &mut VisualTestContext) -> CardView {
    tab.read_with(cx, |tab, _| tab.view())
}

#[gpui_kit::test]
fn original_and_preview_follow_navigation_without_writing_the_source(cx: &mut TestAppContext) {
    let dir = set_folder("name='Demo'", &[("one", FIRST), ("two", SECOND), ("plain", "name='Plain'")]);
    let path = dir.path().join("source.png");
    image::RgbImage::from_pixel(63, 88, image::Rgb([43, 94, 152])).save(&path).unwrap();
    let source = fs::read(&path).unwrap();
    let (ws, cx) = open_on(dir.path(), cx);
    cx.simulate_resize(size(px(1500.), px(980.)));
    let one = open(&ws, "one", cx);
    assert_eq!(view(&one, cx), CardView::Original);
    cx.update(|window, cx| window.click("view-preview", cx));
    assert_eq!(view(&one, cx), CardView::Preview);
    let two = open(&ws, "two", cx);
    assert_eq!(view(&two, cx), CardView::Preview);
    cx.update(|window, cx| window.click("view-original", cx));
    assert_eq!(view(&two, cx), CardView::Original);
    assert_eq!(view(&open(&ws, "plain", cx), cx), CardView::Preview);
    assert!(cx.debug_bounds("view-original").is_none());
    open(&ws, "one", cx);
    assert_eq!(view(&one, cx), CardView::Original);
    assert!(!one.read_with(cx, |v, _| v.has_written()));
    assert_eq!(fs::read_to_string(dir.path().join("card/one.toml")).unwrap(), FIRST);
    assert_eq!(fs::read(&path).unwrap(), source);
}

#[gpui_kit::test]
fn edits_show_native_but_do_not_take_focus_from_toml_or_remove_the_original(cx: &mut TestAppContext) {
    let dir = set_folder("name='Demo'", &[("one", FIRST)]);
    let (ws, cx) = open_on(dir.path(), cx);
    let tab = open(&ws, "one", cx);
    let art = format!("{FIRST}art = 'painting.png'\n");
    tab.update_in(cx, |tab, window, cx| tab.set_text(&art, window, cx));
    assert_eq!(view(&tab, cx), CardView::Preview);
    let edited = format!("{art}power = '3'\ntoughness = '4'\n");
    tab.update_in(cx, |tab, window, cx| {
        tab.set_view(CardView::Original, window, cx);
        tab.set_view(CardView::Toml, window, cx);
        tab.set_text(&edited, window, cx);
        assert_eq!(tab.view(), CardView::Toml);
        tab.toggle_view(window, cx);
        assert_eq!(tab.view(), CardView::Preview);
        assert_eq!(tab.card().unwrap().card_image.as_deref(), Some("source.png"));
        tab.write_now(cx);
        tab.set_view(CardView::Original, window, cx);
        assert_eq!(tab.view(), CardView::Original);
    });
    let text = fs::read_to_string(dir.path().join("card/one.toml")).unwrap();
    let card = card::Card::from_toml(&text).unwrap();
    assert_eq!(card.card_image.as_deref(), Some("source.png"));
    assert_eq!(card.art.as_deref(), Some("painting.png"));
    ws.update_in(cx, |ws, window, cx| ws.close_tab(ws.pane().active, window, cx));
    let reopened = open(&ws, "one", cx);
    assert_ne!(tab, reopened);
    assert_eq!(view(&reopened, cx), CardView::Original);
    reopened.read_with(cx, |v, _| assert_eq!(v.card().unwrap(), &card));
    reopened.update_in(cx, |v, window, cx| v.set_text("name='No original'", window, cx));
    assert_eq!(view(&reopened, cx), CardView::Preview);
}

#[gpui_kit::test]
fn numbering_keeps_original_but_an_external_rules_edit_reveals_preview(cx: &mut TestAppContext) {
    let dir = set_folder("name='Demo'", &[("one", FIRST)]);
    let (ws, cx) = open_on(dir.path(), cx);
    let tab = open(&ws, "one", cx);
    let path = dir.path().join("card/one.toml");
    let numbered = format!("{FIRST}collector_number = '17'\n");
    fs::write(&path, &numbered).unwrap();
    tab.update_in(cx, |v, w, cx| v.reload_from_disk(w, cx));
    assert_eq!(view(&tab, cx), CardView::Original);
    tab.read_with(cx, |v, _| assert_eq!(v.card().unwrap().collector_number.as_deref(), Some("17")));
    fs::write(&path, format!("{numbered}rules_text = 'Flying'\n")).unwrap();
    tab.update_in(cx, |v, w, cx| v.reload_from_disk(w, cx));
    assert_eq!(view(&tab, cx), CardView::Preview);
    assert!(!tab.read_with(cx, |v, _| v.has_written()));
}

#[gpui_kit::test]
fn missing_and_corrupt_originals_can_still_switch_to_preview(cx: &mut TestAppContext) {
    let dir = set_folder("name='Demo'", &[("one", FIRST), ("two", SECOND)]);
    fs::write(dir.path().join("other.png"), b"broken").unwrap();
    unavailable_originals_switch_to_preview(dir.path(), cx);
}

/// As Windows' short names (`RUNNER~1`) are: the folder opened isn't
/// spelled as the workspace names its root.
#[cfg(unix)]
#[gpui_kit::test]
fn unavailable_originals_in_a_set_opened_through_a_link_switch_to_preview(cx: &mut TestAppContext) {
    let dir = set_folder("name='Demo'", &[("one", FIRST), ("two", SECOND)]);
    fs::write(dir.path().join("other.png"), b"broken").unwrap();
    let links = tempfile::tempdir().unwrap();
    let link = links.path().join("set");
    std::os::unix::fs::symlink(dir.path(), &link).unwrap();
    unavailable_originals_switch_to_preview(&link, cx);
}

/// Opens the set in `folder`, whose card "one" names no file and "two" a
/// corrupt one.
fn unavailable_originals_switch_to_preview(folder: &std::path::Path, cx: &mut TestAppContext) {
    cx.update(crate::live_image::init);
    let (ws, cx) = open_on(folder, cx);
    cx.simulate_resize(size(px(1500.), px(980.)));
    // The app names a set's files from its resolved root.
    let root = ws.read_with(cx, |ws, cx| ws.root(cx));
    assert_eq!(root, card::platform::canonical(folder).unwrap());
    for name in ["one", "two"] {
        let tab = open(&ws, name, cx);
        tab.update_in(cx, |v, w, cx| v.set_view(CardView::Original, w, cx));
        cx.run_until_parked();
        assert_eq!(view(&tab, cx), CardView::Original);
        let path = tab.read_with(cx, |t, _| root.join(t.card().unwrap().card_image.as_ref().unwrap()));
        assert!(tab.read_with(cx, |_, cx| crate::live_image::unavailable(&path, cx)));
        assert!(cx.debug_bounds("original-unavailable").is_some(), "{name}: says so");
        cx.update(|window, cx| window.click("view-preview", cx));
        assert_eq!(view(&tab, cx), CardView::Preview);
    }
}
