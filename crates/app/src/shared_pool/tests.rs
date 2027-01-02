//! A collection's shared pool: shown as it is first read, a part at a time
//! in the format's order; read again a set at a time, one read at a time,
//! when a set comes or its cards change; one poller, only while a view
//! shows.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use card::fixtures::{Spec, big_library, big_library_with_own, shared_sets};
use card::play::{Format, Library};
use gpui_kit::{Entity, TestAppContext};

use super::{POLL, SharedPool, of, of_every};
use crate::magic_set::jobs::{Added, jobs};

/// `sets` Magic sets of `cards` cards of the shared fixtures, no
/// translations.
fn small(sets: usize, cards: usize) -> Spec {
    Spec { languages: 0, ..Spec::of(sets, cards) }
}

fn log(pool: &Entity<SharedPool>, cx: &mut TestAppContext) -> Vec<String> {
    pool.read_with(cx, |pool, _| pool.log.clone())
}

/// Writes `path` anew with a time a minute ahead, so the change shows by
/// its time whatever the disk's grain.
fn write_later(path: &std::path::Path, text: &str) {
    std::fs::write(path, text).unwrap();
    let later = std::time::SystemTime::now() + Duration::from_secs(60);
    std::fs::File::options().write(true).open(path).unwrap().set_modified(later).unwrap();
}

/// What a view saw of a pool: how many sets were read of how many, the
/// pool's sets, and whether it was whole.
type Seen = (Option<(usize, usize)>, Vec<String>, bool);

/// A first read gives its views the pool so far after a part, the sets in
/// the format's order, with how many are read (the newest of those that
/// wait to be taken); then the whole one, once.
#[gpui_kit::test]
fn a_first_read_shows_its_parts_in_the_formats_order(cx: &mut TestAppContext) {
    let big = big_library(&small(40, 2));
    let shared = cx.update(|cx| of_every(&big.library, &big.collection.folder, Duration::ZERO, cx));
    let seen: Rc<RefCell<Vec<Seen>>> = Rc::default();
    let record = seen.clone();
    let _watch = cx.update(|cx| {
        cx.observe(&shared, move |shared, cx| {
            let shared = shared.read(cx);
            record.borrow_mut().push((shared.progress(), shared.pool().codes().to_vec(), shared.complete().is_some()));
        })
    });
    cx.run_until_parked();
    let seen = seen.borrow();
    let (last, parts) = seen.split_last().unwrap();
    assert!(!parts.is_empty(), "a part before the whole");
    let mut read = 0;
    for (progress, codes, whole) in parts {
        let (now, of) = progress.expect("how many are read");
        assert!(now > read && of == 40, "{progress:?}");
        assert_eq!(codes, &big.codes[..now], "the format's first sets");
        assert!(!whole, "not whole yet: decks wait");
        read = now;
    }
    assert!(last.0.is_none() && last.2 && last.1 == big.codes);
    assert_eq!(log(&shared, cx), ["begin", &format!("read {}", big.codes[read..].join(" "))]);
    shared.read_with(cx, |shared, _| {
        assert_eq!(shared.version(), parts.len() as u64 + 1);
        assert_eq!(shared.pool().set_count(), 40);
        assert_eq!(shared.looks().len(), 40, "the looks came with the first part");
    });
}

/// The sets an import brings, one after another: each its own read, of that
/// set alone, the last one done before the next begins; two that come at
/// once, one read; asked again while a read runs, one more after it.
#[gpui_kit::test]
fn an_import_reads_each_set_once_as_it_comes(cx: &mut TestAppContext) {
    let spec = small(9, 4);
    let candidates = shared_sets(&spec);
    let dir = tempfile::tempdir().unwrap();
    let library = Library::open(&dir.path().join("play")).unwrap();
    library.register(&candidates[..4]).unwrap();
    let codes: Vec<String> = (0..spec.sets).map(|index| spec.code(index)).collect();
    let mut format = Format::of(&codes);
    for index in 0..spec.sets {
        format.expect_magic_set(&spec.code(index), &spec.scryfall_code(index), &spec.name(index));
    }
    let folder = library.new_collection_with_format(format, Some("Legacy")).unwrap().folder;
    let shared = cx.update(|cx| of(&library, &folder, cx));
    cx.run_until_parked();
    assert_eq!(shared.read_with(cx, |shared, _| shared.pool().set_count()), 4);
    let queue = cx.update(jobs);
    let came = |index: usize, cx: &mut TestAppContext| {
        library.register(&candidates[index..=index]).unwrap();
        let set = &candidates[index];
        let added = Added {
            root: set.path.clone(),
            name: set.name.clone(),
            code: set.code.clone(),
            scryfall: spec.scryfall_code(index),
            update: false,
            notes: Vec::new(),
        };
        queue.update(cx, |_, cx| cx.emit(added));
        // And the workspace's read of the library after it.
        let sets = library.sets().0;
        shared.update(cx, |shared, cx| shared.library_read(&sets, cx));
    };
    for index in 4..7 {
        came(index, cx);
        cx.run_until_parked();
    }
    let reads: Vec<String> = (4..7).flat_map(|index| ["begin".into(), format!("read {}", codes[index])]).collect();
    assert_eq!(log(&shared, cx)[2..], reads, "a read a set, one at a time");
    // Two at once: one read.
    came(7, cx);
    came(8, cx);
    cx.run_until_parked();
    assert_eq!(log(&shared, cx)[8..], ["begin".to_owned(), format!("read {} {}", codes[7], codes[8])]);
    // Asked three times while one reads: one more after it.
    shared.update(cx, |shared, cx| {
        shared.read(cx);
        shared.read(cx);
        shared.read(cx);
    });
    cx.run_until_parked();
    assert_eq!(log(&shared, cx)[10..], ["begin", "read ", "begin", "read "]);
    let pool = shared.read_with(cx, |shared, _| shared.pool().clone());
    assert_eq!(pool.set_count(), 9);
    assert_eq!(pool.cards, card::play::Pool::load(&library.sets().0, &codes).cards);
}

/// While a view shows, one poller reads again only the set whose cards
/// changed, however many views draw; none shows, none reads.
#[gpui_kit::test]
fn a_changed_set_is_read_again_alone_while_a_view_shows(cx: &mut TestAppContext) {
    let spec = Spec { own_sets: 3, ..small(6, 5) };
    let big = big_library_with_own(&spec, &[2]);
    let shared = cx.update(|cx| of(&big.library, &big.collection.folder, cx));
    cx.run_until_parked();
    let before = shared.read_with(cx, |shared, _| shared.pool().clone());
    let ids = card::card_ids::ids(&big.roots[2]);
    let file = card::card_ids::card_path(&big.roots[2], &ids[1].id).unwrap();
    write_later(&file, "name = 'Changed'\ntype_line = 'Instant'\n");
    // Nobody looks: nothing is read.
    cx.executor().advance_clock(POLL * 3);
    cx.run_until_parked();
    assert_eq!(shared.read_with(cx, |shared, _| shared.reads), 1);
    for _ in 0..3 {
        shared.update(cx, |shared, cx| shared.drawn(cx));
    }
    cx.executor().advance_clock(POLL + Duration::from_millis(10));
    cx.run_until_parked();
    let (after, pollers) = shared.read_with(cx, |shared, _| (shared.pool().clone(), shared.pollers));
    assert_eq!(pollers, 1, "one poller for every view");
    assert_eq!(after.read_since(&before), [spec.code(2)], "that set alone");
    let key = format!("{}:{}", spec.code(2), ids[1].id);
    assert_eq!(after.get(&key).map(|card| card.name.as_str()), Some("Changed"));
    let other = format!("{}:{}", spec.code(0), card::card_ids::ids(&big.roots[0])[0].id);
    assert!(std::ptr::eq(after.get(&other).unwrap(), before.get(&other).unwrap()), "the others shared");
    // Nothing more changed: the next polls keep the pool it has.
    let version = shared.read_with(cx, |shared, _| shared.version());
    for _ in 0..2 {
        shared.update(cx, |shared, cx| shared.drawn(cx));
        cx.executor().advance_clock(POLL + Duration::from_millis(10));
        cx.run_until_parked();
    }
    assert_eq!(shared.read_with(cx, |shared, _| shared.version()), version);
}
