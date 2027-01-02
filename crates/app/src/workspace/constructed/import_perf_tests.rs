//! How long a Magic set takes to join the library as an import brings them
//! in one after another, on the shared synthetic library
//! ([`card::fixtures`]: 150 sets of 250 cards, reprints among them, ten
//! `[lang.*]` tables a card): one collection of all of them without decks
//! (a Legacy format being imported, its sets' names known) and one of 20
//! sets with three decks. Ignored by default; run it with
//! `cargo test -p app import_perf -- --ignored --nocapture`.
use std::time::{Duration, Instant};

use card::fixtures::{Spec, shared_sets};
use card::play::{Format, Library};
use gpui_kit::{App, TestAppContext};

use super::tests::{settle, window};
use crate::magic_set::jobs::{Added, jobs, set_source};
use crate::magic_set::tests::Fake;

const SETS: usize = 150;
const CARDS: usize = 250;

/// The shared sets ([`card::fixtures::shared_sets`]), none known to the library yet, a collection "Legacy"
/// expecting them all, and "Casual" of the first 20 with three decks of 60
/// cards.
fn big_library(spec: &Spec) -> (tempfile::TempDir, Library, Vec<card::play::Candidate>) {
    let dir = tempfile::tempdir().unwrap();
    // Written once on this computer, shared by every run after.
    let sets = shared_sets(spec);
    let library = Library::open(&dir.path().join("play")).unwrap();
    let codes: Vec<String> = sets.iter().map(|set| set.code.clone()).collect();
    let mut format = Format::of(&codes);
    for index in 0..spec.sets {
        format.expect_magic_set(&spec.code(index), &spec.scryfall_code(index), &spec.name(index));
    }
    library.new_collection_with_format(format, Some("Legacy")).unwrap();
    let folder = library.new_collection(&codes[..20], Some("Casual")).unwrap().folder;
    let ids: Vec<Vec<String>> =
        sets[..20].iter().map(|set| card::card_ids::ids(&set.path).into_iter().map(|id| id.id).collect()).collect();
    for d in 0..3 {
        let lines: Vec<String> =
            (0..15).map(|i| format!("'4 {}:{}'", codes[(d * 5 + i) % 20], ids[(d * 5 + i) % 20][i * 7])).collect();
        let deck = card::decks::DeckFile::parse(&format!("name = 'Deck {d}'\nmain = [{}]", lines.join(", "))).unwrap();
        library.new_deck_from(&folder, &format!("Deck {d}"), &deck).unwrap();
    }
    (dir, library, sets)
}

fn ms(d: Duration) -> String {
    format!("{:.1} ms", d.as_secs_f64() * 1000.)
}

#[gpui_kit::test]
#[ignore = "a timing, on a library of 37,500 synthetic cards"]
fn import_perf_time_per_registered_set(cx: &mut TestAppContext) {
    let made = Instant::now();
    let spec = Spec::of(SETS, CARDS);
    let (dir, library, sets) = big_library(&spec);
    eprintln!("import_perf: {SETS} sets × {CARDS} cards ready in {} (written on a first run only)", ms(made.elapsed()));
    let scryfall = std::sync::Arc::new(Fake::new(&[]));
    let down = dir.path().join("downloads");
    cx.update(|cx: &mut App| set_source(scryfall, down, cx));
    let (view, cx) = window(cx, &library);
    // The workspace hears of the sets that come, as after Download All.
    view.update_in(cx, |this, window, cx| this.download_magic_sets(Vec::new(), window, cx));
    let queue = cx.update(|_, cx| jobs(cx));
    let mut registered = 0;
    for at in [0, 75, 147] {
        if at > registered {
            library.register(&sets[registered..at]).unwrap();
            registered = at;
        }
        for (index, set) in sets.iter().enumerate().skip(at).take(3) {
            let added = Added {
                root: set.path.clone(),
                name: set.name.clone(),
                code: set.code.clone(),
                scryfall: spec.scryfall_code(index),
                update: false,
                notes: Vec::new(),
            };
            // What the import waits for: the set's `Added`, handled.
            let start = Instant::now();
            queue.update(cx, |_, cx| cx.emit(added));
            let waited = start.elapsed();
            // And what follows it, off the import (the reads in the
            // background and the sets' commit).
            let start = Instant::now();
            cx.executor().advance_clock(Duration::from_secs(6));
            settle(cx);
            let after = start.elapsed();
            registered += 1;
            let pooled = registered * CARDS;
            eprintln!(
                "import_perf: set {registered:>3} ({pooled:>6} cards known): the import waits {}, then {} more",
                ms(waited),
                ms(after)
            );
        }
    }
    let known = library.sets().0;
    assert!(sets.iter().take(registered).all(|set| known.get(&set.code).is_some()));
    let shown = view.read_with(cx, |this, _| this.constructed.as_ref().unwrap().sets.list().len());
    assert_eq!(shown, registered, "the workspace has every set registered");
}
