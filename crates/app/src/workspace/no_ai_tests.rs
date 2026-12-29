//! Without an AI (the stub agent and placeholder art, as in every
//! workspace test): the AI's actions stay visible but locked, a click
//! opens Set Up AI, and the rest works ([`crate::ai_gate`]).

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Entity, TestAppContext, VisualTestContext};

use super::set_views_tests::{open_on, set_folder};
use super::tests::{card, workspace};
use super::{TabItem, Workspace};
use crate::ai_gate::{AiOff, PALETTE_SUFFIX};
use crate::commands::COMMANDS;

fn setup_open(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> bool {
    workspace.read_with(cx, |this, _| this.all_items().any(|tab| matches!(tab, TabItem::Setup(_))))
}

fn close_setup(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
    workspace.update_in(cx, |this, window, cx| {
        loop {
            let Some(ix) = this.pane().items().position(|tab| matches!(tab, TabItem::Setup(_))) else { break };
            this.close_tab(ix, window, cx);
        }
    });
    cx.run_until_parked();
}

/// The card's sidebar, though the test window is narrow.
pub(super) fn show_sidebar(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
    workspace.update_in(cx, |this, _, cx| {
        this.left_open = false;
        let tab = this.active_card_tab().cloned().unwrap();
        if !tab.read(cx).shows_sidebar(cx) {
            tab.update(cx, |tab, cx| tab.toggle_sidebar(cx));
        }
    });
    cx.run_until_parked();
}

pub(super) fn click(id: impl Into<gpui_kit::ElementId>, cx: &mut VisualTestContext) {
    let id = id.into();
    cx.update(|window, cx| {
        window.render_frame(cx);
        // The art rows and the Archive button are below the fold.
        if ["generate-art-1", "generate-with-reference", "archive-card"].map(gpui_kit::ElementId::from).contains(&id) {
            let down = gpui_kit::ScrollDelta::Pixels(gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(-2000.)));
            window.scroll("Rotate clockwise", down, cx);
            window.render_frame(cx);
        }
        window.click(id, cx);
    });
    cx.run_until_parked();
}

pub(super) fn shown(id: impl Into<gpui_kit::ElementId>, cx: &mut VisualTestContext) -> bool {
    let id = id.into();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.try_find(id).is_some()
    })
}

#[gpui_kit::test]
fn the_commands_sidebar_archives_the_open_card_without_ai(cx: &mut TestAppContext) {
    let (workspace, cx, dir) = workspace(&["alpha", "beta"], cx);
    let alpha = card(&workspace, "alpha", cx);
    let beta = card(&workspace, "beta", cx);
    workspace.update_in(cx, |this, window, cx| {
        this.right_open = false;
        this.open_path(beta.clone(), window, cx);
    });
    cx.run_until_parked();
    show_sidebar(&workspace, cx);
    click("archive-card", cx);

    assert!(alpha.exists());
    assert!(!beta.exists());
    assert!(workspace.read_with(cx, |this, cx| this.card_tab_for(&beta, cx).is_none()));
    let entries = card::archive::Archive::new(dir.path()).list();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].card.as_deref(), Some("beta"));
}

#[gpui_kit::test]
fn ai_actions_are_locked_and_open_set_up_ai(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["Alpha"], cx);
    assert_eq!(cx.update(|_, cx| crate::ai_gate::off(cx)), AiOff { text: true, image: true });
    let path = card(&workspace, "Alpha", cx);
    workspace.update_in(cx, |this, window, cx| {
        this.right_open = false;
        this.open_path(path.clone(), window, cx)
    });
    cx.run_until_parked();
    show_sidebar(&workspace, cx);
    let before = std::fs::read_to_string(&path).unwrap();

    // The sidebar's AI rows: still there; a click opens Set Up AI and asks
    // nothing.
    // Every AI row carries the ✦ AI mark, grayed out for another reason
    // too (no missing fields, a field the card can't have).
    for row in [
        "Suggest text for missing fields",
        "Suggest name",
        "Suggest power/toughness",
        "Fix lint issues",
        "Write flavor text",
        "Suggest art prompt",
        "Art prompt + art",
        "Balance check",
        "Make a variant",
        "Write flavor text from the lore",
        "Link to lore",
        "generate-art-1",
        "generate-with-reference",
    ] {
        assert!(shown(row, cx), "{row} stays visible");
        assert!(cx.update(|window, _| window.within(row).try_find("ai-mark").is_some()), "{row} is marked ✦ AI");
    }
    assert!(!shown("generate-art-4", cx), "Generate 4 is gone");
    assert!(cx.update(|window, _| window.within("Rotate clockwise").try_find("ai-mark").is_none()));
    for row in [
        "Write flavor text",
        "Suggest name",
        "Balance check",
        "Art prompt + art",
        "generate-art-1",
        "generate-with-reference",
    ] {
        assert!(shown(row, cx), "{row} stays visible");
        assert!(!setup_open(&workspace, cx));
        click(row, cx);
        assert!(setup_open(&workspace, cx), "{row} opens Set Up AI");
        assert!(!workspace.read_with(cx, |this, _| this.right_open), "{row}: the agent isn't asked");
        close_setup(&workspace, cx);
        workspace.update_in(cx, |this, window, cx| this.open_path(path.clone(), window, cx));
        cx.run_until_parked();
        show_sidebar(&workspace, cx);
    }
    assert_eq!(std::fs::read_to_string(&path).unwrap(), before, "nothing written");
    let art = workspace.read_with(cx, |this, cx| this.root(cx).join("card art"));
    assert!(!art.exists() || std::fs::read_dir(&art).unwrap().next().is_none(), "no art drawn");

    // The menus gray them out, the palette marks them; the rest is as it was.
    let state = workspace.read_with(cx, |this, cx| this.menu_state(cx));
    let command = |name: &str| COMMANDS.iter().find(|command| command.name == name).unwrap();
    for name in
        ["Card: Suggest Name", "Card: Generate Art", "Agent: Fix Lint Issues", "Set: Fill Skeleton Gaps (Agent)"]
    {
        let command = command(name);
        assert_eq!(command.menu_item_state(&state).filter(|on| *on), None, "{name} grayed out");
        assert!(command.palette_label(&state).ends_with(PALETTE_SUFFIX), "{name}");
        assert!(command.menu_label(&state).ends_with(PALETTE_SUFFIX), "{name}");
    }
    for name in ["Card: Duplicate", "Set: New Card", "Set: New Lore Page…", "Set: Export Card Images"] {
        assert_eq!(command(name).menu_item_state(&state), Some(true), "{name}");
        assert_eq!(command(name).palette_label(&state), name);
    }

    // The status bar's "AI off" opens Set Up AI too.
    assert!(shown("status-ai-off", cx));
    click("status-ai-off", cx);
    assert!(setup_open(&workspace, cx));
}

/// Image generation off but the text AI on: only the art actions lock.
#[gpui_kit::test]
fn only_art_locks_without_image_generation(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["Alpha"], cx);
    cx.update(|_, cx| cx.set_global(crate::agent::AgentBackendName("Claude CLI · sonnet".into())));
    assert_eq!(cx.update(|_, cx| crate::ai_gate::off(cx)), AiOff { text: false, image: true });
    let state = workspace.read_with(cx, |this, cx| this.menu_state(cx));
    let command = |name: &str| COMMANDS.iter().find(|command| command.name == name).unwrap();
    assert_eq!(command("Set: Fill Skeleton Gaps (Agent)").palette_label(&state), "Set: Fill Skeleton Gaps (Agent)");
    assert!(command("Set: Generate Art for Cards Without Art…").palette_label(&state).ends_with(PALETTE_SUFFIX));
    assert!(command("Agent: Art Prompt + Art").ai_hint(&state) == Some(crate::ai_gate::IMAGE_HINT));
    assert!(!shown("status-ai-off", cx), "the text AI is on");
}

/// Issues: one-click Fix all fixes without an AI; the agent's Fix all is
/// locked and opens Set Up AI.
#[gpui_kit::test]
fn one_click_fix_all_works_and_the_agents_is_locked(cx: &mut TestAppContext) {
    let creature = |name: &str, rules: &str| {
        format!(
            "name = \"{name}\"\ntype_line = \"Creature — Elf\"\nrarity = \"common\"\nmana_cost = \"{{G}}\"\n\
             power = \"1\"\ntoughness = \"1\"\nrules_text = \"{rules}\"\n"
        )
    };
    let alpha = creature("Alpha", "When this creature enters the battlefield, draw a card.");
    // No power and toughness: only the agent can fix it.
    let delta = "name = \"Delta\"\ntype_line = \"Creature — Elf\"\nrarity = \"common\"\nmana_cost = \"{G}\"\n";
    let dir = set_folder("name = \"Test\"\ncode = \"TST\"\n", &[("alpha", &alpha), ("delta", delta)]);
    let (workspace, cx) = open_on(dir.path(), cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    workspace.update_in(cx, |this, window, cx| {
        this.right_open = false;
        this.open_issues(window, cx)
    });
    cx.run_until_parked();

    // The agent's button (a kind without a one-click fix) is locked.
    let agent_fix = (0..20usize).map(|gx| ("issue-fix", gx)).find(|id| shown(*id, cx)).expect("✦ Fix all of this kind");
    click(agent_fix, cx);
    assert!(setup_open(&workspace, cx));
    assert!(!workspace.read_with(cx, |this, _| this.right_open), "the agent isn't asked");
    close_setup(&workspace, cx);
    workspace.update_in(cx, |this, window, cx| this.open_issues(window, cx));
    cx.run_until_parked();

    // One click fixes the wording, no AI.
    let quick = (0..20usize).map(|gx| ("issue-quick-fix", gx)).find(|id| shown(*id, cx)).expect("Fix all (1)");
    click(quick, cx);
    let text = std::fs::read_to_string(root.join("card/alpha.toml")).unwrap();
    assert!(text.contains("When this creature enters, draw a card."), "{text}");
    assert!(!setup_open(&workspace, cx));
}

/// Play Mode's Set Up AI links (a new event's and the game table's) open
/// the page in the set's editor window, which comes forward.
#[gpui_kit::test]
fn play_modes_set_up_ai_link_opens_the_page_in_an_editor_window(cx: &mut TestAppContext) {
    let dir = set_folder("name = \"Test\"\n", &[]);
    let (workspace, cx) = open_on(dir.path(), cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    let handle = workspace.update_in(cx, |this, window, cx| {
        this.open_drafts(window, cx);
        super::drafts::play_mode(cx).unwrap().0
    });
    cx.run_until_parked();
    assert!(!setup_open(&workspace, cx));
    let mut play = VisualTestContext::from_window(handle, cx);
    play.update(|_, cx| {
        assert!(crate::game_view::editor_window(&root, cx).is_some(), "an editor window: the link shows");
        crate::game_view::open_set_up_ai(&root, cx).unwrap();
    });
    cx.run_until_parked();
    assert!(setup_open(&workspace, cx));
    // A new event's and New Game's, by way of Play Mode's window.
    close_setup(&workspace, cx);
    let view = cx.update(|_, cx| super::drafts::play_mode(cx).unwrap().1);
    let ask = crate::draft_view::DraftEvent::Editor(Some(root), crate::draft_view::EditorTask::SetUpAi);
    view.update(cx, |_, cx| cx.emit(ask));
    cx.run_until_parked();
    assert!(setup_open(&workspace, cx));
}
