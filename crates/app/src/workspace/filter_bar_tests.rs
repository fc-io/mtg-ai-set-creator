//! The shared compact card filter in a headless workspace.

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, Bounds, Modifiers, Pixels, VisualTestContext};

use super::TabItem;
use super::set_views_tests::{open_on, set_folder};
use crate::filter_bar::{Place, place};
use crate::filters::criteria::Criterion;

const ALPHA: &str = "name = \"Alpha\"\ntype_line = \"Creature — Elf\"\nrarity = \"common\"\nmana_cost = \"{G}\"\n\
                     power = \"1\"\ntoughness = \"1\"\nrules_text = \"Flying\"\n";
const BEARS: &str = "name = \"Bears\"\ntype_line = \"Creature — Bear\"\nrarity = \"common\"\nmana_cost = \"{1}{G}\"\n\
                     power = \"2\"\ntoughness = \"2\"\nflavor_text = \"Grr.\"\n";

fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
}

/// A debug selector as `debug_bounds` takes it.
fn sel(selector: String) -> &'static str {
    Box::leak(selector.into_boxed_str())
}

fn bounds(selector: &str, cx: &mut VisualTestContext) -> Option<Bounds<Pixels>> {
    cx.debug_bounds(sel(selector.to_string()))
}

fn click(selector: &str, cx: &mut VisualTestContext) {
    let at = bounds(selector, cx).unwrap_or_else(|| panic!("{selector} isn't drawn"));
    cx.simulate_click(at.center(), Modifiers::default());
    draw(cx);
}

#[gpui_kit::test]
fn the_compact_bar_includes_land_and_keeps_mana_in_more_filters(cx: &mut gpui_kit::TestAppContext) {
    let dir = set_folder("name = \"Test\"\ncode = \"TST\"\n", &[("alpha", ALPHA), ("bears", BEARS)]);
    let (workspace, cx) = open_on(dir.path(), cx);
    workspace.update_in(cx, |this, window, cx| this.open_cards(crate::set_overview::CardsFocus::Filter, window, cx));
    draw(cx);
    for key in "WUBRGMC".chars() {
        assert!(bounds(&format!("cards-filter-pip-{key}"), cx).is_some(), "{key}");
    }
    let (c, l) = (bounds("cards-filter-pip-C", cx).unwrap(), bounds("cards-filter-pip-L", cx).expect("the L pip"));
    assert_eq!((l.origin.y, l.size), (c.origin.y, c.size));
    assert!(l.origin.x > c.origin.x, "L right after C");
    // L is the Filters tab's Land.
    click("cards-filter-pip-L", cx);
    let filters = workspace.read_with(cx, |this, _| this.filters.clone());
    assert!(filters.read_with(cx, |state, _| state.filter().land));
    click("cards-filter-pip-L", cx);
    assert!(!filters.read_with(cx, |state, _| state.filter().land));
    assert!(bounds("cards-filter-mana", cx).is_none());
    assert!(bounds("cards-filter-more", cx).is_some());
}

#[gpui_kit::test]
fn more_filters_hold_every_criterion_and_count_the_hidden_ones(cx: &mut gpui_kit::TestAppContext) {
    let dir = set_folder("name = \"Test\"\ncode = \"TST\"\n", &[("alpha", ALPHA), ("bears", BEARS)]);
    let (workspace, cx) = open_on(dir.path(), cx);
    workspace.update_in(cx, |this, window, cx| this.open_cards(crate::set_overview::CardsFocus::Filter, window, cx));
    draw(cx);
    let filters = workspace.read_with(cx, |this, _| this.filters.clone());
    let shows = |criterion: Criterion, cx: &mut VisualTestContext| match place(criterion) {
        Place::Row => bounds(&format!("cards-filter-{}", criterion.id()), cx).is_some(),
        Place::RowAndMore | Place::More => bounds(&format!("cards-filter-more-{}", criterion.id()), cx).is_some(),
    };
    assert!(!shows(Criterion::RulesText, cx), "closed at first");
    click("cards-filter-more", cx);
    assert!(filters.read_with(cx, |state, _| state.more_open()));
    for criterion in Criterion::shown(false) {
        assert!(shows(criterion, cx), "{criterion:?} isn't in the bar");
    }
    // On a panel of its own, below the first row, holding every row.
    let panel = bounds("cards-filter-more-panel", cx).expect("More filters' panel");
    let toggle = bounds("cards-filter-more", cx).unwrap();
    assert!(panel.origin.y >= toggle.origin.y + toggle.size.height, "{panel:?}");
    for c in Criterion::ALL.into_iter().filter(|c| place(*c) != Place::Row) {
        let row = bounds(&format!("cards-filter-more-{}", c.id()), cx).unwrap();
        assert!(panel.contains(&row.origin) && panel.contains(&row.bottom_right()), "{c:?} outside the panel");
    }
    // Each of More filters' criteria on a row of its own, one under another.
    let rows: Vec<_> = Criterion::ALL
        .into_iter()
        .filter(|c| place(*c) != Place::Row)
        .map(|c| bounds(&format!("cards-filter-more-{}", c.id()), cx).unwrap())
        .collect();
    for pair in rows.windows(2) {
        assert_eq!(pair[0].origin.x, pair[1].origin.x);
        assert!(pair[1].origin.y >= pair[0].origin.y + pair[0].size.height, "{pair:?}");
    }
    // Vanilla, then closed: the toggle counts it and lists it.
    click("cards-filter-more-rules-2", cx);
    click("cards-filter-more", cx);
    assert!(!shows(Criterion::RulesText, cx));
    let filter = filters.read_with(cx, |state, _| state.filter().clone());
    let hidden = crate::filter_bar::hidden(&filter);
    assert_eq!(hidden, ["Rules text: Vanilla"]);
    assert_eq!(crate::filter_bar::toggle_label(false, hidden.len()), "More filters · 1 active ▾");
    // A mana value counts too: it is in More filters only.
    filters.update(cx, |state, cx| state.change(|f| (f.mana_min, f.mana_max) = (Some(2), None), cx));
    draw(cx);
    let filter = filters.read_with(cx, |state, _| state.filter().clone());
    assert_eq!(crate::filter_bar::hidden(&filter), ["Mana value: 2+", "Rules text: Vanilla"]);
    filters.update(cx, |state, cx| state.change(|f| (f.mana_min, f.mana_max) = (None, None), cx));
    // Remembered for the session: a new Cards overview opens it as left.
    click("cards-filter-more", cx);
    workspace.update_in(cx, |this, window, cx| {
        this.close_tab(0, window, cx);
        assert_eq!(this.pane().items().count(), 0);
        this.open_cards(crate::set_overview::CardsFocus::Filter, window, cx)
    });
    draw(cx);
    assert!(shows(Criterion::Art, cx), "More filters stayed open");
}

/// More filters' mana value ends are dropdowns: a click opens one, a
/// choice sets that end.
#[gpui_kit::test]
fn the_mana_value_selects_set_the_range(cx: &mut gpui_kit::TestAppContext) {
    let dir = set_folder("name = \"Test\"\ncode = \"TST\"\n", &[("alpha", ALPHA), ("bears", BEARS)]);
    let (workspace, cx) = open_on(dir.path(), cx);
    workspace.update_in(cx, |this, window, cx| this.open_cards(crate::set_overview::CardsFocus::Filter, window, cx));
    draw(cx);
    let filters = workspace.read_with(cx, |this, _| this.filters.clone());
    let range = |cx: &mut VisualTestContext| {
        filters.read_with(cx, |state, _| (state.filter().mana_min, state.filter().mana_max))
    };
    click("cards-filter-more", cx);
    // The high end, item 2 (after "to"): its 8th choice is Any, the 2nd 1.
    assert!(bounds("cards-filter-more-mana-2-1", cx).is_none(), "closed at first");
    click("cards-filter-more-mana-2", cx);
    assert!(bounds("cards-filter-more-mana-2-7", cx).is_some(), "Any is offered");
    click("cards-filter-more-mana-2-1", cx);
    assert_eq!(range(cx), (None, Some(1)));
    assert_eq!(filters.read_with(cx, |state, _| state.counts()), (1, 2), "Alpha only");
    // The low end above it takes it along.
    click("cards-filter-more-mana-0", cx);
    click("cards-filter-more-mana-0-2", cx);
    assert_eq!(range(cx), (Some(2), Some(2)));
    assert_eq!(filters.read_with(cx, |state, _| state.counts()), (1, 2), "Bears only");
    click("cards-filter-more-mana-2", cx);
    click("cards-filter-more-mana-2-7", cx);
    assert_eq!(range(cx), (Some(2), None));
}

/// How many choices the open select `selector` offers.
fn offered(selector: &str, cx: &mut VisualTestContext) -> usize {
    (0..).take_while(|n| bounds(&format!("{selector}-{n}"), cx).is_some()).count()
}

/// The Filters tab's mana value ends are the compact bar's selects: the
/// same choices, and a pick in either shows in the other.
#[gpui_kit::test]
fn the_filters_tab_has_the_bars_mana_value_selects(cx: &mut gpui_kit::TestAppContext) {
    let dir = set_folder("name = \"Test\"\ncode = \"TST\"\n", &[("alpha", ALPHA), ("bears", BEARS)]);
    let (workspace, cx) = open_on(dir.path(), cx);
    let filters = workspace.read_with(cx, |this, _| this.filters.clone());
    let range = |cx: &mut VisualTestContext| {
        filters.read_with(cx, |state, _| (state.filter().mana_min, state.filter().mana_max))
    };
    let tab = |cx: &mut VisualTestContext| {
        workspace.update_in(cx, |this, window, cx| this.open_filters(window, cx));
        draw(cx);
    };
    let bar = |cx: &mut VisualTestContext| {
        workspace
            .update_in(cx, |this, window, cx| this.open_cards(crate::set_overview::CardsFocus::Filter, window, cx));
        draw(cx);
    };
    filters.update(cx, |state, cx| state.set_more_open(true, cx));
    // Picked in the tab: the high end (its 2nd choice is 1), then a low end
    // above it, which takes it along.
    tab(cx);
    assert!(bounds("filters-mana-2-1", cx).is_none(), "closed at first");
    click("filters-mana-2", cx);
    assert_eq!(offered("filters-mana-2", cx), 8, "0 to 6 and Any");
    click("filters-mana-2-1", cx);
    assert_eq!(range(cx), (None, Some(1)));
    assert_eq!(filters.read_with(cx, |state, _| state.counts()), (1, 2), "Alpha only");
    click("filters-mana-0", cx);
    assert_eq!(offered("filters-mana-0", cx), 7, "0 to 6");
    click("filters-mana-0-2", cx);
    assert_eq!(range(cx), (Some(2), Some(2)));
    // The bar goes on from there.
    bar(cx);
    click("cards-filter-more-mana-2", cx);
    click("cards-filter-more-mana-2-7", cx);
    assert_eq!(range(cx), (Some(2), None));
    // And the tab from the bar's, a high end below taking the low end along.
    tab(cx);
    click("filters-mana-2", cx);
    click("filters-mana-2-1", cx);
    assert_eq!(range(cx), (Some(1), Some(1)));
    // A value past 6, set elsewhere, is one more choice in both.
    filters.update(cx, |state, cx| state.change(|f| f.mana_max = Some(9), cx));
    draw(cx);
    for (show, select) in
        [(&tab as &dyn Fn(&mut VisualTestContext), "filters-mana-2"), (&bar, "cards-filter-more-mana-2")]
    {
        show(cx);
        click(select, cx);
        assert_eq!(offered(select, cx), 9, "{select}");
        cx.simulate_keystrokes("escape");
        draw(cx);
        assert_eq!(offered(select, cx), 0, "{select} closed");
    }
    assert_eq!(range(cx), (Some(1), Some(9)), "looking changes nothing");
}

/// The Filters tab's selects are stops for Tab, open on Enter and pick
/// with the arrows and Enter. The tab alone in a window: its stops only.
#[gpui_kit::test]
fn the_filters_tabs_mana_value_selects_work_by_keyboard(cx: &mut gpui_kit::TestAppContext) {
    let dir = set_folder("name = \"Test\"\ncode = \"TST\"\n", &[("alpha", ALPHA)]);
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
    });
    let filters = cx.new(|_| crate::filters::FilterState::load(dir.path()));
    let window = cx.add_window(|window, cx| {
        let view = cx.new(|cx| crate::filters::FiltersView::new(dir.path(), None, filters.clone(), cx));
        gpui_kit::base::Root::new(view, window, cx)
    });
    let cx = VisualTestContext::from_window(window.into(), cx).into_mut();
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1000.), gpui_kit::px(1400.)));
    draw(cx);
    let press = |key: &str, cx: &mut VisualTestContext| {
        cx.simulate_keystrokes(key);
        cx.simulate_event(gpui_kit::KeyUpEvent { keystroke: gpui_kit::Keystroke::parse(key).unwrap() });
        draw(cx);
    };
    let range = |cx: &mut VisualTestContext| {
        filters.read_with(cx, |state, _| (state.filter().mana_min, state.filter().mana_max))
    };
    // The keymap needs a focus to start from: the first stop. Nothing
    // filters, so there is no Reset and Clear All Filters is disabled.
    cx.update(|window, cx| window.focus_next(cx));
    draw(cx);
    let opens = (0..3).any(|_| {
        press("enter", cx);
        let open = offered("filters-mana-0", cx) > 0;
        if !open {
            press("tab", cx);
        }
        open
    });
    assert!(opens, "Tab and Enter open the low end");
    press("escape", cx);
    assert_eq!(offered("filters-mana-0", cx), 0, "Escape closes it");
    // The focus is on the select again; the next stop is the high end.
    press("tab", cx);
    press("enter", cx);
    assert_eq!(offered("filters-mana-2", cx), 8, "the high end");
    press("down", cx);
    press("down", cx);
    press("enter", cx);
    assert_eq!(range(cx), (None, Some(1)), "its 2nd choice");
    // And back.
    press("shift-tab", cx);
    press("enter", cx);
    assert_eq!(offered("filters-mana-0", cx), 7, "the low end");
    press("up", cx);
    press("enter", cx);
    assert_eq!(range(cx), (Some(6), Some(6)), "its last choice, taking the high end along");
}

#[gpui_kit::test]
fn the_bar_changes_the_filters_tab_and_the_tree_count(cx: &mut gpui_kit::TestAppContext) {
    let dir = set_folder("name = \"Test\"\ncode = \"TST\"\n", &[("alpha", ALPHA), ("bears", BEARS)]);
    let (workspace, cx) = open_on(dir.path(), cx);
    workspace.update_in(cx, |this, window, cx| this.open_cards(crate::set_overview::CardsFocus::Filter, window, cx));
    draw(cx);
    let filters = workspace.read_with(cx, |this, _| this.filters.clone());
    assert_eq!(filters.read_with(cx, |state, _| state.counts()), (2, 2));
    click("cards-filter-more", cx);
    click("cards-filter-more-rules-2", cx);
    // The file tree's count, and the session's filter.
    assert_eq!(filters.read_with(cx, |state, _| state.counts()), (1, 2));
    let session = std::fs::read_to_string(dir.path().join(".mtg/session.toml")).unwrap();
    assert!(session.contains("rules_text = \"vanilla\""), "{session}");
    // The Filters tab shows it on, and a click there shows on the bar.
    workspace.update_in(cx, |this, window, cx| this.open_filters(window, cx));
    draw(cx);
    let page = workspace.read_with(cx, |this, _| {
        this.all_items().find_map(|tab| match tab {
            TabItem::Filters(view) => Some(view.clone()),
            _ => None,
        })
    });
    assert!(page.is_some());
    // The section is below the fold: scroll the page to it.
    let section = bounds("filters-rules-0", cx).expect("the Rules text section");
    cx.simulate_event(gpui_kit::ScrollWheelEvent {
        position: gpui_kit::point(section.center().x, gpui_kit::px(500.)),
        delta: gpui_kit::ScrollDelta::Pixels(gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(-600.))),
        ..Default::default()
    });
    draw(cx);
    click("filters-rules-0", cx);
    assert_eq!(filters.read_with(cx, |state, _| state.counts()), (2, 2));
    workspace.update_in(cx, |this, window, cx| this.open_cards(crate::set_overview::CardsFocus::Filter, window, cx));
    draw(cx);
    let filter = filters.read_with(cx, |state, _| state.filter().clone());
    assert!(crate::filter_bar::hidden(&filter).is_empty());
}

/// Every section of the Filters tab is in the compact bar, and every
/// criterion has a section: a criterion added to one shows in the other.
#[gpui_kit::test]
fn the_compact_bar_has_every_criterion_of_the_filters_tab(cx: &mut gpui_kit::TestAppContext) {
    let dir = set_folder("name = \"Test\"\ncode = \"TST\"\n", &[("alpha", ALPHA)]);
    let (workspace, cx) = open_on(dir.path(), cx);
    workspace.update_in(cx, |this, window, cx| this.open_filters(window, cx));
    draw(cx);
    let on_page: Vec<Criterion> =
        Criterion::ALL.into_iter().filter(|c| bounds(&format!("filters-section-{}", c.id()), cx).is_some()).collect();
    assert!(!on_page.contains(&Criterion::Set), "one set's cards have no sets to choose from");
    assert_eq!(on_page, Criterion::shown(false).collect::<Vec<_>>(), "a section per criterion");
    workspace.update_in(cx, |this, window, cx| this.open_cards(crate::set_overview::CardsFocus::Filter, window, cx));
    draw(cx);
    click("cards-filter-more", cx);
    for criterion in on_page {
        let in_row = bounds(&format!("cards-filter-{}", criterion.id()), cx).is_some();
        let in_more = bounds(&format!("cards-filter-more-{}", criterion.id()), cx).is_some();
        assert!(in_row || in_more, "the Filters tab's {} isn't in the compact bar", criterion.title());
        assert_eq!(in_more, place(criterion) != Place::Row, "{criterion:?}");
    }
}

#[gpui_kit::test]
fn the_set_tree_comparisons_and_art_tools_share_the_bar(cx: &mut gpui_kit::TestAppContext) {
    use crate::compare_view::Kind;
    let dir = set_folder("name = \"Test\"\ncode = \"TST\"\n", &[("alpha", ALPHA), ("bears", BEARS)]);
    std::fs::write(dir.path().join("goals.toml"), "preset = \"zendikar\"\nsize = 60\n").unwrap();
    let (workspace, cx) = open_on(dir.path(), cx);
    let filters = workspace.read_with(cx, |this, _| this.filters.clone());
    workspace.update_in(cx, |this, window, cx| this.open_overview(window, cx));
    draw(cx);
    click("set-filter-more", cx);
    click("set-filter-more-rules-2", cx);
    assert_eq!(filters.read_with(cx, |state, _| state.counts()), (1, 2));
    click("set-filter-more", cx);
    assert!(bounds("tree-filter-more", cx).is_none());
    click("tree-filter-toggle", cx);
    click("tree-filter-pip-L", cx);
    assert_eq!(filters.read_with(cx, |state, _| state.counts()), (0, 2));
    click("tree-filter-pip-L", cx);
    click("tree-filter-toggle", cx);
    for kind in [Kind::Creatures, Kind::ManaCosts] {
        workspace.update_in(cx, |this, window, cx| this.open_compare(kind, window, cx));
        draw(cx);
        click("compare-filter-more", cx);
        assert!(bounds("compare-filter-more-panel", cx).is_some());
        click("compare-filter-more", cx);
    }
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    card::art_styles::copy_default(&root).unwrap();
    let style_path = card::folders::art_styles_dir(&root).join("noir.toml");
    workspace.update_in(cx, |this, window, cx| this.open_path(style_path, window, cx));
    draw(cx);
    assert!(bounds("style-filter-more", cx).is_some());
    for style in [false, true] {
        workspace.update(cx, |this, cx| {
            if style {
                this.open_style_batch(None, cx);
            } else {
                this.open_missing_art(cx);
            }
        });
        draw(cx);
        let count = |cx: &mut VisualTestContext| {
            workspace.read_with(cx, |this, _| this.batch.confirm.as_ref().unwrap().missing.len())
        };
        assert_eq!(count(cx), 1);
        click("batch-filter-pip-L", cx);
        assert_eq!(count(cx), 0);
        click("batch-filter-pip-L", cx);
        assert_eq!(count(cx), 1);
        workspace.update(cx, |this, cx| {
            this.batch.confirm = None;
            cx.notify();
        });
    }
}

#[gpui_kit::test]
fn custom_type_choices_follow_the_whole_set_not_the_filtered_results(cx: &mut gpui_kit::TestAppContext) {
    use card::filter::{ALL_CUSTOM_TYPES, reserved_type};

    let dir = set_folder("name='Test'", &[("alpha", ALPHA)]);
    card::card_types::create(dir.path()).unwrap(); // Unused Fortress definition.
    let (workspace, cx) = open_on(dir.path(), cx);
    let filters = workspace.read_with(cx, |this, _| this.filters.clone());
    let custom = |cx: &mut VisualTestContext| {
        filters.read_with(cx, |state, _| {
            state.type_words().iter().filter(|w| !reserved_type(w)).cloned().collect::<Vec<_>>()
        })
    };
    let refresh = |cx: &mut VisualTestContext| {
        workspace.update_in(cx, |this, _, cx| this.refresh_entries_from(cx));
        draw(cx);
    };
    assert!(custom(cx).is_empty());
    let stone = dir.path().join("card/stone.toml");
    std::fs::write(&stone, "name='Stone'\ntype_line='Rune'\ngalder=3").unwrap();
    refresh(cx);
    assert_eq!(custom(cx), [ALL_CUSTOM_TYPES, "rune"]);
    workspace.update_in(cx, |this, window, cx| this.open_cards(crate::set_overview::CardsFocus::Filter, window, cx));
    draw(cx);
    click("cards-filter-more", cx);
    let group =
        filters.read_with(cx, |state, _| state.type_words().iter().position(|w| w == ALL_CUSTOM_TYPES).unwrap());
    click(&format!("cards-filter-more-type-{group}"), cx);
    assert_eq!(filters.read_with(cx, |state, _| state.counts()), (1, 2));
    assert_eq!(crate::filters::FilterState::load(dir.path()).filter().types, [ALL_CUSTOM_TYPES]);
    std::fs::write(dir.path().join("card/tower.toml"), "name='Tower'\ntype_line='Fortress'\ndurability=2").unwrap();
    refresh(cx);
    assert_eq!(filters.read_with(cx, |state, _| state.counts()), (2, 3));
    filters.update(cx, |state, cx| state.change(|f| f.toggle_type("rune"), cx));
    draw(cx);
    assert_eq!(custom(cx), [ALL_CUSTOM_TYPES, "fortress", "rune"]);
    assert_eq!(filters.read_with(cx, |state, _| state.counts()), (1, 3));
    std::fs::write(&stone, "name='Mark'\ntype_line='Enchantment — Rune'").unwrap();
    refresh(cx);
    assert_eq!(custom(cx), [ALL_CUSTOM_TYPES, "fortress"]);
    assert!(filters.read_with(cx, |state, _| state.filter().types.is_empty()));
    filters.update(cx, |state, cx| state.change(|f| f.toggle_type(ALL_CUSTOM_TYPES), cx));
    std::fs::remove_file(dir.path().join("card/tower.toml")).unwrap();
    refresh(cx);
    assert!(custom(cx).is_empty());
    assert_eq!(filters.read_with(cx, |state, _| state.counts()), (2, 2));
    assert!(super::load_card_filter(dir.path()).types.is_empty());
}

/// Every full page with the compact bar scrolls as one, as the Set
/// overview does: the wheel over the bar (not only over the content)
/// scrolls the page, and the bar goes up with the heading instead of
/// staying put or coming back pinned.
#[gpui_kit::test]
fn pages_with_the_bar_scroll_whole(cx: &mut gpui_kit::TestAppContext) {
    use crate::compare_view::Kind;
    let many: Vec<(String, String)> = (0..40)
        .map(|i| {
            (format!("card{i:02}"), format!("name = \"Card {i}\"\n{}", &BEARS[BEARS.find("type_line").unwrap()..]))
        })
        .collect();
    let files: Vec<(&str, &str)> = many.iter().map(|(n, t)| (n.as_str(), t.as_str())).collect();
    let dir = set_folder("name = \"Test\"\ncode = \"TST\"\n", &files);
    std::fs::write(dir.path().join("goals.toml"), "preset = \"zendikar\"\nsize = 60\n").unwrap();
    let (workspace, cx) = open_on(dir.path(), cx);
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(1200.), gpui_kit::px(640.)));
    type Open = fn(&mut super::Workspace, &mut gpui_kit::Window, &mut gpui_kit::Context<super::Workspace>);
    // With a column's 40 cards listed under its chart, so the page is
    // taller than the window.
    let pages: [(&str, Open, Option<&str>); 4] = [
        ("set-filter", |this, window, cx| this.open_overview(window, cx), None),
        ("cards-filter", |this, window, cx| this.open_cards(crate::set_overview::CardsFocus::Filter, window, cx), None),
        ("compare-filter", |this, window, cx| this.open_compare(Kind::Creatures, window, cx), Some("creature-sum-2")),
        ("compare-filter", |this, window, cx| this.open_compare(Kind::ManaCosts, window, cx), Some("mana-curve-2")),
    ];
    for (id, open, column) in pages {
        workspace.update_in(cx, open);
        draw(cx);
        if let Some(column) = column {
            click(column, cx);
        }
        let toggle = format!("{id}-more");
        let before = bounds(&toggle, cx).unwrap_or_else(|| panic!("{toggle} isn't drawn"));
        cx.simulate_event(gpui_kit::ScrollWheelEvent {
            position: before.center(),
            delta: gpui_kit::ScrollDelta::Pixels(gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(-120.))),
            ..Default::default()
        });
        draw(cx);
        // Up with the page, or out of a list's drawn items altogether.
        let after = bounds(&toggle, cx);
        let moved = after.is_none_or(|after| after.origin.y < before.origin.y - gpui_kit::px(20.));
        assert!(moved, "{toggle}: {before:?} → {after:?}");
        // Far down: the bar is gone, not pinned over the content. (This
        // set's page is barely taller than the window.)
        if id == "set-filter" {
            continue;
        }
        for _ in 0..10 {
            cx.simulate_event(gpui_kit::ScrollWheelEvent {
                position: before.center(),
                delta: gpui_kit::ScrollDelta::Pixels(gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(-400.))),
                ..Default::default()
            });
            draw(cx);
        }
        // Above the window's top, where a pinned bar never is.
        let gone = bounds(&toggle, cx).is_none_or(|b| b.bottom() <= gpui_kit::px(0.));
        assert!(gone, "{toggle} stays on screen: {:?}", bounds(&toggle, cx));
    }
}

#[gpui_kit::test]
fn a_fresh_bar_hides_nothing_and_clear_all_goes_back_to_it(cx: &mut gpui_kit::TestAppContext) {
    use card::filter::{CardFilter, ColorMode, CostMode};
    const STOMPER: &str = "name = \"Stomper\"\nlayout = \"adventure\"\nmana_cost = \"{2}{R}{G}\"\n\
        type_line = \"Creature — Giant\"\nrarity = \"rare\"\npower = \"4\"\ntoughness = \"3\"\n\
        [[faces]]\nname = \"Stomp\"\nmana_cost = \"{1}{R}\"\ntype_line = \"Instant — Adventure\"\n";
    let dir = set_folder("name = \"Test\"\ncode = \"TST\"\n", &[("alpha", ALPHA), ("stomper", STOMPER)]);
    let (workspace, cx) = open_on(dir.path(), cx);
    let filters = workspace.read_with(cx, |this, _| this.filters.clone());
    workspace.update_in(cx, |this, window, cx| this.open_cards(crate::set_overview::CardsFocus::Filter, window, cx));
    draw(cx);
    let state = |cx: &mut VisualTestContext| filters.read_with(cx, |s, _| (s.filter().clone(), s.counts()));
    assert_eq!(state(cx), (CardFilter::default(), (2, 2)));
    assert!(bounds("cards-filter-clear", cx).is_none(), "nothing to clear");
    // The pills alone filter nothing either.
    click("cards-filter-color-mode", cx);
    click("cards-filter-costs", cx);
    let (filter, counts) = state(cx);
    assert_eq!((filter.color_mode, filter.costs, counts), (ColorMode::Including, CostMode::EachFace, (2, 2)));
    assert!(bounds("cards-filter-clear", cx).is_none());
    // Including green finds the red-green card too; Exactly doesn't.
    click("cards-filter-pip-G", cx);
    assert_eq!(state(cx).1, (2, 2));
    click("cards-filter-color-mode", cx);
    assert_eq!(state(cx).1, (1, 2));
    // Each face stays when the set opens again.
    assert_eq!(super::load_card_filter(dir.path()).costs, CostMode::EachFace);
    click("cards-filter-clear", cx);
    assert_eq!(state(cx), (CardFilter::default(), (2, 2)));
    assert!(bounds("cards-filter-clear", cx).is_none());
}

/// A red creature for {0}: only its `color` says it is red.
const WHELP: &str = "name = \"Whelp\"\ntype_line = \"Creature — Dragon\"\nrarity = \"common\"\nmana_cost = \"{0}\"\n\
                     color = \"red\"\npower = \"1\"\ntoughness = \"1\"\n";
const GOLEM: &str = "name = \"Golem\"\ntype_line = \"Artifact Creature — Golem\"\nrarity = \"common\"\n\
                     mana_cost = \"{0}\"\npower = \"0\"\ntoughness = \"1\"\n";

#[gpui_kit::test]
fn a_red_zero_cost_creature_is_found_under_red_and_counted_for_the_goals(cx: &mut gpui_kit::TestAppContext) {
    let dir = set_folder("name = \"Test\"\ncode = \"TST\"\n", &[("alpha", ALPHA), ("whelp", WHELP), ("golem", GOLEM)]);
    let (workspace, cx) = open_on(dir.path(), cx);
    workspace.update_in(cx, |this, window, cx| this.open_cards(crate::set_overview::CardsFocus::Filter, window, cx));
    draw(cx);
    let (view, set_cards) = workspace.read_with(cx, |this, _| {
        let view = this.all_items().find_map(|tab| match tab {
            TabItem::Cards(view) => Some(view.clone()),
            _ => None,
        });
        (view.expect("the Cards tab"), this.set_cards.as_ref().expect("the set's cards").0.clone())
    });
    let shown = |cx: &mut VisualTestContext| view.read_with(cx, |view, cx| view.counts(cx));
    assert_eq!(shown(cx), (3, 3));
    click("cards-filter-pip-R", cx);
    assert_eq!(shown(cx), (1, 3));
    // Exactly red, too.
    click("cards-filter-color-mode", cx);
    assert_eq!(shown(cx), (1, 3));
    // Colorless is the golem alone.
    click("cards-filter-pip-R", cx);
    click("cards-filter-pip-C", cx);
    assert_eq!(shown(cx), (1, 3));
    click("cards-filter-pip-C", cx);
    // And green is the elf alone: the whelp is no other color.
    click("cards-filter-pip-G", cx);
    assert_eq!(shown(cx), (1, 3));
    // The set page counts it for red's goals: one green, one red, one
    // colorless, and the red common of mana value 0.
    set_cards.read_with(cx, |cards, _| {
        let report = cards.report();
        assert_eq!(report.colors, [0, 0, 0, 1, 1, 0, 1, 0]);
        assert_eq!((report.skeleton[3][0], report.common_curve[3][0]), (1, 1));
    });
}

#[gpui_kit::test]
fn recent_filters_replay_and_explain_refresh_without_the_agent_sidebar(cx: &mut gpui_kit::TestAppContext) {
    let dir = set_folder("name = 'Test'\ncode = 'TST'\n", &[("alpha", ALPHA), ("bears", BEARS)]);
    let cache = tempfile::tempdir().unwrap();
    let (workspace, cx) = open_on(dir.path(), cx);
    let filters = workspace.update_in(cx, |w, window, cx| {
        w.right_open = false;
        let context = w.agent_context_without_cards(cx);
        w.filters.update(cx, |s, cx| {
            s.seed_history(cache.path(), &context, "creatures");
            s.change(|f| f.colors = "R".into(), cx);
        });
        w.filter.update(cx, |input, cx| input.set_value("alpha", window, cx));
        w.search_changed(cx);
        w.filters.clone()
    });
    let settle = |cx: &mut VisualTestContext| {
        for _ in 0..3 {
            draw(cx);
        }
    };
    settle(cx);
    let search = bounds("tree-search", cx).unwrap();
    assert!(bounds("recent-filters", cx).is_none(), "no history beside the file search");
    click("tree-filter-toggle", cx);
    let history = bounds("recent-filters", cx).expect("the sidebar's compact card filters");
    assert!(history.top() >= search.bottom());
    click("tree-filter-toggle", cx);
    assert!(bounds("recent-filters", cx).is_none());
    workspace.update_in(cx, |w, window, cx| w.open_cards(crate::set_overview::CardsFocus::Filter, window, cx));
    settle(cx);
    let history = bounds("recent-filters", cx).expect("the overview's compact filter bar");
    assert!(history.left() >= search.right());
    click("recent-filters", cx);
    settle(cx);
    assert!(bounds("recent-filter-0-Ready · 2 matches", cx).is_some());
    assert!(bounds("recent-filter-pin-0", cx).is_none());
    assert!(bounds("recent-filter-unpin-0", cx).is_none());
    assert!(bounds("ai-filter-refresh", cx).is_none());
    assert_eq!(filters.read_with(cx, |s, _| s.with_search().text), "alpha");
    click("recent-filter-pick-0", cx);
    settle(cx);
    assert!(bounds("recent-filter-list", cx).is_none());
    filters.read_with(cx, |s, _| {
        assert_eq!(s.ai.as_ref().unwrap().query, "creatures");
        assert!(s.with_search().is_empty());
    });
    assert!(workspace.read_with(cx, |w, cx| w.filter.read(cx).value().is_empty()));
    workspace.update_in(cx, |w, window, cx| {
        w.left_open = false;
        w.open_filters(window, cx);
    });
    settle(cx);
    assert!(bounds("recent-filter-0-Ready · 2 matches", cx).is_some());
    assert!(bounds("recent-filter-pin-0", cx).is_none());
    assert!(bounds("recent-filter-unpin-0", cx).is_none());
    assert!(bounds("ai-filter-save", cx).is_none());
    assert!(bounds("ai-filter-refresh", cx).is_none());
    let path = dir.path().join("card/alpha.toml");
    std::fs::write(&path, "name = 'Alpha'\ntype_line = 'Instant'\n").unwrap();
    workspace.update_in(cx, |w, window, cx| w.files_changed([path].into(), window, cx));
    settle(cx);
    assert!(bounds("recent-filter-0-Needs refresh", cx).is_some());
    assert!(bounds("recent-filter-0-Ready · 2 matches", cx).is_none());
    assert!(bounds("ai-filter-refresh-reason", cx).is_some());
    assert!(bounds("ai-filter-refresh", cx).is_some());
    filters.update(cx, |s, cx| s.change(|f| f.colors = "R".into(), cx));
    settle(cx);
    click("ai-filter-refresh", cx);
    settle(cx);
    filters.read_with(cx, |s, _| {
        assert_eq!(s.filter().colors, "R");
        let active = s.ai.as_ref().unwrap();
        assert!(active.stale.is_empty());
        assert_eq!(active.paths.len(), 1);
    });
    assert!(bounds("ai-filter-refresh", cx).is_none());
    assert!(bounds("ai-filter-refresh-reason", cx).is_none());
}
