//! Timings of a pool as big as a Legacy format (`card::fixtures`), ignored
//! by default as the first run of a size writes a few hundred MB of card
//! files (into `target/fixtures`, kept for the runs after):
//!
//! ```text
//! cargo test -p card --release --features test-writes --test pool_perf -- --ignored --nocapture
//! ```
//!
//! 200 sets of 300 cards unless `POOL_SETS` and `POOL_CARDS` say otherwise;
//! `POOL_OWN` of them a person's own sets (none by default, as a Legacy
//! format's are all Magic sets), each card in `POOL_LANGS` languages (ten),
//! every set in the language `POOL_SET_LANGUAGE` names (English, so a pool
//! keeps none of its cards' translations, unless it is one of them: `de`).
//! The limits are rough, several times what this Mac takes, to catch a
//! return of the old costs rather than to time the machine. The disk
//! cache is warm throughout: the files were just written.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::{Duration, Instant};

use card::fixtures::{Spec, big_library_with_own};
use card::play::Pool;

/// The heap in use, to tell a pool's bytes per card.
struct Counting;

static IN_USE: AtomicIsize = AtomicIsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        IN_USE.fetch_add(layout.size() as isize, Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        IN_USE.fetch_sub(layout.size() as isize, Ordering::Relaxed);
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        IN_USE.fetch_add(new_size as isize - layout.size() as isize, Ordering::Relaxed);
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn spec() -> Spec {
    let number = |name: &str, default: usize| std::env::var(name).ok().and_then(|n| n.parse().ok()).unwrap_or(default);
    Spec {
        own_sets: number("POOL_OWN", 0),
        languages: number("POOL_LANGS", card::fixtures::LANGUAGES.len()),
        language: std::env::var("POOL_SET_LANGUAGE").ok().filter(|code| !code.is_empty()),
        ..Spec::of(number("POOL_SETS", 200), number("POOL_CARDS", 300))
    }
}

/// `f`'s result, printed with how long it took, which must be under `limit`.
fn timed<T>(what: &str, limit: Duration, f: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let out = f();
    let took = start.elapsed();
    println!("{what:<44} {:>9.1} ms", took.as_secs_f64() * 1000.0);
    assert!(took < limit, "{what} took {took:?}, over {limit:?}");
    out
}

/// `f` of each of `items` on 8 threads, in order.
fn on_threads<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let chunk = items.len().div_ceil(8).max(1);
    std::thread::scope(|scope| {
        let f = &f;
        let threads: Vec<_> =
            items.chunks(chunk).map(|part| scope.spawn(move || part.iter().map(f).collect::<Vec<R>>())).collect();
        threads.into_iter().flat_map(|thread| thread.join().unwrap()).collect()
    })
}

#[test]
#[ignore = "its first run writes a few hundred MB; run by hand, in release"]
fn a_legacy_sized_pool_loads_and_checks_in_time() {
    let spec = spec();
    // The sets shared (written on the first run of a spec), but the one this
    // test adds a card to.
    let big = timed("the library (its sets written on a first run)", Duration::from_secs(600), || {
        big_library_with_own(&spec, &[spec.sets / 2])
    });
    let bytes: u64 = big
        .roots
        .iter()
        .flat_map(|root| card::project::card_files(root))
        .filter_map(|file| file.metadata().ok())
        .map(|meta| meta.len())
        .sum();
    println!("{} sets × {} cards, {:.0} MB of card files", spec.sets, spec.cards, bytes as f64 / 1e6);

    // What a load is made of: reading the files, and parsing them.
    let files: Vec<std::path::PathBuf> = big.roots.iter().flat_map(|root| card::project::card_files(root)).collect();
    let texts: Vec<String> = timed("reading every card file, 8 threads", Duration::from_secs(60), || {
        on_threads(&files, |file| String::from_utf8(card::platform::read_regular(file).unwrap()).unwrap())
    });
    timed("parsing every card file, 8 threads", Duration::from_secs(60), || {
        on_threads(&texts, |text| card::Card::from_toml(text).unwrap())
    });
    drop(texts);
    // What a packed cache of the frozen cards could save: the same cards
    // as JSON (not yet binary), parsed back.
    let frozen: Vec<Vec<u8>> = {
        let sample = Pool::load_unstamped(&big.sets, &big.codes);
        sample.cards.iter().map(|(_, card)| serde_json::to_vec(card).unwrap()).collect()
    };
    let packed: usize = frozen.iter().map(Vec::len).sum();
    println!("the frozen cards as JSON: {:.0} MB", packed as f64 / 1e6);
    timed("parsing them back from JSON, 8 threads", Duration::from_secs(60), || {
        on_threads(&frozen, |bytes| serde_json::from_slice::<card::Card>(bytes).unwrap())
    });
    drop(frozen);

    let before = IN_USE.load(Ordering::Relaxed);
    let pool = timed("Pool::load", Duration::from_secs(120), || Pool::load(&big.sets, &big.codes));
    let held = IN_USE.load(Ordering::Relaxed) - before;
    let cards = pool.iter().count();
    println!("{cards} cards, {:.1} MB held, {} bytes a card", held as f64 / 1e6, held / cards.max(1) as isize);
    println!(
        "a Card is {} bytes itself, a Translation {}",
        std::mem::size_of::<card::Card>(),
        std::mem::size_of::<card::lang::Translation>()
    );
    assert!(cards >= spec.sets * spec.cards * 9 / 10, "{cards}");

    timed("Pool::load_unstamped", Duration::from_secs(120), || Pool::load_unstamped(&big.sets, &big.codes));
    timed("is_stale, in the window after the load", Duration::from_secs(60), || {
        assert!(!pool.is_stale(&big.sets));
    });
    std::thread::sleep(Duration::from_millis(2200));
    timed("is_stale, first past the window", Duration::from_secs(60), || assert!(!pool.is_stale(&big.sets)));
    timed("is_stale, settled (what every poll costs)", Duration::from_secs(20), || {
        assert!(!pool.is_stale(&big.sets));
    });

    let same = timed("Pool::reload, nothing changed", Duration::from_secs(20), || pool.reload(&big.sets, &big.codes));
    assert_eq!(same.cards.len(), pool.cards.len());
    // One set gets a card more, as an import or an update adds them.
    let root = &big.roots[spec.sets / 2];
    let added = spec.card(spec.sets / 2, 0);
    let added = card::Card { name: format!("{} Again", added.name), ..added };
    std::fs::write(root.join("card/an_added_card.toml"), added.to_toml()).unwrap();
    assert!(same.is_stale(&big.sets));
    let more = timed("Pool::reload, one set changed", Duration::from_secs(20), || same.reload(&big.sets, &big.codes));
    assert_eq!(more.cards.len(), pool.cards.len() + 1);
    let tight: isize = {
        let before = IN_USE.load(Ordering::Relaxed);
        let copy = card::CardMap::to_map(&pool.cards);
        let held = IN_USE.load(Ordering::Relaxed) - before;
        drop(copy);
        held
    };
    println!("the same cards copied (no spare capacity): {} bytes a card", tight / cards.max(1) as isize);
}
