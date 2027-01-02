//! How long Paste Deck List… takes to be ready on a Legacy-sized library
//! (the shared fixture, [`card::fixtures::Spec::legacy`]: 410 sets of 240
//! cards) with a collection of half its sets: reading the format's cards
//! and all the other sets, as it did, against a catalog of the
//! collection's shared pool, with the other sets read only for a list that
//! names a card the format lacks. Ignored by default; run it with
//! `cargo test --release -p app deck_import::perf -- --ignored --nocapture`.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Instant;

use card::SetMeta;
use card::deck_list::Catalog;
use card::fixtures::{Spec, big_library};
use card::play::Pool;

use super::{Known, Others};

fn ms(at: Instant) -> String {
    format!("{:.0} ms", at.elapsed().as_secs_f64() * 1000.)
}

#[test]
#[ignore = "a timing, on a library of 98,400 synthetic cards"]
fn deck_import_perf_reading_the_cards() {
    let big = big_library(&Spec::legacy());
    let codes: Vec<String> = big.codes[..205].to_vec();
    let sets = big.library.sets().0;
    // As it was: the format's cards and every other set's, read for the dialog.
    let at = Instant::now();
    let pool = Pool::load_unstamped(&sets, &codes);
    let metas: BTreeMap<String, SetMeta> =
        sets.roots_of(&codes).into_iter().map(|(code, root)| (code, card::project::load_set(&root).unwrap())).collect();
    let catalog = Catalog::new(&pool.cards, &metas);
    let format = at.elapsed();
    let others = Others::read(&big.library, &codes);
    eprintln!("deck_import perf: before, the format's cards {format:?}, with the other sets {}", ms(at));
    drop((pool, catalog, others));
    // Now: the collection's shared pool is read (by its views); the dialog
    // makes its catalog, and reads the other sets only when a line needs them.
    let shared = Arc::new(Pool::load(&sets, &codes));
    let at = Instant::now();
    let known = Known::read(&big.library, shared.clone(), &codes);
    eprintln!("deck_import perf: after, the format's catalog of the shared pool {}", ms(at));
    assert!(Arc::ptr_eq(&known.pool, &shared));
    let at = Instant::now();
    let others = Others::read(&big.library, &codes);
    eprintln!("deck_import perf: after, the other sets, for a list naming a card the format lacks {}", ms(at));
    assert!(!others.sets.is_empty());
}
