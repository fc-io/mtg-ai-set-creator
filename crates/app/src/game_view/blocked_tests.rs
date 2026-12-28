use super::*;
// `super::*` brings in gpui's `test` macro; `#[test]` must stay the built-in one.
use card::play::{Library, deck_key};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{TestAppContext, VisualTestContext, WindowHandle, px, size};
use std::cell::RefCell;
use std::fs;
use std::prelude::v1::test;
use std::rc::Rc;

type Told = Rc<RefCell<Vec<GameEvent>>>;

fn open(
    make: impl FnOnce(&mut Context<GameView>) -> GameView,
    cx: &mut TestAppContext,
) -> (WindowHandle<GameView>, VisualTestContext, Told) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
    });
    let window = cx.add_window(|_, cx| make(cx));
    let told = Told::default();
    let entity = window.root(cx).unwrap();
    cx.update(|cx| {
        let told = told.clone();
        cx.subscribe(&entity, move |_, event: &GameEvent, _| told.borrow_mut().push(event.clone())).detach();
    });
    let vcx = VisualTestContext::from_window(window.into(), cx);
    vcx.simulate_resize(size(px(1400.), px(1000.)));
    (window, vcx, told)
}

fn click(cx: &mut VisualTestContext, id: impl Into<ElementId>) {
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    cx.update(|window, cx| window.click(id, cx));
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
}

/// Start shows exactly when nothing is in the way.
fn starts(window: WindowHandle<GameView>, cx: &mut VisualTestContext) -> bool {
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    let found = window.update(cx, |v, _, _| v.blockers()).unwrap();
    let (start, blocked) =
        cx.update(|window, _| (window.try_find("start").is_some(), window.try_find("start-blocked").is_some()));
    assert_eq!((start, blocked), (found.is_empty(), !found.is_empty()), "{found:?}");
    start
}

#[gpui_kit::test]
fn a_random_deck_needs_cards_and_starts_once_there_is_one(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    fs::create_dir(root.join("card")).unwrap();
    fs::write(root.join("set.toml"), "name='New'").unwrap();
    fs::write(root.join("card/land.toml"), "name='Moor'\ntype_line='Land'").unwrap();
    let (window, mut cx, told) = open(|cx| GameView::new(root.clone(), cx), cx);
    let cx = &mut cx;
    assert!(!starts(window, cx));
    click(cx, "start-blocked");
    assert!(window.update(cx, |v, _, _| v.game.is_none() && v.error.is_none()).unwrap());
    click(cx, ("game-fix", 0usize));
    assert!(matches!(told.borrow().last(), Some(GameEvent::Editor(EditorTask::SetPage))));

    let card = root.join("card/bear.toml");
    fs::write(&card, "name='Bear'\ntype_line='Creature — Bear'\nmana_cost='{1}{G}'").unwrap();
    window.update(cx, |v, _, cx| v.files_changed(&[card].into(), None, cx)).unwrap();
    assert!(starts(window, cx));
    click(cx, "start");
    assert!(window.update(cx, |v, _, _| v.game.is_some()).unwrap());
}

#[gpui_kit::test]
fn an_llm_bot_needs_an_ai(cx: &mut TestAppContext) {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sample-set");
    let (window, mut cx, told) = open(|cx| GameView::new(root, cx), cx);
    let cx = &mut cx;
    assert!(starts(window, cx), "the Non-LLM bot plays without one");
    click(cx, "set-up-ai");
    assert!(matches!(told.borrow().last(), Some(GameEvent::Editor(EditorTask::SetUpAi))));
    // Chosen while there was one.
    window.update(cx, |v, _, _| v.setup.who[1] = Who::Llm).unwrap();
    assert!(!starts(window, cx));
    assert_eq!(window.update(cx, |v, _, _| v.blockers()).unwrap(), [Blocker::NoAi]);
    click(cx, ("game-fix", 0usize));
    assert_eq!(told.borrow().len(), 2);
    window.update(cx, |v, _, _| v.setup.who[1] = Who::Local).unwrap();
    assert!(starts(window, cx));
}

#[gpui_kit::test]
fn a_constructed_game_needs_two_decks_that_can_be_played(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let set = dir.path().join("Alpha");
    fs::create_dir_all(set.join("card")).unwrap();
    fs::write(set.join("set.toml"), "name='Alpha'\ncode='ALP'").unwrap();
    fs::write(set.join("card/bolt.toml"), "name='Bolt'\nmana_cost='{R}'\ntype_line='Instant'").unwrap();
    let library = Library::open(&dir.path().join("play")).unwrap();
    library.register(&crate::play_library::candidates_from(Some(&set), &[], None)).unwrap();
    let folder = library.new_collection(&["ALP".to_owned()], Some("Mixed")).unwrap().folder;
    let (window, mut cx, told) = open(|cx| GameView::constructed(library.clone(), cx), cx);
    let cx = &mut cx;
    let why = |cx: &mut VisualTestContext| {
        window
            .update(cx, |v, _, _| {
                v.refresh_saved_decks();
                v.blockers().iter().map(Blocker::what).collect::<Vec<_>>()
            })
            .unwrap()
    };
    assert_eq!(why(cx), ["You have no decks to play yet."]);
    assert!(!starts(window, cx));
    click(cx, ("game-fix", 0usize));
    assert!(matches!(told.borrow().last(), Some(GameEvent::Decks)));

    let key = library.new_deck(&folder, "Burn").unwrap();
    let empty = "deck can't be played. It has no cards in its main deck.";
    assert_eq!(why(cx), [format!("Seat 1's {empty}"), format!("Seat 2's {empty}")]);
    assert!(!starts(window, cx));
    let path = library.root().join("collections").join(&folder).join("decks/Burn.toml");
    let deck = |main: &str| format!("name = 'Burn'\nmain = [{main}]\n");
    fs::write(&path, deck("'20 ALP:bolt', '3 ALP:shock'")).unwrap();
    assert_eq!(key, deck_key(&folder, "Burn"));
    assert_eq!(why(cx)[0], "Seat 1's deck can't be played. Its sets don't have these cards any more: shock.");
    fs::write(&path, deck("'20 ALP:bolt'")).unwrap();
    assert!(why(cx).is_empty());
    assert!(starts(window, cx));
    // Its set goes: said before Start, not after.
    fs::rename(&set, dir.path().join("Elsewhere")).unwrap();
    let gone = why(cx);
    assert!(gone[0].contains("The folder of") && gone[0].contains("until you have the set"), "{gone:?}");
    assert!(!starts(window, cx));
    fs::rename(dir.path().join("Elsewhere"), &set).unwrap();
    assert!(why(cx).is_empty());
    click(cx, "start");
    assert!(window.update(cx, |v, _, _| v.game.is_some()).unwrap());
}
