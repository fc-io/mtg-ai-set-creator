//! Lore: Always Read by the Agent on an open lore page, and creature-type
//! pages with their cards.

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

#[gpui_kit::test]
fn a_creature_type_page_lists_its_cards_and_they_list_it(cx: &mut gpui_kit::TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["alpha"], cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    let shivan = root.join("card/shivan_dragon.toml");
    std::fs::write(&shivan, "name = \"Shivan Dragon\"\nmana_cost = \"{4}{R}{R}\"\ntype_line = \"Creature — Dragon\"\n")
        .unwrap();
    let page = root.join("lore/creature_types/dragons.md");
    std::fs::create_dir_all(page.parent().unwrap()).unwrap();
    std::fs::write(&page, "# Dragons\nCreature type: Dragon\n\nOld and proud.\n").unwrap();
    workspace.update_in(cx, |this, window, cx| this.open_path(page.clone(), window, cx));
    cx.run_until_parked();
    let listed = |workspace: &Entity<Workspace>, cx: &mut VisualTestContext| {
        workspace.read_with(cx, |this, cx| {
            let tab = this.active_card_tab().expect("the lore tab").read(cx);
            tab.cards_of_type().iter().map(|(name, _, cost)| (name.clone(), cost.clone())).collect::<Vec<_>>()
        })
    };
    assert_eq!(listed(&workspace, cx), [("Shivan Dragon".to_string(), Some("{4}{R}{R}".to_string()))]);

    // A new card of the type shows up as cards change.
    let whelp = root.join("card/whelp.toml");
    std::fs::write(&whelp, "name = \"Dragon Whelp\"\ntype_line = \"Creature — Dragon\"\n").unwrap();
    workspace.update_in(cx, |this, window, cx| this.files_changed([whelp].into(), window, cx));
    cx.run_until_parked();
    let names: Vec<String> = listed(&workspace, cx).into_iter().map(|(name, _)| name).collect();
    assert_eq!(names, ["Dragon Whelp", "Shivan Dragon"]);

    // The card's lore lists the page, by type, without a `lore` field.
    workspace.update_in(cx, |this, window, cx| this.open_path(shivan.clone(), window, cx));
    cx.run_until_parked();
    let by_type = workspace.read_with(cx, |this, cx| this.active_card_tab().unwrap().read(cx).lore_by_type().to_vec());
    assert_eq!(by_type, [("Dragons".to_string(), page)]);
    assert!(!std::fs::read_to_string(&shivan).unwrap().contains("lore"));
}
