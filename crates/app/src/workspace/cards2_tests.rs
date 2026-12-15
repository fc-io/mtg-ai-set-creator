//! Cards overview 2 (dev builds only) in a headless workspace: the page
//! in the tree and the palette by channel, its compact filter bar's first
//! row against Cards overview's filter row, More filters, the hidden
//! filters' count, the shared filter, and the bar against the Filters tab.

use std::path::PathBuf;

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Bounds, Entity, Modifiers, Pixels, VisualTestContext};

use super::set_views_tests::{open_on, set_folder};
use super::{TabItem, Workspace};
use crate::build_info::{Channel, TestChannel};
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

fn rows(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Vec<PathBuf> {
    workspace.read_with(cx, |this, _| this.entries.iter().map(|e| e.path.clone()).collect())
}

/// Whether the palette offers "View: Cards Overview 2 (dev)".
fn in_palette(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> bool {
    let state = workspace.read_with(cx, |this, cx| this.menu_state(cx));
    let command = crate::commands::COMMANDS.iter().find(|c| c.name == "View: Cards Overview 2 (dev)").unwrap();
    command.applies(&state)
}

/// Open tabs' titles: "Cards overview", "Cards overview 2", "Filters", …
fn card_tabs(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Vec<&'static str> {
    workspace.read_with(cx, |this, cx| {
        this.all_items()
            .filter_map(|tab| match tab {
                TabItem::Cards(view) => Some(view.read(cx).title()),
                _ => None,
            })
            .collect()
    })
}

#[gpui_kit::test]
fn cards_overview_2_shows_in_a_dev_build_only(cx: &mut gpui_kit::TestAppContext) {
    let dir = set_folder("name = \"Test\"\ncode = \"TST\"\n", &[("alpha", ALPHA)]);
    let root = dir.path().canonicalize().unwrap();
    {
        let _dev = TestChannel::new(Channel::Dev);
        let (workspace, cx) = open_on(dir.path(), cx);
        let rows = rows(&workspace, cx);
        let at = rows.iter().position(|path| *path == root.join(".mtg/cards")).expect("Cards overview's row");
        assert_eq!(rows[at + 1], root.join(".mtg/cards2"), "right below Cards overview");
        assert!(in_palette(&workspace, cx));
        workspace.update_in(cx, |this, window, cx| this.open_cards2(window, cx));
        draw(cx);
        assert_eq!(card_tabs(&workspace, cx), ["Cards overview 2"]);
        assert!(!root.join(".mtg/cards2").exists(), "no file");
    }
    for channel in [Channel::Beta, Channel::Stable] {
        let _channel = TestChannel::new(channel);
        let (workspace, cx) = open_on(dir.path(), cx);
        assert!(!rows(&workspace, cx).contains(&root.join(".mtg/cards2")), "{channel:?}");
        assert!(!in_palette(&workspace, cx), "{channel:?}");
        // Not from the command, nor from the dev build's session.
        workspace.update_in(cx, |this, window, cx| this.open_cards2(window, cx));
        draw(cx);
        assert!(card_tabs(&workspace, cx).is_empty(), "{channel:?}");
    }
}

#[gpui_kit::test]
fn the_compact_bar_starts_with_cards_overviews_row_but_mana_value(cx: &mut gpui_kit::TestAppContext) {
    let _dev = TestChannel::new(Channel::Dev);
    let dir = set_folder("name = \"Test\"\ncode = \"TST\"\n", &[("alpha", ALPHA), ("bears", BEARS)]);
    let (workspace, cx) = open_on(dir.path(), cx);
    let controls = ["type", "colour", "mana", "rarity"];
    let drawn = |cx: &mut VisualTestContext| {
        controls.iter().map(|c| bounds(&format!("cards-filter-{c}"), cx)).collect::<Vec<_>>()
    };
    workspace.update_in(cx, |this, window, cx| this.open_cards(crate::set_overview::CardsFocus::Filter, window, cx));
    draw(cx);
    let row = drawn(cx);
    assert!(row.iter().all(Option::is_some), "{row:?}");
    assert!(bounds("cards-filter-more", cx).is_none(), "Cards overview has no More filters");
    assert!(bounds("cards-filter-pip-L", cx).is_none(), "nor an L pip");
    workspace.update_in(cx, |this, window, cx| this.open_cards2(window, cx));
    draw(cx);
    let bar = drawn(cx);
    // Cards overview's row minus MV ▾, with L for Land after C: Type ▾ and
    // the colours where they were, the rarities after them.
    assert_eq!(bar[0], row[0], "Type ▾ the same, in the same place");
    let (colour_bar, colour_row) = (bar[1].unwrap(), row[1].unwrap());
    assert_eq!((colour_bar.origin, colour_bar.size.height), (colour_row.origin, colour_row.size.height));
    assert!(colour_bar.size.width > colour_row.size.width, "one pip more");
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
    assert_eq!(bar[2], None, "no MV ▾: the range is in More filters");
    let (rarity_bar, rarity_row) = (bar[3].unwrap(), row[3].unwrap());
    assert_eq!(rarity_bar.size, rarity_row.size);
    assert!(rarity_bar.origin.x < rarity_row.origin.x, "moved left into MV ▾'s place");
    assert!(bounds("cards-filter-more", cx).is_some());
    assert_eq!(card_tabs(&workspace, cx), ["Cards overview", "Cards overview 2"]);
}

#[gpui_kit::test]
fn more_filters_hold_every_criterion_and_count_the_hidden_ones(cx: &mut gpui_kit::TestAppContext) {
    let _dev = TestChannel::new(Channel::Dev);
    let dir = set_folder("name = \"Test\"\ncode = \"TST\"\n", &[("alpha", ALPHA), ("bears", BEARS)]);
    let (workspace, cx) = open_on(dir.path(), cx);
    workspace.update_in(cx, |this, window, cx| this.open_cards2(window, cx));
    draw(cx);
    let filters = workspace.read_with(cx, |this, _| this.filters.clone());
    let shows = |criterion: Criterion, cx: &mut VisualTestContext| match place(criterion) {
        Place::Row => bounds(&format!("cards-filter-{}", criterion.id()), cx).is_some(),
        Place::RowAndMore | Place::More => bounds(&format!("cards-filter-more-{}", criterion.id()), cx).is_some(),
    };
    assert!(!shows(Criterion::RulesText, cx), "closed at first");
    click("cards-filter-more", cx);
    assert!(filters.read_with(cx, |state, _| state.more_open()));
    for criterion in Criterion::ALL {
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
    // Remembered for the session: a new Cards overview 2 opens it as left.
    click("cards-filter-more", cx);
    workspace.update_in(cx, |this, window, cx| {
        this.close_tab(0, window, cx);
        assert_eq!(this.pane().items().count(), 0);
        this.open_cards2(window, cx)
    });
    draw(cx);
    assert!(shows(Criterion::Art, cx), "More filters stayed open");
}

#[gpui_kit::test]
fn the_bar_changes_the_filters_tab_and_the_tree_count(cx: &mut gpui_kit::TestAppContext) {
    let _dev = TestChannel::new(Channel::Dev);
    let dir = set_folder("name = \"Test\"\ncode = \"TST\"\n", &[("alpha", ALPHA), ("bears", BEARS)]);
    let (workspace, cx) = open_on(dir.path(), cx);
    workspace.update_in(cx, |this, window, cx| this.open_cards2(window, cx));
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
    workspace.update_in(cx, |this, window, cx| this.open_cards2(window, cx));
    draw(cx);
    let filter = filters.read_with(cx, |state, _| state.filter().clone());
    assert!(crate::filter_bar::hidden(&filter).is_empty());
}

/// Every section of the Filters tab is in the compact bar, and every
/// criterion has a section: a criterion added to one shows in the other.
#[gpui_kit::test]
fn the_compact_bar_has_every_criterion_of_the_filters_tab(cx: &mut gpui_kit::TestAppContext) {
    let _dev = TestChannel::new(Channel::Dev);
    let dir = set_folder("name = \"Test\"\ncode = \"TST\"\n", &[("alpha", ALPHA)]);
    let (workspace, cx) = open_on(dir.path(), cx);
    workspace.update_in(cx, |this, window, cx| this.open_filters(window, cx));
    draw(cx);
    let on_page: Vec<Criterion> =
        Criterion::ALL.into_iter().filter(|c| bounds(&format!("filters-section-{}", c.id()), cx).is_some()).collect();
    assert_eq!(on_page, Criterion::ALL, "the Filters tab draws a section per criterion");
    workspace.update_in(cx, |this, window, cx| this.open_cards2(window, cx));
    draw(cx);
    click("cards-filter-more", cx);
    for criterion in on_page {
        let in_row = bounds(&format!("cards-filter-{}", criterion.id()), cx).is_some();
        let in_more = bounds(&format!("cards-filter-more-{}", criterion.id()), cx).is_some();
        assert!(in_row || in_more, "the Filters tab's {} isn't in the compact bar", criterion.title());
        assert_eq!(in_more, place(criterion) != Place::Row, "{criterion:?}");
    }
}
