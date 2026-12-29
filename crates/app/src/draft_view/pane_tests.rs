//! Limited's parts in panes: two on one event stay one event, and each is
//! laid out in its pane, in a window much larger than it.
use super::super::tests::sample_copy;
use super::*;
// Not `gpui_kit::test`, which `super::*` brings.
use core::prelude::v1::test;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{TestAppContext, VisualTestContext, WindowHandle};
use std::sync::{Arc, Mutex};

/// The picks once you made one: that round's, and the bots' of the next.
const AFTER_ONE: usize = 2 * draft::SEATS - 1;

/// A pane at the left of a window, `width` wide.
pub(in crate::draft_view) struct Host {
    view: Entity<DraftView>,
    width: Pixels,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(div().w(self.width).h_full().child(self.view.clone()))
    }
}

pub(in crate::draft_view) struct Shown {
    window: WindowHandle<Host>,
    pub(in crate::draft_view) view: Entity<DraftView>,
    pub(in crate::draft_view) cx: VisualTestContext,
}

impl Shown {
    pub(in crate::draft_view) fn new(view: Entity<DraftView>, width: f32, cx: &mut TestAppContext) -> Self {
        let window = cx.add_window(|_, _| Host { view: view.clone(), width: px(width) });
        let cx = VisualTestContext::from_window(window.into(), cx);
        cx.simulate_resize(size(px(1500.), px(3000.)));
        let mut shown = Self { window, view, cx };
        shown.draw();
        shown.cx.update(|window, cx| shown.view.focus_handle(cx).focus(window, cx));
        shown.draw();
        shown
    }

    /// Twice: a pane is measured by the first.
    pub(in crate::draft_view) fn draw(&mut self) {
        for _ in 0..2 {
            self.cx.run_until_parked();
            self.cx.update(|window, cx| window.render_frame(cx));
        }
    }

    fn draft(&mut self) -> Draft {
        self.view.read_with(&self.cx, |v, _| v.current.clone().expect("an event"))
    }

    pub(in crate::draft_view) fn click(&mut self, id: impl Into<ElementId>) {
        let id = id.into();
        self.cx.update(|window, cx| window.click(id, cx));
        self.draw();
    }

    pub(in crate::draft_view) fn double_click(&mut self, id: impl Into<ElementId>) {
        let id = id.into();
        self.cx.update(|window, cx| window.double_click(id, cx));
        self.draw();
    }

    pub(in crate::draft_view) fn press(&mut self, keys: &str) {
        self.cx.simulate_keystrokes(keys);
        self.draw();
    }

    pub(in crate::draft_view) fn bounds(&mut self, id: impl Into<ElementId>) -> Option<Bounds<Pixels>> {
        let id = id.into();
        self.cx.update(|window, _| window.try_find(id).map(|el| el.bounds()))
    }

    fn resize(&mut self, width: f32) {
        self.window
            .update(&mut self.cx, |host, _, cx| {
                host.width = px(width);
                cx.notify();
            })
            .unwrap();
        self.draw();
    }
}

pub(in crate::draft_view) fn init(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
        crate::workspace::bind_keys(cx);
    });
}

pub(in crate::draft_view) fn sample() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sample-set")
}

/// A saved Booster draft of the sample set in `root`, nothing picked.
fn saved(root: &Path) -> Draft {
    let deal = draft::supply::deal(&sample(), "draft-night", true, Some(5), 15).unwrap();
    let d = Draft { id: store::new_id(), deal, local: true, model: "Local".into(), ..Default::default() };
    store::save(root, &d).unwrap();
    d
}

fn part(part: Part, root: &Path, id: &str, cx: &mut TestAppContext) -> Entity<DraftView> {
    cx.update(|cx| DraftView::open_part(part, root, Some(id), cx)).unwrap()
}

fn desk(view: &Entity<DraftView>, cx: &TestAppContext) -> Entity<DraftView> {
    view.read_with(cx, |v, _| v.desk().cloned().expect("an event's pane"))
}

fn tile(main: bool, id: Id) -> SharedString {
    format!("deck-tile-{}-{id}", if main { "main" } else { "side" }).into()
}

#[gpui_kit::test]
fn two_panes_on_one_draft_stay_one_draft(cx: &mut TestAppContext) {
    init(cx);
    let folder = tempfile::tempdir().unwrap();
    let root = card::platform::canonical_or_same(folder.path());
    let id = saved(&root).id;
    let (table, deck) = (part(Part::Table, &root, &id, cx), part(Part::Deck, &root, &id, cx));
    assert_eq!(desk(&table, cx), desk(&deck, cx), "one owner");
    let files = Arc::new(Mutex::new(Vec::new()));
    let _heard = cx.update(|cx| {
        let files = files.clone();
        cx.subscribe(&deck, move |_, event: &DraftEvent, _| {
            if let DraftEvent::Changed(file) = event {
                files.lock().unwrap().push(file.clone());
            }
        })
    });
    let (mut table, mut deck) = (Shown::new(table, 1400., cx), Shown::new(deck, 700., cx));
    let same = |table: &mut Shown, deck: &mut Shown| {
        table.draw();
        deck.draw();
        let d = table.draft();
        assert_eq!(d, deck.draft());
        assert_eq!(d, store::read(&root, &id).unwrap(), "and the file's");
        for shown in [table, deck] {
            shown.view.read_with(&shown.cx, |v, _| assert_eq!(v.error, None));
        }
        d
    };
    // A pick at the table shows in the deck, and the bots pass on once: the
    // rest of this round was picked, and the next is up to you.
    let first = table.draft().turn(0).unwrap().offered[0];
    table.double_click(("pack-card", first));
    let d = same(&mut table, &mut deck);
    assert_eq!((d.picks.len(), &d.working.main), (AFTER_ONE, &vec![first]));
    assert!(deck.bounds(tile(true, first)).is_some());
    assert_eq!(*files.lock().unwrap().first().unwrap(), format!("drafts/{id}.json"));
    // Moved in the deck's pane, it moves at the table; a pick after that is
    // of the draft as it is now, not as the table's pane had it.
    deck.double_click(tile(true, first));
    assert!(same(&mut table, &mut deck).working.main.is_empty());
    assert!(table.bounds(tile(false, first)).is_some());
    let second = table.draft().turn(0).unwrap().offered[0];
    table.click(("pack-card", second));
    table.press("enter");
    let d = same(&mut table, &mut deck);
    assert_eq!((d.pool(0), &d.working.main), (vec![first, second], &vec![second]));
    // Undo is the event's: either pane takes back what the other did.
    table.press("secondary-z");
    let d = same(&mut table, &mut deck);
    assert_eq!((d.pool(0).len(), d.working.main.len()), (2, 2), "{:?}", d.working.main);
    deck.press("secondary-shift-z");
    assert_eq!(same(&mut table, &mut deck).working.main, [second]);
}

#[gpui_kit::test]
fn a_pane_keeps_its_own_selection_and_the_decks_picks_nothing(cx: &mut TestAppContext) {
    init(cx);
    let folder = tempfile::tempdir().unwrap();
    let id = saved(folder.path()).id;
    let mut a = Shown::new(part(Part::Table, folder.path(), &id, cx), 1400., cx);
    let mut b = Shown::new(part(Part::Table, folder.path(), &id, cx), 1400., cx);
    let offered = a.draft().turn(0).unwrap().offered;
    a.click(("pack-card", offered[0]));
    b.click(("pack-card", offered[1]));
    let focus = |shown: &Shown| shown.view.read_with(&shown.cx, |v, _| v.focus);
    assert_eq!((focus(&a), focus(&b)), (Some(offered[0]), Some(offered[1])));
    a.press("d");
    assert!(b.view.read_with(&b.cx, |v, _| !v.collapsed) && a.view.read_with(&a.cx, |v, _| v.collapsed));
    // The pack went on: what the other had selected in it is gone, so its
    // Enter picks nothing.
    a.press("enter");
    b.draw();
    assert_eq!(focus(&b), None);
    b.press("enter");
    assert_eq!(b.draft().picks.len(), AFTER_ONE);
    // The deck's pane shows no pack, and its keys don't pick from one.
    let mut deck = Shown::new(part(Part::Deck, folder.path(), &id, cx), 1400., cx);
    let next = deck.draft().turn(0).unwrap().offered[0];
    assert!(deck.bounds(("pack-card", next)).is_none() && deck.bounds("main-area").is_some());
    deck.view.update(&mut deck.cx, |v, _| v.focus = Some(next));
    deck.press("enter");
    deck.press("d");
    assert_eq!(deck.draft().picks.len(), AFTER_ONE);
    assert!(deck.bounds("main-area").is_some());
}

#[gpui_kit::test]
fn a_part_is_laid_out_in_its_pane_not_the_window(cx: &mut TestAppContext) {
    init(cx);
    let folder = tempfile::tempdir().unwrap();
    let id = saved(folder.path()).id;
    let mut shown = Shown::new(part(Part::Table, folder.path(), &id, cx), 480., cx);
    let first = shown.draft().turn(0).unwrap().offered[0];
    shown.double_click(("pack-card", first));
    let offered = shown.draft().turn(0).unwrap().offered;
    let widest = |shown: &mut Shown, pane: f32| {
        let mut widths = vec![];
        for &id in &offered {
            let card = shown.bounds(("pack-card", id)).expect("on the page");
            assert!(card.left() >= px(0.) && card.right() <= px(pane), "{card:?} in {pane}");
            widths.push(f32::from(card.size.width));
        }
        for area in ["main-area", "side-area"] {
            let area = shown.bounds(area).expect("the deck area");
            assert!(area.right() <= px(pane), "{area:?} in {pane}");
        }
        widths.into_iter().fold(0., f32::max)
    };
    // The window is 1,500 wide: laid out by it, the pack would leave the
    // pane, beside a sidebar with no room.
    let narrow = widest(&mut shown, 480.);
    assert!(shown.bounds("event-commands").is_none());
    let card = shown.bounds(tile(true, first)).unwrap();
    assert!(card.right() <= px(480.), "{card:?}");
    // The pane made wide: larger cards, and the Commands sidebar beside them.
    shown.resize(1400.);
    assert!(widest(&mut shown, 1400.) > narrow);
    let rail = shown.bounds("event-commands").expect("the sidebar");
    assert!(rail.right() <= px(1400.) && rail.left() > px(900.), "{rail:?}");
    shown.resize(480.);
    assert_eq!(widest(&mut shown, 480.), narrow);
}

#[gpui_kit::test]
fn every_part_draws_alone_in_a_narrow_pane(cx: &mut TestAppContext) {
    init(cx);
    let folder = sample_copy(&["draft-night"]);
    let id = saved(folder.path()).id;
    for (part, heading) in
        [(Part::Lobby, "format"), (Part::Events, "load"), (Part::PickOrder, "filter"), (Part::Analytics, "filter")]
    {
        let view = cx.update(|cx| DraftView::open_part(part, folder.path(), None, cx)).unwrap();
        let mut shown = Shown::new(view, 420., cx);
        assert_eq!(shown.view.read_with(&shown.cx, |v, _| v.shown_part()), Some(part));
        let el = shown.bounds((heading, 0usize)).unwrap_or_else(|| panic!("{part:?}"));
        assert!(el.right() <= px(420.), "{part:?}: {el:?}");
        assert!(shown.bounds(("tab", 0usize)).is_none(), "{part:?}: the window's buttons are not its own");
    }
    // Only an event's pages need an event; games have tabs of their own.
    for (part, event) in
        [(Part::Games, None), (Part::Table, None), (Part::Events, Some(id.as_str())), (Part::Deck, Some("gone"))]
    {
        assert!(cx.update(|cx| DraftView::open_part(part, folder.path(), event, cx)).is_err(), "{part:?}");
    }
}

#[gpui_kit::test]
fn nothing_of_the_other_seats_shows_before_the_table_is_revealed(cx: &mut TestAppContext) {
    init(cx);
    let folder = tempfile::tempdir().unwrap();
    let mut d = saved(folder.path());
    while !d.complete() {
        for seat in 0..draft::SEATS {
            let turn = d.turn(seat).unwrap();
            let id = turn.offered[0];
            let (who, why, plan) = match seat {
                0 => (Source::Human, "", ""),
                _ => (Source::Local, "Why.", "Plan."),
            };
            d.lock(seat, turn, id, who, why.into(), plan.into()).unwrap();
        }
    }
    store::save(folder.path(), &d).unwrap();
    let mut results = Shown::new(part(Part::Results, folder.path(), &d.id, cx), 900., cx);
    let mut replay = Shown::new(part(Part::Replay, folder.path(), &d.id, cx), 900., cx);
    assert!(results.bounds(("seat", 1usize)).is_none() && replay.bounds(("seat", 1usize)).is_none());
    // Revealed in the deck's pane, both show it.
    let mut deck = Shown::new(part(Part::Deck, folder.path(), &d.id, cx), 900., cx);
    deck.click("Reveal Table");
    results.draw();
    replay.draw();
    assert!(results.bounds(("seat", 1usize)).is_some() && replay.bounds(("seek", 0usize)).is_some());
}

#[gpui_kit::test]
fn an_event_started_in_the_lobbys_pane_is_shared_like_any_other(cx: &mut TestAppContext) {
    init(cx);
    let folder = sample_copy(&["draft-night"]);
    let view = cx.update(|cx| DraftView::open_part(Part::Lobby, folder.path(), None, cx)).unwrap();
    let mut lobby = Shown::new(view, 900., cx);
    lobby.click(("format", 0usize));
    lobby.click("start");
    assert_eq!(lobby.view.read_with(&lobby.cx, |v, _| v.shown_part()), Some(Part::Table));
    let d = lobby.draft();
    assert_eq!(d.picks.len(), draft::SEATS - 1, "the bots picked");
    // Resumed from the list in another pane: the same event.
    let view = cx.update(|cx| DraftView::open_part(Part::Events, folder.path(), None, cx)).unwrap();
    let mut events = Shown::new(view, 900., cx);
    events.click(("load", 0usize));
    assert_eq!(events.draft(), d);
    assert_eq!(desk(&events.view, cx), desk(&lobby.view, cx));
    lobby.double_click(("pack-card", d.turn(0).unwrap().offered[0]));
    assert_eq!(events.draft(), lobby.draft());
    // Closed from the list: its bots stop, and the pane that has it open
    // follows, rather than finding another draft in its place.
    let view = cx.update(|cx| DraftView::open_part(Part::Events, folder.path(), None, cx)).unwrap();
    let mut list = Shown::new(view, 900., cx);
    list.click(("close", 0usize));
    lobby.draw();
    let now = lobby.draft();
    assert!(now.closed && now == store::read(folder.path(), &d.id).unwrap());
    lobby.view.read_with(&lobby.cx, |v, _| assert!(v.paused && v.error.is_none(), "{:?}", v.error));
}

#[gpui_kit::test]
fn two_panes_ask_the_llm_bots_once_and_the_last_to_go_stops_them(cx: &mut TestAppContext) {
    init(cx);
    let folder = tempfile::tempdir().unwrap();
    let mut d = saved(folder.path());
    (d.local, d.model, d.model_key) = (false, "Test".into(), Some("claude:test".into()));
    store::save(folder.path(), &d).unwrap();
    let (a, b) = (part(Part::Table, folder.path(), &d.id, cx), part(Part::Table, folder.path(), &d.id, cx));
    let owner = desk(&a, cx);
    let asked = Arc::new(Mutex::new(0));
    let count = asked.clone();
    owner.update(cx, |v, _| {
        assert!(v.paused, "an LLM draft opens paused");
        v.script = Some(Arc::new(move |input| {
            *count.lock().unwrap() += 1;
            let input: serde_json::Value = serde_json::from_str(input).unwrap();
            let chosen = &input["offered"][0]["id"];
            Ok(serde_json::json!({"chosen": chosen, "reason": "Curve.", "strategy": "Stay open."}).to_string())
        }));
    });
    let (mut a, mut b) = (Shown::new(a, 1000., cx), Shown::new(b, 1000., cx));
    assert!(b.bounds("retry").is_some());
    a.cx.update(|window, cx| window.click("retry", cx));
    b.cx.update(|window, cx| {
        if window.try_find("retry").is_some() {
            window.click("retry", cx);
        }
    });
    a.draw();
    b.draw();
    assert_eq!(*asked.lock().unwrap(), draft::SEATS - 1, "each seat once");
    assert_eq!((a.draft().picks.len(), b.draft()), (draft::SEATS - 1, a.draft()));
    // Paused in one, paused in both.
    a.click("pause");
    b.draw();
    assert!(b.bounds("retry").is_some());
    // An event is let go of with its last pane.
    let owner = {
        let weak = owner.downgrade();
        drop(owner);
        weak
    };
    let close = |shown: Shown, cx: &mut TestAppContext| {
        let Shown { window, view, cx: mut vcx } = shown;
        window.update(&mut vcx, |_, window, _| window.remove_window()).unwrap();
        drop((view, vcx));
        // What was let go of outside an update goes with the next one.
        cx.update(|_| {});
        cx.run_until_parked();
    };
    close(a, cx);
    assert!(owner.upgrade().is_some());
    close(b, cx);
    assert!(owner.upgrade().is_none());
}

#[gpui_kit::test]
fn a_draft_changed_outside_stops_every_pane_until_it_is_opened_again(cx: &mut TestAppContext) {
    init(cx);
    let folder = tempfile::tempdir().unwrap();
    let root = card::platform::canonical_or_same(folder.path());
    let d = saved(&root);
    let (a, b) = (part(Part::Table, &root, &d.id, cx), part(Part::Deck, &root, &d.id, cx));
    cx.run_until_parked();
    // The bots have picked since.
    let mut d = store::read(&root, &d.id).unwrap();
    d.excluded = true;
    store::save(&root, &d).unwrap();
    let paths = [root.join(format!("drafts/{}.json", d.id))].into();
    a.update(cx, |v, cx| v.files_changed(&paths, None, false, cx));
    cx.run_until_parked();
    for view in [&a, &b] {
        view.read_with(cx, |v, _| assert!(v.paused && v.error.as_ref().is_some_and(|e| e.contains("outside"))));
    }
    let c = part(Part::Table, &root, &d.id, cx);
    cx.run_until_parked();
    for view in [&a, &b, &c] {
        view.read_with(cx, |v, _| {
            assert!(v.error.is_none() && v.current.as_ref().is_some_and(|now| now.excluded), "{:?}", v.error);
        });
    }
}

/// A pane has no game table of its own: it asks for the set's Game Lobby,
/// with the event whose deck to play.
#[gpui_kit::test]
fn a_pane_leads_to_the_sets_game_lobby(cx: &mut TestAppContext) {
    init(cx);
    let folder = sample_copy(&["draft-night"]);
    let mut d = saved(folder.path());
    while !d.complete() {
        for seat in 0..draft::SEATS {
            let turn = d.turn(seat).unwrap();
            let id = turn.offered[0];
            let who = if seat == 0 { Source::Human } else { Source::Local };
            let (why, plan) = if seat == 0 { ("", "") } else { ("Why.", "Plan.") };
            d.lock(seat, turn, id, who, why.into(), plan.into()).unwrap();
        }
    }
    let build = draft::deck::local_build(&d, 0);
    d.builds.push(draft::Build { source: Source::Human, ..build });
    store::save(folder.path(), &d).unwrap();
    let deck = part(Part::Deck, folder.path(), &d.id, cx);
    let lobby = cx.update(|cx| DraftView::open_part(Part::Lobby, folder.path(), None, cx)).unwrap();
    let asked = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let _asked = [&deck, &lobby].map(|view| {
        let asked = asked.clone();
        cx.update(|cx| {
            cx.subscribe(view, move |_, event: &DraftEvent, _| {
                if let DraftEvent::Games(event) = event {
                    asked.borrow_mut().push(event.clone());
                }
            })
        })
    });
    deck.update(cx, |v, cx| v.play_deck(cx).unwrap());
    lobby.update(cx, |v, cx| v.open_games(cx));
    assert_eq!(asked.borrow().as_slice(), [Some(d.id), None]);
    assert_eq!(deck.read_with(cx, |v, _| v.shown_part()), Some(Part::Deck));
    assert_eq!(lobby.read_with(cx, |v, _| v.shown_part()), Some(Part::Lobby));
}
