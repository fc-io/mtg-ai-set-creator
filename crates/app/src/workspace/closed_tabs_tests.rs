//! Reopen Closed Tab ([`super::closed_tabs`]): closed tabs come back
//! where they were, newest first; files gone are skipped and files open
//! again are shown.

use gpui_kit::{Entity, TestAppContext, VisualTestContext};

use super::pane::CloseKind;
use super::tests::{card, workspace};
use super::{TabItem, Workspace};
use crate::card_tab::CardView;

/// Each pane's tabs by file stem ("overview" for the overview), in layout
/// order, and which pane (its place in that order) and tab are active.
fn layout(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> (Vec<Vec<String>>, usize, usize) {
    workspace.read_with(cx, |this, cx| {
        let ids = this.center.panes();
        let tabs = ids
            .iter()
            .map(|id| {
                let pane = this.pane_by_id(*id).unwrap();
                pane.items()
                    .map(|tab| match tab {
                        TabItem::Overview(_) => "overview".to_string(),
                        tab => tab.path(cx).file_stem().unwrap().to_string_lossy().into_owned(),
                    })
                    .collect()
            })
            .collect();
        let active = ids.iter().position(|id| *id == this.active_pane).unwrap();
        (tabs, active, this.pane().active)
    })
}

fn strings(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| name.to_string()).collect()
}

/// The overview and a tab on each of `names`, in order, the last active.
fn open(workspace: &Entity<Workspace>, names: &[&str], cx: &mut VisualTestContext) {
    for name in names {
        let path = card(workspace, name, cx);
        workspace.update_in(cx, |this, window, cx| this.open_path(path, window, cx));
    }
    cx.run_until_parked();
}

fn close_active(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
    workspace.update_in(cx, |this, window, cx| {
        let active = this.pane().active;
        this.close_tab(active, window, cx)
    });
    cx.run_until_parked();
}

fn reopen(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
    workspace.update_in(cx, |this, window, cx| this.reopen_closed_tab(window, cx));
    cx.run_until_parked();
}

fn notice(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Option<String> {
    workspace.read_with(cx, |this, _| this.notice.as_ref().map(|notice| notice.to_string()))
}

#[gpui_kit::test]
fn a_closed_tab_reopens_in_its_pane_at_its_place_with_its_view(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["alpha", "beta", "gamma"], cx);
    open(&workspace, &["alpha", "beta", "gamma"], cx);
    let beta = card(&workspace, "beta", cx);
    workspace.update_in(cx, |this, window, cx| {
        this.activate(2, window, cx);
        let tab = this.card_tab_for(&beta, cx).unwrap();
        tab.update(cx, |tab, cx| tab.set_view(CardView::Toml, window, cx));
    });
    close_active(&workspace, cx);
    assert_eq!(layout(&workspace, cx), (vec![strings(&["overview", "alpha", "gamma"])], 0, 2));

    reopen(&workspace, cx);
    assert_eq!(layout(&workspace, cx), (vec![strings(&["overview", "alpha", "beta", "gamma"])], 0, 2));
    let view = workspace.read_with(cx, |this, cx| this.card_tab_for(&beta, cx).unwrap().read(cx).view());
    assert_eq!(view, CardView::Toml, "it shows what it showed");

    // In a split, a tab closed in the other pane goes back to that pane,
    // which becomes active.
    workspace.update_in(cx, |this, window, cx| this.split(super::pane_group::SplitDirection::Right, window, cx));
    let left = workspace.read_with(cx, |this, _| this.center.panes()[0]);
    workspace.update_in(cx, |this, window, cx| this.close_tab_by_mouse(left, 1, window, cx));
    cx.run_until_parked();
    assert_eq!(layout(&workspace, cx), (vec![strings(&["overview", "beta", "gamma"]), strings(&["beta"])], 1, 0));
    reopen(&workspace, cx);
    assert_eq!(
        layout(&workspace, cx),
        (vec![strings(&["overview", "alpha", "beta", "gamma"]), strings(&["beta"])], 0, 1)
    );
}

#[gpui_kit::test]
fn closed_tabs_reopen_newest_first_and_close_others_comes_back_in_order(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["alpha", "beta", "gamma", "delta"], cx);
    open(&workspace, &["alpha", "beta", "gamma", "delta"], cx);
    // Close delta, then gamma: gamma comes back first.
    close_active(&workspace, cx);
    close_active(&workspace, cx);
    assert_eq!(layout(&workspace, cx), (vec![strings(&["overview", "alpha", "beta"])], 0, 2));
    reopen(&workspace, cx);
    assert_eq!(layout(&workspace, cx), (vec![strings(&["overview", "alpha", "beta", "gamma"])], 0, 3));
    reopen(&workspace, cx);
    assert_eq!(layout(&workspace, cx), (vec![strings(&["overview", "alpha", "beta", "gamma", "delta"])], 0, 4));

    // Close Others from beta, then three reopens put each back at its place.
    workspace.update_in(cx, |this, window, cx| {
        let pane = this.active_pane;
        this.close_kind(pane, CloseKind::Others, 2, window, cx)
    });
    cx.run_until_parked();
    assert_eq!(layout(&workspace, cx), (vec![strings(&["beta"])], 0, 0));
    for _ in 0..4 {
        reopen(&workspace, cx);
    }
    assert_eq!(layout(&workspace, cx).0, vec![strings(&["overview", "alpha", "beta", "gamma", "delta"])]);
    reopen(&workspace, cx);
    assert_eq!(notice(&workspace, cx).as_deref(), Some("No closed tabs to reopen"));
}

#[gpui_kit::test]
fn a_deleted_file_is_skipped_for_the_tab_closed_before_it(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["alpha", "beta"], cx);
    open(&workspace, &["alpha", "beta"], cx);
    // Alpha closes first, then beta, whose file then goes.
    workspace.update_in(cx, |this, window, cx| this.activate(1, window, cx));
    close_active(&workspace, cx);
    close_active(&workspace, cx);
    std::fs::remove_file(card(&workspace, "beta", cx)).unwrap();
    reopen(&workspace, cx);
    assert_eq!(layout(&workspace, cx), (vec![strings(&["overview", "alpha"])], 0, 1));
    reopen(&workspace, cx);
    assert_eq!(notice(&workspace, cx).as_deref(), Some("No closed tabs to reopen"));
}

#[gpui_kit::test]
fn a_file_open_again_is_shown_and_its_entry_dropped(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["alpha", "beta"], cx);
    open(&workspace, &["alpha", "beta"], cx);
    close_active(&workspace, cx);
    open(&workspace, &["beta"], cx);
    workspace.update_in(cx, |this, window, cx| this.activate(0, window, cx));
    reopen(&workspace, cx);
    assert_eq!(layout(&workspace, cx), (vec![strings(&["overview", "alpha", "beta"])], 0, 2));
    assert_eq!(workspace.read_with(cx, |this, _| this.closed_tabs.len()), 0);
}

#[gpui_kit::test]
fn an_overview_page_reopens_too(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["alpha"], cx);
    open(&workspace, &["alpha"], cx);
    workspace.update_in(cx, |this, window, cx| this.close_tab(0, window, cx));
    cx.run_until_parked();
    reopen(&workspace, cx);
    assert_eq!(layout(&workspace, cx), (vec![strings(&["overview", "alpha"])], 0, 0));
}
