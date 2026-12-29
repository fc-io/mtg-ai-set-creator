//! A deck's section that fills Constructed's window: what is away and what
//! stays, in a split too, the notices, the key and the menu, and every way
//! the window goes back by itself.
use card::decks::{DeckFile, Part};
use card::play::Library;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Entity, Focusable as _, SharedString, TestAppContext, VisualTestContext, px};

use super::super::pane_group::SplitDirection;
use super::super::{ToggleCardView, Workspace};
use super::tests::{draw, library, preview, settle, window};
use super::{DrawSeven, SuggestLands};
use crate::card_tab::CardView;
use crate::commands::COMMANDS;
use crate::deck_sections::Sections as _;
use crate::deck_sections::expand::ExpandDeckArea;

const BURN: &str = "ALP/Burn";
const BEARS: &str = "ALP/Bears";

fn decks() -> (tempfile::TempDir, Library) {
    let (dir, library) = library();
    library.new_collection(&["ALP".into()], None).unwrap();
    let burn =
        DeckFile { main: vec!["4 ALP:bolt".into()], sideboard: vec!["1 ALP:bear".into()], ..DeckFile::named("Burn") };
    library.new_deck_from_in("ALP", "", "Burn", &burn).unwrap();
    library.new_deck_from_in("ALP", "", "Bears", &DeckFile::default()).unwrap();
    (dir, library)
}

fn open(view: &Entity<Workspace>, key: &'static str, cx: &mut VisualTestContext) {
    view.update_in(cx, |this, window, cx| this.open_deck(key, window, cx));
    settle(cx);
}

fn press(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    settle(cx);
}

/// Which section fills the window, by the deck and by what is drawn.
fn filling(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> Option<Part> {
    draw(cx);
    let part = view.update(cx, |this, cx| this.expanded_deck(cx).and_then(|deck| deck.read(cx).eyes.expanded()));
    let page = ["status-bar", "tab-bar"].map(|bar| cx.debug_bounds(bar).is_some());
    assert_eq!(page, [part.is_none(); 2], "{part:?}");
    assert_eq!(cx.debug_bounds("deck-expanded").is_some(), part.is_some());
    assert!(cx.debug_bounds("title-bar").is_some());
    part
}

fn click(cx: &mut VisualTestContext, id: &'static str) {
    cx.update(|window, cx| window.click(SharedString::from(id), cx));
    settle(cx);
}

#[gpui_kit::test]
fn highlighted_area_gets_the_zoom_and_fill_keys(cx: &mut TestAppContext) {
    let (_dir, library) = decks();
    let (view, cx) = window(cx, &library);
    cx.simulate_resize(gpui_kit::size(px(1500.), px(3000.)));
    open(&view, BURN, cx);
    let deck = view.read_with(cx, |this, cx| this.previewed_deck(cx).unwrap());
    let zoom = |part, cx: &mut VisualTestContext| deck.read_with(cx, |v, _| v.eyes().of(part).zoom);
    let active = |cx: &mut VisualTestContext| {
        draw(cx);
        ["active-deck-area-main", "active-deck-area-side", "active-deck-area-interest"]
            .map(|id| cx.debug_bounds(id).is_some())
    };
    assert_eq!(active(cx), [true, false, false]);
    press(cx, "secondary-1");
    assert_eq!(zoom(Part::Main, cx), 0.9);
    click(cx, "side-title");
    assert_eq!(active(cx), [false, true, false]);
    press(cx, "secondary-2");
    assert_eq!(zoom(Part::Sideboard, cx), 1.1);
    assert_eq!(zoom(Part::Main, cx), 0.9);
    click(cx, "interest-title");
    assert_eq!(active(cx), [false, false, true]);
    press(cx, "secondary-1");
    assert_eq!(zoom(Part::Interest, cx), 0.9);
    press(cx, "secondary-shift-enter");
    assert_eq!(filling(&view, cx), Some(Part::Interest));
    let fit = zoom(Part::Interest, cx);
    press(cx, "secondary-2");
    assert!(zoom(Part::Interest, cx) > fit);
    press(cx, "secondary-shift-enter");
    assert_eq!(filling(&view, cx), None);
    assert_eq!(active(cx), [false, false, true]);
    assert_eq!(zoom(Part::Interest, cx), 0.9);
    assert_eq!(zoom(Part::Sideboard, cx), 1.1);
    assert_eq!(zoom(Part::Main, cx), 0.9);
}

#[gpui_kit::test]
fn it_is_over_all_but_the_title_bar_and_in_a_split_over_both_panes(cx: &mut TestAppContext) {
    let (_dir, library) = decks();
    let (view, cx) = window(cx, &library);
    open(&view, BURN, cx);
    view.update_in(cx, |this, window, cx| {
        (this.left_open, this.right_open) = (true, true);
        this.split(SplitDirection::Right, window, cx);
        this.open_deck(BEARS, window, cx);
        // Burn, in the left pane.
        let left = this.panes[0].id;
        this.activate_in(left, 0, window, cx);
    });
    settle(cx);
    assert_eq!(filling(&view, cx), None);
    assert!(cx.debug_bounds("agent-panel").is_some());
    let left = |id: &'static str, cx: &mut VisualTestContext| {
        cx.update(|window, _| window.within(("pane", 0usize)).find(SharedString::from(id)).bounds())
    };
    let main = left("main-frame", cx);
    assert!(main.size.width < px(700.), "{main:?}");
    let button = cx.update(|window, _| {
        let button = SharedString::from("main-expand");
        window.within(("pane", 0usize)).find((button, 0usize)).bounds().center()
    });
    cx.simulate_click(button, Default::default());
    settle(cx);
    let deck = view.read_with(cx, |this, cx| this.previewed_deck(cx)).unwrap();
    assert_eq!(filling(&view, cx), Some(Part::Main));
    assert!(cx.debug_bounds("agent-panel").is_none());
    let title = cx.debug_bounds("title-bar").unwrap();
    let whole = cx.debug_bounds("deck-expanded").unwrap();
    assert_eq!((whole.left(), whole.top(), whole.right()), (px(0.), title.bottom(), px(1600.)));
    assert_eq!(whole.bottom(), px(1000.));
    let area = cx.update(|window, _| window.find("main-area").bounds());
    assert!(area.size.width > px(1550.) && area.size.height > px(880.), "{area:?}");
    press(cx, "escape");
    assert_eq!(filling(&view, cx), None);
    view.read_with(cx, |this, _| assert!(this.panes.len() == 2 && this.left_open && this.right_open));
    assert_eq!(left("main-frame", cx), main);
    // Escape, with what had the keys away.
    view.update_in(cx, |this, window, cx| this.agent.update(cx, |agent, cx| agent.focus(window, cx)));
    deck.update(cx, |deck, cx| {
        deck.eyes.expand(Part::Sideboard);
        cx.notify();
    });
    assert_eq!(filling(&view, cx), Some(Part::Sideboard));
    press(cx, "escape");
    assert_eq!(filling(&view, cx), None);
}

#[gpui_kit::test]
fn the_key_and_the_view_menu_take_the_section_last_clicked_in(cx: &mut TestAppContext) {
    let (_dir, library) = decks();
    let (view, cx) = window(cx, &library);
    let command = COMMANDS.iter().find(|command| command.name == "View: Expand Deck Area").unwrap();
    let applies = |view: &Entity<Workspace>, cx: &mut VisualTestContext| {
        view.read_with(cx, |this, cx| command.applies(&this.menu_state(cx)))
    };
    assert!(!applies(&view, cx), "no deck is open");
    open(&view, BURN, cx);
    assert!(applies(&view, cx));
    // Main before any was clicked in, wherever the keys are.
    view.update_in(cx, |this, window, cx| this.tree_focus.focus(window, cx));
    press(cx, "shift-escape");
    assert_eq!(filling(&view, cx), Some(Part::Main));
    press(cx, "shift-escape");
    assert_eq!(filling(&view, cx), None);
    // A press on its top row is one in the section.
    click(cx, "side-title");
    press(cx, "shift-escape");
    assert_eq!(filling(&view, cx), Some(Part::Sideboard));
    press(cx, "escape");
    cx.dispatch_action(ExpandDeckArea);
    assert_eq!(filling(&view, cx), Some(Part::Sideboard));
    cx.dispatch_action(ExpandDeckArea);
    assert_eq!(filling(&view, cx), None);
    // Not in the TOML.
    cx.dispatch_action(ToggleCardView);
    settle(cx);
    assert!(!applies(&view, cx));
    press(cx, "shift-escape");
    assert_eq!(filling(&view, cx), None);
}

#[gpui_kit::test]
fn whatever_shows_something_else_goes_back(cx: &mut TestAppContext) {
    let (_dir, library) = decks();
    let (view, cx) = window(cx, &library);
    open(&view, BEARS, cx);
    open(&view, BURN, cx);
    let fill = |cx: &mut VisualTestContext| {
        open(&view, BURN, cx);
        press(cx, "shift-escape");
        assert_eq!(filling(&view, cx), Some(Part::Main));
    };
    // Another deck, a page, another tab, by whatever: and Burn's own page
    // when it shows again.
    fill(cx);
    open(&view, BEARS, cx);
    assert_eq!(filling(&view, cx), None);
    open(&view, BURN, cx);
    assert_eq!(filling(&view, cx), None);
    fill(cx);
    view.update_in(cx, |this, window, cx| this.open_format_cards("ALP", window, cx));
    settle(cx);
    assert_eq!(filling(&view, cx), None);
    for keys in ["ctrl-tab", "secondary-b", "secondary-r", "secondary-shift-a", "secondary-e", "secondary-\\"] {
        fill(cx);
        press(cx, keys);
        assert_eq!(filling(&view, cx), None, "{keys}");
        view.update_in(cx, |this, window, cx| {
            if let Some(tab) = this.active_card_tab().cloned() {
                tab.update(cx, |tab, cx| tab.set_view(CardView::Preview, window, cx));
            }
        });
    }
    // The search takes what is typed, in sight.
    fill(cx);
    view.update_in(cx, |this, _, _| this.left_open = true);
    cx.dispatch_action(super::super::FocusSearch);
    settle(cx);
    assert_eq!(filling(&view, cx), None);
    assert!(view.update_in(cx, |this, window, cx| this.filter.focus_handle(cx).is_focused(window)));
    // A sample hand shows in the page.
    fill(cx);
    press(cx, "h");
    assert_eq!(filling(&view, cx), None);
    assert_eq!(preview(&view, BURN, cx).read_with(cx, |deck, _| deck.hand.len()), 4);
    fill(cx);
    cx.dispatch_action(DrawSeven);
    settle(cx);
    assert_eq!(filling(&view, cx), None);
    // What acts on the deck alone doesn't.
    fill(cx);
    cx.dispatch_action(SuggestLands);
    settle(cx);
    assert_eq!(filling(&view, cx), Some(Part::Main));
    // To the archive; and the last tab closed.
    view.update_in(cx, |this, window, cx| this.delete_deck(BURN, window, cx)).unwrap();
    settle(cx);
    assert_eq!(filling(&view, cx), None);
    open(&view, BEARS, cx);
    press(cx, "shift-escape");
    assert_eq!(filling(&view, cx), Some(Part::Main));
    for _ in 0..12 {
        press(cx, "secondary-w");
    }
    assert!(cx.debug_bounds("deck-expanded").is_none() && cx.debug_bounds("status-bar").is_some());
}

#[gpui_kit::test]
fn the_agent_changes_the_deck_in_sight_and_notices_and_dialogs_show(cx: &mut TestAppContext) {
    let (_dir, library) = decks();
    let (view, cx) = window(cx, &library);
    open(&view, BURN, cx);
    press(cx, "shift-escape");
    let bolts = |cx: &mut VisualTestContext| {
        let deck = preview(&view, BURN, cx);
        deck.read_with(cx, |deck, _| deck.open.as_ref().unwrap().deck.count_of(Part::Main, "ALP:bolt"))
    };
    assert_eq!(bolts(cx), 4);
    let context = view.read_with(cx, |this, cx| this.agent_context_without_cards(cx));
    let actions = "```actions\n[{\"type\": \"add_cards\", \"cards\": [\"1 ALP:bear\"]}]\n```";
    let reply = crate::agent::actions::parse_reply(&context, actions);
    let mark = card::attribution::AgentMark::new("codex", "m", "Ann");
    view.update_in(cx, |this, window, cx| this.apply_agent_batch(reply.actions, true, &mark, window, cx)).unwrap();
    settle(cx);
    assert_eq!(filling(&view, cx), Some(Part::Main));
    assert!(cx.update(|window, _| window.try_find(SharedString::from("deck-tile-main-ALP:bear")).is_some()));
    // What the status bar would say.
    assert!(cx.debug_bounds("expanded-said").is_none() || view.read_with(cx, |this, _| this.notice.is_some()));
    view.update(cx, |this, cx| {
        this.notice = Some("Something happened".into());
        cx.notify();
    });
    settle(cx);
    let said = cx.debug_bounds("expanded-said").unwrap();
    let area = cx.update(|window, _| window.find("main-area").bounds());
    assert!(said.bottom() <= area.top() && said.right() <= px(1600.));
    // A long one is whole: on more lines, the section lower.
    view.update(cx, |this, cx| {
        this.notice = Some("The file could not be written because the disk is full. ".repeat(12).into());
        cx.notify();
    });
    settle(cx);
    let long = cx.debug_bounds("expanded-said").unwrap();
    let lower = cx.update(|window, _| window.find("main-area").bounds());
    assert!(long.size.height > said.size.height * 1.9 && long.right() <= px(1600.), "{long:?} after {said:?}");
    assert!(lower.top() >= long.bottom() && lower.bottom() == area.bottom(), "{lower:?} after {area:?}");
    // The palette lies on top, takes the keys, and Escape is its own.
    press(cx, "secondary-shift-p");
    assert!(view.read_with(cx, |this, _| this.palette.is_some()));
    press(cx, "escape");
    assert!(view.read_with(cx, |this, _| this.palette.is_none()));
    assert_eq!(filling(&view, cx), Some(Part::Main));
    press(cx, "escape");
    assert_eq!(filling(&view, cx), None);
}

#[gpui_kit::test]
fn quick_adds_key_and_the_expanding_one_from_its_field(cx: &mut TestAppContext) {
    let (_dir, library) = decks();
    let (view, cx) = window(cx, &library);
    let command = COMMANDS.iter().find(|command| command.name == "Deck: Quick Add").unwrap();
    let applies = |view: &Entity<Workspace>, cx: &mut VisualTestContext| {
        view.read_with(cx, |this, cx| command.applies(&this.menu_state(cx)))
    };
    let count = |view: &Entity<Workspace>, cx: &mut VisualTestContext| {
        let deck = view.read_with(cx, |this, cx| this.previewed_deck(cx)).unwrap();
        deck.read_with(cx, |deck, _| Part::ALL.map(|part| deck.open.as_ref().unwrap().deck.count_of(part, "ALP:bear")))
    };
    assert!(!applies(&view, cx));
    open(&view, BURN, cx);
    assert!(applies(&view, cx));
    // From wherever the keys are, into the main deck's.
    view.update_in(cx, |this, window, cx| this.tree_focus.focus(window, cx));
    press(cx, "secondary-f");
    cx.simulate_input("bolt");
    // Again, in it: the text is selected.
    press(cx, "secondary-f");
    cx.simulate_input("bear");
    press(cx, "enter");
    assert_eq!(count(&view, cx), [1, 1, 0]);
    // It fills the window and goes back, still typed in.
    press(cx, "shift-escape");
    assert_eq!(filling(&view, cx), Some(Part::Main));
    press(cx, "enter");
    press(cx, "shift-enter");
    assert_eq!(count(&view, cx), [2, 2, 0]);
    press(cx, "shift-escape");
    assert_eq!(filling(&view, cx), None);
    press(cx, "enter");
    assert_eq!(count(&view, cx), [3, 2, 0]);
    // Escape: the text, the field, what was added selected, the page.
    press(cx, "shift-escape");
    for _ in 0..3 {
        press(cx, "escape");
        assert_eq!(filling(&view, cx), Some(Part::Main));
    }
    press(cx, "escape");
    assert_eq!(filling(&view, cx), None);
    // The section last clicked in.
    click(cx, "side-title");
    press(cx, "secondary-f");
    cx.simulate_input("bear");
    press(cx, "enter");
    assert_eq!(count(&view, cx), [3, 3, 0]);
    // Tab goes on from it, and back.
    let typed_in = |view: &Entity<Workspace>, cx: &mut VisualTestContext| {
        let deck = view.read_with(cx, |this, cx| this.previewed_deck(cx)).unwrap();
        cx.update(|window, cx| deck.read(cx).types_in(Part::Sideboard, window, cx))
    };
    assert!(typed_in(&view, cx));
    press(cx, "tab");
    assert!(!typed_in(&view, cx));
    press(cx, "shift-tab");
    assert!(typed_in(&view, cx));
    // In the TOML it is the editor's own.
    cx.dispatch_action(ToggleCardView);
    settle(cx);
    assert!(!applies(&view, cx));
    press(cx, "secondary-f");
    assert_eq!(filling(&view, cx), None);
}
