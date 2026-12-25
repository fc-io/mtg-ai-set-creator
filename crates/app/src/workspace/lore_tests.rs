//! Lore: Always Read by the Agent on an open lore page, New Lore Page… in
//! a folder and Duplicate on a page, and creature-type
//! pages with their cards.

use gpui_kit::{Entity, VisualTestContext};

use super::Workspace;
use super::tests::workspace;

fn open_text(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> String {
    workspace.read_with(cx, |this, cx| this.active_card_tab().expect("the lore tab").read(cx).shown_text(cx))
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

#[gpui_kit::test]
fn new_creature_type_writes_and_opens_its_page(cx: &mut gpui_kit::TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["alpha"], cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    workspace.update_in(cx, |this, window, cx| this.create_creature_type("Troll", window, cx));
    cx.run_until_parked();
    let page = root.join("lore/creature types/troll.md");
    let text = std::fs::read_to_string(&page).unwrap();
    assert!(text.starts_with("# Troll\nCreature type: Troll\n"), "{text}");
    let open = workspace.read_with(cx, |this, cx| this.active_card_tab().map(|tab| tab.read(cx).path().to_path_buf()));
    assert_eq!(open, Some(page));
}

#[gpui_kit::test]
fn an_old_creature_types_folder_moves_with_one_history_commit(cx: &mut gpui_kit::TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["alpha"], cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    std::fs::create_dir_all(root.join("lore/creature_types")).unwrap();
    std::fs::write(root.join("lore/creature_types/dragons.md"), "# Dragons\n").unwrap();
    std::fs::write(root.join("card/alpha.toml"), "name = \"alpha\"\nlore = [\"creature_types/dragons\"]\n").unwrap();
    let told = workspace.update(cx, |this, cx| this.migrate_creature_types(&root, cx));
    assert_eq!(told.as_deref(), Some("Moved lore/creature_types/ to lore/creature types/"));
    assert!(root.join("lore/creature types/dragons.md").is_file());
    let card = std::fs::read_to_string(root.join("card/alpha.toml")).unwrap();
    assert!(card.contains("\"creature types/dragons\""), "{card}");
    workspace.read_with(cx, |this, _| {
        let history = this.history.clone().expect("the set's history");
        let history = history.lock().unwrap();
        let last = history.log(0, 1).unwrap();
        assert_eq!(last[0].entry.message, "Move the creature types to lore/creature types/");
        assert!(last[0].files.iter().any(|(_, path)| path == "card/alpha.toml"), "{:?}", last[0].files);
        assert!(history.changed_files().unwrap().is_empty());
    });
}

#[gpui_kit::test]
fn new_lore_page_in_a_folder_and_duplicate_write_and_open_pages(cx: &mut gpui_kit::TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["alpha"], cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    let gods = root.join("lore/gods");
    std::fs::create_dir_all(&gods).unwrap();
    let open = |workspace: &Entity<Workspace>, cx: &mut VisualTestContext| {
        workspace.read_with(cx, |this, cx| this.active_card_tab().map(|tab| tab.read(cx).path().to_path_buf()))
    };

    // The folder's "+": the template picker for that folder, then the name.
    workspace.update_in(cx, |this, window, cx| this.new_lore_page_in(gods.clone(), window, cx));
    let picking = workspace.read_with(cx, |this, _| match &this.palette.as_ref().map(|open| &open.kind) {
        Some(super::palette::PaletteKind::NewLore(templates, Some(folder))) => (templates[0], folder.clone()),
        _ => panic!("the template picker"),
    });
    assert_eq!(picking, (card::lore::Template::Blank, gods.clone()));
    workspace.update_in(cx, |this, window, cx| {
        this.close_palette(window, cx);
        this.create_lore_page_in(card::lore::Template::Blank, gods.clone(), "Sun King", window, cx)
    });
    cx.run_until_parked();
    let page = gods.join("sun-king.md");
    assert!(std::fs::read_to_string(&page).unwrap().starts_with("# Sun King\n"));
    assert_eq!(open(&workspace, cx), Some(page.clone()));

    std::fs::write(&page, "# Sun King\nAgent: always\n\nBright.\n").unwrap();
    workspace.update_in(cx, |this, window, cx| this.duplicate_lore_page(page.clone(), window, cx));
    cx.run_until_parked();
    let copy = gods.join("sun-king-copy.md");
    assert_eq!(std::fs::read_to_string(&copy).unwrap(), "# Sun King Copy\nAgent: always\n\nBright.\n");
    assert_eq!(open(&workspace, cx), Some(copy));
}
