//! The workspace in a headless window, on a set in a temporary folder:
//! Open in New Tab opens its tab in the background.

mod original;

use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{App, AppContext as _, Entity, FocusHandle, TestAppContext, VisualTestContext};

use super::pane::PaneId;
use super::session::Session;
use super::{TabItem, Workspace};
use crate::agent::{AgentAction, AgentBackend};
use crate::cards_view::CardAction;

/// A set with a card for each name, the workspace on it in a window
/// (without the file watcher) and the overview open, the only tab.
pub(super) fn workspace<'a>(
    cards: &[&str],
    cx: &'a mut TestAppContext,
) -> (Entity<Workspace>, &'a mut VisualTestContext, tempfile::TempDir) {
    workspace_with(cards, Arc::new(crate::agent::stub::StubBackend), cx)
}

/// [`workspace`] with `backend` answering in its agent panel, and the panel.
pub(crate) fn workspace_and_agent<'a>(
    cards: &[&str],
    backend: Arc<dyn AgentBackend>,
    cx: &'a mut TestAppContext,
) -> (Entity<Workspace>, Entity<crate::agent::panel::AgentPanel>, &'a mut VisualTestContext, tempfile::TempDir) {
    let (workspace, cx, dir) = workspace_with(cards, backend, cx);
    let agent = workspace.read_with(cx, |this, _| this.agent.clone());
    (workspace, agent, cx, dir)
}

fn workspace_with<'a>(
    cards: &[&str],
    backend: Arc<dyn AgentBackend>,
    cx: &'a mut TestAppContext,
) -> (Entity<Workspace>, &'a mut VisualTestContext, tempfile::TempDir) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
    });
    // In the temp folder as the workspace names its root (canonical): on
    // Windows %TEMP% can be an 8.3 short path (C:\Users\RUNNER~1\…), and the
    // tests compare dir.path()'s paths with the workspace's.
    let temp = card::platform::canonical_or_same(&std::env::temp_dir());
    let dir = tempfile::tempdir_in(temp).unwrap();
    std::fs::write(dir.path().join("set.toml"), "name = \"Test\"\ncode = \"TST\"\n").unwrap();
    std::fs::create_dir(dir.path().join("card")).unwrap();
    for name in cards {
        let card = format!("name = \"{name}\"\ntype_line = \"Creature\"\n");
        std::fs::write(dir.path().join("card").join(format!("{name}.toml")), card).unwrap();
    }
    let root = dir.path().to_path_buf();
    let mut workspace = None;
    let window = cx.add_window(|window, cx| {
        let view = cx.new(|cx| {
            let mut this = Workspace::new(root, backend, window, cx);
            // No file watcher: its thread would wake the test's scheduler.
            this._watcher = None;
            this._watch_task = None;
            this
        });
        workspace = Some(view.clone());
        gpui_kit::base::Root::new(view, window, cx)
    });
    let workspace = workspace.unwrap();
    let cx = VisualTestContext::from_window(window.into(), cx).into_mut();
    workspace.update_in(cx, |this, window, cx| this.open_overview(window, cx));
    cx.run_until_parked();
    (workspace, cx, dir)
}

/// The card file `name` in the set as the workspace names it.
pub(super) fn card(workspace: &Entity<Workspace>, name: &str, cx: &mut VisualTestContext) -> PathBuf {
    workspace.read_with(cx, |this, cx| this.root(cx).join("card").join(format!("{name}.toml")))
}

/// Each pane's tabs by file stem ("overview" for the overview), in layout
/// order, and which pane (its place in that order) and tab are active.
fn layout(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> (Vec<Vec<String>>, usize, usize) {
    workspace.read_with(cx, |this, cx| {
        let ids = this.center.panes();
        let tabs = ids.iter().map(|id| stems(this, *id, cx)).collect();
        let active = ids.iter().position(|id| *id == this.active_pane).unwrap();
        (tabs, active, this.pane().active)
    })
}

fn stems(this: &Workspace, pane: PaneId, cx: &App) -> Vec<String> {
    let pane = this.pane_by_id(pane).unwrap();
    pane.items()
        .map(|tab| match tab {
            TabItem::Overview(_) => "overview".to_string(),
            tab => tab.path(cx).file_stem().unwrap().to_string_lossy().into_owned(),
        })
        .collect()
}

fn act(workspace: &Entity<Workspace>, action: CardAction, name: &str, cx: &mut VisualTestContext) {
    let path = card(workspace, name, cx);
    workspace.update_in(cx, |this, window, cx| this.overview_card_action(action, path, window, cx));
    cx.run_until_parked();
}

fn focused(cx: &mut VisualTestContext) -> Option<FocusHandle> {
    cx.update(|window, cx| window.focused(cx))
}

/// What `Session::load` finds: each pane's tabs and active tab, and the
/// active pane.
fn saved(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> (Vec<(Vec<String>, usize)>, usize) {
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    let session = Session::load(&root);
    (session.panes.into_iter().map(|pane| (pane.tabs, pane.active)).collect(), session.active_pane)
}

fn strings(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| name.to_string()).collect()
}

#[gpui_kit::test]
fn open_in_new_tab_keeps_the_active_tab_and_its_focus(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["alpha", "beta"], cx);
    let before = focused(cx);
    assert!(before.is_some(), "the overview has the keys");
    act(&workspace, CardAction::OpenInNewTab, "alpha", cx);
    assert_eq!(layout(&workspace, cx), (vec![strings(&["overview", "alpha"])], 0, 0));
    assert_eq!(focused(cx), before, "the keys stay with the overview");
    assert!(workspace.read_with(cx, |this, _| matches!(this.active_item(), Some(TabItem::Overview(_)))));
    // Saved like any tab.
    assert_eq!(saved(&workspace, cx), (vec![(strings(&[".set-overview", "card/alpha.toml"]), 0)], 0));
    // Shown later, it has its card and draws.
    workspace.update_in(cx, |this, window, cx| this.activate(1, window, cx));
    cx.update(|window, cx| window.render_frame(cx));
    cx.run_until_parked();
    let name = workspace.read_with(cx, |this, cx| {
        let tab = this.active_card_tab().expect("alpha's tab is shown").read(cx);
        (tab.parse_error().map(String::from), tab.card().map(|card| card.name.clone()))
    });
    assert_eq!(name, (None, Some("alpha".to_string())));
    // Plain Open still shows the tab it opens.
    workspace.update_in(cx, |this, window, cx| this.activate(0, window, cx));
    act(&workspace, CardAction::Open, "beta", cx);
    assert_eq!(layout(&workspace, cx), (vec![strings(&["overview", "beta", "alpha"])], 0, 1));
}

/// Art whose images never come: unlike the placeholder backend, no
/// thread of its own wakes the test's scheduler while the test runs.
pub(super) struct NoArt;

impl crate::art::ArtBackend for NoArt {
    fn name(&self) -> &str {
        "No art"
    }

    fn generate(
        &self,
        _: crate::art::ArtRequest,
    ) -> futures::future::BoxFuture<'static, anyhow::Result<crate::art::Generated>> {
        Box::pin(futures::future::pending())
    }
}

#[gpui_kit::test]
fn a_new_cards_art_is_drawn_for_the_file_it_was_written_to(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["alpha"], cx);
    workspace.update(cx, |this, _| this.art_backend = Arc::new(NoArt));
    // There is an alpha.toml: the new card is written to alpha_2.toml.
    let new = card::Card::from_toml("name = \"alpha\"\ntype_line = \"Creature\"\n").unwrap();
    let applied = workspace
        .update_in(cx, |this, window, cx| {
            this.apply_agent_actions(
                vec![AgentAction::CreateCard { card: Box::new(new), art: vec![2], folder: String::new(), from: None }],
                &Default::default(),
                window,
                cx,
            )
        })
        .unwrap();
    let path = card(&workspace, "alpha_2", cx);
    let chips: Vec<_> = applied.iter().map(|chip| (chip.verb, chip.path.clone())).collect();
    assert_eq!(chips, [("Created", path.clone()), ("Generating art for", path.clone())]);
    let jobs = workspace.read_with(cx, |this, _| {
        this.art_jobs.iter().map(|job| (job.card.clone(), job.targets.len())).collect::<Vec<_>>()
    });
    // The versions arrive as for any card's job (its end isn't waited for).
    assert_eq!(jobs, [(path, 2)]);
}

#[gpui_kit::test]
fn background_tabs_keep_the_order_they_were_opened_in(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["alpha", "beta", "gamma", "delta", "omega"], cx);
    let path = card(&workspace, "omega", cx);
    workspace.update_in(cx, |this, window, cx| {
        this.open_path(path, window, cx);
        this.activate(0, window, cx);
    });
    for name in ["alpha", "beta", "gamma"] {
        act(&workspace, CardAction::OpenInNewTab, name, cx);
    }
    assert_eq!(layout(&workspace, cx), (vec![strings(&["overview", "alpha", "beta", "gamma", "omega"])], 0, 0));
    // Showing a tab ends the run: the next goes right after the active tab.
    workspace.update_in(cx, |this, window, cx| {
        this.activate(4, window, cx);
        this.activate(0, window, cx);
    });
    act(&workspace, CardAction::OpenInNewTab, "delta", cx);
    assert_eq!(
        layout(&workspace, cx),
        (vec![strings(&["overview", "delta", "alpha", "beta", "gamma", "omega"])], 0, 0)
    );
}

#[gpui_kit::test]
fn open_in_new_tab_on_a_card_the_pane_shows_splits_and_keeps_the_pane_active(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["alpha"], cx);
    let path = card(&workspace, "alpha", cx);
    workspace.update_in(cx, |this, window, cx| {
        this.open_path(path, window, cx);
        this.activate(0, window, cx);
    });
    let before = focused(cx);
    act(&workspace, CardAction::OpenInNewTab, "alpha", cx);
    // The split is to the right, with the new tab; the overview stays.
    assert_eq!(layout(&workspace, cx), (vec![strings(&["overview", "alpha"]), strings(&["alpha"])], 0, 0));
    assert_eq!(focused(cx), before);
    assert_eq!(
        saved(&workspace, cx),
        (vec![(strings(&[".set-overview", "card/alpha.toml"]), 0), (strings(&["card/alpha.toml"]), 0)], 0)
    );
}

#[gpui_kit::test]
fn a_style_file_previews_the_style_and_other_toml_has_no_preview(cx: &mut TestAppContext) {
    use crate::card_tab::{CardView, TabKind};
    let (workspace, cx, dir) = workspace(&["alpha"], cx);
    card::art_styles::copy_default(dir.path()).unwrap();
    std::fs::create_dir_all(dir.path().join("template")).unwrap();
    std::fs::write(dir.path().join("template/template.toml"), "name = \"Mine\"\n").unwrap();
    let style = workspace.read_with(cx, |this, cx| this.root(cx).join("art styles/classic-painterly.toml"));
    let alpha = card(&workspace, "alpha", cx);
    workspace.update_in(cx, |this, window, cx| this.open_path(alpha, window, cx));
    workspace.update_in(cx, |this, window, cx| this.open_path(style.clone(), window, cx));
    cx.update(|window, cx| window.render_frame(cx));
    cx.run_until_parked();
    let tab = workspace.read_with(cx, |this, _| this.active_card_tab().cloned()).expect("the style's tab");
    let shown = |cx: &mut VisualTestContext| {
        tab.read_with(cx, |tab, _| {
            (tab.kind(), tab.view(), tab.style().map(|entry| entry.label().to_string()), tab.parse_error().is_some())
        })
    };
    // It opens on its Preview, the style.
    assert_eq!(shown(cx), (TabKind::ArtStyle, CardView::Preview, Some("Classic MTG painterly".into()), false));
    // It has no test image any more: Draw all art in this style… only.
    let preview = include_str!("../art_styles_view/render.rs");
    assert!(preview.contains("style-draw-all") && !preview.contains("style-test") && !preview.contains("test image"));
    // Edits show as they are typed; a parse error keeps the last style.
    let text = tab.read_with(cx, |tab, cx| tab.shown_text(cx));
    tab.update_in(cx, |tab, window, cx| tab.set_text(&text.replace("Classic MTG painterly", "Mine"), window, cx));
    cx.update(|window, cx| window.render_frame(cx));
    assert_eq!(shown(cx), (TabKind::ArtStyle, CardView::Preview, Some("Mine".into()), false));
    tab.update_in(cx, |tab, window, cx| tab.set_text("name = ", window, cx));
    cx.update(|window, cx| window.render_frame(cx));
    assert_eq!(shown(cx), (TabKind::ArtStyle, CardView::Preview, Some("Mine".into()), true));
    // template.toml has only its TOML (and History): ⌘E stays there.
    let template = workspace.read_with(cx, |this, cx| this.root(cx).join("template/template.toml"));
    workspace.update_in(cx, |this, window, cx| this.open_path(template, window, cx));
    let tab = workspace.read_with(cx, |this, _| this.active_card_tab().cloned()).expect("template's tab");
    assert_eq!(tab.read_with(cx, |tab, _| (tab.kind(), tab.view())), (TabKind::Toml, CardView::Toml));
    tab.update_in(cx, |tab, window, cx| tab.toggle_view(window, cx));
    cx.update(|window, cx| window.render_frame(cx));
    assert_eq!(tab.read_with(cx, |tab, _| tab.view()), CardView::Toml);
}

#[gpui_kit::test]
fn a_style_preview_shows_the_art_batch_however_it_was_started(cx: &mut TestAppContext) {
    use crate::art_styles_view::{ArtStylesEvent, ArtStylesView};
    use crate::set_overview::ProgressAction;
    let (workspace, cx, _dir) = workspace(&["alpha", "beta", "gamma"], cx);
    workspace.update(cx, |this, _| this.art_backend = Arc::new(NoArt));
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    let entry = card::art_styles::find(&root, "classic-painterly").unwrap();
    let view = cx.new(|_| ArtStylesView::for_file(&root, entry, String::new()));
    view.update(cx, |view, cx| view.watch(&workspace, cx));
    let shown = |cx: &mut VisualTestContext| view.read_with(cx, |view, cx| view.shown_progress(cx));
    assert_eq!(shown(cx), None);
    // Drawing in the style shown (asked from anywhere, as the menu does).
    let draw = |style: &str, workspace: &Entity<Workspace>, cx: &mut VisualTestContext| {
        workspace.update_in(cx, |this, window, cx| {
            this.run_art_styles_event(&ArtStylesEvent::DrawAll(style.into()), window, cx);
            this.start_missing_art(window, cx);
        });
        cx.run_until_parked();
    };
    draw("classic-painterly", &workspace, cx);
    assert_eq!(shown(cx), Some(("Drawing art in Classic MTG painterly".into(), true)));
    let progress = workspace.read_with(cx, |this, _| this.art_progress()).unwrap();
    assert_eq!(progress.ticks.len(), 3);
    // The count, the card drawing and the time left.
    assert!(
        progress.line.starts_with("1/3 · alpha… · about ") && progress.line.ends_with(" left"),
        "{}",
        progress.line
    );
    // Cancel all from the page: the strip stays, the button is itself again.
    workspace.update_in(cx, |this, window, cx| {
        this.run_art_styles_event(&ArtStylesEvent::Progress(ProgressAction::CancelArt), window, cx)
    });
    assert_eq!(shown(cx), Some(("Drawing art in Classic MTG painterly".into(), false)));
    workspace.update_in(cx, |this, window, cx| {
        this.run_art_styles_event(&ArtStylesEvent::Progress(ProgressAction::DismissArt), window, cx)
    });
    assert_eq!(shown(cx), None);
    // Another style's batch shows, labeled; so does the cards without art.
    draw("watercolor", &workspace, cx);
    let (title, drawing) = shown(cx).unwrap();
    assert!(title.ends_with("(another style)"), "{title}");
    assert!(!drawing);
    workspace.update(cx, |this, cx| {
        this.cancel_batch(cx);
        this.dismiss_batch(cx);
        this.open_missing_art(cx);
    });
    workspace.update_in(cx, |this, window, cx| this.start_missing_art(window, cx));
    assert_eq!(shown(cx), Some(("Art for cards without art".into(), false)));
}

#[gpui_kit::test]
fn the_create_new_art_style_page_opens_a_new_style_on_its_toml(cx: &mut TestAppContext) {
    use crate::card_tab::{CardView, TabKind};
    let (workspace, cx, _dir) = workspace(&["alpha"], cx);
    workspace.update_in(cx, |this, window, cx| this.open_art_styles(window, cx));
    let page = workspace
        .read_with(cx, |this, _| {
            this.all_items().find_map(|tab| match tab {
                TabItem::ArtStyles(view) => Some(view.clone()),
                _ => None,
            })
        })
        .expect("the Create New Art Style page");
    page.update(cx, |page, cx| page.create("Ink", cx));
    cx.run_until_parked();
    let tab = workspace.read_with(cx, |this, _| this.active_card_tab().cloned()).expect("the new style's tab");
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    assert_eq!(
        tab.read_with(cx, |tab, _| tab.path().to_path_buf()),
        card::folders::art_styles_dir(&root).join("ink.toml")
    );
    assert_eq!(tab.read_with(cx, |tab, _| (tab.kind(), tab.view())), (TabKind::ArtStyle, CardView::Toml));
}

#[gpui_kit::test]
fn accepting_several_cards_opens_the_first_and_draws_placeholders_in_the_background(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["alpha"], cx);
    workspace.update(cx, |this, _| this.art_backend = Arc::new(NoArt));
    let new = |name: &str| {
        let text = format!("name = \"{name}\"\ntype_line = \"Creature\"\nart = \"card art/{name}.png\"\n");
        card::Card::from_toml(&text).unwrap()
    };
    let alpha = card(&workspace, "alpha", cx);
    let actions = vec![
        AgentAction::CreateCard { card: Box::new(new("one")), art: vec![], folder: String::new(), from: None },
        AgentAction::CreateCard { card: Box::new(new("two")), art: vec![], folder: String::new(), from: None },
        AgentAction::UpdateCard { path: alpha.clone(), text: "name = \"alpha\"\ntype_line = \"Instant\"\n".into() },
        AgentAction::CreateCard { card: Box::new(new("three")), art: vec![1], folder: String::new(), from: None },
    ];
    let applied = workspace
        .update_in(cx, |this, window, cx| this.apply_agent_actions(actions, &Default::default(), window, cx))
        .unwrap();
    let chips: Vec<_> = applied.iter().map(|chip| chip.verb).collect();
    assert_eq!(chips, ["Created", "Created", "Updated", "Created", "Generating art for"]);
    // Only the first card opens; the others are chips.
    assert_eq!(layout(&workspace, cx), (vec![strings(&["overview", "one"])], 0, 1));
    assert!(std::fs::read_to_string(&alpha).unwrap().contains("Instant"), "the update is written");
    cx.run_until_parked();
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    for name in ["one", "two", "three"] {
        assert!(root.join(format!("card art/{name}.png")).is_file(), "{name}'s placeholder");
    }
    // The tree's search index, read in the background, has them.
    let mut names = workspace.read_with(cx, |this, _| this.search.cards().map(|c| c.name.clone()).collect::<Vec<_>>());
    names.sort();
    assert_eq!(names, ["alpha", "one", "three", "two"]);
}

#[gpui_kit::test]
fn an_answers_commit_says_who_asked_and_which_ai(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["alpha"], cx);
    let alpha = card(&workspace, "alpha", cx);
    let mark = card::attribution::AgentMark::new("codex", "gpt-5.2-codex", "Fredrik Carlsson")
        .with_reasoning("high")
        .with_prompt("Make alpha an instant");
    let actions =
        vec![AgentAction::UpdateCard { path: alpha, text: "name = \"alpha\"\ntype_line = \"Instant\"\n".into() }];
    workspace.update_in(cx, |this, window, cx| this.apply_agent_actions(actions, &mark, window, cx)).unwrap();
    cx.run_until_parked();
    let log = workspace.read_with(cx, |this, _| this.history.clone().unwrap().lock().unwrap().log(0, 5).unwrap());
    let step =
        log.iter().find(|commit| commit.entry.message == "Agent: updated card/alpha.toml").expect("the answer's step");
    assert_eq!(step.entry.who, card::news::Who::ViaAgent { by: Box::new(card::news::Who::You), mark });
    assert_eq!(step.entry.who.label(), "You via Agent (Codex gpt-5.2-codex · high)");
}

#[gpui_kit::test]
fn dropping_a_card_into_a_subfolder_moves_it_its_tab_and_its_references(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["bolt", "shock"], cx);
    // The set's folder as the workspace names it: resolved (`/private/var/…`
    // for a temporary folder on macOS, the long `C:\Users\runneradmin\…`
    // on Windows), so the folders dropped on are inside it, as the tree's
    // rows are.
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    let notice = |cx: &mut VisualTestContext| {
        workspace.read_with(cx, |this, _| this.notice.clone().unwrap_or_default().to_string())
    };
    std::fs::create_dir_all(root.join("card/red")).unwrap();
    std::fs::create_dir_all(root.join("card art")).unwrap();
    std::fs::write(root.join("card/red/bolt.toml"), "name = \"Red Bolt\"\ntype_line = \"Instant\"\n").unwrap();
    std::fs::create_dir_all(root.join("print runs")).unwrap();
    let run = "name = \"R\"\nkind = \"print-run\"\n\n[generated]\nrecipe = \"x\"\n\n[[generated.group]]\nlabel = \"R\"\ncards = [\"bolt\", \"red/bolt\", \"shock\"]\n";
    std::fs::write(root.join("print runs/r.toml"), run).unwrap();
    let shock = card(&workspace, "shock", cx);
    workspace.update_in(cx, |this, window, cx| this.open_path(shock.clone(), window, cx));
    // A unique name moves without touching the runs; the tab follows.
    workspace.update_in(cx, |this, window, cx| this.move_into(shock.clone(), root.join("card/red"), window, cx));
    let moved = root.join("card/red/shock.toml");
    assert!(moved.is_file() && !shock.exists(), "{}", notice(cx));
    assert_eq!(layout(&workspace, cx).0, vec![strings(&["overview", "shock"])]);
    let tab_path = workspace.read_with(cx, |this, cx| this.active_item().unwrap().path(cx).to_path_buf());
    assert_eq!(tab_path, moved);
    // A card that goes by its path: the run follows it.
    std::fs::create_dir_all(root.join("card/blue")).unwrap();
    let red_bolt = root.join("card/red/bolt.toml");
    workspace.update_in(cx, |this, window, cx| this.move_into(red_bolt, root.join("card/blue"), window, cx));
    let run = std::fs::read_to_string(root.join("print runs/r.toml")).unwrap();
    assert!(run.contains("\"blue/bolt\"") && !run.contains("red/bolt"), "{run}");
    // Not into another content folder: nothing moves, the notice says why.
    workspace.update_in(cx, |this, window, cx| this.move_into(moved.clone(), root.join("card art"), window, cx));
    assert!(moved.is_file());
    assert_eq!(notice(cx), "Cards stay in card/: shock.toml can't move into card art/");
    // Renaming a folder takes its cards along.
    workspace.update_in(cx, |this, window, cx| this.rename_folder(&root.join("card/blue"), "cyan", window, cx));
    assert!(root.join("card/cyan/bolt.toml").is_file(), "{}", notice(cx));
    let run = std::fs::read_to_string(root.join("print runs/r.toml")).unwrap();
    assert!(run.contains("\"cyan/bolt\""), "{run}");
}

#[gpui_kit::test]
fn renaming_a_style_file_renames_the_style_on_the_cards_and_the_set(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["alpha"], cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    let notice = |cx: &mut VisualTestContext| {
        workspace.read_with(cx, |this, _| this.notice.clone().unwrap_or_default().to_string())
    };
    std::fs::create_dir_all(root.join("art styles")).unwrap();
    let ink = root.join("art styles/ink.toml");
    std::fs::write(&ink, "name = \"Ink\"\nprompt = \"ink wash\"\n").unwrap();
    std::fs::write(root.join("set.toml"), "name = \"Test\"\ncode = \"TST\"\nart_style = \"ink\"\n").unwrap();
    let alpha = card(&workspace, "alpha", cx);
    std::fs::write(&alpha, "name = \"alpha\"\ntype_line = \"Creature\"\nart_style = \"ink\"\n").unwrap();
    workspace.update_in(cx, |this, window, cx| this.open_path(ink.clone(), window, cx));
    // The name typed becomes an id; the card, the set and the tab follow.
    workspace.update_in(cx, |this, window, cx| this.rename_art_style_file(&ink, "Sea Ink", window, cx));
    let sea_ink = root.join("art styles/sea-ink.toml");
    assert!(sea_ink.is_file() && !ink.exists(), "{}", notice(cx));
    assert!(std::fs::read_to_string(&alpha).unwrap().contains("art_style = \"sea-ink\""));
    assert!(std::fs::read_to_string(root.join("set.toml")).unwrap().contains("art_style = \"sea-ink\""));
    let tab_path = workspace.read_with(cx, |this, cx| this.active_item().unwrap().path(cx).to_path_buf());
    assert_eq!(tab_path, sea_ink);
    assert_eq!(notice(cx), "Renamed art styles/ink.toml to art styles/sea-ink.toml, updating 2 files");
    // Not onto a built-in's id, which would replace that style.
    workspace.update_in(cx, |this, window, cx| {
        this.rename_art_style_file(&sea_ink, card::art_styles::DEFAULT_ID, window, cx)
    });
    assert!(sea_ink.is_file());
    assert!(notice(cx).contains("is a built-in style's id"), "{}", notice(cx));
}

#[gpui_kit::test]
fn duplicating_a_style_file_copies_it_beside_it_and_opens_the_copy(cx: &mut TestAppContext) {
    use crate::card_tab::{CardView, TabKind};
    let (workspace, cx, _dir) = workspace(&["alpha"], cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    std::fs::create_dir_all(root.join("art styles/night")).unwrap();
    let ink = root.join("art styles/night/ink.toml");
    std::fs::write(&ink, "# mine\nname = \"Ink\"\nprompt = \"ink wash\"\n").unwrap();
    workspace.update_in(cx, |this, window, cx| this.duplicate_art_style_file(ink.clone(), window, cx));
    cx.run_until_parked();
    let copy = root.join("art styles/night/ink-2.toml");
    assert_eq!(std::fs::read_to_string(&copy).unwrap(), "# mine\nname = \"Ink copy\"\nprompt = \"ink wash\"\n");
    let tab = workspace.read_with(cx, |this, _| this.active_card_tab().cloned()).expect("the copy's tab");
    let shown = tab.read_with(cx, |tab, _| (tab.path().to_path_buf(), tab.kind(), tab.view()));
    assert_eq!(shown, (copy, TabKind::ArtStyle, CardView::Preview));
    let message = workspace.read_with(cx, |this, _| {
        let history = this.history.clone().unwrap();
        let history = history.lock().unwrap();
        history.log(0, 1).unwrap().remove(0).entry.message.clone()
    });
    assert_eq!(message, "Duplicate art styles/night/ink.toml as art styles/night/ink-2.toml");
}

#[gpui_kit::test]
fn keywords_move_to_files_and_a_keyword_file_previews_it(cx: &mut TestAppContext) {
    use crate::card_tab::{CardView, TabKind};
    let (workspace, cx, dir) = workspace(&["alpha"], cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    std::fs::write(
        root.join("set.toml"),
        "name = \"Test\"\ncode = \"TST\"\n\n[[keywords]]\nname = \"Pack\"\npattern = \"Pack {N}\"\nreminder = \"Find {N:words}.\"\n",
    )
    .unwrap();
    std::fs::write(
        root.join("card/alpha.toml"),
        "name = \"alpha\"\ntype_line = \"Creature\"\nrules_text = \"Pack 2\"\n",
    )
    .unwrap();
    // Opening the set moves the keyword into keywords/pack.toml (as
    // open_project does, without its file watcher).
    let told = workspace.update(cx, |this, cx| this.migrate_keywords(&root, cx));
    assert_eq!(told.as_deref(), Some("Moved 1 keyword from set.toml to keywords/, one file each"));
    let pack = root.join("keywords/pack.toml");
    assert!(pack.is_file(), "{:?}", std::fs::read_dir(dir.path()).unwrap().collect::<Vec<_>>());
    assert!(!std::fs::read_to_string(root.join("set.toml")).unwrap().contains("keywords"));
    let names = workspace.read_with(cx, |this, cx| {
        this.project.read(cx).set.keywords.iter().map(|k| k.name.clone()).collect::<Vec<_>>()
    });
    assert_eq!(names, ["Pack"]);
    // Its file opens on its Preview, which follows the text.
    workspace.update_in(cx, |this, window, cx| this.open_path(pack.clone(), window, cx));
    cx.update(|window, cx| window.render_frame(cx));
    cx.run_until_parked();
    let tab = workspace.read_with(cx, |this, _| this.active_card_tab().cloned()).expect("the keyword's tab");
    let shown = |cx: &mut VisualTestContext| {
        tab.read_with(cx, |tab, _| (tab.kind(), tab.view(), tab.keyword().map(|entry| entry.label().to_string())))
    };
    assert_eq!(shown(cx), (TabKind::Keyword, CardView::Preview, Some("Pack".into())));
    let text = tab.read_with(cx, |tab, cx| tab.shown_text(cx));
    tab.update_in(cx, |tab, window, cx| tab.set_text(&text.replace("\"Pack\"", "\"Herd\""), window, cx));
    cx.update(|window, cx| window.render_frame(cx));
    assert_eq!(shown(cx), (TabKind::Keyword, CardView::Preview, Some("Herd".into())));
    // The Keywords page lists it.
    workspace.update_in(cx, |this, window, cx| this.open_keywords(Some("pack"), window, cx));
    cx.update(|window, cx| window.render_frame(cx));
    let page = workspace.read_with(cx, |this, _| this.active_item().map(|tab| matches!(tab, TabItem::Keywords(_))));
    assert_eq!(page, Some(true));
}

#[gpui_kit::test]
fn renaming_a_keyword_renames_it_on_cards_in_one_history_step(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["alpha", "beta"], cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    std::fs::create_dir_all(root.join("keywords")).unwrap();
    let pack = root.join("keywords/pack.toml");
    std::fs::write(
        &pack,
        "# Pack\nname = \"Pack\"\npattern = \"Pack {N}\"\nreminder = \"When {this:creature} attacks, find {N:a}.\"\nexample_card = \"alpha\"\n",
    )
    .unwrap();
    let alpha = card(&workspace, "alpha", cx);
    std::fs::write(&alpha, "name = \"alpha\"\ntype_line = \"Creature\"\nrules_text = \"Trample, Pack 2\"\n").unwrap();
    let last_commit = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        workspace.read_with(cx, |this, _| {
            let history = this.history.clone().unwrap();
            let history = history.lock().unwrap();
            let commit = history.log(0, 1).unwrap().remove(0);
            (commit.entry.message.clone(), commit.files.iter().map(|(_, path)| path.clone()).collect::<Vec<_>>())
        })
    };
    let notice = |cx: &mut VisualTestContext| {
        workspace.read_with(cx, |this, _| this.notice.clone().unwrap_or_default().to_string())
    };

    // The Keywords page: the name field renames it on the cards.
    workspace.update_in(cx, |this, window, cx| this.open_keywords(Some("Pack"), window, cx));
    cx.update(|window, cx| window.render_frame(cx));
    let page = workspace.read_with(cx, |this, _| match this.active_item() {
        Some(TabItem::Keywords(view)) => view.clone(),
        _ => panic!("the Keywords page"),
    });
    let headings = page.read_with(cx, |view, _| view.used_heading(view.selected_keyword().unwrap()));
    assert_eq!(headings, ("Used on 1 card".to_string(), "No cards use Pack yet.".to_string()));
    page.update_in(cx, |view, window, cx| view.rename_to("Herd", window, cx));
    cx.run_until_parked();
    assert_eq!(page.read_with(cx, |view, _| view.message()).as_deref(), Some("Renamed Pack to Herd on 1 card"));
    let headings = page.read_with(cx, |view, _| view.used_heading(view.selected_keyword().unwrap()));
    assert_eq!(headings.0, "Used on 1 card");
    assert_eq!(notice(cx), "Renamed Pack to Herd on 1 card");
    assert!(std::fs::read_to_string(&alpha).unwrap().contains("rules_text = \"Trample, Herd 2\""));
    let text = std::fs::read_to_string(&pack).unwrap();
    assert_eq!(
        text,
        "# Pack\nname = \"Herd\"\npattern = \"Herd {N}\"\nreminder = \"When {this:creature} attacks, find {N:a}.\"\n"
    );
    let (message, mut files) = last_commit(cx);
    files.sort();
    assert_eq!(message, "Rename keyword Pack to Herd on 1 card");
    assert_eq!(files, ["card/alpha.toml", "keywords/pack.toml"]);

    // Its file renamed to the name it has: just the file, the keyword
    // working as before.
    workspace.update_in(cx, |this, window, cx| this.rename_keyword_file(&pack, "herd", window, cx));
    let herd = root.join("keywords/herd.toml");
    assert!(herd.is_file() && !pack.exists());
    assert_eq!(last_commit(cx).0, "Rename keywords/pack.toml to keywords/herd.toml");
    let names: Vec<String> = card::project::load_set(&root).unwrap().keywords.into_iter().map(|k| k.name).collect();
    assert_eq!(names, ["Herd"]);

    // File and name together (the prompt's first answer), from the
    // file's Preview: one step.
    workspace.update_in(cx, |this, window, cx| this.open_path(herd.clone(), window, cx));
    cx.update(|window, cx| window.render_frame(cx));
    let old = card::keywords::Keyword::from_toml(&std::fs::read_to_string(&herd).unwrap()).unwrap();
    let new = card::keywords::rename::renamed(&old, "Swarm");
    let text = card::keywords::files::with_fields(&std::fs::read_to_string(&herd).unwrap(), &new);
    let swarm = root.join("keywords/swarm.toml");
    let summary = workspace.update_in(cx, |this, window, cx| {
        this.rename_keyword(&herd, &text, &old, &new, Some(swarm.clone()), window, cx)
    });
    assert_eq!(summary, "Renamed Herd to Swarm on 1 card");
    assert!(swarm.is_file() && !herd.exists());
    assert!(std::fs::read_to_string(&alpha).unwrap().contains("Trample, Swarm 2"));
    assert_eq!(last_commit(cx).0, "Rename keyword Herd to Swarm on 1 card (keywords/herd.toml to keywords/swarm.toml)");
    let tab_path =
        workspace.read_with(cx, |this, cx| this.active_card_tab().map(|tab| tab.read(cx).path().to_path_buf()));
    assert_eq!(tab_path, Some(swarm.clone()));

    // The Preview's name field: through the tab, to the workspace.
    let view = workspace
        .read_with(cx, |this, _| this.active_card_tab().cloned())
        .and_then(|tab| tab.read_with(cx, |tab, _| tab.keyword_view_for_test()))
        .expect("the Preview's view");
    view.update_in(cx, |view, window, cx| view.rename_to("Horde", window, cx));
    cx.run_until_parked();
    assert!(std::fs::read_to_string(&alpha).unwrap().contains("Trample, Horde 2"));
    assert!(std::fs::read_to_string(&swarm).unwrap().contains("name = \"Horde\""));
    assert_eq!(last_commit(cx).0, "Rename keyword Swarm to Horde on 1 card");
}

/// The tree after a frame is drawn: its selected row and open folders.
fn tree(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> (Option<PathBuf>, Vec<PathBuf>) {
    cx.update(|window, cx| window.render_frame(cx));
    workspace.read_with(cx, |this, _| (this.tree_selected.clone(), this.expanded.iter().cloned().collect()))
}

#[gpui_kit::test]
fn showing_a_card_opens_its_folders_and_selects_its_row(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["Alpha"], cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    let deep = root.join("card/white/rares/Deep.toml");
    std::fs::create_dir_all(deep.parent().unwrap()).unwrap();
    std::fs::write(&deep, "name = \"Deep\"\ntype_line = \"Creature\"\n").unwrap();
    workspace.update_in(cx, |this, _, cx| this.refresh_entries_from(cx));
    assert_eq!(tree(&workspace, cx).0, Some(root.join(".set-overview")), "the overview's row");

    workspace.update_in(cx, |this, window, cx| this.open_path(deep.clone(), window, cx));
    cx.run_until_parked();
    let (selected, expanded) = tree(&workspace, cx);
    assert_eq!(selected, Some(deep.clone()));
    for folder in ["card", "card/white", "card/white/rares"] {
        assert!(expanded.contains(&root.join(folder)), "{folder} opened");
    }
    let saved = Session::load(&root).expanded.unwrap();
    assert!(saved.contains(&"card/white/rares".to_string()), "kept as an open by hand is: {saved:?}");
    workspace.read_with(cx, |this, _| assert!(this.entries.iter().any(|entry| entry.path == deep)));

    // Closed by hand, the folder stays closed while the tab stays shown.
    workspace.update_in(cx, |this, _, cx| this.toggle_expanded(root.join("card/white"), cx));
    assert!(!tree(&workspace, cx).1.contains(&root.join("card/white")));

    // Back to the overview tab, and to the card's: open again.
    workspace.update_in(cx, |this, window, cx| this.activate(0, window, cx));
    assert_eq!(tree(&workspace, cx).0, Some(root.join(".set-overview")));
    workspace.update_in(cx, |this, window, cx| this.activate(1, window, cx));
    let (selected, expanded) = tree(&workspace, cx);
    assert_eq!(selected, Some(deep));
    assert!(expanded.contains(&root.join("card/white")));
}

#[gpui_kit::test]
fn cards_and_issues_select_their_rows_and_settings_leaves_the_tree(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["Alpha"], cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    workspace.update_in(cx, |this, window, cx| this.open_issues(window, cx));
    assert_eq!(tree(&workspace, cx).0, Some(root.join(crate::issues_view::TAB_FILE)));
    workspace.update_in(cx, |this, window, cx| this.open_cards(crate::set_overview::CardsFocus::Filter, window, cx));
    let (selected, expanded) = tree(&workspace, cx);
    assert_eq!(selected, Some(root.join(crate::cards_view::TAB_FILE)));
    assert!(!expanded.contains(&root.join(".mtg")), "no hidden folder opened");

    workspace.update_in(cx, |this, window, cx| this.open_settings(window, cx));
    let (selected, expanded) = tree(&workspace, cx);
    assert_eq!(selected, Some(root.join(crate::cards_view::TAB_FILE)), "no row: the selection stays");
    assert!(!expanded.contains(&root.join(".mtg")));
}

#[gpui_kit::test]
fn the_tree_with_the_keys_isnt_moved_until_they_leave(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["Alpha", "Beta"], cx);
    let (alpha, beta) = (card(&workspace, "Alpha", cx), card(&workspace, "Beta", cx));
    workspace.update_in(cx, |this, window, cx| {
        this.tree_focus.focus(window, cx);
        this.tree_selected = Some(alpha.clone());
        this.open_in_new_tab(beta.clone(), window, cx);
        this.activate(1, window, cx);
        this.tree_focus.focus(window, cx);
    });
    assert_eq!(tree(&workspace, cx).0, Some(alpha.clone()), "the keys' row stays");
    workspace.update_in(cx, |this, window, cx| this.focus_active_tab(window, cx));
    assert_eq!(tree(&workspace, cx).0, Some(beta));
    // Space on a row: the tab is the keys' row, which stays.
    workspace.update_in(cx, |this, window, cx| {
        this.tree_focus.focus(window, cx);
        this.tree_selected = Some(alpha.clone());
        this.open_selected_row(true, window, cx);
    });
    assert_eq!(tree(&workspace, cx).0, Some(alpha));
}

/// App ▸ About (the menus' and the palette's action) opens About in the
/// window, not a native alert; Esc closes it.
#[gpui_kit::test]
fn about_opens_in_the_window_and_escape_closes_it(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["Alpha"], cx);
    workspace.update_in(cx, |this, window, cx| this.focus_handle.focus(window, cx));
    cx.dispatch_action(super::ShowAbout);
    cx.run_until_parked();
    assert!(!cx.has_pending_prompt());
    assert!(workspace.read_with(cx, |this, _| this.about.is_some()));
    cx.simulate_keystrokes("escape");
    assert!(workspace.read_with(cx, |this, _| this.about.is_none()));
}

#[gpui_kit::test]
fn the_trees_copy_path_puts_the_full_or_set_relative_path_on_the_clipboard(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["alpha"], cx);
    let path = card(&workspace, "alpha", cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    let copied = |cx: &mut VisualTestContext| cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text()));
    workspace.update(cx, |this, cx| this.copy_tree_path(&path, true, cx));
    assert_eq!(copied(cx).as_deref(), Some("card/alpha.toml"));
    workspace.update(cx, |this, cx| this.copy_tree_path(&path, false, cx));
    assert_eq!(copied(cx), Some(path.display().to_string()));
    workspace.update(cx, |this, cx| this.copy_tree_path(&root.join("card"), true, cx));
    assert_eq!(copied(cx).as_deref(), Some("card"));
}

/// A set in Swedish names a card's tab in Swedish, with the English name
/// in its tooltip; the menus offer English names (`crate::card_names`).
#[gpui_kit::test]
fn a_set_in_swedish_titles_card_tabs_with_their_swedish_names(cx: &mut TestAppContext) {
    let (workspace, cx, dir) = workspace(&["giant"], cx);
    let path = card(&workspace, "giant", cx);
    std::fs::write(dir.path().join("set.toml"), "name = \"Test\"\ncode = \"TST\"\nlanguage = \"sv\"\n").unwrap();
    let giant = "name = \"Giant of Hesterslid\"\ntype_line = \"Creature — Giant\"\n\n\
                 [lang.sv]\nname = \"Jätten från Hesterslid\"\n";
    std::fs::write(&path, giant).unwrap();
    workspace.update_in(cx, |this, window, cx| {
        this.project.update(cx, |project, cx| {
            project.reload_set();
            cx.notify();
        });
        this.open_path(path.clone(), window, cx);
    });
    cx.run_until_parked();
    let (title, tip) = workspace.read_with(cx, |this, cx| {
        let tab = this.card_tab_for(&path, cx).unwrap().read(cx);
        (tab.title(cx), tab.title_tip(cx))
    });
    assert_eq!(title, "Jätten från Hesterslid");
    assert_eq!(tip, "Jätten från Hesterslid · Giant of Hesterslid");
    let state = workspace.read_with(cx, |this, cx| this.menu_state(cx));
    assert_eq!((state.language.as_deref(), state.names_in_english), (Some("Swedish"), false));
    // The tree keeps the file name, with both names as its tooltip.
    let set = workspace.read_with(cx, |this, cx| this.project.read(cx).set.clone());
    let card = card::Card::from_toml(giant).unwrap();
    assert_eq!(
        crate::card_names::both_names(&set, &card).as_deref(),
        Some("Jätten från Hesterslid · Giant of Hesterslid")
    );
}
