//! The sets' files as they change under Limited: from outside the app, and
//! its own writes as a watcher reports them back.

use std::collections::HashSet;

use super::*;
use crate::filters::FilterState;
use crate::game_view::GameView;

/// As the set's watcher does.
fn report(view: &Entity<Workspace>, root: &Path, files: &[&str], cx: &mut VisualTestContext) {
    let paths: HashSet<PathBuf> = files.iter().map(|file| root.join(file)).collect();
    view.update_in(cx, |ws, window, cx| ws.limited_disk_changed(root, &paths, window, cx));
    draw(cx);
}

fn games(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> Entity<GameView> {
    view.read_with(cx, |ws, _| match ws.active_item() {
        Some(TabItem::Games(view)) => view.clone(),
        _ => panic!("expected a game's tab"),
    })
}

fn file(id: &str) -> String {
    format!("drafts/{id}.json")
}

#[gpui_kit::test]
fn a_file_from_outside_shows_in_its_set_and_no_other(cx: &mut TestAppContext) {
    let stage = Stage::new();
    stage.add(&["ALP", "BET"]);
    let (view, cx) = open(Some(&stage.library), cx);
    for root in [&stage.alpha, &stage.beta] {
        view.update(cx, |ws, cx| ws.toggle_expanded(Spot::Events.path(root), cx));
    }
    let lobbies = [&stage.beta, &stage.alpha].map(|root| {
        view.update_in(cx, |ws, window, cx| ws.open_set_lobby(root, None, window, cx).unwrap());
        draw(cx);
        games(&view, cx)
    });
    assert_eq!(titles(&view, cx), ["BET · Game Lobby", "ALP · Game Lobby"]);
    let events = |cx: &mut VisualTestContext| {
        let rows = rows(&view, cx);
        rows.iter().filter(|row| row.contains("event ")).cloned().collect::<Vec<_>>()
    };
    let offered = |cx: &mut VisualTestContext| {
        lobbies.each_ref().map(|lobby| lobby.read_with(cx, |lobby, _| lobby.offered_events().len()))
    };
    assert!(events(cx).is_empty());
    let id = event(&stage.alpha, true, 1);
    report(&view, &stage.alpha, &[&file(&id)], cx);
    assert_eq!(events(cx), ["    event done"]);
    assert!(view.read_with(cx, |ws, _| ws.limited_event(&stage.beta, &id).is_none()));
    assert_eq!(offered(cx), [0, 1], "the deck is the lobby's of its own set");
    // A game dealt elsewhere, and both gone again.
    let table = cx.update(|_, cx| cx.new(|cx| GameView::new(stage.alpha.clone(), cx)));
    let game = table.update(cx, |table, cx| {
        table.start(cx).unwrap();
        crate::game_view::file(&table.current().unwrap().id)
    });
    report(&view, &stage.alpha, &[&game], cx);
    let active = |cx: &mut VisualTestContext| {
        let rows = rows(&view, cx);
        rows.iter().filter(|row| row.contains("Active Games")).cloned().collect::<Vec<_>>()
    };
    assert_eq!(active(cx), ["  Active Games (1)", "  Active Games (0)"]);
    fs::remove_file(stage.alpha.join(&game)).unwrap();
    fs::remove_file(stage.alpha.join(file(&id))).unwrap();
    report(&view, &stage.alpha, &[&game, &file(&id)], cx);
    assert!(events(cx).is_empty());
    assert_eq!(active(cx), ["  Active Games (0)", "  Active Games (0)"]);
    assert_eq!(offered(cx), [0, 0]);
}

/// The table on screen is the event as its file has it, whoever wrote it.
#[gpui_kit::test]
fn an_open_event_follows_its_file(cx: &mut TestAppContext) {
    let stage = Stage::new();
    stage.add(&["ALP"]);
    let id = event(&stage.alpha, false, 0);
    let (view, cx) = open(Some(&stage.library), cx);
    view.update_in(cx, |ws, window, cx| ws.open_path(Spot::Event(id.clone()).path(&stage.alpha), window, cx));
    draw(cx);
    let tab = page(&view, cx);
    let excluded = |cx: &mut VisualTestContext| {
        tab.read_with(cx, |page, cx| page.view().unwrap().read(cx).shown_event().unwrap().excluded)
    };
    let mut d = store::read(&stage.alpha, &id).unwrap();
    d.excluded = true;
    store::save(&stage.alpha, &d).unwrap();
    assert!(!excluded(cx));
    report(&view, &stage.alpha, &[&file(&id)], cx);
    assert!(excluded(cx));
    // Changing it here goes on from there.
    view.update(cx, |ws, cx| ws.change_event(&stage.alpha, &id, cx, |d| d.excluded = false).unwrap());
    assert!(!store::read(&stage.alpha, &id).unwrap().excluded);
    fs::remove_file(stage.alpha.join(file(&id))).unwrap();
    report(&view, &stage.alpha, &["drafts"], cx);
    let why = tab.read_with(cx, |page, _| page.why().map(str::to_owned)).expect("nothing to show");
    assert!(why.contains("is gone"), "{why}");
    store::save(&stage.alpha, &d).unwrap();
    report(&view, &stage.alpha, &[&file(&id)], cx);
    assert!(excluded(cx), "back again");
}

/// The watcher reports what the app writes too: that was taken in as it was
/// written, and nothing reads every draft a second time for it.
#[gpui_kit::test]
fn its_own_writes_reported_back_are_no_news(cx: &mut TestAppContext) {
    let stage = Stage::new();
    stage.add(&["ALP"]);
    let id = event(&stage.alpha, false, 0);
    let (view, cx) = open(Some(&stage.library), cx);
    for spot in [Spot::PickOrder, Spot::Lobby] {
        view.update_in(cx, |ws, window, cx| ws.open_path(spot.path(&stage.alpha), window, cx));
        draw(cx);
    }
    let hidden = view.read_with(cx, |ws, _| ws.limited_pages()[0].clone());
    view.update(cx, |ws, cx| ws.change_event(&stage.alpha, &id, cx, |d| d.excluded = true).unwrap());
    assert!(hidden.read_with(cx, |page, _| page.is_stale()));
    view.update_in(cx, |ws, window, cx| ws.open_path(Spot::PickOrder.path(&stage.alpha), window, cx));
    draw(cx);
    view.update_in(cx, |ws, window, cx| ws.open_path(Spot::Lobby.path(&stage.alpha), window, cx));
    draw(cx);
    assert!(!hidden.read_with(cx, |page, _| page.is_stale()));
    report(&view, &stage.alpha, &[&file(&id)], cx);
    assert!(!hidden.read_with(cx, |page, _| page.is_stale()), "its own");
    let mut d = store::read(&stage.alpha, &id).unwrap();
    d.excluded = false;
    store::save(&stage.alpha, &d).unwrap();
    report(&view, &stage.alpha, &[&file(&id)], cx);
    assert!(hidden.read_with(cx, |page, _| page.is_stale()), "someone else's");
}

#[gpui_kit::test]
fn a_set_renamed_or_moved_away_and_back_shows(cx: &mut TestAppContext) {
    let stage = Stage::new();
    stage.add(&["ALP", "BET"]);
    let (view, cx) = open(Some(&stage.library), cx);
    let events = asked(&view, cx);
    let toml = stage.beta.join("set.toml");
    let renamed = fs::read_to_string(&toml).unwrap().replace("Beta", "Gamma");
    fs::write(&toml, renamed).unwrap();
    report(&view, &stage.beta, &["set.toml"], cx);
    assert_eq!(rows(&view, cx), [&["Alpha"][..], &IN_A_SET, &["Gamma"], &IN_A_SET].concat());
    assert!(events.borrow().is_empty(), "the same sets to watch, and nothing to commit: {:?}", events.borrow());
    event(&stage.beta, false, 0);
    let away = stage._dir.path().join("away");
    fs::rename(&stage.beta, &away).unwrap();
    report(&view, &stage.beta, &[""], cx);
    assert_eq!(events.borrow_mut().pop(), Some(LimitedEvent::Sets(vec![stage.alpha.clone()])));
    fs::rename(&away, &stage.beta).unwrap();
    view.update_in(cx, |ws, window, cx| {
        ws.limited_activated(window, cx);
        ws.toggle_expanded(Spot::Events.path(&stage.beta), cx);
    });
    draw(cx);
    let both = vec![stage.alpha.clone(), stage.beta.clone()];
    assert_eq!(events.borrow_mut().pop(), Some(LimitedEvent::Sets(both)));
    assert!(rows(&view, cx).contains(&"    event 0/45".to_owned()));
}

/// Both in one window: the event's deck, and a game of it beside.
#[gpui_kit::test]
fn a_game_is_played_beside_its_deck(cx: &mut TestAppContext) {
    let stage = Stage::new();
    stage.add(&["ALP", "BET"]);
    let id = event(&stage.alpha, true, 1);
    event(&stage.beta, true, 1);
    let (view, cx) = open(Some(&stage.library), cx);
    view.update_in(cx, |ws, window, cx| ws.open_path(Spot::Event(id.clone()).path(&stage.alpha), window, cx));
    draw(cx);
    let deck = page(&view, cx);
    view.update_in(cx, |ws, window, cx| ws.split(SplitDirection::Right, window, cx));
    draw(cx);
    // Play This Deck, as the event's tab asks it.
    let beside = page(&view, cx).read_with(cx, |page, _| page.view().unwrap().clone());
    beside.update(cx, |_, cx| cx.emit(crate::draft_view::DraftEvent::Games(Some(id.clone()))));
    draw(cx);
    let lobby = games(&view, cx);
    lobby.read_with(cx, |v, _| {
        let offered = v.offered_events();
        assert!(!offered.is_empty() && offered.iter().all(|event| *event == id), "of Alpha alone: {offered:?}");
    });
    let asked = asked(&view, cx);
    let game = lobby.update(cx, |v, cx| {
        v.start(cx).unwrap();
        v.current().unwrap().clone()
    });
    draw(cx);
    assert_eq!(game.origin.as_ref().map(|from| from.draft.as_str()), Some(id.as_str()));
    let changed = LimitedEvent::Changed(stage.alpha.clone(), crate::game_view::file(&game.id));
    assert!(asked.borrow().contains(&changed));
    assert!(rows(&view, cx).contains(&"  Active Games (1)".to_owned()));
    view.read_with(cx, |ws, _| {
        assert_eq!(ws.panes.len(), 2);
        assert!(matches!(ws.panes[0].active_item(), Some(TabItem::Limited(page)) if *page == deck), "still there");
    });
    assert!(!lobby.read_with(cx, |v, _| v.tab_hidden()));
}

/// A set's Pick order comes back with its filter: its own, kept with
/// Limited's tabs, neither another set's nor its editor's.
#[gpui_kit::test]
fn a_pick_orders_filter_is_remembered(cx: &mut TestAppContext) {
    let stage = Stage::new();
    stage.add(&["ALP", "BET"]);
    event(&stage.alpha, true, 1);
    event(&stage.beta, true, 1);
    let before = tree_of(&stage.alpha);
    let filter = |view: &Entity<Workspace>, root: &Path, cx: &mut VisualTestContext| -> Entity<FilterState> {
        view.update_in(cx, |ws, window, cx| ws.open_path(Spot::PickOrder.path(root), window, cx));
        draw(cx);
        let page = page(view, cx);
        page.read_with(cx, |page, cx| page.view().unwrap().read(cx).order_filter().expect("drawn"))
    };
    let colors = |state: &Entity<FilterState>, cx: &mut VisualTestContext| {
        state.read_with(cx, |state, _| state.filter().colors.clone())
    };
    {
        let (view, cx) = open(Some(&stage.library), cx);
        let alpha = filter(&view, &stage.alpha, cx);
        alpha.update(cx, |state, cx| state.change(|f| f.colors = "R".into(), cx));
        let beta = filter(&view, &stage.beta, cx);
        assert_eq!(colors(&beta, cx), "");
        beta.update(cx, |state, cx| state.change(|f| f.colors = "U".into(), cx));
        beta.update(cx, |state, cx| state.clear(cx));
        cx.update(|window, _| window.remove_window());
        cx.run_until_parked();
    }
    let kept = stage.library.root().join(".mtg/limited/pick-order.toml");
    let text = fs::read_to_string(&kept).unwrap();
    assert!(text.contains("[ALP]") && !text.contains("BET"), "{text}");
    let (view, cx) = open(Some(&stage.library), cx);
    let alpha = filter(&view, &stage.alpha, cx);
    assert_eq!(colors(&alpha, cx), "R");
    let beta = filter(&view, &stage.beta, cx);
    assert_eq!(colors(&beta, cx), "");
    assert_eq!(tree_of(&stage.alpha), before);
    let session = fs::read_to_string(stage.alpha.join(".mtg/session.toml")).unwrap_or_default();
    assert!(!session.contains("filter"), "{session}");
}
