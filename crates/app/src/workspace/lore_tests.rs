//! Lore: Always Read by the Agent on an open lore page.

use gpui_kit::{Entity, VisualTestContext};

use super::Workspace;
use super::tests::workspace;

fn open_text(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> String {
    workspace.read_with(cx, |this, cx| this.active_card_tab().expect("the lore tab").read(cx).text(cx))
}

#[gpui_kit::test]
fn the_toggle_writes_and_removes_the_always_line(cx: &mut gpui_kit::TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["alpha"], cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    let page = root.join("lore/sprakbruk.md");
    std::fs::create_dir_all(page.parent().unwrap()).unwrap();
    let text = "# Språkbruk\n\nGubbe för Creature.\n";
    std::fs::write(&page, text).unwrap();
    workspace.update_in(cx, |this, window, cx| this.open_path(page.clone(), window, cx));
    cx.run_until_parked();

    workspace.update_in(cx, |this, window, cx| this.toggle_lore_always(window, cx));
    assert_eq!(open_text(&workspace, cx), "# Språkbruk\nAgent: always\n\nGubbe för Creature.\n");
    cx.executor().advance_clock(std::time::Duration::from_secs(1));
    cx.run_until_parked();
    assert_eq!(std::fs::read_to_string(&page).unwrap(), "# Språkbruk\nAgent: always\n\nGubbe för Creature.\n");
    workspace.update_in(cx, |this, window, cx| this.toggle_lore_always(window, cx));
    assert_eq!(open_text(&workspace, cx), text);
}
