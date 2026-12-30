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
    issues.read_with(cx, |view, _| view.groups().iter().map(|g| (g.id, g.severity, g.issues.len())).collect())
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
    let flagged: Vec<String> = issues.read_with(cx, |view, _| view.flagged().iter().map(|f| f.name.clone()).collect());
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
        let grid = cards.read_with(cx, |view, cx| view.counts(cx));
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

/// The file tree's card rows, by file name, and the card count it shows
/// beside the card folder.
fn tree_cards(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> (Vec<String>, (usize, usize)) {
    workspace.read_with(cx, |this, cx| {
        let (entries, _) = this.visible_entries(None);
        let cards = entries
            .iter()
            .filter(|entry| card::project::is_card_file(&entry.path))
            .map(|entry| entry.path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        (cards, this.filters.read(cx).counts())
    })
}

#[gpui_kit::test]
fn the_tree_hides_what_the_filter_hides_and_follows_changed_cards(cx: &mut TestAppContext) {
    use card::filter::{ArtFilter, LintFilter};
    let broken = BETA.replace("mana_cost = \"{R}\"", "mana_cost = \"{R\"");
    let dir = set_folder("name = \"Test\"\ncode = \"TST\"\n", &[("alpha", ALPHA), ("beta", &broken)]);
    let (workspace, cx) = open_on(dir.path(), cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    workspace.update_in(cx, |this, window, cx| this.open_cards(crate::set_overview::CardsFocus::Filter, window, cx));
    cx.update(|window, cx| window.render_frame(cx));
    cx.run_until_parked();
    let cards = workspace
        .read_with(cx, |this, _| {
            this.all_items().find_map(|tab| match tab {
                TabItem::Cards(view) => Some(view.clone()),
                _ => None,
            })
        })
        .expect("Cards");
    let filters = workspace.read_with(cx, |this, _| this.filters.clone());
    let s = |names: &[&str]| names.iter().map(|name| name.to_string()).collect::<Vec<_>>();
    assert_eq!(tree_cards(&workspace, cx), (vec![], (2, 2)), "a closed folder still counts its cards");
    workspace.update(cx, |this, cx| this.toggle_expanded(root.join("card"), cx));
    assert_eq!(tree_cards(&workspace, cx), (s(&["alpha.toml", "beta.toml"]), (2, 2)));

    // Creatures only: Beta's row goes.
    filters.update(cx, |state, cx| state.change(|f| f.toggle_type("creature"), cx));
    cx.run_until_parked();
    assert_eq!(tree_cards(&workspace, cx), (s(&["alpha.toml"]), (1, 2)));
    // Beta made a creature outside the app: its row comes back.
    let beta = root.join("card/beta.toml");
    std::fs::write(&beta, broken.replace("Instant", "Creature — Goblin")).unwrap();
    workspace.update_in(cx, |this, window, cx| this.files_changed(HashSet::from([beta.clone()]), window, cx));
    cx.run_until_parked();
    assert_eq!(tree_cards(&workspace, cx), (s(&["alpha.toml", "beta.toml"]), (2, 2)));
    filters.update(cx, |state, cx| state.clear(cx));
    cx.run_until_parked();

    // Lints and art, worked out by the tree and by Cards: the same cards.
    for (lints, art) in [
        (LintFilter::Errors, ArtFilter::Any),
        (LintFilter::Clean, ArtFilter::Any),
        (LintFilter::Any, ArtFilter::Missing),
        (LintFilter::Any, ArtFilter::Has),
    ] {
        filters.update(cx, |state, cx| {
            state.change(
                |f| {
                    f.lints = lints;
                    f.art = art;
                },
                cx,
            )
        });
        cx.run_until_parked();
        let (rows, counts) = tree_cards(&workspace, cx);
        assert_eq!(counts, cards.read_with(cx, |view, cx| view.counts(cx)), "{lints:?} {art:?}");
        assert_eq!(rows.len(), counts.0, "{lints:?} {art:?}");
    }
    // Beta a creature without power and toughness, an error: the only
    // card with one.
    std::fs::write(&beta, BETA.replace("Instant", "Creature — Goblin")).unwrap();
    workspace.update_in(cx, |this, window, cx| this.files_changed(HashSet::from([beta.clone()]), window, cx));
    filters.update(cx, |state, cx| {
        state.clear(cx);
        state.change(|f| f.lints = LintFilter::Errors, cx)
    });
    cx.run_until_parked();
    assert_eq!(tree_cards(&workspace, cx), (s(&["beta.toml"]), (1, 2)), "Beta has no power and toughness");
    assert_eq!(cards.read_with(cx, |view, cx| view.counts(cx)), (1, 2));
    cx.update(|window, cx| window.render_frame(cx));
}

#[gpui_kit::test]
fn the_sets_own_checks_show_in_issues_and_a_broken_file_once(cx: &mut TestAppContext) {
    let dir = set_folder("name = \"Test\"\ncode = \"TST\"\n", &[("alpha", ALPHA), ("beta", BETA)]);
    let (workspace, cx) = open_on(dir.path(), cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    workspace.update_in(cx, |this, window, cx| this.open_issues(window, cx));
    cx.run_until_parked();
    let issues = issues_tab(&workspace, cx);
    assert!(!shown_groups(&issues, cx).iter().any(|(id, ..)| *id == "no-damage"));

    // A check written outside the app: every card linted again.
    let checks = root.join(card::checks::CHECKS_FILE);
    std::fs::write(
        &checks,
        "[[check]]\nid = \"no-damage\"\nseverity = \"error\"\nmessage = \"No burn\"\nforbid_words = \"damage\"\n",
    )
    .unwrap();
    workspace.update_in(cx, |this, window, cx| this.files_changed(HashSet::from([checks.clone()]), window, cx));
    cx.run_until_parked();
    let groups = shown_groups(&issues, cx);
    assert!(groups.contains(&("no-damage", Severity::Error, 1)), "{groups:?}");

    // A file that doesn't parse: one issue for the set, no crash.
    std::fs::write(&checks, "[[check]\nid = ").unwrap();
    workspace.update_in(cx, |this, window, cx| this.files_changed(HashSet::from([checks.clone()]), window, cx));
    cx.run_until_parked();
    let groups = shown_groups(&issues, cx);
    assert!(groups.contains(&(card::checks::FILE_LINT, Severity::Error, 1)), "{groups:?}");
    assert!(!groups.iter().any(|(id, ..)| *id == "no-damage"), "{groups:?}");
    cx.update(|window, cx| window.render_frame(cx));
}
