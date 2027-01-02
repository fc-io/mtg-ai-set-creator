//! A collection's views share one pool (`crate::shared_pool`): its Cards
//! overview, its Decks tab, its open decks (and what they make of it, made
//! once for all of them), Paste Deck List… and the agent take the same
//! cards, read once.

use std::sync::Arc;

use card::decks::DeckFile;
use card::fixtures::{BigLibrary, Spec, big_library};
use gpui_kit::TestAppContext;

use super::super::TabItem;
use super::tests::{overview, preview, settle, window};
use crate::shared_pool;

/// Two decks of the collection, of four cards of one of its sets each:
/// their keys.
fn two_decks(big: &BigLibrary) -> Vec<String> {
    let folder = &big.collection.folder;
    let keys = (0..2).map(|d| {
        let ids = card::card_ids::ids(&big.roots[d]);
        let lines: Vec<String> = ids.iter().take(4).map(|id| format!("'1 {}:{}'", big.codes[d], id.id)).collect();
        let deck = DeckFile::parse(&format!("name = 'Deck {d}'\nmain = [{}]", lines.join(", "))).unwrap();
        big.library.new_deck_from(folder, &format!("Deck {d}"), &deck).unwrap().0
    });
    keys.collect()
}

#[gpui_kit::test]
fn a_collections_views_share_one_pool_read_once(cx: &mut TestAppContext) {
    let big = big_library(&Spec { languages: 0, ..Spec::of(5, 12) });
    let keys = two_decks(&big);
    let folder = big.collection.folder.clone();
    let made = crate::deck_view::indexes::MAKES.with(std::cell::Cell::get);
    let (view, cx) = window(cx, &big.library);
    view.update_in(cx, |this, window, cx| {
        this.open_format_cards(&folder, window, cx);
        this.open_decks_overview(&folder, window, cx);
    });
    for key in &keys {
        view.update_in(cx, |this, window, cx| this.open_deck(key, window, cx));
        settle(cx);
    }
    settle(cx);
    let pools = cx.update(|_, cx| shared_pool::all(&big.library, cx));
    assert_eq!(pools.len(), 1, "one pool for the collection");
    let shared = pools[0].clone();
    let (pool, log) = shared.read_with(cx, |shared, _| (shared.complete().cloned().unwrap(), shared.log.clone()));
    // Each view opening looks for changed cards, reading none.
    let loads: Vec<&String> = log.iter().filter(|line| line.starts_with("read ") && line.len() > 5).collect();
    assert_eq!(loads.len(), 1, "read once for every view: {log:?}");
    assert_eq!(pool.set_count(), 5);
    let cards = overview(&view, &folder, cx);
    assert!(Arc::ptr_eq(&cards.read_with(cx, |cards, _| cards.pool()), &pool), "the Cards overview's");
    for key in &keys {
        let deck = preview(&view, key, cx);
        assert!(Arc::ptr_eq(&deck.read_with(cx, |deck, _| deck.pool.clone()), &pool), "{key}'s");
    }
    let made = crate::deck_view::indexes::MAKES.with(std::cell::Cell::get) - made;
    assert_eq!(made, 1, "the decks' catalog, names and lands made once for both");
    let decks = view.read_with(cx, |this, cx| {
        this.all_items().find_map(|item| match item {
            TabItem::Decks(decks) => Some(decks.read(cx).pool()),
            _ => None,
        })
    });
    assert!(decks.flatten().is_some_and(|decks| Arc::ptr_eq(&decks, &pool)), "the Decks tab's");
    // The agent takes it as it is: no read.
    let reads = crate::agent::play::pools::READS.with(std::cell::Cell::get);
    let mut context = view.read_with(cx, |this, cx| this.constructed_context(cx));
    let play = context.play.as_mut().unwrap();
    play.load();
    assert!(Arc::ptr_eq(&play.pool, &pool), "the agent's");
    assert_eq!(crate::agent::play::pools::READS.with(std::cell::Cell::get), reads);
    // Paste Deck List… reads no cards of its own.
    view.update_in(cx, |this, window, cx| this.ask_paste_deck(&folder, window, cx));
    settle(cx);
    let dialog = view.read_with(cx, |this, _| this.import_dialog()).expect("the dialog");
    assert!(dialog.read_with(cx, |dialog, _| dialog.known_pool()).is_some_and(|known| Arc::ptr_eq(&known, &pool)));
    let log = shared.read_with(cx, |shared, _| shared.log.clone());
    assert_eq!(log.iter().filter(|line| line.starts_with("read ") && line.len() > 5).count(), 1, "{log:?}");
    assert_eq!(shared.read_with(cx, |shared, _| shared.pollers), 1, "one poller for all");
}
