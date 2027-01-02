//! Timings of a pool as big as a Legacy format (`card::fixtures`), ignored
//! by default as they write a few hundred MB of card files:
//!
//! ```text
//! cargo test -p card --release --features test-writes --test pool_perf -- --ignored --nocapture
//! ```
//!
//! 200 sets of 300 cards unless `POOL_SETS` and `POOL_CARDS` say otherwise.
//! The limits are rough, several times what this Mac takes, to catch a
//! return of the old costs rather than to time the machine. The disk
//! cache is warm throughout: the files were just written.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::{Duration, Instant};

use card::fixtures::{Spec, big_library};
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
    Spec::of(number("POOL_SETS", 200), number("POOL_CARDS", 300))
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

#[test]
#[ignore = "writes a few hundred MB; run by hand, in release"]
fn a_legacy_sized_pool_loads_and_checks_in_time() {
    let spec = spec();
    let big = timed("writing the library", Duration::from_secs(600), || big_library(&spec));
    let bytes: u64 = big
        .roots
        .iter()
        .flat_map(|root| card::project::card_files(root))
        .filter_map(|file| file.metadata().ok())
        .map(|meta| meta.len())
        .sum();
    println!("{} sets × {} cards, {:.0} MB of card files", spec.sets, spec.cards, bytes as f64 / 1e6);

    let before = IN_USE.load(Ordering::Relaxed);
    let pool = timed("Pool::load", Duration::from_secs(120), || Pool::load(&big.sets, &big.codes));
    let held = IN_USE.load(Ordering::Relaxed) - before;
    let cards = pool.iter().count();
    println!("{cards} cards, {:.1} MB held, {} bytes a card", held as f64 / 1e6, held / cards.max(1) as isize);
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
}
