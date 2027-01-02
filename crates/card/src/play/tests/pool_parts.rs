//! A pool read a part at a time and shown as it comes, two pools made one,
//! and a big set's cards freed on a thread of their own.

use std::time::Duration;

use super::*;
use crate::fixtures::{Spec, big_library, big_library_with_own};

/// `sets` small Magic sets of the shared fixtures, no translations.
fn small(sets: usize) -> Spec {
    Spec { languages: 0, ..Spec::of(sets, 3) }
}

/// A first read by parts gives the pool so far after each part, the sets in
/// the order asked for, each read once: the whole pool shares every set of
/// the last part before it, and is the pool [`Pool::load`] reads.
#[test]
fn a_read_by_parts_gives_the_pool_so_far_in_the_order_asked() {
    let big = big_library(&small(40));
    let mut codes = big.codes.clone();
    codes.reverse();
    let mut parts: Vec<(Pool, (usize, usize))> = Vec::new();
    let whole = Pool::default().reload_by_parts(&big.sets, &codes, Duration::ZERO, &mut |pool, read| {
        parts.push((pool, read));
    });
    let reads: Vec<(usize, usize)> = parts.iter().map(|(_, read)| *read).collect();
    assert_eq!(reads, [(16, 40), (32, 40)], "a part of 16 sets at a time, the last one whole");
    for (pool, (read, _)) in &parts {
        assert_eq!(pool.codes(), &codes[..*read], "the first sets asked for");
        assert_eq!(pool.set_count(), *read);
        assert!(!pool.is_stale(&big.sets), "each set with its stamp");
    }
    let last = &parts[1].0;
    assert_eq!(whole.read_since(last), {
        let mut rest = codes[32..].to_vec();
        rest.sort();
        rest
    });
    assert!(last.read_since(&whole).is_empty(), "each set read once");
    assert_eq!(whole.codes(), codes);
    assert_eq!(whole.cards, Pool::load(&big.sets, &codes).cards);
    assert!(!whole.is_stale(&big.sets));
    // Nothing given before `every` has passed.
    let mut given = 0;
    Pool::default().reload_by_parts(&big.sets, &codes, Duration::from_secs(600), &mut |_, _| given += 1);
    assert_eq!(given, 0);
}

/// A reload by parts keeps the sets it has, and gives them in every part.
#[test]
fn a_reload_by_parts_gives_the_sets_kept_with_each_part() {
    let big = big_library(&small(40));
    let first = Pool::load(&big.sets, &big.codes[..10]);
    let mut parts = Vec::new();
    let whole = first.reload_by_parts(&big.sets, &big.codes, Duration::ZERO, &mut |pool, read| {
        parts.push((pool, read));
    });
    let reads: Vec<(usize, usize)> = parts.iter().map(|(_, read)| *read).collect();
    assert_eq!(reads, [(16, 30)], "the 30 not kept, 16 at a time");
    assert_eq!(parts[0].0.codes(), &big.codes[..26]);
    assert!(parts[0].0.read_since(&first).len() == 16, "the ten kept, as they were");
    assert_eq!(whole.read_since(&first).len(), 30);
    assert_eq!(whole.cards, Pool::load(&big.sets, &big.codes).cards);
}

/// Two pools made one share both's sets; it is as stale as either.
#[test]
fn a_pool_with_another_shares_both_sets() {
    let (dir, library) = library();
    let swe =
        make_set(&dir.path().join("swe"), "Swedish Tales", "SWE", "", &[("shock", card("Shock", "Instant", "{R}"))]);
    let nor = make_set(&dir.path().join("nor"), "Norse", "NOR", "", &[("troll", card("Troll", "Creature", "{B}"))]);
    let (sets, ..) =
        library.register(&[candidate(&swe, "Swedish Tales", "SWE"), candidate(&nor, "Norse", "NOR")]).unwrap();
    let (a, b) = (Pool::load(&sets, &codes(&["SWE"])), Pool::load(&sets, &codes(&["NOR", "SWE"])));
    let both = a.with(&b);
    assert_eq!(both.codes(), ["SWE", "NOR"]);
    assert!(std::ptr::eq(both.get("SWE:shock").unwrap(), a.get("SWE:shock").unwrap()), "SWE is a's");
    assert!(std::ptr::eq(both.get("NOR:troll").unwrap(), b.get("NOR:troll").unwrap()));
    assert_eq!(both.cards.keys().collect::<Vec<_>>(), ["NOR:troll", "SWE:shock"]);
    assert!(both.read_since(&a) == ["NOR"] && both.read_since(&b) == ["SWE"], "SWE as a has it");
    assert!(!both.is_stale(&sets));
    std::fs::write(nor.join("card/troll.toml"), card("Troll", "Creature", "{1}{B}")).unwrap();
    let later = std::time::SystemTime::now() + Duration::from_secs(60);
    std::fs::File::options().write(true).open(nor.join("card/troll.toml")).unwrap().set_modified(later).unwrap();
    assert!(both.is_stale(&sets));
    // One read from no files keeps any keys, and is always stale.
    let named = Pool::of([("\"Bolt\"".to_owned(), crate::Card::named("Bolt"))].into());
    let mixed = a.with(&named);
    assert!(mixed.get("\"Bolt\"").is_some() && mixed.get("SWE:shock").is_some());
    assert!(mixed.is_stale(&sets));
    assert!(!a.same_as(&both) && both.same_as(&a.with(&b)));
}

/// A big set's cards are freed on a thread of their own once the last pool
/// that has them goes.
#[test]
fn a_big_sets_cards_are_freed_on_a_thread_of_their_own() {
    // A set of its own size, to tell it among the others' freed meanwhile.
    const CARDS: usize = 83;
    let freed = || crate::play::pool::AWAY.lock().unwrap().iter().filter(|&&n| n == CARDS).count();
    let big = big_library_with_own(&Spec { languages: 0, ..Spec::of(1, CARDS) }, &[]);
    let pool = Pool::load(&big.sets, &big.codes);
    let kept = pool.reload(&big.sets, &big.codes);
    let before = freed();
    drop(pool);
    drop(kept);
    let waited = std::time::Instant::now();
    while freed() == before {
        assert!(waited.elapsed() < Duration::from_secs(10), "freed on the thread of their own");
        std::thread::sleep(Duration::from_millis(5));
    }
}
