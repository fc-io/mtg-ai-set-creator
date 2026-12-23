//! A perf guard, not run by default: times what a view of the sample set
//! (`examples/sample-set`) costs, the render cache's key for 400 cards and
//! drawing every side twice (the second time with the template's caches
//! warm). Run it optimized and compare before and after a change:
//!
//! ```sh
//! cargo test --release -p card_render --test perf -- --ignored --nocapture
//! ```

use std::path::{Path, PathBuf};
use std::time::Instant;

use card_render::{RenderOptions, cache_key, render};

fn sample_set() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sample-set")
}

#[test]
#[ignore = "a timing, run by hand with --release"]
fn time_cache_keys_and_sample_renders() {
    let root = sample_set();
    let set = card::project::load_set(&root).unwrap();
    let cards: Vec<card::Card> = card::project::card_files(&root)
        .iter()
        .map(|path| card::Card::from_toml(&std::fs::read_to_string(path).unwrap()).unwrap())
        .collect();
    assert!(!cards.is_empty());
    let opts = RenderOptions::default();
    // Warm the template and the art index once, as a running app has.
    let _ = cache_key(&cards[0], &set, &root, &opts);

    let start = Instant::now();
    let mut keys = 0;
    for card in cards.iter().cycle().take(400) {
        std::hint::black_box(cache_key(card, &set, &root, &opts));
        keys += 1;
    }
    let keyed = start.elapsed();
    eprintln!("cache_key ×{keys}: {keyed:?} ({:?} each)", keyed / keys);

    for round in 1..=2 {
        let start = Instant::now();
        let mut sides = 0;
        for card in &cards {
            for face in 0..card.sides() {
                let opts = RenderOptions { face, ..RenderOptions::default() };
                std::hint::black_box(render(card, &set, &root, &opts).unwrap());
                sides += 1;
            }
        }
        let drawn = start.elapsed();
        eprintln!("render round {round}, {sides} sides: {drawn:?} ({:?} each)", drawn / sides);
    }
}
