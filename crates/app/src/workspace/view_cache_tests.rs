//! The set's views (the set page, Cards, Issues, the Creature and Mana cost
//! overviews) in a tab draw what they would if the whole window were drawn
//! afresh, after every change they show: a card edited outside the app,
//! the filter, the zoom, the mouse wheel, a key in the agent's composer
//! next to them. A frame on screen draws only what changed, so these
//! compare such a frame (`window.draw`) with one drawn anew
//! (`window.refresh()` first), quad for quad: a view drawn from a stale
//! cache paints its old quads with its old text, and each change here
//! moves a quad (a bar, a card's outline, a row).

use gpui_kit::{Entity, Modifiers, ScrollDelta, ScrollWheelEvent, TestAppContext, VisualTestContext};
use gpui_kit::{point, px, size};

use super::Workspace;
use super::set_views_tests::{open_on, set_folder};
use crate::compare_view::Kind;
use crate::set_overview::CardsFocus;

const ALPHA: &str = "name = \"Alpha\"\ntype_line = \"Creature — Elf\"\nrarity = \"common\"\nmana_cost = \"{G}\"\n\
                     power = \"1\"\ntoughness = \"1\"\nrules_text = \"When this creature enters the battlefield, draw a card.\"\n";
const BETA: &str = "name = \"Beta\"\ntype_line = \"Instant\"\nrarity = \"rare\"\nmana_cost = \"{R}\"\n\
                    rules_text = \"Beta deals 3 damage to any target.\"\nflag = \"Too strong?\"\n";
const GIANT: &str = "name = \"Giant\"\ntype_line = \"Creature — Giant\"\nrarity = \"uncommon\"\n\
                     mana_cost = \"{2}{R}{R}\"\npower = \"4\"\ntoughness = \"4\"\n";

/// What the window's last frame painted: its quads and underlines.
pub(super) fn painted(cx: &mut VisualTestContext) -> Vec<String> {
    cx.update(|window, _| {
        let mut lines: Vec<String> = window.painted_quads().iter().map(|quad| format!("{quad:?}")).collect();
        lines.extend(window.painted_underlines().iter().map(|line| format!("{line:?}")));
        lines.sort();
        lines
    })
}

/// Draws a frame as a window on screen does (only what changed), then the
/// whole window anew, and checks they painted the same. What was painted.
pub(super) fn check_frame(what: &str, cx: &mut VisualTestContext) -> Vec<String> {
    // Two frames, as a window on screen draws them: a view that lays out
    // from the size it had last frame (Cards) takes a new one a frame later.
    for _ in 0..2 {
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }
    let drawn = painted(cx);
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
    let fresh = painted(cx);
    if drawn != fresh {
        let missing: Vec<&String> = fresh.iter().filter(|line| !drawn.contains(line)).take(5).collect();
        let extra: Vec<&String> = drawn.iter().filter(|line| !fresh.contains(line)).take(5).collect();
        panic!("{what}: the frame differs from one drawn anew\nmissing: {missing:#?}\nstale: {extra:#?}");
    }
    fresh
}

fn open(view: &str, workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
    workspace.update_in(cx, |this, window, cx| match view {
        "set page" => this.open_overview(window, cx),
        "Cards" => this.open_cards(CardsFocus::Filter, window, cx),
        "Issues" => this.open_issues(window, cx),
        "Creature overview" => this.open_compare(Kind::Creatures, window, cx),
        "Mana cost overview" => this.open_compare(Kind::ManaCosts, window, cx),
        _ => unreachable!("{view}"),
    });
}

const VIEWS: [&str; 5] = ["set page", "Cards", "Issues", "Creature overview", "Mana cost overview"];

#[gpui_kit::test]
fn the_set_views_follow_a_card_changed_outside_the_app(cx: &mut TestAppContext) {
    let dir = set_folder("name = \"Test\"\ncode = \"TST\"\n", &[("alpha", ALPHA), ("beta", BETA)]);
    let (workspace, cx) = open_on(dir.path(), cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    for (ix, view) in VIEWS.into_iter().enumerate() {
        open(view, &workspace, cx);
        let before = check_frame(&format!("{view} opened"), cx);
        // A new card, then one edited, as the watcher hands them in.
        let added = root.join("card").join(format!("giant{ix}.toml"));
        std::fs::write(&added, GIANT.replace("Giant", &format!("Giant {ix}"))).unwrap();
        workspace.update_in(cx, |this, window, cx| this.files_changed([added].into(), window, cx));
        let after = check_frame(&format!("{view}: a card added"), cx);
        assert_ne!(before, after, "{view}: a card added shows");
        let alpha = root.join("card/alpha.toml");
        let flagged =
            format!("{ALPHA}flag = \"Check {ix}\"\n").replace("power = \"1\"", &format!("power = \"{}\"", ix + 2));
        std::fs::write(&alpha, flagged).unwrap();
        workspace.update_in(cx, |this, window, cx| this.files_changed([alpha].into(), window, cx));
        check_frame(&format!("{view}: a card edited"), cx);
    }
}

#[gpui_kit::test]
fn the_set_views_follow_the_filter_and_the_zoom(cx: &mut TestAppContext) {
    let dir = set_folder("name = \"Test\"\ncode = \"TST\"\n", &[("alpha", ALPHA), ("beta", BETA), ("giant", GIANT)]);
    let (workspace, cx) = open_on(dir.path(), cx);
    for view in VIEWS {
        open(view, &workspace, cx);
        let before = check_frame(&format!("{view} opened"), cx);
        workspace
            .update(cx, |this, cx| this.filters.update(cx, |state, cx| state.change(|f| f.colors = "R".into(), cx)));
        let red = check_frame(&format!("{view}: red only"), cx);
        assert_ne!(before, red, "{view}: the filter shows");
        workspace.update(cx, |this, cx| this.filters.update(cx, |state, cx| state.change(|f| f.colors.clear(), cx)));
        check_frame(&format!("{view}: any color"), cx);
        cx.update(|_, cx| crate::zoom::set(125, cx));
        let zoomed = check_frame(&format!("{view} at 125%"), cx);
        assert_ne!(before, zoomed, "{view}: the zoom shows");
        cx.update(|_, cx| crate::zoom::set(100, cx));
        check_frame(&format!("{view} at 100%"), cx);
        // The window narrower, then as it was: Cards lays out more or
        // fewer cards a row.
        let wide = cx.update(|window, _| window.viewport_size());
        cx.simulate_resize(size(wide.width * 0.6, wide.height));
        let narrow = check_frame(&format!("{view} in a narrower window"), cx);
        assert_ne!(before, narrow, "{view}: the width shows");
        cx.simulate_resize(wide);
        check_frame(&format!("{view} in the window as it was"), cx);
    }
}

/// An agent that is an AI as far as the views' buttons go.
struct Claude;

impl crate::agent::AgentBackend for Claude {
    fn name(&self) -> &str {
        "Claude CLI"
    }

    fn reply(
        &self,
        _: crate::agent::AgentRequest,
    ) -> futures::future::BoxFuture<'static, anyhow::Result<crate::agent::AgentReply>> {
        Box::pin(async { anyhow::bail!("not in this test") })
    }
}

/// Their AI actions (Issues' Review, the set page's Fill skeleton gaps)
/// lock and unlock as the agent is picked again after a settings change.
#[gpui_kit::test]
fn the_set_views_follow_the_agent_picked(cx: &mut TestAppContext) {
    let dir = set_folder("name = \"Test\"\ncode = \"TST\"\n", &[("alpha", ALPHA), ("beta", BETA)]);
    let (workspace, cx) = open_on(dir.path(), cx);
    for view in VIEWS {
        open(view, &workspace, cx);
        let stub = check_frame(&format!("{view} with the stub agent"), cx);
        workspace.update(cx, |this, cx| this.use_agent_backend(std::sync::Arc::new(Claude), None, cx));
        let claude = check_frame(&format!("{view} with Claude"), cx);
        if matches!(view, "set page" | "Issues") {
            assert_ne!(stub, claude, "{view}: its AI actions unlock");
        }
        let back: std::sync::Arc<dyn crate::agent::AgentBackend> = std::sync::Arc::new(crate::agent::stub::StubBackend);
        workspace.update(cx, |this, cx| this.use_agent_backend(back, None, cx));
        check_frame(&format!("{view} with the stub agent again"), cx);
    }
}

/// The guard: a key in the agent's composer draws the panel and the
/// workspace again, not the Creature overview beside them, which took
/// half of such a frame in a 400-card set (16 ms a key, 8 cached).
#[gpui_kit::test]
fn a_key_in_the_composer_leaves_the_overview_beside_it_drawn(cx: &mut TestAppContext) {
    let dir = set_folder("name = \"Test\"\ncode = \"TST\"\n", &[("alpha", ALPHA), ("giant", GIANT)]);
    let (workspace, cx) = open_on(dir.path(), cx);
    open("Creature overview", &workspace, cx);
    check_frame("Creature overview opened", cx);
    let overview = workspace.read_with(cx, |this, _| {
        this.all_items().find_map(|tab| match tab {
            super::TabItem::Compare(view) => Some(view.clone()),
            _ => None,
        })
    });
    let overview = overview.unwrap();
    let renders = |cx: &mut VisualTestContext| overview.read_with(cx, |view, _| view.renders);
    let before = renders(cx);
    let agent = workspace.read_with(cx, |this, _| this.agent.clone());
    for _ in 0..3 {
        agent.update(cx, |_, cx| cx.notify());
        workspace.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }
    assert_eq!(renders(cx), before, "drawn again for keys beside it");
    // And drawn again when it changes.
    workspace.update(cx, |this, cx| this.filters.update(cx, |state, cx| state.change(|f| f.colors = "R".into(), cx)));
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(renders(cx) > before, "not drawn again for a new filter");
}

#[gpui_kit::test]
fn the_set_views_follow_the_wheel_and_keys_beside_them(cx: &mut TestAppContext) {
    let names: Vec<(String, String)> =
        (0..40).map(|ix| (format!("giant{ix:02}"), GIANT.replace("Giant", &format!("Giant {ix:02}")))).collect();
    let cards: Vec<(&str, &str)> = names.iter().map(|(name, toml)| (name.as_str(), toml.as_str())).collect();
    let dir = set_folder("name = \"Test\"\ncode = \"TST\"\n", &cards);
    let (workspace, cx) = open_on(dir.path(), cx);
    let center = cx.update(|window, _| {
        let size = window.viewport_size();
        point(size.width / 2., size.height / 2.)
    });
    for view in VIEWS {
        open(view, &workspace, cx);
        let before = check_frame(&format!("{view} opened"), cx);
        cx.simulate_event(ScrollWheelEvent {
            position: center,
            delta: ScrollDelta::Pixels(point(px(0.), px(-300.))),
            modifiers: Modifiers::default(),
            ..Default::default()
        });
        let scrolled = check_frame(&format!("{view} scrolled down"), cx);
        assert_ne!(before, scrolled, "{view}: the wheel shows");
        // What a key in the composer does to the rest of the window: the
        // panel and the workspace around it are drawn again.
        let agent = workspace.read_with(cx, |this, _| this.agent.clone());
        agent.update(cx, |_, cx| cx.notify());
        workspace.update(cx, |_, cx| cx.notify());
        check_frame(&format!("{view} beside a key in the composer"), cx);
    }
}

/// Art that never comes: the batch stays running.
struct SlowArt;

impl crate::art::ArtBackend for SlowArt {
    fn name(&self) -> &str {
        "Slow art"
    }

    fn generate(
        &self,
        _: crate::art::ArtRequest,
    ) -> futures::future::BoxFuture<'static, anyhow::Result<crate::art::Generated>> {
        Box::pin(futures::future::pending())
    }
}

/// The set page, its tab's view.
fn set_page(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Entity<crate::set_overview::SetOverview> {
    let overview = workspace.read_with(cx, |this, _| {
        this.all_items().find_map(|tab| match tab {
            super::TabItem::Overview(view) => Some(view.clone()),
            _ => None,
        })
    });
    overview.expect("the set page's tab")
}

/// The set page's heading follows Fill skeleton gaps and the art batch,
/// which are the workspace's: started, moving on, ended and dismissed.
/// While one runs its strip moves (a spinner, a sliding bar), so no two
/// frames paint the same: then the page must have been drawn again.
#[gpui_kit::test]
fn the_set_page_follows_fill_and_art_progress(cx: &mut TestAppContext) {
    use crate::set_progress::{AgentOutcome, FillGaps};
    let dir = set_folder("name = \"Test\"\ncode = \"TST\"\n", &[("alpha", ALPHA), ("beta", BETA)]);
    let (workspace, cx) = open_on(dir.path(), cx);
    open("set page", &workspace, cx);
    let before = check_frame("the set page opened", cx);
    let overview = set_page(&workspace, cx);
    let renders = |cx: &mut VisualTestContext| overview.read_with(cx, |view, _| view.renders);
    let drawn = |cx: &mut VisualTestContext| {
        for _ in 0..2 {
            cx.run_until_parked();
            cx.update(|window, cx| window.draw(cx).clear(cx));
        }
    };

    let started = std::time::Instant::now() - std::time::Duration::from_secs(3);
    let was = renders(cx);
    workspace.update(cx, |this, cx| {
        this.fill.fill = Some(FillGaps::start(3, None, started));
        cx.notify();
    });
    drawn(cx);
    assert!(renders(cx) > was, "not drawn again for the fill started");
    let was = renders(cx);
    workspace.update(cx, |this, cx| {
        this.fill.fill.as_mut().unwrap().streamed(400);
        cx.notify();
    });
    drawn(cx);
    assert!(renders(cx) > was, "not drawn again for the answer streaming");
    workspace.update(cx, |this, cx| {
        this.fill.fill.as_mut().unwrap().finish(AgentOutcome::Cards { created: 2 });
        cx.notify();
    });
    let ready = check_frame("gaps filled", cx);
    assert_ne!(before, ready, "the fill's end shows");
    workspace.update(cx, |this, cx| this.dismiss_fill(cx));
    let dismissed = check_frame("the fill dismissed", cx);
    assert_ne!(ready, dismissed, "the strip goes");
    assert_eq!(before, dismissed, "the page as it was");

    let was = renders(cx);
    workspace.update_in(cx, |this, window, cx| {
        this.art_backend = std::sync::Arc::new(SlowArt);
        this.open_missing_art(cx);
        this.start_missing_art(window, cx);
    });
    drawn(cx);
    assert!(renders(cx) > was, "not drawn again for the art batch started");
    workspace.update(cx, |this, cx| this.cancel_batch(cx));
    let canceled = check_frame("the art batch canceled", cx);
    assert_ne!(dismissed, canceled, "the cancel shows");
    workspace.update(cx, |this, cx| this.dismiss_batch(cx));
    let gone = check_frame("the art batch dismissed", cx);
    assert_eq!(before, gone, "the page as it was");
}

/// The guard: the workspace changing (as it does for every key in a card
/// tab, whose changes it follows) draws the set page beside it again only
/// when what the page shows of it, the running actions, moved.
#[gpui_kit::test]
fn the_workspace_changing_leaves_the_set_page_drawn(cx: &mut TestAppContext) {
    let dir = set_folder("name = \"Test\"\ncode = \"TST\"\n", &[("alpha", ALPHA), ("beta", BETA)]);
    let (workspace, cx) = open_on(dir.path(), cx);
    open("set page", &workspace, cx);
    check_frame("the set page opened", cx);
    let overview = set_page(&workspace, cx);
    let renders = |cx: &mut VisualTestContext| overview.read_with(cx, |view, _| view.renders);
    let before = renders(cx);
    for _ in 0..3 {
        workspace.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }
    assert_eq!(renders(cx), before, "drawn again for a workspace change it doesn't show");
    workspace.update(cx, |this, cx| {
        this.fill.fill = Some(crate::set_progress::FillGaps::start(3, None, std::time::Instant::now()));
        cx.notify();
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(renders(cx) > before, "not drawn again for a fill started");
}
