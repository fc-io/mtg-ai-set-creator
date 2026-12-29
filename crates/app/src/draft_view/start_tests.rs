//! Play Mode's start screen, Limited's New event and each format's setup
//! page, and each mode's menu, clicked as a person would.
use super::sets::Play;
use super::start::Mode;
use super::{DraftView, Page};
use card::draft::{Format, SEATS, ranking::Filter};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{TestAppContext, VisualTestContext, WindowHandle, px, size};

/// Play Mode on a copy of the sample set with no booster file (so packs
/// come from all its print runs as one pile, in a size to pick), with a
/// Play library, on its start screen, as the window opens it.
fn play_mode(cx: &mut TestAppContext) -> (WindowHandle<DraftView>, VisualTestContext, [tempfile::TempDir; 2]) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
    });
    let set = super::tests::sample_copy(&[]);
    let library = tempfile::tempdir().unwrap();
    let candidates = crate::play_library::candidates_from(Some(set.path()), &[], None);
    let play = Play::open(Some(library.path().join("play")), &candidates, vec![]);
    let root = set.path().to_owned();
    let window = cx.add_window(|_, cx| {
        let mut view = DraftView::play_mode(None, play, cx);
        view.open_start(cx);
        view.use_set(Some(root), cx);
        view
    });
    let vcx = VisualTestContext::from_window(window.into(), cx);
    vcx.simulate_resize(size(px(1400.), px(1000.)));
    (window, vcx, [set, library])
}

fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
}

fn click(cx: &mut VisualTestContext, id: impl Into<gpui_kit::ElementId>) {
    draw(cx);
    cx.update(|window, cx| window.click(id, cx));
    draw(cx);
}

fn shown(cx: &mut VisualTestContext, id: impl Into<gpui_kit::ElementId>) -> bool {
    cx.update(|window, _| window.try_find(id).is_some())
}

fn read<T>(window: WindowHandle<DraftView>, cx: &mut VisualTestContext, f: impl FnOnce(&DraftView) -> T) -> T {
    window.update(cx, |v, _, _| f(v)).unwrap()
}

fn menu(window: WindowHandle<DraftView>, cx: &mut VisualTestContext) -> Vec<&'static str> {
    read(window, cx, |v| v.menu().into_iter().map(|(_, label)| label).collect())
}

#[gpui_kit::test]
fn the_start_screen_offers_only_limited_and_constructed(cx: &mut TestAppContext) {
    let (window, mut cx, _dirs) = play_mode(cx);
    let cx = &mut cx;
    draw(cx);
    assert_eq!(read(window, cx, |v| (v.page, v.mode())), (Page::Start, None));
    assert!(shown(cx, "mode-limited") && shown(cx, "mode-constructed"));
    // Nothing else: no menu, no formats, no way back to a start screen.
    assert!(menu(window, cx).is_empty());
    assert!(!shown(cx, ("tab", 0usize)) && !shown(cx, ("format", 0usize)) && !shown(cx, "play-mode-start"));

    // Limited: New event, its formats.
    click(cx, "mode-limited");
    assert_eq!(read(window, cx, |v| (v.page, v.mode())), (Page::Formats, Some(Mode::Limited)));
    // Back to the start, then Constructed: its decks, for now.
    click(cx, "play-mode-start");
    assert_eq!(read(window, cx, |v| v.page), Page::Start);
    click(cx, "mode-constructed");
    assert_eq!(read(window, cx, |v| (v.page, v.mode())), (Page::Decks, Some(Mode::Constructed)));
}

#[gpui_kit::test]
fn each_mode_has_its_own_menu(cx: &mut TestAppContext) {
    let (window, mut cx, _dirs) = play_mode(cx);
    let cx = &mut cx;
    click(cx, "mode-limited");
    assert_eq!(menu(window, cx), ["Home", "New event", "Pick order", "Set analytics", "Games"]);
    // Home: the set and its draft history, not a format, game or deck.
    click(cx, ("tab", 0usize));
    assert_eq!(read(window, cx, |v| v.page), Page::History);
    assert!(shown(cx, ("limited-set", 0usize)));
    assert!(!shown(cx, ("format", 0usize)) && !shown(cx, "mode-constructed"));
    // Games: the limited set's alone.
    click(cx, ("tab", 4usize));
    assert_eq!(read(window, cx, |v| (v.page, v.games_of)), (Page::Game, super::sets::Games::Limited));
    assert_eq!(read(window, cx, |v| v.mode()), Some(Mode::Limited));

    click(cx, "play-mode-start");
    click(cx, "mode-constructed");
    assert_eq!(menu(window, cx), ["← Home", "Decks", "Games"]);
    assert_eq!(read(window, cx, |v| v.page), Page::Decks, "the formats and decks");
    click(cx, ("tab", 2usize));
    assert_eq!(read(window, cx, |v| (v.page, v.games_of)), (Page::Game, super::sets::Games::Constructed));
    assert_eq!(read(window, cx, |v| v.mode()), Some(Mode::Constructed));
    assert_eq!(menu(window, cx), ["← Home", "Decks", "Games"], "no limited page in Constructed's menu");
    // Home: back to the start.
    click(cx, ("tab", 0usize));
    assert_eq!(read(window, cx, |v| v.mode()), None);
}

#[gpui_kit::test]
fn new_event_lists_only_the_formats_and_each_opens_its_own_setup(cx: &mut TestAppContext) {
    let (window, mut cx, _dirs) = play_mode(cx);
    let cx = &mut cx;
    click(cx, "mode-limited");
    assert!(shown(cx, ("format", 0usize)) && shown(cx, ("format", 1usize)) && shown(cx, ("format", 2usize)));
    assert!(!shown(cx, ("format", 3usize)) && !shown(cx, "start") && !shown(cx, ("limited-set", 0usize)));
    let captions: Vec<_> = super::start::FORMATS.iter().map(|(_, title, caption)| (*title, *caption)).collect();
    assert_eq!(
        captions,
        [
            ("Booster draft", None),
            ("Sealed", None),
            ("Arena", Some("Choose one of three cards, 45 times. No passing.")),
        ]
    );
    for (i, format) in [Format::Booster, Format::Sealed, Format::Arena].into_iter().enumerate() {
        click(cx, ("tab", 1usize));
        assert_eq!(read(window, cx, |v| v.page), Page::Formats);
        click(cx, ("format", i));
        assert_eq!(read(window, cx, |v| (v.page, v.format)), (Page::Setup, format));
        // New event stays the active tab; each page has the set and Start.
        assert!(read(window, cx, |v| v.tab_active(Page::Formats)));
        assert!(shown(cx, ("limited-set", 0usize)) && shown(cx, "start"));
        // Opponents only where there are some: the Booster draft's bots.
        assert_eq!(shown(cx, "non-llm-bots"), format == Format::Booster, "{format:?}");
        assert_eq!(shown(cx, "guide"), format == Format::Booster);
        assert_eq!(shown(cx, "blind"), format == Format::Booster);
        // A pack size for a pile, but Arena's offers are always three.
        assert_eq!(shown(cx, ("size", 12usize)), format != Format::Arena, "{format:?}");
        assert_eq!(shown(cx, ("sampling", 0usize)), format == Format::Arena, "{format:?}");
        let title = read(window, cx, |v| v.preview.as_ref().map(super::setup::deal_title));
        let want = match format {
            Format::Booster => "All print runs",
            Format::Sealed => "Sealed pool   ·   All print runs",
            Format::Arena => "Arena offers   ·   All print runs",
        };
        assert_eq!(title.as_deref(), Some(want));
    }
}

#[gpui_kit::test]
fn booster_defaults_to_combined_even_after_blind_and_a_different_review_filter(cx: &mut TestAppContext) {
    let (window, mut cx, _dirs) = play_mode(cx);
    let cx = &mut cx;
    click(cx, "mode-limited");
    click(cx, ("format", 0usize));
    assert!(read(window, cx, |v| v.guided && v.filter == Filter::Both));
    assert!(read(window, cx, |v| v.new_draft().unwrap().guide.is_empty()));
    click(cx, "blind");
    click(cx, "start");
    let stem = window
        .update(cx, |v, _, cx| {
            let d = v.current.as_ref().unwrap();
            let id = d.turn(0).unwrap().offered[0];
            let stem = d.deal.copies[id].clone();
            v.choose(id, true, cx).unwrap();
            stem
        })
        .unwrap();
    click(cx, ("tab", 0usize));
    window
        .update(cx, |v, _, _| {
            assert!(!v.history[0].complete());
            v.filter = Filter::Llm;
        })
        .unwrap();
    click(cx, ("tab", 1usize));
    click(cx, ("format", 0usize));
    // Reuse the same cards to check the guide independent of collation.
    window
        .update(cx, |v, _, _| {
            v.preview = Some(v.history[0].deal.clone());
            assert!(v.guided);
            assert_eq!(v.new_draft().unwrap().guide[0], stem);
        })
        .unwrap();
    click(cx, "blind");
    assert!(read(window, cx, |v| v.new_draft().unwrap().guide.is_empty()));
    click(cx, "guide");
    click(cx, "start");
    assert_eq!(read(window, cx, |v| v.current.as_ref().unwrap().guide[0].clone()), stem);
}

/// What each setup page sets reaches the deal it starts.
#[gpui_kit::test]
fn each_setup_pages_options_reach_the_deal(cx: &mut TestAppContext) {
    let (window, mut cx, _dirs) = play_mode(cx);
    let cx = &mut cx;
    click(cx, "mode-limited");

    // Booster draft: 9-card packs, Non-LLM bots, eight seats.
    click(cx, ("format", 0usize));
    click(cx, ("size", 9usize));
    click(cx, "non-llm-bots");
    click(cx, "start");
    let (format, seats, size, local) = read(window, cx, |v| {
        let d = v.current.as_ref().expect("a draft");
        (d.deal.format, d.seats(), d.deal.size(), d.local)
    });
    assert_eq!((format, seats, size, local), (Format::Booster, SEATS, 9, true));
    // The menu during a draft: back Home, and its table.
    assert_eq!(menu(window, cx), ["← Home", "Draft table"]);
    assert!(shown(cx, "play-mode-start"));
    click(cx, ("tab", 0usize));
    assert_eq!(read(window, cx, |v| (v.page, v.current.is_none(), v.history.len())), (Page::History, true, 1));

    // Sealed: 12-card packs, your six alone.
    click(cx, ("tab", 1usize));
    click(cx, ("format", 1usize));
    click(cx, ("size", 12usize));
    click(cx, "start");
    let (format, seats, pool, builds) = read(window, cx, |v| {
        let d = v.current.as_ref().expect("a pool");
        (d.deal.format, d.seats(), d.pool(0).len(), d.builds.len())
    });
    assert_eq!((format, seats, pool, builds), (Format::Sealed, 1, 72, 0));
    assert_eq!(menu(window, cx), ["← Home", "Deck builder"]);
    assert!(!shown(cx, "reveal"), "no table to reveal");

    // Arena: offers weighted by LLM picks, your 45 alone.
    click(cx, ("tab", 0usize));
    click(cx, ("tab", 1usize));
    click(cx, ("format", 2usize));
    click(cx, ("sampling", 1usize));
    click(cx, "start");
    let (format, seats, filter, offers) = read(window, cx, |v| {
        let d = v.current.as_ref().expect("an Arena");
        (d.deal.format, d.seats(), d.deal.arena_filter, d.deal.packs.len())
    });
    assert_eq!((format, seats, filter, offers), (Format::Arena, 1, Some(Filter::Llm), 45));
}

/// A set picked on a setup page deals from that set, on the same page.
#[gpui_kit::test]
fn picking_a_set_on_a_setup_page_keeps_the_page(cx: &mut TestAppContext) {
    let (window, mut cx, _dirs) = play_mode(cx);
    let cx = &mut cx;
    click(cx, "mode-limited");
    click(cx, ("format", 1usize));
    let other = super::tests::sample_copy(&[]);
    window
        .update(cx, |v, _, cx| {
            v.use_set(Some(other.path().to_owned()), cx);
        })
        .unwrap();
    let (page, format, dealt) = read(window, cx, |v| (v.page, v.format, v.preview.is_some()));
    assert_eq!((page, format, dealt), (Page::Setup, Format::Sealed, true));
}
