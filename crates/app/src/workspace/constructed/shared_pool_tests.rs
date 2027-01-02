//! A collection's views share one pool (`crate::shared_pool`): its Cards
//! overview, its Decks tab, its open decks (and what they make of it, made
//! once for all of them), Paste Deck List… and the agent take the same
//! cards, read once. A first read's parts leave the cards in view as they
//! are: the same images, in the same place.

use std::sync::Arc;
use std::time::{Duration, Instant};

use card::decks::DeckFile;
use card::fixtures::{BigLibrary, Spec, big_library};
use card::play::Pool;
use gpui_kit::{TestAppContext, VisualTestContext};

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

/// The key each card in view of the Cards overview is drawn with, and how
/// many keys were asked for.
fn image_keys(cx: &mut VisualTestContext) -> (u64, std::collections::BTreeMap<String, blake3::Hash>) {
    cx.update(|_, cx| crate::card_image::slot_keys("format-cards:", cx))
}

/// Where the Cards overview draws the card `key`, top first.
fn top_of(key: &str, cx: &mut VisualTestContext) -> gpui_kit::Pixels {
    let name: &'static str = Box::leak(format!("format-card {key}").into_boxed_str());
    cx.debug_bounds(name).unwrap_or_else(|| panic!("{key} isn't drawn")).origin.y
}

#[gpui_kit::test]
fn a_first_reads_parts_leave_the_cards_in_view_as_they_are(cx: &mut TestAppContext) {
    let big = big_library(&Spec { languages: 0, ..Spec::of(40, 3) });
    let folder = big.collection.folder.clone();
    let (view, cx) = window(cx, &big.library);
    cx.update(|_, cx| crate::card_image::keys_only(cx));
    view.update_in(cx, |this, window, cx| this.open_format_cards(&folder, window, cx));
    settle(cx);
    let shared = cx.update(|_, cx| shared_pool::existing(&big.library, &folder, cx)).unwrap();
    let sets = shared.read_with(cx, |shared, _| shared.sets().clone());
    let mut parts = Vec::new();
    let whole = Pool::default().reload_by_parts(&sets, &big.codes, Duration::ZERO, &mut |pool, read| {
        parts.push((Arc::new(pool), read));
    });
    assert_eq!(parts.len(), 2, "16 and 32 of the 40 sets");
    let (first, read) = parts[0].clone();
    shared.update(cx, |shared, cx| shared.show_part(first, read, cx));
    settle(cx);
    let started = Instant::now();
    let (asked, shown) = image_keys(cx);
    assert!(!shown.is_empty(), "cards in view");
    let top = shown.keys().next().unwrap().trim_start_matches("format-cards:").to_owned();
    let at = top_of(&top, cx);
    assert!(cx.debug_bounds("format-reading-16-of-40").is_some(), "how far the read is");
    let (second, read) = parts[1].clone();
    shared.update(cx, |shared, cx| shared.show_part(second, read, cx));
    settle(cx);
    assert_eq!(top_of(&top, cx), at, "the next part's cards come after");
    shared.update(cx, |shared, cx| shared.show_whole(Arc::new(whole), cx));
    settle(cx);
    assert_eq!(top_of(&top, cx), at, "the status row keeps its room once read");
    assert!(cx.debug_bounds("format-read-all").is_some(), "40 sets read");
    let (asked_after, after) = image_keys(cx);
    for (slot, key) in &shown {
        assert_eq!(after.get(slot), Some(key), "{slot}: drawn with the same key");
    }
    // A key is asked for again once it is older than the keys' freshness
    // (half a second), which a slow run may pass; none for the parts.
    if started.elapsed() < Duration::from_millis(400) {
        assert_eq!(asked_after, asked, "no card's key asked for again");
    }
}
