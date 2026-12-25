//! A perf guard, not run by default: times what a view of the sample set
//! (`examples/sample-set`) costs, the render cache's key for 400 cards and
//! drawing every side twice (the second time with the template's caches
//! warm), and drawing them on the export's threads. Run it optimized and
//! compare before and after a change:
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

/// The first cache key in a process loads the built-in template and its
/// fingerprint. Opening a set with a card tab asks for it on the main
/// thread before the window's first frame, so it must stay quick: hashing
/// the default template's files at run time (instead of in `build.rs`)
/// took 40–90 ms here. Run it alone (the template is loaded once per
/// process).
#[test]
#[ignore = "a timing, run by hand with --release"]
fn time_the_first_cache_key() {
    let root = sample_set();
    let set = card::project::load_set(&root).unwrap();
    let path = &card::project::card_files(&root)[0];
    let card = card::Card::from_toml(&std::fs::read_to_string(path).unwrap()).unwrap();
    let start = Instant::now();
    std::hint::black_box(cache_key(&card, &set, &root, &RenderOptions::default()));
    let first = start.elapsed();
    eprintln!("first cache_key (built-in template loaded): {first:?}");
    assert!(first.as_millis() < 25, "the first cache key took {first:?}");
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

/// Every side of the sample set drawn on the export's threads, as `render`
/// and opening a set do: the first round cold (the built-in template's
/// caches are empty in a new process, so run this test alone), then warm.
/// The threads all start on the same frames, which each placed and blended
/// image is made once for.
#[test]
#[ignore = "a timing, run by hand with --release"]
fn time_parallel_renders() {
    let root = sample_set();
    let set = card::project::load_set(&root).unwrap();
    let cards: Vec<card::Card> = card::project::card_files(&root)
        .iter()
        .map(|path| card::Card::from_toml(&std::fs::read_to_string(path).unwrap()).unwrap())
        .collect();
    let sides: Vec<(usize, usize)> =
        cards.iter().enumerate().flat_map(|(i, card)| (0..card.sides()).map(move |face| (i, face))).collect();
    let threads = card_render::parallel::threads();
    for round in ["cold", "warm"] {
        let start = Instant::now();
        let drawn = card_render::parallel::map(&sides, threads, |&(i, face)| {
            let opts = RenderOptions { face, ..RenderOptions::default() };
            render(&cards[i], &set, &root, &opts).is_ok()
        });
        assert!(drawn.iter().all(|ok| *ok));
        eprintln!("{round}: {} sides on {threads} threads in {:?}", sides.len(), start.elapsed());
    }
}
