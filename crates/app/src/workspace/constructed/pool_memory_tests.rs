//! How much memory a Legacy-sized collection's cards take with its views
//! open: the Cards overview, the Decks tab, two open decks and a request of
//! the agent, on the shared synthetic fixture ([`card::fixtures::Spec::legacy`]:
//! 410 sets of 240 cards, ten `[lang.*]` tables a card). Ignored by default;
//! run it alone (the process's resident memory is measured) with
//! `cargo test --release -p app pool_memory -- --ignored --nocapture
//! --test-threads 1`.

use std::time::Instant;

use card::decks::DeckFile;
use card::fixtures::{Spec, big_library};
use gpui_kit::TestAppContext;

use super::tests::{settle, window};

/// The process's resident memory now, in MB (`ps`).
fn resident() -> u64 {
    let out = std::process::Command::new("ps").args(["-o", "rss=", "-p", &std::process::id().to_string()]).output();
    let kb: u64 = out.ok().and_then(|out| String::from_utf8(out.stdout).ok()?.trim().parse().ok()).unwrap_or(0);
    kb / 1024
}

#[gpui_kit::test]
#[ignore = "a measure, on a library of 98,400 synthetic cards"]
fn pool_memory_of_a_legacy_collections_views(cx: &mut TestAppContext) {
    let started = Instant::now();
    let big = big_library(&Spec::legacy());
    let folder = big.collection.folder.clone();
    let keys: Vec<String> = (0..2)
        .map(|d| {
            let ids = card::card_ids::ids(&big.roots[d * 7]);
            let lines: Vec<String> =
                ids.iter().take(15).map(|id| format!("'4 {}:{}'", big.codes[d * 7], id.id)).collect();
            let deck = DeckFile::parse(&format!("name = 'Deck {d}'\nmain = [{}]", lines.join(", "))).unwrap();
            big.library.new_deck_from(&folder, &format!("Deck {d}"), &deck).unwrap().0
        })
        .collect();
    let (view, cx) = window(cx, &big.library);
    settle(cx);
    let say = |what: &str, at: Instant| {
        eprintln!("pool_memory: {what:<28} {:>6} MB resident ({:.1} s)", resident(), at.elapsed().as_secs_f64());
    };
    say("the library open", started);
    let at = Instant::now();
    view.update_in(cx, |this, window, cx| this.open_format_cards(&folder, window, cx));
    settle(cx);
    say("+ the Cards overview", at);
    let at = Instant::now();
    view.update_in(cx, |this, window, cx| this.open_decks_overview(&folder, window, cx));
    settle(cx);
    say("+ the Decks tab", at);
    for (n, key) in keys.iter().enumerate() {
        let at = Instant::now();
        view.update_in(cx, |this, window, cx| this.open_deck(key, window, cx));
        settle(cx);
        say(&format!("+ open deck {}", n + 1), at);
    }
    let at = Instant::now();
    let mut context = view.read_with(cx, |this, cx| this.constructed_context(cx));
    let play = context.play.as_mut().unwrap();
    play.load();
    say("+ an agent request's cards", at);
    assert!(play.pool.cards.len() >= 98_000);
}
