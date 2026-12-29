//! The Draft Lobby, clicked as a person would: one page for every format,
//! its own set, and the events to go on with. Why an event can't start is
//! in `blocked_tests.rs`; what reaches the deal in `start_tests.rs`.
use super::super::tests::sample_copy;
use super::*;
use crate::agent::models::Choice;
use crate::draft_view::pane::Part;
use crate::draft_view::sets::Play;
// Not `gpui_kit::test`, which `super::*` brings.
use core::prelude::v1::test;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{TestAppContext, VisualTestContext, WindowHandle};

struct Lobby {
    window: WindowHandle<DraftView>,
    cx: VisualTestContext,
    _library: tempfile::TempDir,
}

impl Lobby {
    /// Play Mode in the set at `root`, on its lobby.
    fn open(root: &Path, cx: &mut TestAppContext) -> Self {
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::init(cx);
        });
        let library = tempfile::tempdir().unwrap();
        let candidates = crate::play_library::candidates_from(Some(root), &[], None);
        let play = Play::open(Some(library.path().join("play")), &candidates, vec![]);
        let root = root.to_path_buf();
        let window = cx.add_window(|_, cx| {
            let mut view = DraftView::play_mode(Some(root), play, cx);
            view.navigate(Page::Lobby);
            view
        });
        let vcx = VisualTestContext::from_window(window.into(), cx);
        vcx.simulate_resize(size(px(1400.), px(1600.)));
        let mut lobby = Self { window, cx: vcx, _library: library };
        lobby.draw();
        lobby
    }
    fn draw(&mut self) {
        self.cx.run_until_parked();
        self.cx.update(|window, cx| window.render_frame(cx));
    }
    fn click(&mut self, id: impl Into<ElementId>) {
        self.draw();
        self.cx.update(|window, cx| window.click(id, cx));
        self.draw();
    }
    fn top(&mut self, id: impl Into<ElementId>) -> Option<Pixels> {
        self.cx.update(|window, _| window.try_find(id).map(|el| el.bounds().top()))
    }
    fn shown(&mut self, id: impl Into<ElementId>) -> bool {
        self.top(id).is_some()
    }
    fn read<T>(&mut self, f: impl FnOnce(&DraftView) -> T) -> T {
        self.window.update(&mut self.cx, |v, _, _| f(v)).unwrap()
    }
    fn change(&mut self, f: impl FnOnce(&mut DraftView, &mut Context<DraftView>)) {
        self.window
            .update(&mut self.cx, |v, _, cx| {
                f(v, cx);
                cx.notify();
            })
            .unwrap();
        self.draw();
    }
}

fn saved(root: &Path, deal: Deal, finish: bool) -> Draft {
    let mut d = Draft { id: store::new_id(), deal, local: true, model: "Local".into(), ..Default::default() };
    if finish {
        let build = Build { source: Source::Human, ..deck::local_build(&d, 0) };
        d.builds.push(build);
    }
    store::save(root, &d).unwrap();
    d
}

#[gpui_kit::test]
fn one_page_has_every_format_and_only_what_it_needs(cx: &mut TestAppContext) {
    let set = sample_copy(&["draft-night"]);
    let mut lobby = Lobby::open(set.path(), cx);
    assert_eq!(lobby.read(|v| (v.page, v.format)), (Page::Lobby, Format::Booster));
    for (i, (format, start)) in
        [(Format::Booster, "Start draft →"), (Format::Sealed, "Open sealed pool →"), (Format::Arena, "Start Arena →")]
            .into_iter()
            .enumerate()
    {
        lobby.click(("format", i));
        assert_eq!(lobby.read(|v| (v.page, v.format, v.start_label())), (Page::Lobby, format, start));
        for i in 0..3usize {
            assert!(lobby.shown(("format", i)));
        }
        assert!(lobby.shown(("limited-set", 0usize)) && lobby.shown("shuffle"));
        assert_eq!(lobby.shown("non-llm-bots"), format == Format::Booster);
        assert_eq!(lobby.shown("guide"), format == Format::Booster);
        assert_eq!(lobby.shown(("sampling", 0usize)), format == Format::Arena);
        // The set, the format, the deal, then Start.
        let tops = [("limited-set", 0usize).into(), ("format", 0usize).into(), "shuffle".into(), "start".into()]
            .map(|id: ElementId| lobby.top(id).unwrap());
        assert!(tops.is_sorted(), "{tops:?}");
    }
    assert!(!lobby.shown(("resume", 0usize)), "nothing to go on with");
}

#[gpui_kit::test]
fn another_format_keeps_the_boosters_and_the_opponents(cx: &mut TestAppContext) {
    let set = sample_copy(&["draft-night", "league-night"]);
    let mut lobby = Lobby::open(set.path(), cx);
    lobby.change(|v, _| v.set_bots(Choice::parse("claude:test-model")));
    lobby.click(("source", 1usize));
    lobby.click("non-llm-bots");
    lobby.click("blind");
    let league = Some(("league-night".to_owned(), true));
    lobby.click(("format", 1usize));
    assert_eq!(lobby.read(|v| v.selected.clone()), league);
    assert_eq!(lobby.read(|v| v.preview.as_ref().unwrap().format), Format::Sealed);
    lobby.click(("format", 0usize));
    let (selected, local, guided, bots) =
        lobby.read(|v| (v.selected.clone(), v.local, v.guided, v.bots.as_ref().map(Choice::key)));
    assert_eq!((selected, local, guided), (league, true, false));
    assert_eq!(bots.as_deref(), Some("claude:test-model"));
    // The one chosen already deals nothing new.
    lobby.click("shuffle");
    let seed = lobby.read(|v| v.preview.as_ref().unwrap().seed);
    lobby.click(("format", 0usize));
    assert_eq!(lobby.read(|v| v.preview.as_ref().unwrap().seed), seed);
}

#[gpui_kit::test]
fn what_llm_bots_cost_is_said_right_above_their_start(cx: &mut TestAppContext) {
    let set = sample_copy(&["draft-night"]);
    let mut lobby = Lobby::open(set.path(), cx);
    lobby.change(|v, _| v.set_bots(None));
    assert!(!lobby.shown("costs") && lobby.shown("set-up-ai"));
    lobby.change(|v, _| v.set_bots(Choice::parse("claude:test-model")));
    assert_eq!(lobby.read(|v| v.start_label()), "Start LLM draft →");
    assert!(!lobby.shown("set-up-ai"));
    let (costs, guide, start) = (lobby.top("costs"), lobby.top("guide"), lobby.top("start"));
    assert!(guide < costs && costs < start && costs.is_some());
    // Nobody to pay for: none said, and none started.
    lobby.click("non-llm-bots");
    assert!(!lobby.shown("costs"));
    lobby.click("llm-bots");
    lobby.click(("format", 1usize));
    assert!(!lobby.shown("costs"));
    lobby.click("start");
    assert_eq!(lobby.read(|v| v.current.as_ref().map(|d| (d.local, d.model_key.clone()))), Some((true, None)));
}

#[gpui_kit::test]
fn go_on_with_lists_the_unfinished_events_and_opens_them(cx: &mut TestAppContext) {
    let set = sample_copy(&["draft-night"]);
    let root = card::platform::canonical_or_same(set.path());
    let sealed = |seed| draft::supply::sealed(&root, "draft-night", true, Some(seed), 15).unwrap();
    let pool = saved(&root, sealed(1), false);
    saved(&root, sealed(2), true);
    let mut closed = saved(&root, sealed(3), false);
    closed.closed = true;
    store::save(&root, &closed).unwrap();
    let table = saved(&root, draft::supply::deal(&root, "draft-night", true, Some(4), 15).unwrap(), false);
    let mut lobby = Lobby::open(&root, cx);
    // The latest first; neither the finished one nor the closed one.
    assert!(lobby.shown(("resume", 0usize)) && lobby.shown(("resume", 1usize)) && !lobby.shown(("resume", 2usize)));
    assert!(lobby.top("start") < lobby.top(("resume", 0usize)));
    assert_eq!((open_label(&table), open_label(&pool)), ("Resume", "Build deck"));
    assert_eq!(progress(&table), "0 / 45 picks   ·   Non-LLM bots");
    assert_eq!(progress(&pool), "90 cards in pool   ·   no build saved");
    lobby.click(("resume", 0usize));
    assert_eq!(lobby.read(|v| (v.page, v.current.as_ref().map(|d| d.id.clone()))), (Page::Table, Some(table.id)));
    lobby.change(|v, _| v.navigate(Page::Lobby));
    lobby.click(("resume", 1usize));
    assert_eq!(lobby.read(|v| v.current.as_ref().map(|d| d.id.clone())), Some(pool.id.clone()));
    // One closed elsewhere leaves the list as its file changes.
    lobby.change(|v, _| v.navigate(Page::Lobby));
    let path = root.join(format!("drafts/{}.json", pool.id));
    let mut pool = store::read(&root, &pool.id).unwrap();
    pool.closed = true;
    store::save(&root, &pool).unwrap();
    lobby.change(|v, cx| v.files_changed(&[path].into(), None, false, cx));
    assert!(lobby.shown(("resume", 0usize)) && !lobby.shown(("resume", 1usize)));
}

#[gpui_kit::test]
fn a_draft_that_does_not_read_is_said_and_a_new_one_starts(cx: &mut TestAppContext) {
    let set = sample_copy(&["draft-night"]);
    let sealed = draft::supply::sealed(set.path(), "draft-night", true, Some(1), 15).unwrap();
    saved(set.path(), sealed, false);
    std::fs::write(set.path().join(format!("drafts/{}.json", store::new_id())), "{").unwrap();
    let mut lobby = Lobby::open(set.path(), cx);
    assert!(lobby.shown("events-unread") && !lobby.shown(("resume", 0usize)));
    assert!(lobby.read(|v| v.error.is_none()), "said once");
    lobby.click("start");
    assert!(lobby.read(|v| v.current.is_some()));
    // Home says it as it always has.
    lobby.change(|v, _| v.navigate(Page::History));
    assert!(lobby.read(|v| v.error.as_ref().is_some_and(|e| e.contains("can't be read"))));
}

#[gpui_kit::test]
fn same_packs_are_dealt_again_until_new_ones_are_asked_for(cx: &mut TestAppContext) {
    let set = sample_copy(&["draft-night"]);
    let old = saved(set.path(), draft::supply::sealed(set.path(), "draft-night", true, Some(1), 15).unwrap(), true);
    let mut lobby = Lobby::open(set.path(), cx);
    let dealt = |lobby: &mut Lobby| lobby.read(|v| v.preview.as_ref().unwrap().copies.clone());
    let same_packs = |lobby: &mut Lobby| {
        lobby.change(|v, _| v.navigate(Page::History));
        lobby.click(("redraft", 0usize));
        assert_eq!(lobby.read(|v| (v.page, v.format)), (Page::Lobby, Format::Sealed));
        assert!(lobby.shown("new-deal") && !lobby.shown("shuffle"));
        assert_eq!(dealt(lobby), old.deal.copies);
    };
    same_packs(&mut lobby);
    lobby.click("new-deal");
    assert!(lobby.shown("shuffle") && !lobby.shown("new-deal"));
    assert_ne!(dealt(&mut lobby), old.deal.copies);
    // Another format has packs of its own.
    same_packs(&mut lobby);
    lobby.click(("format", 0usize));
    assert_eq!(lobby.read(|v| v.preview.as_ref().unwrap().format), Format::Booster);
    same_packs(&mut lobby);
    lobby.click("start");
    assert_eq!(lobby.read(|v| v.current.as_ref().unwrap().deal.copies.clone()), old.deal.copies);
}

#[gpui_kit::test]
fn another_format_drops_the_event_still_being_dealt(cx: &mut TestAppContext) {
    let set = sample_copy(&["draft-night"]);
    let mut lobby = Lobby::open(set.path(), cx);
    lobby
        .window
        .update(&mut lobby.cx, |v, _, cx| {
            v.frozen.background = true;
            v.start(cx).unwrap();
            assert!(v.dealing());
            v.choose_format(Format::Sealed, cx);
        })
        .unwrap();
    lobby.draw();
    assert!(lobby.read(|v| !v.dealing() && v.current.is_none() && v.notice.is_empty()));
    assert!(store::load(set.path()).unwrap().is_empty());
    lobby.click("start");
    assert_eq!(lobby.read(|v| v.current.as_ref().map(|d| d.deal.format)), Some(Format::Sealed));
}

#[gpui_kit::test]
fn opened_from_a_set_the_lobby_is_that_sets(cx: &mut TestAppContext) {
    let (a, b) = (sample_copy(&["draft-night"]), sample_copy(&["league-night"]));
    let (a, b) = (a.path().to_path_buf(), card::platform::canonical_or_same(b.path()));
    let mut lobby = Lobby::open(&a, cx);
    let at = |lobby: &mut Lobby| lobby.read(|v| (v.page, v.root.clone(), v.selected.clone().map(|s| s.0)));
    let of_b = (Page::Lobby, b.clone(), Some("league-night".to_owned()));
    lobby.change(|v, cx| v.open_limited_in(Some(b.clone()), cx));
    assert_eq!(at(&mut lobby), of_b);
    for start in [Page::Start, Page::Decks] {
        lobby.change(|v, cx| {
            v.use_set(Some(a.clone()), cx);
            v.navigate(start);
            v.open_limited_in(Some(b.clone()), cx);
        });
        assert_eq!(at(&mut lobby), of_b, "{start:?}");
    }
    // An event open stays open, in its own set.
    lobby.click("start");
    lobby.change(|v, cx| v.open_limited_in(Some(a.clone()), cx));
    assert!(lobby.read(|v| v.page == Page::Table && v.current.is_some() && v.root == b));
    // From no set's editor: the set as it was.
    lobby.change(|v, cx| {
        v.open_start(cx);
        v.open_limited(cx);
    });
    assert_eq!(at(&mut lobby), of_b);
}

#[gpui_kit::test]
fn simulate_draft_is_a_booster_draft_whatever_was_chosen_last(cx: &mut TestAppContext) {
    let set = sample_copy(&["draft-night", "league-night"]);
    let mut lobby = Lobby::open(set.path(), cx);
    lobby.click(("format", 2usize));
    lobby.change(|v, cx| v.setup("league-night".into(), true, cx));
    let (format, dealt) = lobby.read(|v| (v.format, v.preview.as_ref().map(|d| d.format)));
    assert_eq!((format, dealt), (Format::Booster, Some(Format::Booster)));
    assert_eq!(lobby.read(|v| v.selected.clone()), Some(("league-night".into(), true)));
}

#[gpui_kit::test]
fn in_a_pane_the_set_is_given_and_nothing_picks_another(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
    });
    let set = sample_copy(&["draft-night"]);
    let view = cx.update(|cx| DraftView::open_part(Part::Lobby, set.path(), None, cx)).unwrap();
    let shown = view.clone();
    let window = cx.add_window(|_, _| Host(shown));
    let cx = &mut VisualTestContext::from_window(window.into(), cx);
    cx.simulate_resize(size(px(700.), px(1200.)));
    // Twice: a pane is measured by the first.
    for _ in 0..2 {
        cx.run_until_parked();
        cx.update(|window, cx| window.render_frame(cx));
    }
    cx.update(|window, cx| {
        assert!(window.try_find("start").is_some() && window.try_find(("limited-set", 0usize)).is_none());
        window.click(("format", 1usize), cx);
        window.render_frame(cx);
        window.click("start", cx);
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.current.as_ref().map(|d| d.deal.format), Some(Format::Sealed), "{:?}", v.error);
    });
}

struct Host(Entity<DraftView>);
impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(self.0.clone())
    }
}
