//! The set's views keep what they show in step with the cards and the
//! filter: Issues' groups and flagged cards, the set page's "n of N",
//! News' lines for files no longer in the set.

use std::collections::HashSet;
use std::path::PathBuf;

use card::lint::Severity;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Entity, TestAppContext, VisualTestContext};

use super::set_views_tests::{open_on, set_folder};
use super::{TabItem, Workspace};

const ALPHA: &str = "name = \"Alpha\"\ntype_line = \"Creature — Elf\"\nrarity = \"common\"\nmana_cost = \"{G}\"\n\
                     power = \"1\"\ntoughness = \"1\"\nrules_text = \"When this creature enters the battlefield, draw a card.\"\n";
const BETA: &str = "name = \"Beta\"\ntype_line = \"Instant\"\nrarity = \"rare\"\nmana_cost = \"{R}\"\n\
                    rules_text = \"Beta deals 3 damage to any target.\"\n";

fn issues_tab(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Entity<crate::issues_view::IssuesView> {
    workspace
        .read_with(cx, |this, _| {
            this.all_items().find_map(|tab| match tab {
                TabItem::Issues(view) => Some(view.clone()),
                _ => None,
            })
        })
        .expect("the Issues tab")
}

/// (id, severity, issues) of each group Issues shows.
fn shown_groups(
    issues: &Entity<crate::issues_view::IssuesView>,
    cx: &mut VisualTestContext,
) -> Vec<(&'static str, Severity, usize)> {
    issues.read_with(cx, |view, cx| view.groups(cx).iter().map(|g| (g.id, g.severity, g.issues.len())).collect())
}

#[gpui_kit::test]
fn issues_follow_the_severity_toggles_and_changed_cards(cx: &mut TestAppContext) {
    let dir = set_folder("name = \"Test\"\ncode = \"TST\"\n", &[("alpha", ALPHA), ("beta", BETA)]);
    let (workspace, cx) = open_on(dir.path(), cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    workspace.update_in(cx, |this, window, cx| this.open_issues(window, cx));
    cx.update(|window, cx| window.render_frame(cx));
    cx.run_until_parked();
    let issues = issues_tab(&workspace, cx);
    let all = shown_groups(&issues, cx);
    assert!(all.iter().any(|(id, ..)| *id == "etb-wording"), "{all:?}");
    // Groups are the set's issues of the severities shown, each counted once.
    let counts = issues.read_with(cx, |view, cx| view.set_cards_for_test().read(cx).counts());
    assert_eq!(all.iter().map(|(.., n)| n).sum::<usize>(), counts.iter().sum::<usize>());

    // Warnings hidden: no group of only warnings; shown again: as before.
    issues.update(cx, |view, cx| view.toggle(Severity::Warn, cx));
    let fewer = shown_groups(&issues, cx);
    assert!(fewer.iter().all(|(_, severity, _)| *severity != Severity::Warn), "{fewer:?}");
    assert_eq!(fewer.iter().map(|(.., n)| n).sum::<usize>(), counts[0] + counts[2]);
    issues.update(cx, |view, cx| view.toggle(Severity::Warn, cx));
    assert_eq!(shown_groups(&issues, cx), all);

    // A card changed outside the app: its lints and its flag follow.
    let alpha: PathBuf = root.join("card/alpha.toml");
    let fixed = ALPHA.replace("enters the battlefield", "enters") + "flag = \"Check\"\n";
    std::fs::write(&alpha, fixed).unwrap();
    workspace.update_in(cx, |this, window, cx| this.files_changed(HashSet::from([alpha.clone()]), window, cx));
    cx.run_until_parked();
    let after = shown_groups(&issues, cx);
    assert!(!after.iter().any(|(id, ..)| *id == "etb-wording"), "{after:?}");
    let flagged: Vec<String> = issues.read_with(cx, |view, cx| view.flagged(cx).into_iter().map(|f| f.name).collect());
    assert_eq!(flagged, ["Alpha"]);
    let flagged_count = issues.read_with(cx, |view, cx| view.set_cards_for_test().read(cx).flagged_count());
    assert_eq!(flagged_count, 1);
    cx.update(|window, cx| window.render_frame(cx));
}

/// The search box's words, as typing them does.
fn search(workspace: &Entity<Workspace>, text: &str, cx: &mut VisualTestContext) {
    workspace.update_in(cx, |this, window, cx| {
        this.filter.update(cx, |input, cx| input.set_value(text, window, cx));
        this.search_changed(cx);
    });
    cx.run_until_parked();
}

#[gpui_kit::test]
fn the_set_page_and_cards_count_the_search_and_follow_changed_cards(cx: &mut TestAppContext) {
    let dir = set_folder("name = \"Test\"\ncode = \"TST\"\n", &[("alpha", ALPHA), ("beta", BETA)]);
    let (workspace, cx) = open_on(dir.path(), cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    workspace.update_in(cx, |this, window, cx| {
        this.open_overview(window, cx);
        this.open_cards(crate::set_overview::CardsFocus::Filter, window, cx);
    });
    cx.update(|window, cx| window.render_frame(cx));
    cx.run_until_parked();
    let (overview, cards) = workspace.read_with(cx, |this, _| {
        let overview = this.all_items().find_map(|tab| match tab {
            TabItem::Overview(view) => Some(view.clone()),
            _ => None,
        });
        let cards = this.all_items().find_map(|tab| match tab {
            TabItem::Cards(view) => Some(view.clone()),
            _ => None,
        });
        (overview.expect("the set page"), cards.expect("Cards"))
    });
    let counts = |cx: &mut VisualTestContext| {
        let page = overview.read_with(cx, |view, cx| view.filter_counts(cx));
        let grid = cards.read_with(cx, |view, _| view.counts());
        assert_eq!(page, grid, "the set page and Cards agree");
        page
    };
    assert_eq!(counts(cx), (2, 2));
    search(&workspace, "beta", cx);
    assert_eq!(counts(cx), (1, 2));
    search(&workspace, "dragon", cx);
    assert_eq!(counts(cx), (0, 2));
    // A card renamed while searching: the count follows it.
    let beta = root.join("card/beta.toml");
    std::fs::write(&beta, BETA.replace("name = \"Beta\"", "name = \"Beta Dragon\"")).unwrap();
    workspace.update_in(cx, |this, window, cx| this.files_changed(HashSet::from([beta.clone()]), window, cx));
    cx.run_until_parked();
    assert_eq!(counts(cx), (1, 2));
    // With a filter too: common and "dragon".
    let filters = workspace.read_with(cx, |this, _| this.filters.clone());
    filters.update(cx, |state, cx| state.change(|f| f.rarities = vec!["common".into()], cx));
    cx.run_until_parked();
    assert_eq!(counts(cx), (0, 2));
    search(&workspace, "", cx);
    assert_eq!(counts(cx), (1, 2));
    cx.update(|window, cx| window.render_frame(cx));
}
