//! A constructed deck flagged and reviewed as a card is
//! (`workspace/reviews_tests.rs` has the cards'): the same dialog, Review
//! view, marks and search, its thread in its collection's folder, following
//! the deck, committed with the library, and told to the agent.
use std::fs;
use std::path::PathBuf;

use card::play::{How, Library, deck_rel};
use card::reviews::{self, Author, Kind};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Entity, Modifiers, ScrollDelta, ScrollWheelEvent, TestAppContext, VisualTestContext, point, px, size};

use super::super::Workspace;
use super::super::reviews_tests::{assert_flag_count_fits, press};
use super::tests::{draw, library, preview, settle, window};
use super::{ConstructedEvent, FlagForReview, ShowFlaggedCards};
use crate::card_tab::review_view::ReviewAction;
use crate::card_tab::{CardTab, CardView};

const BURN: &str = "Red/Burn";
const AT: i64 = 1_796_558_400;

fn anna() -> Author {
    Author { login: Some("anna".into()), name: Some("Anna".into()) }
}

/// The collections Red (with Burn: 4 Bolt, 56 Mountain) and Blue.
fn with_burn() -> (tempfile::TempDir, Library) {
    let (dir, library) = library();
    library.new_collection(&["ALP".into()], Some("Red")).unwrap();
    library.new_collection(&["BET".into()], Some("Blue")).unwrap();
    let mut deck = card::decks::DeckFile::named("Burn");
    deck.main = vec!["4 ALP:bolt".into()];
    deck.basics.mountain = 56;
    library.new_deck_from("Red", "Burn", &deck).unwrap();
    (dir, library)
}

fn path(library: &Library, key: &str) -> PathBuf {
    library.root().join(deck_rel(key))
}

fn text(library: &Library, key: &str) -> String {
    fs::read_to_string(path(library, key)).unwrap()
}

fn says(library: &Library, key: &str) -> Vec<String> {
    library.deck_thread(key).into_iter().map(|comment| comment.text).collect()
}

fn write(library: &Library, key: &str, text: &str, time: i64) -> PathBuf {
    reviews::write(library.root(), &path(library, key), &anna(), text, time, Kind::Comment).unwrap()
}

fn open(view: &Entity<Workspace>, key: &str, cx: &mut VisualTestContext) -> Entity<CardTab> {
    view.update_in(cx, |this, window, cx| this.open_deck(key, window, cx));
    settle(cx);
    active(view, cx)
}

fn active(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> Entity<CardTab> {
    view.read_with(cx, |this, _| this.active_card_tab().cloned().expect("a deck's tab"))
}

/// The newest step of the collection Red's own history.
fn last_step(library: &Library) -> String {
    let history = library.collection_history("Red").unwrap();
    let log = history.lock().unwrap().log(0, 1).unwrap();
    log.into_iter().next().unwrap().entry.message
}

fn found(view: &Entity<Workspace>, cx: &mut VisualTestContext) -> Vec<String> {
    view.read_with(cx, |this, cx| {
        let (rows, _) = this.visible_entries(this.filter_query(cx).as_ref());
        rows.iter().filter_map(|row| this.deck_key_of(&row.path)).collect()
    })
}

fn search(view: &Entity<Workspace>, words: &str, cx: &mut VisualTestContext) -> Vec<String> {
    view.update_in(cx, |this, window, cx| {
        this.filter.update(cx, |input, cx| input.set_value(words.to_owned(), window, cx));
        this.search_changed(cx);
    });
    draw(cx);
    found(view, cx)
}

/// ⌘⇧L, a note, the marks, a reply, Resolve and Reopen, each a step of the
/// library's history, the deck's cards untouched.
#[gpui_kit::test]
fn a_deck_is_flagged_discussed_resolved_and_reopened_as_a_card_is(cx: &mut TestAppContext) {
    let (_dir, library) = with_burn();
    let before = library.deck(BURN).unwrap();
    let (view, cx) = window(cx, &library);
    let tab = open(&view, BURN, cx);
    assert!(cx.debug_bounds("deck-flag Red/Burn").is_none());
    cx.simulate_keystrokes(if cfg!(target_os = "macos") { "cmd-shift-l" } else { "ctrl-shift-l" });
    draw(cx);
    assert!(view.read_with(cx, |this, _| this.palette.is_some()), "the cards' prompt");
    cx.simulate_input("Too few lands?");
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert!(text(&library, BURN).contains("\nflag = true\n"));
    assert_eq!(says(&library, BURN), ["Too few lands?"]);
    let me = cx.update(|_, cx| crate::workspace::reviews::author(library.root(), cx));
    let first = library.deck_thread(BURN).remove(0);
    assert_eq!((&first.login, &first.name), (&me.login, &me.name));
    assert!(first.file.starts_with("collections/Red/reviews/Burn/"), "{}", first.file);
    assert_eq!(last_step(&library), "Flag deck Burn for review");
    assert!(library.pending().unwrap().is_empty());
    // Marked: on the tab, its row, the menus; its TOML and preview follow.
    draw(cx);
    assert!(cx.debug_bounds("deck-flag Red/Burn").is_some());
    view.read_with(cx, |this, cx| {
        assert!(tab.read(cx).is_flagged(cx) && this.menu_state(cx).card.flagged);
        assert!(tab.read(cx).shown_text(cx).contains("flag = true"));
        assert!(this.search.flag(&path(&library, BURN)).unwrap().ends_with(": Too few lands?"));
    });
    assert_flag_count_fits(cx);
    // The Review view, where a card's is, counting its comments.
    assert_eq!(tab.read_with(cx, |tab, _| tab.comments().len()), 1);
    press("view-review", cx);
    draw(cx);
    assert_eq!(tab.read_with(cx, |tab, _| tab.view()), CardView::Review);
    // Another's comment beside one's own, and a reply typed and sent.
    let file = write(&library, BURN, "56 seem plenty.", AT + 9_000_000);
    view.update_in(cx, |this, window, cx| this.library_changed(&[file.clone()].into(), window, cx));
    settle(cx);
    assert_eq!(tab.read_with(cx, |tab, _| tab.comments().len()), 2, "it shows as it arrives");
    assert!(file.exists());
    tab.update_in(cx, |tab, window, cx| tab.show_review(window, cx));
    draw(cx);
    cx.simulate_input("Fewer then");
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert!(says(&library, BURN).contains(&"Fewer then".to_owned()));
    assert_eq!(last_step(&library), "Comment on deck Burn");
    // Flag for Review… again: to the reply box, no prompt.
    press("view-preview", cx);
    draw(cx);
    cx.update(|window, cx| window.dispatch_action(Box::new(FlagForReview), cx));
    settle(cx);
    assert!(view.read_with(cx, |this, _| this.palette.is_none()));
    assert_eq!(tab.read_with(cx, |tab, _| tab.view()), CardView::Review);
    // Resolve, then Reopen, by their buttons.
    press("review-resolve", cx);
    settle(cx);
    assert!(!text(&library, BURN).contains("flag"));
    assert!(library.deck_thread(BURN).iter().any(|c| c.resolves && c.text.ends_with("resolved")));
    assert_eq!(last_step(&library), "Resolve deck Burn");
    assert!(cx.debug_bounds("deck-flag Red/Burn").is_none());
    press("review-reopen", cx);
    settle(cx);
    assert!(text(&library, BURN).contains("\nflag = true\n"));
    assert_eq!(last_step(&library), "Reopen deck Burn");
    assert!(library.pending().unwrap().is_empty());
    // The deck itself is as it was.
    let mut now = library.deck(BURN).unwrap();
    assert_eq!(now.flag.take().as_deref(), Some(""));
    assert_eq!(now.to_toml(), before.to_toml());
}

/// A comment sent on a deck nobody flagged flags it; edits waiting in the
/// preview are saved, not lost.
#[gpui_kit::test]
fn the_first_comment_flags_the_deck_and_keeps_its_unsaved_edits(cx: &mut TestAppContext) {
    let (_dir, library) = with_burn();
    let (view, cx) = window(cx, &library);
    open(&view, BURN, cx);
    let deck = preview(&view, BURN, cx);
    deck.update(cx, |deck, cx| deck.add_card("ALP:bear", card::decks::Part::Main, cx).unwrap());
    let file = path(&library, BURN);
    view.update_in(cx, |this, window, cx| {
        this.review_action(file.clone(), &ReviewAction::Send("Bears?".into()), window, cx)
    });
    settle(cx);
    let saved = library.deck(BURN).unwrap();
    assert!(saved.is_flagged());
    assert_eq!(saved.count_of(card::decks::Part::Main, "ALP:bear"), 1);
    assert_eq!(library.all_deck_keys().len(), 1, "no copy of it was made");
    // It goes on being edited, flagged, and plays.
    deck.update(cx, |deck, cx| deck.add_card("ALP:bear", card::decks::Part::Main, cx).unwrap());
    let played = std::rc::Rc::new(std::cell::RefCell::new(None));
    let _listen = cx.update(|_, cx| {
        let played = played.clone();
        cx.subscribe(&view, move |_, event, _| {
            if let ConstructedEvent::Play(key, _) = event {
                *played.borrow_mut() = Some(key.clone());
            }
        })
    });
    view.update(cx, |this, cx| this.play_deck(BURN, cx));
    settle(cx);
    assert_eq!(played.borrow().as_deref(), Some(BURN));
    let saved = library.deck(BURN).unwrap();
    assert!(saved.is_flagged());
    assert_eq!((saved.main_count(), saved.count_of(card::decks::Part::Main, "ALP:bear")), (62, 2));
    // Text in its TOML that doesn't read: nothing is written over it.
    let tab = active(&view, cx);
    tab.update_in(cx, |tab, window, cx| tab.set_text("name = ", window, cx));
    view.update_in(cx, |this, window, cx| this.set_flags(std::slice::from_ref(&file), None, window, cx));
    settle(cx);
    assert!(library.deck(BURN).unwrap().is_flagged());
    assert_eq!(tab.read_with(cx, |tab, cx| tab.shown_text(cx)), "name = ");
    let notice = view.read_with(cx, |this, _| this.notice.clone().unwrap_or_default());
    assert!(notice.contains("doesn't read"), "{notice}");
}

/// The tree finds flagged decks by `flag:` and their comments' words, open
/// or not, and View ▸ Show Flagged Decks searches so.
#[gpui_kit::test]
fn flagged_decks_are_found_in_the_tree(cx: &mut TestAppContext) {
    let (_dir, library) = with_burn();
    library.new_deck("Blue", "Birds").unwrap();
    library.new_deck("Blue", "Fish").unwrap();
    let (view, cx) = window(cx, &library);
    assert!(search(&view, "flag:", cx).is_empty());
    search(&view, "", cx);
    // Closed decks, by their rows' menu.
    for (key, note) in [("Blue/Birds", "Which finisher?"), (BURN, "")] {
        let file = path(&library, key);
        view.update_in(cx, |this, window, cx| this.set_flags(&[file], Some(note), window, cx));
        settle(cx);
        assert!(library.deck(key).unwrap().is_flagged());
    }
    assert_eq!(last_step(&library), "Flag deck Burn for review");
    assert_eq!(search(&view, "flag:finisher", cx), ["Blue/Birds"]);
    assert_eq!(search(&view, "finisher", cx), ["Blue/Birds"]);
    search(&view, "", cx);
    cx.update(|window, cx| window.dispatch_action(Box::new(ShowFlaggedCards), cx));
    settle(cx);
    assert_eq!(found(&view, cx), ["Blue/Birds", BURN]);
    view.update_in(cx, |this, window, cx| this.set_flags(&[path(&library, BURN)], None, window, cx));
    settle(cx);
    assert_eq!(found(&view, cx), ["Blue/Birds"]);
    assert_eq!(last_step(&library), "Clear the flag of deck Burn");
}

/// Renamed, moved, copied, archived and restored: the thread is where a
/// card's would be, in the open tab too.
#[gpui_kit::test]
fn a_decks_thread_follows_it(cx: &mut TestAppContext) {
    let (_dir, library) = with_burn();
    write(&library, BURN, "Ours", AT);
    let (view, cx) = window(cx, &library);
    let tab = open(&view, BURN, cx);
    let shown = |tab: &Entity<CardTab>, cx: &mut VisualTestContext| tab.read_with(cx, |tab, _| tab.comments().len());
    assert_eq!(shown(&tab, cx), 1);
    view.update(cx, |this, cx| this.rename_deck(BURN, "Fire", cx).unwrap());
    settle(cx);
    assert_eq!((says(&library, "Red/Fire"), shown(&tab, cx)), (vec!["Ours".into()], 1));
    view.update_in(cx, |this, window, cx| this.transfer("Red/Fire", false, "Blue/", How::Move, window, cx));
    settle(cx);
    assert_eq!((says(&library, "Blue/Fire"), shown(&tab, cx)), (vec!["Ours".into()], 1));
    view.update_in(cx, |this, window, cx| this.rename_collection("Blue", "Cold", window, cx).unwrap());
    settle(cx);
    assert_eq!((says(&library, "Cold/Fire"), shown(&tab, cx)), (vec!["Ours".into()], 1));
    let copy = view.update_in(cx, |this, window, cx| this.duplicate_deck("Cold/Fire", "Ice", window, cx).unwrap());
    settle(cx);
    let copied = active(&view, cx);
    assert_eq!((says(&library, &copy).len(), shown(&copied, cx)), (0, 0));
    view.update_in(cx, |this, window, cx| this.delete_deck("Cold/Fire", window, cx).unwrap());
    settle(cx);
    let notice = view.read_with(cx, |this, _| this.notice.clone().unwrap_or_default());
    assert!(notice.contains("with its 1 review comment"), "{notice}");
    assert!(says(&library, "Cold/Fire").is_empty());
    let id = library.deleted_decks()[0].id.clone();
    view.update_in(cx, |this, window, cx| this.restore_deck(&id, true, window, cx).unwrap());
    settle(cx);
    let back = active(&view, cx);
    assert_eq!((says(&library, "Cold/Fire"), shown(&back, cx)), (vec!["Ours".into()], 1));
    assert!(library.pending().unwrap().is_empty(), "{:?}", library.pending());
}

/// The agent is told of the open deck's flag and comments, clears the flag
/// with its fix, flags with a note, and is asked for every flagged deck.
#[gpui_kit::test]
fn the_agent_sees_a_decks_flag_and_comments_and_settles_them(cx: &mut TestAppContext) {
    let (_dir, library) = with_burn();
    write(&library, BURN, "One bolt too many", AT);
    let (view, cx) = window(cx, &library);
    open(&view, BURN, cx);
    let told = |view: &Entity<Workspace>, cx: &mut VisualTestContext| {
        let context = view.read_with(cx, |this, cx| this.constructed_context(cx));
        crate::agent::prompt::user_prompt(&context, &[], "Address the feedback")
    };
    let prompt = told(&view, cx);
    assert!(!prompt.contains("One bolt too many") && !prompt.contains("FLAGGED"), "a resolved thread isn't told");
    let file = path(&library, BURN);
    view.update_in(cx, |this, window, cx| this.set_flags(std::slice::from_ref(&file), Some(""), window, cx));
    settle(cx);
    let prompt = told(&view, cx);
    assert!(prompt.contains("## FLAGGED for review") && prompt.contains("@anna: One bolt too many"), "{prompt}");
    assert!(prompt.contains("Burn (60, FLAGGED)"), "{prompt}");

    let request = crate::agent::play::flagged::request(&library, &crate::agent::play::flagged::decks(&library));
    assert!(request.contains("- collections/Red/decks/Burn.toml (Burn): @anna: One bolt too many"), "{request}");
    assert!(request.contains("4 ALP:bolt"), "its list goes with it");
    let ask = |message: &str, cx: &mut VisualTestContext| {
        view.update_in(cx, |this, window, cx| this.agent.update(cx, |agent, cx| agent.ask(message, window, cx)));
        settle(cx);
    };
    ask("remove 1 Bolt; add 1 Mountain; clear the flag", cx);
    let deck = library.deck(BURN).unwrap();
    assert!(!deck.is_flagged());
    assert_eq!(deck.main_count(), 60);
    assert_eq!(says(&library, BURN), ["One bolt too many"], "as for a card, it leaves no comment");
    let next = crate::agent::play::flagged::follow_up(&request, library.root()).unwrap();
    assert!(next.contains("nothing is left"), "{next}");
    // Its own flag, with a note: a comment by the agent, in the open tab.
    ask("flag it: Enough burn left?", cx);
    assert!(library.deck(BURN).unwrap().is_flagged());
    let last = library.deck_thread(BURN).pop().unwrap();
    assert_eq!((last.author().as_str(), last.text.as_str()), ("Agent", "Enough burn left?"));
    assert_eq!(active(&view, cx).read_with(cx, |tab, _| tab.comments().len()), 2);
    assert!(library.pending().unwrap().is_empty(), "{:?}", library.pending());
    // Review Flagged Decks, sent to its panel.
    cx.update(|window, cx| window.dispatch_action(Box::new(super::ReviewFlaggedCards), cx));
    settle(cx);
    let chat = view.read_with(cx, |this, cx| this.agent.read(cx).chat_text());
    assert!(chat.contains("Review the flagged deck, Burn"), "{chat}");
}

/// Two decks called Burn in two folders: each tab its own thread, also
/// when a new one takes the name the other's thread went by.
#[gpui_kit::test]
fn decks_of_one_name_in_two_folders_show_their_own_threads(cx: &mut TestAppContext) {
    let (_dir, library) = with_burn();
    let deck = library.deck(BURN).unwrap();
    let (fast, _) = library.new_deck_from_in("Red", "Fast", "Rush", &deck).unwrap();
    write(&library, &fast, "The fast one's", AT);
    let (view, cx) = window(cx, &library);
    let tab = open(&view, &fast, cx);
    assert_eq!(tab.read_with(cx, |tab, _| tab.comments().len()), 1);
    let new = view.update_in(cx, |this, window, cx| this.new_deck("Red", "Rush", window, cx).unwrap());
    settle(cx);
    let other = active(&view, cx);
    let file = path(&library, &new);
    view.update_in(cx, |this, window, cx| {
        this.review_action(file, &ReviewAction::Send("The new one's".into()), window, cx)
    });
    settle(cx);
    let shown = |tab: &Entity<CardTab>, cx: &mut VisualTestContext| {
        tab.read_with(cx, |tab, _| tab.comments().iter().map(|c| c.text.clone()).collect::<Vec<_>>())
    };
    assert_eq!((shown(&tab, cx), shown(&other, cx)), (vec!["The fast one's".into()], vec!["The new one's".into()]));
    assert_eq!(search(&view, "flag:", cx), [new]);
    // The folder renamed in the tree: the open tab goes on with its own.
    let folder = library.folder_path("Red/Fast").unwrap();
    view.update_in(cx, |this, window, cx| this.rename_library_row(&folder, "Quick", window, cx).unwrap());
    settle(cx);
    assert_eq!(says(&library, "Red/Quick/Rush"), ["The fast one's"]);
    assert_eq!(shown(&tab, cx), ["The fast one's"]);
    assert!(library.pending().unwrap().is_empty(), "{:?}", library.pending());
}

/// A library whose folder is reached another way (a data folder moved with a
/// link; Windows' short names): its paths are the window's, so a deck is
/// known by its name, not by its file.
#[cfg(unix)]
#[gpui_kit::test]
fn a_library_reached_through_a_link_has_the_windows_paths(cx: &mut TestAppContext) {
    let (dir, library) = with_burn();
    let link = dir.path().join("another way");
    std::os::unix::fs::symlink(library.root(), &link).unwrap();
    let library = Library::open(&link).unwrap();
    let (view, cx) = window(cx, &library);
    view.read_with(cx, |this, cx| {
        assert_eq!(this.root(cx), library.root());
        assert_eq!(this.deck_key_of(&path(&library, BURN)).as_deref(), Some(BURN));
    });
    view.update_in(cx, |this, window, cx| this.set_flags(&[path(&library, BURN)], Some("Lands?"), window, cx));
    settle(cx);
    assert_eq!(last_step(&library), "Flag deck Burn for review");
}

/// The card last hovered is the first thing in a deck's sidebar, over the
/// flag, the checks, the commands and the facts; a double-faced one in a low
/// window still leaves them a scroll away.
#[gpui_kit::test]
fn the_card_hovered_tops_a_decks_sidebar(cx: &mut TestAppContext) {
    let (dir, library) = with_burn();
    let delver = "name='Delver'\nmana_cost='{U}'\ntype_line='Creature — Human'\nlayout='transform'\ncollector_number='3'\n\
                  [[faces]]\nname='Insect'\ntype_line='Creature — Insect'\n";
    fs::write(dir.path().join("Alpha/card/delver.toml"), delver).unwrap();
    let mut deck = library.deck(BURN).unwrap();
    deck.main.push("1 ALP:delver".into());
    library.save_deck(BURN, &deck).unwrap();
    library.flag_deck(BURN, true).unwrap();
    let (view, cx) = window(cx, &library);
    open(&view, BURN, cx);
    let bounds = |cx: &mut VisualTestContext, id: &'static str| {
        draw(cx);
        cx.update(|window, _| window.find(id).bounds())
    };
    let in_order = |cx: &mut VisualTestContext| {
        let side = bounds(cx, "deck-sidebar");
        let card = bounds(cx, "deck-side-card");
        assert_eq!(card.top(), side.top(), "at the very top");
        assert!(card.left() >= side.left() && card.right() <= side.right());
        let below = ["sidebar-flag", "Draw Seven", "archive-card"].map(|id| bounds(cx, id));
        let mut end = card.bottom();
        for next in below {
            assert!(next.top() >= end, "{next:?} under {end:?}");
            end = next.bottom();
        }
        (side, card)
    };
    // Nothing hovered yet: the note is there.
    let (_, empty) = in_order(cx);
    let hover = |cx: &mut VisualTestContext, tile: &'static str| {
        let at = bounds(cx, tile).origin + point(px(20.), px(3.));
        cx.simulate_mouse_move(at, None, Modifiers::default());
        draw(cx);
        draw(cx);
    };
    hover(cx, "deck-tile-main-ALP:bolt");
    let (_, bolt) = in_order(cx);
    assert!(bolt.size.height > empty.size.height + px(200.), "the card, large: {bolt:?}");
    let image_only = |cx: &mut VisualTestContext| {
        let card = bounds(cx, "deck-side-card");
        let images = cx.debug_bounds("deck-preview-images").expect("the card images");
        assert!(card.bottom() - images.bottom() <= px(5.), "only padding below the images: {card:?} {images:?}");
    };
    image_only(cx);
    hover(cx, "deck-tile-main-ALP:delver");
    let (_, delver) = in_order(cx);
    image_only(cx);
    assert!(delver.size.height > bolt.size.height, "both sides, one over the other: {delver:?}");
    // In a low window the end of the sidebar is under the edge until scrolled to.
    cx.simulate_resize(size(px(1200.), px(500.)));
    let (side, _) = in_order(cx);
    assert!(bounds(cx, "archive-card").top() > side.bottom());
    cx.simulate_event(ScrollWheelEvent {
        position: side.center(),
        delta: ScrollDelta::Pixels(point(px(0.), px(-5000.))),
        ..Default::default()
    });
    let last = bounds(cx, "archive-card");
    assert!(last.bottom() <= side.bottom() && last.top() > side.top(), "{last:?} in {side:?}");
}
