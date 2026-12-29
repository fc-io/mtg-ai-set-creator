//! Where everything of Limited's window before it was a workspace went: its
//! Home, its pages and their states, one test for each group of the plan's
//! table. What the lobby, an event's views, the rankings and the games do is
//! tested with them (`draft_view/lobby_tests.rs`, `blocked_tests.rs`,
//! `pick_order_tests.rs`, `event_tests.rs`, `workspace/games_tests.rs`); here,
//! that each is reached from the tree and leads on to the next.
use gpui_kit::ElementId;
use gpui_kit::test::TestWindowExt as _;

use super::*;
use crate::draft_view::{EditorTask, EventView};
use crate::game_view::GameView;

fn press(cx: &mut VisualTestContext, id: impl Into<ElementId>) {
    let id = id.into();
    cx.update(|window, cx| window.click(id, cx));
    draw(cx);
}

fn there(cx: &mut VisualTestContext, id: impl Into<ElementId>) -> bool {
    cx.update(|window, _| window.try_find(id).is_some())
}

fn unlooked(stage: &Stage) {
    fs::remove_file(stage.library.root().join(super::super::DIR).join(super::super::UNSEEN)).unwrap();
}

/// The set picker, now folders; and the ways to a first set.
#[gpui_kit::test]
fn with_no_set_there_are_buttons_that_get_one(cx: &mut TestAppContext) {
    let stage = Stage::new();
    let (view, cx) = open(Some(&stage.library), cx);
    let asked = asked(&view, cx);
    press(cx, "open-a-set");
    press(cx, "add-magic-set");
    let root = view.read_with(cx, |ws, cx| ws.root(cx));
    let editor = |task| LimitedEvent::Editor(root.clone(), task);
    assert_eq!(*asked.borrow(), [editor(EditorTask::OpenSet), editor(EditorTask::AddMagicSet)]);
    press(cx, "add-limited-set");
    assert!(view.read_with(cx, |ws, _| ws.palette.is_some()), "Add Set…");
}

/// A set whose folder is gone: grayed out with why, and Open a Set… in what
/// tabs of it are open.
#[gpui_kit::test]
fn a_missing_sets_tab_leads_to_an_editor(cx: &mut TestAppContext) {
    let stage = Stage::new();
    stage.add(&["ALP"]);
    let (view, cx) = open(Some(&stage.library), cx);
    view.update_in(cx, |ws, window, cx| ws.open_path(Spot::Lobby.path(&stage.alpha), window, cx));
    let away = stage.alpha.with_extension("away");
    fs::rename(&stage.alpha, &away).unwrap();
    view.update_in(cx, |ws, window, cx| ws.limited_activated(window, cx));
    draw(cx);
    let asked = asked(&view, cx);
    press(cx, "find-missing-set");
    assert_eq!(*asked.borrow(), [LimitedEvent::Editor(stage.alpha.clone(), EditorTask::OpenSet)]);
    fs::rename(&away, &stage.alpha).unwrap();
}

/// The draft history's rows: the facts and the card on hover, the state and
/// the mark of an excluded one in the row.
#[gpui_kit::test]
fn an_events_row_has_what_homes_history_had(cx: &mut TestAppContext) {
    let stage = Stage::new();
    stage.add(&["ALP"]);
    let id = event(&stage.alpha, true, 2);
    let (view, cx) = open(Some(&stage.library), cx);
    let summary = view.read_with(cx, |ws, _| ws.limited_event(&stage.alpha, &id).unwrap().clone());
    for fact in ["Booster · Draft night", "45 / 45 picks", "Non-LLM bots", "Seed 7"] {
        assert!(summary.facts.contains(fact), "{fact}: {}", summary.facts);
    }
    assert_eq!((summary.state.as_str(), summary.builds, summary.excluded), ("done", 2, false));
    let d = store::read(&stage.alpha, &id).unwrap();
    assert_eq!(summary.signature.unwrap().name, d.deal.card(d.signature_card().unwrap()).name);
    // Hovered, the row shows it.
    view.update(cx, |ws, cx| ws.toggle_expanded(Spot::Events.path(&stage.alpha), cx));
    draw(cx);
    let at = cx.debug_bounds(Box::leak(row(&Spot::Event(id).path(&stage.alpha)).into_boxed_str())).unwrap().center();
    cx.simulate_mouse_move(at, None, Modifiers::default());
    cx.executor().advance_clock(std::time::Duration::from_secs(2));
    draw(cx);
    assert!(cx.debug_bounds("event-tip").is_some());
}

/// Resume, Build deck and Review: a click opens an event where it is; its
/// views are the pages that were buttons, and Play This Deck goes on to the
/// set's Game Lobby.
#[gpui_kit::test]
fn an_event_opens_where_it_is_and_leads_to_a_game(cx: &mut TestAppContext) {
    let stage = Stage::new();
    stage.add(&["ALP"]);
    let (begun, ready, done) =
        (event(&stage.alpha, false, 0), event(&stage.alpha, true, 1), event(&stage.alpha, true, 1));
    let mut revealed = store::read(&stage.alpha, &done).unwrap();
    revealed.revealed = true;
    store::save(&stage.alpha, &revealed).unwrap();
    let (view, cx) = open(Some(&stage.library), cx);
    for (id, at) in [(&begun, EventView::Draft), (&done, EventView::Results), (&ready, EventView::Deck)] {
        view.update_in(cx, |ws, window, cx| ws.open_path(Spot::Event(id.clone()).path(&stage.alpha), window, cx));
        draw(cx);
        let shown = view.read_with(cx, |ws, cx| ws.active_event(cx).unwrap().read(cx).event_view());
        assert_eq!(shown, Some(at));
    }
    press(cx, gpui_kit::SharedString::from("Play This Deck"));
    let games = view.read_with(cx, |ws, _| match ws.active_item() {
        Some(TabItem::Games(games)) => games.clone(),
        _ => panic!("no Game Lobby"),
    });
    games.update(cx, |games: &mut GameView, cx| {
        assert_eq!(games.games_root(), stage.alpha);
        games.start(cx).unwrap();
        let origin = games.current().unwrap().origin.clone().unwrap();
        assert_eq!((origin.draft, origin.seats[0]), (ready.clone(), 0));
    });
}

/// Pick order, Set analytics and Games were buttons: each set has a row for
/// each. The Balance test is in Set analytics.
#[gpui_kit::test]
fn every_old_page_has_a_row_in_each_set(cx: &mut TestAppContext) {
    let stage = Stage::new();
    stage.add(&["ALP", "BET"]);
    let (view, cx) = open(Some(&stage.library), cx);
    for (root, code) in [(&stage.alpha, "ALP"), (&stage.beta, "BET")] {
        for (spot, want, name) in [
            (Spot::PickOrder, Part::PickOrder, "Pick order"),
            (Spot::Analytics, Part::Analytics, "Set analytics"),
            (Spot::Lobby, Part::Lobby, "Draft Lobby"),
        ] {
            view.update_in(cx, |ws, window, cx| ws.open_path(spot.path(root), window, cx));
            draw(cx);
            let page = page(&view, cx);
            assert_eq!(part(&page, cx), Some(want));
            assert_eq!(page.read_with(cx, |page, _| page.title()), format!("{code} · {name}"));
            assert_eq!(there(cx, ("batch", 5usize)), want == Part::Analytics);
        }
        view.update_in(cx, |ws, window, cx| ws.open_set_lobby(root, None, window, cx)).unwrap();
        draw(cx);
        let of = view.read_with(cx, |ws, cx| match ws.active_item() {
            Some(TabItem::Games(games)) => games.read(cx).games_root().to_path_buf(),
            _ => panic!("no Game Lobby"),
        });
        assert_eq!(of, *root);
    }
    // Nothing of the row of buttons, nor of the set picker.
    for id in ["tab", "limited-set"] {
        assert!(!there(cx, (id, 0usize)), "{id}");
    }
    assert!(!there(cx, "play-mode-start"));
}

/// Files of an app before this one: a Sealed event dealt for eight seats,
/// with no model kept, and a game of it.
#[gpui_kit::test]
fn old_drafts_and_games_open(cx: &mut TestAppContext) {
    let stage = Stage::new();
    let deal = draft::supply::sealed_table(&stage.alpha, "draft-night", true, Some(3), 15).unwrap();
    let mut old = Draft { id: store::new_id(), deal, local: true, model: "Local".into(), ..Draft::default() };
    for seat in 0..draft::SEATS {
        let source = if seat == 0 { Source::Human } else { Source::Local };
        old.builds.push(Build { source, ..draft::deck::local_build(&old, seat) });
    }
    old.revealed = true;
    store::save(&stage.alpha, &old).unwrap();
    let game = cx.new(|cx| GameView::new(stage.alpha.clone(), cx));
    let game = game.update(cx, |games, cx| {
        games.setup_from_draft(&old);
        games.start(cx).unwrap();
        games.current().unwrap().id.clone()
    });
    // On the first opening its set is there by itself.
    unlooked(&stage);
    let (view, cx) = open(Some(&stage.library), cx);
    assert_eq!(stage.added(), ["ALP"]);
    let saved = fs::read(stage.alpha.join(format!("drafts/{}.json", old.id))).unwrap();
    view.update_in(cx, |ws, window, cx| ws.open_path(Spot::Event(old.id.clone()).path(&stage.alpha), window, cx));
    draw(cx);
    let shown = view.read_with(cx, |ws, cx| ws.active_event(cx).unwrap().read(cx).shown_event().cloned());
    assert_eq!(shown.as_ref(), Some(&old));
    assert_eq!(fs::read(stage.alpha.join(format!("drafts/{}.json", old.id))).unwrap(), saved, "as it was");
    let resume = stage.alpha.join(ACTIVE_GAMES).join(format!("{game}.resume"));
    view.update_in(cx, |ws, window, cx| ws.open_path(resume, window, cx));
    draw(cx);
    let open = view.read_with(cx, |ws, cx| match ws.active_item() {
        Some(TabItem::Games(games)) => games.read(cx).current().map(|game| game.id.clone()),
        _ => None,
    });
    assert_eq!(open, Some(game));
}

/// The first time, every known set with drafts or games is added, and no
/// other; one taken out stays out, and one that was missing is looked at once
/// it is back.
#[gpui_kit::test]
fn sets_already_played_are_added_the_first_time_only(cx: &mut TestAppContext) {
    let stage = Stage::new();
    unlooked(&stage);
    event(&stage.alpha, false, 0);
    // A README is no draft.
    fs::create_dir(stage.beta.join("drafts")).unwrap();
    fs::write(stage.beta.join("drafts/README.md"), "Nothing yet").unwrap();
    let away = stage.alpha.with_extension("away");
    fs::rename(&stage.alpha, &away).unwrap();
    let (_, cx) = open(Some(&stage.library), cx);
    assert_eq!(stage.added(), [""; 0], "missing, and never played");
    fs::rename(&away, &stage.alpha).unwrap();
    // Played only since: a set is added by hand from now on.
    event(&stage.beta, false, 0);
    let (view, cx) = open(Some(&stage.library), &mut cx.cx);
    assert_eq!(stage.added(), ["ALP"]);
    assert_eq!(view.read_with(cx, |ws, _| ws.limited_roots()), std::slice::from_ref(&stage.alpha));
    view.update_in(cx, |ws, window, cx| ws.remove_limited_set(&stage.alpha, window, cx)).unwrap();
    open(Some(&stage.library), &mut cx.cx);
    assert_eq!(stage.added(), [""; 0], "taken out for good");
}

/// Simulate Draft from the editor: the set added, its one lobby on a Booster
/// draft of that booster file; and the event it starts keeps its tab when
/// another is simulated.
#[gpui_kit::test]
fn simulate_draft_there_and_back(cx: &mut TestAppContext) {
    let stage = Stage::new();
    let (view, cx) = open(Some(&stage.library), cx);
    let simulate = |cx: &mut VisualTestContext| {
        view.update_in(cx, |ws, window, cx| {
            ws.simulate_in(&stage.beta, ("draft-night".into(), true), window, cx);
        });
        draw(cx);
        draw(cx);
        let page = page(&view, cx);
        let deal = page.read_with(cx, |page, cx| page.view().unwrap().read(cx).lobby_deal().cloned()).unwrap();
        assert_eq!((deal.format, deal.name.as_str()), (draft::Format::Booster, "Draft night"));
        page
    };
    let lobby = simulate(cx);
    assert_eq!(stage.added(), ["BET"]);
    press(cx, ("format", 1usize));
    assert_eq!(simulate(cx), lobby, "the lobby open, on a Booster draft again");
    press(cx, "start");
    assert_eq!(part(&lobby, cx), Some(Part::Table));
    let begun = titles(&view, cx);
    simulate(cx);
    assert_eq!(titles(&view, cx), [begun[0].clone(), "BET · Draft Lobby".into()]);
}
