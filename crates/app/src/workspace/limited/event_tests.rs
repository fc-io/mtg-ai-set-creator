//! An event's tab, with real clicks and keys in the whole workspace: its
//! four views, picking, undo, saved builds, the Commands sidebar beside it
//! and in a pane too narrow for it, and that closing it stops the bots.

use std::path::Path;
use std::sync::{Arc, Mutex};

use card::draft::{self, Build, Draft, Format, Source, store};
use gpui_kit::component::input::Undo;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{ElementId, Entity, Modifiers, MouseButton, SharedString, TestAppContext, VisualTestContext, px, size};

use super::super::pane_group::SplitDirection;
use super::super::{CloseActiveTab, ReopenClosedTab, ToggleCardSidebar, Workspace};
use super::tests::{Stage, event, open, page, part, row, rows, titles};
use super::{EventAction, Spot};
use crate::draft_view::{DraftView, EventCommand, EventView, Part};
use crate::workspace::constructed::tests::{click as click_row, draw};

/// Presses the element `id`, which must be drawn.
fn press(cx: &mut VisualTestContext, id: impl Into<ElementId>) {
    let id = id.into();
    cx.update(|window, cx| window.click(id, cx));
    draw(cx);
}

fn keys(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    draw(cx);
}

fn drawn(cx: &mut VisualTestContext, id: impl Into<ElementId>) -> bool {
    let id = id.into();
    cx.update(|window, _| window.try_find(id).is_some())
}

/// A command's row in the sidebar.
fn command(name: &'static str) -> SharedString {
    name.into()
}

fn tile(main: bool, id: usize) -> SharedString {
    format!("deck-tile-{}-{id}", if main { "main" } else { "side" }).into()
}

fn table(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> Entity<DraftView> {
    page(view, cx).read_with(cx, |page, _| page.view().expect("the event").clone())
}

fn shows(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> EventView {
    table(view, cx).read_with(cx, |v, _| v.event_view().expect("an event's tab"))
}

fn draft_of(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> Draft {
    let table = table(view, cx);
    table.read_with(cx, |v, _| {
        assert_eq!(v.page_error(), None);
        v.shown_event().unwrap().clone()
    })
}

/// Opens the event `id` of Alpha by its row.
fn open_event<'a>(
    stage: &Stage,
    id: &str,
    cx: &'a mut TestAppContext,
) -> (Entity<Workspace>, &'a mut VisualTestContext) {
    stage.add(&["ALP"]);
    let (view, cx) = open(Some(&stage.library), cx);
    // Tall enough for the whole page, and wide enough beside the agent: a
    // click needs its element in sight.
    cx.simulate_resize(size(px(1960.), px(2600.)));
    view.update(cx, |ws, cx| ws.toggle_expanded(Spot::Events.path(&stage.alpha), cx));
    draw(cx);
    click_row(cx, row(&Spot::Event(id.to_owned()).path(&stage.alpha)));
    draw(cx);
    (view, cx)
}

/// Saves `d` over what it was, picks and builds taken back too.
fn rewrite(root: &Path, d: &Draft) {
    std::fs::remove_file(Spot::Event(d.id.clone()).path(root)).unwrap();
    store::save(root, d).unwrap();
}

/// An event dealt to you alone.
fn alone(root: &Path, format: Format, picked: bool) -> String {
    let deal = match format {
        Format::Sealed => draft::supply::sealed(root, "draft-night", true, Some(7), 15),
        _ => draft::supply::arena_with_strength(
            root,
            "draft-night",
            true,
            Some(7),
            &[],
            draft::ranking::Filter::Human,
            100,
        ),
    };
    let mut d =
        Draft { id: store::new_id(), deal: deal.unwrap(), local: true, model: "Local".into(), ..Draft::default() };
    while picked && !d.complete() {
        let turn = d.turn(0).unwrap();
        let id = turn.offered[0];
        d.lock(0, turn, id, Source::Human, String::new(), String::new()).unwrap();
    }
    store::save(root, &d).unwrap();
    d.id
}

#[gpui_kit::test]
fn cards_are_picked_with_the_keys_the_mouse_and_the_sidebar(cx: &mut TestAppContext) {
    let stage = Stage::new();
    let id = event(&stage.alpha, false, 0);
    let (view, cx) = open_event(&stage, &id, cx);
    assert_eq!(shows(&view, cx), EventView::Draft);
    assert!(drawn(cx, "event-commands") && drawn(cx, "event-card"));
    // Nothing is selected: the command picks nothing.
    press(cx, command("Pick to Main Deck"));
    assert!(draft_of(&view, cx).pool(0).is_empty());
    let offered = |cx: &mut VisualTestContext| draft_of(&view, cx).turn(0).unwrap().offered;
    let [first, second, third] = [0, 1, 2].map(|n| {
        let card = offered(cx)[0];
        press(cx, ("pack-card", card));
        match n {
            0 => press(cx, command("Pick to Main Deck")),
            1 => keys(cx, "shift-enter"),
            _ => keys(cx, "enter"),
        }
        card
    });
    let d = draft_of(&view, cx);
    assert_eq!((d.pool(0), &d.working.main), (vec![first, second, third], &vec![first, third]));
    // Its row in the tree counts them.
    assert!(rows(&view, cx).contains(&"    event 3/45".to_owned()));
    // Moved in the deck area, and taken back; the picks stay.
    cx.update(|window, cx| window.double_click(tile(true, first), cx));
    draw(cx);
    assert_eq!(draft_of(&view, cx).working.main, [third]);
    keys(cx, "secondary-z");
    let d = draft_of(&view, cx);
    assert_eq!((d.pool(0).len(), d.working.main.len()), (3, 2));
    // D and the row hide the deck, and show it again.
    keys(cx, "d");
    assert!(!drawn(cx, "main-area"));
    press(cx, command("Show Deck"));
    assert!(drawn(cx, "main-area"));
    // The menu and the palette do the same as the sidebar.
    let card = offered(cx)[0];
    press(cx, ("pack-card", card));
    cx.dispatch_action(EventAction(EventCommand::PickSide));
    draw(cx);
    assert_eq!(draft_of(&view, cx).pool(0).len(), 4);
    let can = view.read_with(cx, |ws, cx| ws.menu_state(cx).scope.event);
    assert!(can.is_event() && can.can(EventCommand::Close) && !can.can(EventCommand::PickMain));
    assert!(!can.can(EventCommand::SaveBuild));
}

/// The last pick leads to the deck, a saved build to a row, the reveal to
/// the results and the replay.
#[gpui_kit::test]
fn an_event_goes_through_its_four_views_in_one_tab(cx: &mut TestAppContext) {
    let stage = Stage::new();
    let id = event(&stage.alpha, true, 0);
    // The last round again.
    let mut d = store::read(&stage.alpha, &id).unwrap();
    d.picks.truncate(d.picks.len() - draft::SEATS);
    rewrite(&stage.alpha, &d);
    let (view, cx) = open_event(&stage, &id, cx);
    let title = titles(&view, cx);
    assert_eq!(shows(&view, cx), EventView::Draft);
    // The deck shows while picking too; nothing is revealed yet.
    press(cx, "event-deck");
    assert_eq!((shows(&view, cx), part(&page(&view, cx), cx)), (EventView::Deck, Some(Part::Deck)));
    for off in ["event-results", "event-replay"] {
        press(cx, off);
        assert_eq!(shows(&view, cx), EventView::Deck);
    }
    press(cx, "event-draft");
    let last = draft_of(&view, cx).turn(0).unwrap().offered[0];
    cx.update(|window, cx| window.double_click(("pack-card", last), cx));
    draw(cx);
    assert!(draft_of(&view, cx).complete());
    assert_eq!(shows(&view, cx), EventView::Deck);
    // What the sidebar has isn't on the page as well.
    assert!(!drawn(cx, "reveal") && !drawn(cx, "hand") && drawn(cx, "save-build"));
    press(cx, command("Suggest Deck"));
    press(cx, command("Draw Seven"));
    assert!(drawn(cx, "clear-hand"));
    press(cx, command("Save Build"));
    assert!(draft_of(&view, cx).latest(0).is_some() && drawn(cx, "as-saved"));
    click_row(cx, "limited-fold".into());
    assert!(rows(&view, cx).contains(&"      build 1".to_owned()));
    // The pool, where the packs were: no pack to pick from.
    press(cx, "event-draft");
    assert!(drawn(cx, ("pack-card", last)) && !drawn(cx, "main-area"));
    keys(cx, "enter");
    press(cx, command("Reveal Table"));
    assert_eq!(shows(&view, cx), EventView::Results);
    press(cx, ("seat", 1usize));
    assert!(drawn(cx, command("Rebuild")) && !drawn(cx, "rebuild"));
    press(cx, "event-replay");
    assert_eq!(shows(&view, cx), EventView::Replay);
    assert!(drawn(cx, ("seek", 0usize)));
    assert_eq!(titles(&view, cx), title, "one tab all along");
    assert_eq!(draft_of(&view, cx), store::read(&stage.alpha, &id).unwrap());
}

/// Two different builds, then the row of each.
#[gpui_kit::test]
fn a_saved_builds_row_opens_the_deck_at_that_build(cx: &mut TestAppContext) {
    let stage = Stage::new();
    let id = event(&stage.alpha, true, 2);
    let mut d = store::read(&stage.alpha, &id).unwrap();
    let cut = d.builds.iter().rposition(|build| build.seat == 0).unwrap();
    let moved = d.builds[cut].main.pop().unwrap();
    d.builds[cut].basics[0] += 1;
    let own: Vec<Build> = d.builds.iter().filter(|build| build.seat == 0).cloned().collect();
    rewrite(&stage.alpha, &d);
    let (view, cx) = open_event(&stage, &id, cx);
    press(cx, "event-draft");
    click_row(cx, "limited-fold".into());
    let same = |d: &Draft, build: &Build| {
        let sorted = |build: &Build| std::collections::BTreeSet::from_iter(build.main.iter().copied());
        sorted(&d.working) == sorted(build) && d.working.basics == build.basics
    };
    for n in [1, 2] {
        click_row(cx, format!("tree-row build-{n}"));
        assert_eq!(shows(&view, cx), EventView::Deck);
        assert!(same(&draft_of(&view, cx), &own[n - 1]), "build {n}");
        assert!(drawn(cx, "as-saved"));
    }
    assert_eq!(titles(&view, cx).len(), 1);
    // A change no build has isn't thrown away: it asks, and can be kept.
    cx.update(|window, cx| window.double_click(tile(false, moved), cx));
    draw(cx);
    let changed = draft_of(&view, cx);
    assert!(!own.iter().any(|build| same(&changed, build)) && !drawn(cx, "as-saved"));
    click_row(cx, "tree-row build-1".into());
    assert_eq!(draft_of(&view, cx), changed);
    press(cx, "keep-deck");
    assert!(!drawn(cx, "open-build"));
    assert_eq!(draft_of(&view, cx), changed);
    click_row(cx, "tree-row build-1".into());
    press(cx, "open-build");
    assert!(same(&draft_of(&view, cx), &own[0]));
    // And taken back.
    cx.dispatch_action(Undo);
    draw(cx);
    assert_eq!(draft_of(&view, cx).working.main.len(), changed.working.main.len());
    // Asked for with the tab closed, it opens the event at the build too.
    cx.dispatch_action(CloseActiveTab);
    draw(cx);
    assert_eq!(view.read_with(cx, |ws, _| ws.all_items().count()), 0);
    click_row(cx, "tree-row build-2".into());
    assert_eq!(shows(&view, cx), EventView::Deck);
    // Go to File's ⌘↵ does so in a pane of its own.
    press(cx, "open-build");
    press(cx, "event-draft");
    let path = Spot::Build(id, 1).path(&stage.alpha);
    view.update_in(cx, |ws, window, cx| ws.open_path_in_split(path, window, cx));
    draw(cx);
    assert_eq!(view.read_with(cx, |ws, _| ws.panes.len()), 2);
    assert_eq!(shows(&view, cx), EventView::Deck);
    assert!(same(&draft_of(&view, cx), &own[0]));
}

/// LLM bots that count what they are asked.
#[gpui_kit::test]
fn closing_the_tab_stops_the_bots_and_opening_it_goes_on(cx: &mut TestAppContext) {
    let stage = Stage::new();
    let id = event(&stage.alpha, false, 0);
    let mut d = store::read(&stage.alpha, &id).unwrap();
    (d.local, d.model, d.model_key) = (false, "Test".into(), Some("claude:test".into()));
    store::save(&stage.alpha, &d).unwrap();
    let (view, cx) = open_event(&stage, &id, cx);
    let asked = Arc::new(Mutex::new(0));
    let script = |view: &Entity<Workspace>, cx: &mut VisualTestContext| {
        let (count, event) = (asked.clone(), table(view, cx));
        event.update(cx, |v, cx| {
            assert!(v.bots_paused(), "none is paid for by opening a tab");
            let answer = move |input: &str| {
                *count.lock().unwrap() += 1;
                let input: serde_json::Value = serde_json::from_str(input).unwrap();
                let chosen = &input["offered"][0]["id"];
                Ok(serde_json::json!({"chosen": chosen, "reason": "Curve.", "strategy": "Stay open."}).to_string())
            };
            v.script_bots(Arc::new(answer), cx);
        });
    };
    script(&view, cx);
    // Set to work, and the tab closed before any has answered.
    cx.update(|window, cx| window.click(command("Resume Bots"), cx));
    let left = table(&view, cx).downgrade();
    view.update_in(cx, |ws, window, cx| ws.close_tab(0, window, cx));
    draw(cx);
    assert!(left.upgrade().is_none(), "nothing holds on to it");
    assert!(*asked.lock().unwrap() <= 3, "no round goes on after it");
    assert!(store::read(&stage.alpha, &id).unwrap().picks.is_empty());
    // Reopened, it is as it was; its bots go on when asked.
    cx.dispatch_action(ReopenClosedTab);
    draw(cx);
    script(&view, cx);
    *asked.lock().unwrap() = 0;
    press(cx, command("Resume Bots"));
    assert_eq!(*asked.lock().unwrap(), draft::SEATS - 1);
    assert_eq!(draft_of(&view, cx).picks.len(), draft::SEATS - 1);
    press(cx, command("Pause Bots"));
    assert!(table(&view, cx).read_with(cx, |v, _| v.bots_paused()));
    // Behind another tab it stays open; Close Draft closes it for good.
    view.update_in(cx, |ws, window, cx| ws.open_path(Spot::PickOrder.path(&stage.alpha), window, cx));
    draw(cx);
    click_row(cx, row(&Spot::Event(id.clone()).path(&stage.alpha)));
    press(cx, command("Close Draft"));
    assert_eq!(titles(&view, cx), ["ALP · Pick order"]);
    assert!(store::read(&stage.alpha, &id).unwrap().closed);
}

#[gpui_kit::test]
fn a_narrow_pane_hides_the_sidebar_until_asked(cx: &mut TestAppContext) {
    let stage = Stage::new();
    let id = event(&stage.alpha, false, 0);
    let (view, cx) = open_event(&stage, &id, cx);
    let bounds = |id: ElementId, cx: &mut VisualTestContext| {
        cx.update(|window, _| window.try_find(id.clone()).unwrap_or_else(|| panic!("{id:?}")).bounds())
    };
    // The whole width: the sidebar is beside the pack.
    let first = draft_of(&view, cx).turn(0).unwrap().offered[0];
    let side = bounds("event-commands".into(), cx);
    assert!(side.right() <= px(1600.) && bounds(("pack-card", first).into(), cx).right() < side.left());
    // Two panes in a small window: no room for it.
    cx.simulate_resize(size(px(1100.), px(800.)));
    view.update_in(cx, |ws, window, cx| ws.split(SplitDirection::Right, window, cx));
    view.update_in(cx, |ws, window, cx| ws.close_path(&Spot::PickOrder.path(&stage.alpha), window, cx));
    draw(cx);
    draw(cx);
    let events = view.read_with(cx, |ws, _| ws.limited_pages());
    assert_eq!(events.len(), 2);
    let shown = |cx: &mut VisualTestContext| {
        events
            .iter()
            .map(|page| page.read_with(cx, |page, cx| page.view().unwrap().read(cx).commands_shown(cx)))
            .collect::<Vec<_>>()
    };
    assert_eq!(shown(cx), [false, false]);
    // Asked for, it shows in this pane alone, and goes again.
    cx.dispatch_action(ToggleCardSidebar);
    draw(cx);
    assert_eq!(shown(cx), [false, true]);
    assert!(bounds("event-commands".into(), cx).right() <= px(1100.));
    cx.dispatch_action(ToggleCardSidebar);
    draw(cx);
    assert_eq!(shown(cx), [false, false]);
    // The other pane follows a pick; each has its own view.
    let ours = table(&view, cx);
    ours.update(cx, |v, cx| v.go_view(EventView::Deck, cx));
    draw(cx);
    let other = events[0].read_with(cx, |page, _| page.view().unwrap().clone());
    assert_eq!(other.read_with(cx, |v, _| v.event_view()), Some(EventView::Draft));
}

#[gpui_kit::test]
fn a_sealed_event_opens_at_its_deck_with_its_pool_beside(cx: &mut TestAppContext) {
    let stage = Stage::new();
    let id = alone(&stage.alpha, Format::Sealed, false);
    let (view, cx) = open_event(&stage, &id, cx);
    assert_eq!(shows(&view, cx), EventView::Deck);
    assert!(!drawn(cx, command("Reveal Table")), "nobody else's to reveal");
    press(cx, "event-draft");
    let pool = draft_of(&view, cx).pool(0);
    assert!(pool.iter().all(|&id| drawn(cx, ("pack-card", id))));
    press(cx, "event-results");
    assert_eq!(shows(&view, cx), EventView::Draft, "no build yet");
    press(cx, command("Suggest Deck"));
    press(cx, command("Save Build"));
    // Your own build, and nobody to compare it with.
    press(cx, "event-results");
    assert_eq!(shows(&view, cx), EventView::Results);
    assert!(!drawn(cx, ("seat", 0usize)) && !drawn(cx, ("compare", 0usize)));
    press(cx, command("Edit This Build"));
    assert_eq!(shows(&view, cx), EventView::Deck);
    press(cx, "event-replay");
    assert_eq!(shows(&view, cx), EventView::Deck, "a pool has no picks");
}

#[gpui_kit::test]
fn an_arena_event_alone_replays_its_picks(cx: &mut TestAppContext) {
    let stage = Stage::new();
    let id = alone(&stage.alpha, Format::Arena, true);
    let (view, cx) = open_event(&stage, &id, cx);
    press(cx, "event-replay");
    assert_eq!(shows(&view, cx), EventView::Replay);
    let first = draft_of(&view, cx).picks[0].clone();
    assert!(first.offered.iter().all(|&id| drawn(cx, ("pack-card", id))));
    assert!(!drawn(cx, ("seat", 0usize)));
    press(cx, "event-draft");
    assert_eq!(draft_of(&view, cx).pool(0).len(), 45);
    keys(cx, "1");
    keys(cx, "enter");
    assert_eq!(draft_of(&view, cx), store::read(&stage.alpha, &id).unwrap());
}

/// From the row's right-click menu, and from the event's own tab.
#[gpui_kit::test]
fn same_packs_opens_the_lobby_with_the_events_deal(cx: &mut TestAppContext) {
    let stage = Stage::new();
    let id = event(&stage.alpha, true, 1);
    stage.add(&["ALP"]);
    let (view, cx) = open(Some(&stage.library), cx);
    view.update(cx, |ws, cx| ws.toggle_expanded(Spot::Events.path(&stage.alpha), cx));
    draw(cx);
    let deal = store::read(&stage.alpha, &id).unwrap().deal;
    let selector: &'static str = Box::leak(row(&Spot::Event(id.clone()).path(&stage.alpha)).into_boxed_str());
    let at = cx.debug_bounds(selector).unwrap().center();
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
    draw(cx);
    // Open, Same Packs.
    keys(cx, "down down enter");
    assert_eq!(titles(&view, cx), ["ALP · Draft Lobby"]);
    let dealt = |cx: &mut VisualTestContext| table(&view, cx).read_with(cx, |v, _| v.lobby_deal().cloned());
    assert_eq!(dealt(cx), Some(deal.clone()));
    // Reshuffled meanwhile, it is that deal again.
    press(cx, "new-deal");
    assert_ne!(dealt(cx), Some(deal.clone()));
    click_row(cx, row(&Spot::Event(id).path(&stage.alpha)));
    press(cx, command("Same Packs"));
    assert_eq!(dealt(cx), Some(deal));
    assert_eq!(titles(&view, cx).len(), 2);
}

/// As a sync, or another window, writes it.
#[gpui_kit::test]
fn an_event_changed_outside_shows_so_in_the_view_its_tab_is_in(cx: &mut TestAppContext) {
    let stage = Stage::new();
    let id = event(&stage.alpha, true, 1);
    let begun = event(&stage.alpha, false, 0);
    let mut d = store::read(&stage.alpha, &id).unwrap();
    d.revealed = true;
    store::save(&stage.alpha, &d).unwrap();
    let (view, cx) = open_event(&stage, &id, cx);
    let changed = |id: &str, edit: &dyn Fn(&mut Draft), cx: &mut VisualTestContext| {
        let mut d = store::read(&stage.alpha, id).unwrap();
        edit(&mut d);
        rewrite(&stage.alpha, &d);
        let paths = [Spot::Event(id.to_owned()).path(&stage.alpha)].into();
        view.update_in(cx, |ws, window, cx| ws.limited_disk_changed(&stage.alpha, &paths, window, cx));
        draw(cx);
        assert_eq!(draft_of(&view, cx), d, "as the file has it");
    };
    // Whatever view it is in, and there as it was.
    let views = [
        ("event-results", EventView::Results),
        ("event-replay", EventView::Replay),
        ("event-deck", EventView::Deck),
        ("event-draft", EventView::Draft),
    ];
    let tab = table(&view, cx);
    for (button, shown) in views {
        press(cx, button);
        changed(&id, &|d| d.excluded = !d.excluded, cx);
        assert_eq!(shows(&view, cx), shown);
        assert_eq!(table(&view, cx), tab, "the same page, with its place and the keys");
    }
    // Results that are gone aren't held on to.
    press(cx, "event-results");
    changed(&id, &|d| d.revealed = false, cx);
    assert_eq!(shows(&view, cx), EventView::Deck);
    // In a draft going on, the deck stays too, and the keys pick on.
    click_row(cx, row(&Spot::Event(begun.clone()).path(&stage.alpha)));
    press(cx, "event-deck");
    changed(&begun, &|d| d.excluded = true, cx);
    assert_eq!(shows(&view, cx), EventView::Deck);
    press(cx, "event-draft");
    changed(&begun, &|d| d.excluded = false, cx);
    let card = draft_of(&view, cx).turn(0).unwrap().offered[0];
    press(cx, ("pack-card", card));
    changed(&begun, &|d| d.excluded = true, cx);
    keys(cx, "enter");
    let d = draft_of(&view, cx);
    assert_eq!((d.pool(0), d.excluded), (vec![card], true));
}
