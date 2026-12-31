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
            // The top rows can be offscreen after the first visit.
            window.scroll("card-sidebar", down, cx);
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

const PERSIST: &str = "name = 'Mossling'\ntype_line = 'Creature — Plant'\nmana_cost = '{G}'\npower = '1'\ntoughness = '1'\nart_prompt = 'A tiny plant'\nrules_text = 'Persist'\n";

fn open_linted_card(workspace: &Entity<Workspace>, text: &str, cx: &mut VisualTestContext) -> std::path::PathBuf {
    let path = card(workspace, "Mossling", cx);
    std::fs::write(&path, text).unwrap();
    workspace.update_in(cx, |this, window, cx| {
        this.right_open = false;
        this.open_path(path.clone(), window, cx);
    });
    cx.run_until_parked();
    show_sidebar(workspace, cx);
    path
}

// Art and other lints can precede this one, depending on the project.
fn reminder_row(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> usize {
    workspace.read_with(cx, |w, cx| {
        let lints = w.active_card_tab().unwrap().read(cx).lints(cx);
        lints.iter().position(|lint| lint.id == "reminder-text").expect("missing reminder")
    })
}

#[gpui_kit::test]
fn the_persist_fix_works_in_commands_without_ai(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["Mossling"], cx);
    let path = open_linted_card(&workspace, PERSIST, cx);
    let ix = reminder_row(&workspace, cx);
    assert!(shown(("lint-fix", ix), cx));
    assert!(!shown(("lint-agent-fix", ix), cx));
    click(("lint-fix", ix), cx);
    workspace.update(cx, |w, cx| w.write_all(cx));
    let after = std::fs::read_to_string(path).unwrap();
    let card = card::Card::from_toml(&after).unwrap();
    assert!(card.rules_text.as_deref().unwrap().starts_with("Persist (When this creature dies,"));
    assert!(!shown(("lint-fix", ix), cx));
    workspace.read_with(cx, |w, cx| {
        let lints = w.active_card_tab().unwrap().read(cx).lints(cx);
        assert!(lints.iter().any(|lint| lint.id == "no-art"));
        assert!(!lints.iter().any(|lint| lint.id == "reminder-text"));
    });
    assert!(!setup_open(&workspace, cx));
    assert!(!workspace.read_with(cx, |w, _| w.right_open));
}

#[gpui_kit::test]
fn a_lint_needing_ai_opens_setup_instead_of_changing_the_card(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["Mossling"], cx);
    let path = open_linted_card(&workspace, &PERSIST.replace("Persist", "Kicker {2}"), cx);
    let before = std::fs::read_to_string(&path).unwrap();
    let ix = reminder_row(&workspace, cx);
    assert!(shown(("lint-agent-fix", ix), cx));
    assert!(!shown(("lint-fix", ix), cx));
    click(("lint-agent-fix", ix), cx);
    assert!(setup_open(&workspace, cx));
    assert!(!workspace.read_with(cx, |w, _| w.right_open));
    assert_eq!(std::fs::read_to_string(path).unwrap(), before);
}

#[derive(Default)]
struct LintRecorder(std::sync::Mutex<Vec<String>>);

impl crate::agent::AgentBackend for LintRecorder {
    fn name(&self) -> &str {
        "Claude CLI"
    }

    fn reply(
        &self,
        request: crate::agent::AgentRequest,
    ) -> futures::future::BoxFuture<'static, anyhow::Result<crate::agent::AgentReply>> {
        self.0.lock().unwrap().push(request.message);
        Box::pin(async { anyhow::bail!("test backend, no changes") })
    }
}

#[gpui_kit::test]
fn commands_asks_for_only_the_clicked_lint_on_this_card(cx: &mut TestAppContext) {
    let agent = std::sync::Arc::new(LintRecorder::default());
    let (workspace, _, cx, _dir) = super::tests::workspace_and_agent(&["Mossling", "Other"], agent.clone(), cx);
    open_linted_card(&workspace, &PERSIST.replace("Persist", "Kicker {2}"), cx);
    let tab = workspace.read_with(cx, |w, _| w.active_card_tab().unwrap().clone());
    tab.update_in(cx, |tab, window, cx| tab.set_text(&PERSIST.replace("Persist", "Kicker {3}"), window, cx));
    cx.run_until_parked();
    let ix = reminder_row(&workspace, cx);
    click(("lint-agent-fix", ix), cx);
    assert!(!setup_open(&workspace, cx));
    assert!(workspace.read_with(cx, |w, _| w.right_open));
    let requests = agent.0.lock().unwrap();
    assert_eq!(requests.len(), 1);
    let prompt = &requests[0];
    assert!(prompt.contains("Lint reminder-text") && prompt.contains("Mossling.toml"), "{prompt}");
    assert!(prompt.contains("Kicker {3}") && !prompt.contains("Kicker {2}"), "{prompt}");
    assert!(!prompt.contains("Other.toml") && !prompt.contains("Lint no-art"));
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

#[gpui_kit::test]
fn drawing_a_whole_style_without_an_image_provider_only_offers_setup(cx: &mut TestAppContext) {
    let (workspace, cx, dir) = workspace(&["alpha"], cx);
    card::art_styles::copy_default(dir.path()).unwrap();
    let style = workspace.read_with(cx, |ws, cx| ws.root(cx).join("art styles/classic-painterly.toml"));
    workspace.update_in(cx, |ws, window, cx| ws.open_path(style, window, cx));
    cx.run_until_parked();
    click("style-draw-all", cx);
    assert!(setup_open(&workspace, cx));
    workspace.read_with(cx, |ws, _| {
        assert!(ws.batch.confirm.is_none());
        assert_eq!(ws.running_art_jobs(), 0);
    });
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
        this.open_drafts_in(super::drafts::Mode::Constructed, window, cx);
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
    workspace.update_in(cx, |this, window, cx| this.open_drafts_in(super::drafts::Mode::Limited, window, cx));
    cx.run_until_parked();
    let view = cx.update(|_, cx| super::drafts::limited::shown(cx).unwrap().1);
    let ask = super::games::LimitedEvent::Editor(root, crate::draft_view::EditorTask::SetUpAi);
    view.update(cx, |_, cx| cx.emit(ask));
    cx.run_until_parked();
    assert!(setup_open(&workspace, cx));
}
