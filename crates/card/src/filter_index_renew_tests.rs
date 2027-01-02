//! An index renewed from another ([`FilterIndex::renew`]): as a new one of
//! the same pool, with only the sets read again made anew.

use std::sync::Arc;
use std::time::Instant;

use super::*;
use crate::filter::CardFilter;
use crate::fixtures::{Spec, big_library_with_own};

fn keys(index: &FilterIndex, rows: &[u32]) -> Vec<String> {
    rows.iter().map(|&row| index.key(row).to_owned()).collect()
}

/// Writes `path` anew with a time a minute ahead, so the change shows by its
/// time whatever the disk's grain.
fn write_later(path: &std::path::Path, text: &str) {
    std::fs::write(path, text).unwrap();
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(60);
    std::fs::File::options().write(true).open(path).unwrap().set_modified(later).unwrap();
}

/// The filters the overview asks most: none, a search, a color, a type, a
/// set, and a search of a translation.
fn filters(codes: &[String]) -> Vec<CardFilter> {
    vec![
        CardFilter::default(),
        CardFilter { text: "a".into(), ..CardFilter::default() },
        CardFilter { colors: "R".into(), ..CardFilter::default() },
        CardFilter { types: vec!["creature".into()], ..CardFilter::default() },
        CardFilter { sets: vec![codes[1].clone()], ..CardFilter::default() },
        CardFilter { text: "(de)".into(), ..CardFilter::default() },
    ]
}

/// A reload that read one set again: its index renewed from the one before
/// makes that set's rows alone, and shows what a new index shows, in the
/// same order, one printing per card the same.
#[test]
fn a_renewed_index_makes_only_the_sets_read_again() {
    let spec = Spec { own_sets: 2, languages: 2, ..Spec::of(6, 30) };
    let big = big_library_with_own(&spec, &[1]);
    let mut listed = big.codes.clone();
    listed.rotate_left(2);
    let preferred: Vec<String> = big.codes.iter().rev().cloned().collect();
    let pool = Arc::new(Pool::load(&big.sets, &big.codes));
    let first = FilterIndex::new(pool.clone(), &listed, &preferred);
    assert_eq!(first.made_sets(), 6);
    first.warm();
    let file = crate::card_ids::card_path(&big.roots[1], &crate::card_ids::ids(&big.roots[1])[3].id).unwrap();
    let mut changed = crate::Card::from_toml(&std::fs::read_to_string(&file).unwrap()).unwrap();
    changed.name = "Zebra Aardvark".into();
    write_later(&file, &changed.to_toml());
    let reloaded = Arc::new(pool.reload(&big.sets, &big.codes));
    assert_eq!(reloaded.read_since(&pool), [spec.code(1)]);
    let renewed = FilterIndex::renew(Some(&first), reloaded.clone(), &listed, &preferred);
    assert_eq!(renewed.made_sets(), 1, "the set read again");
    let new = FilterIndex::new(reloaded.clone(), &listed, &preferred);
    let (all, never) = (|_: &str| true, || false);
    for filter in filters(&big.codes) {
        let rows = renewed.filter(&filter, &all, None, &never).unwrap();
        assert_eq!(keys(&renewed, &rows), keys(&new, &new.filter(&filter, &all, None, &never).unwrap()), "{filter:?}");
        let unique = renewed.one_per_name(&rows);
        let new_rows = new.filter(&filter, &all, None, &never).unwrap();
        assert_eq!(keys(&renewed, &unique), keys(&new, &new.one_per_name(&new_rows)), "{filter:?}");
    }
    let zebra = CardFilter { text: "zebra aardvark".into(), ..CardFilter::default() };
    assert_eq!(renewed.filter(&zebra, &all, None, &never).unwrap().len(), 1, "the set's new text");
    assert_eq!((renewed.total(), renewed.names()), (new.total(), new.names()));
    assert_eq!(renewed.text_bytes(), new.text_bytes(), "texts shared as a new index shares them");
    for key in reloaded.cards.keys() {
        assert_eq!(renewed.row_of(key).map(|row| renewed.key(row)), Some(key.as_str()));
    }
    // Another order of the sets lists them so, with no set made again.
    listed.reverse();
    let reordered = FilterIndex::renew(Some(&renewed), reloaded.clone(), &listed, &preferred);
    assert_eq!(reordered.made_sets(), 0);
    let rows = reordered.filter(&CardFilter::default(), &all, None, &never).unwrap();
    let again = FilterIndex::new(reloaded, &listed, &preferred);
    assert_eq!(
        keys(&reordered, &rows),
        keys(&again, &again.filter(&CardFilter::default(), &all, None, &never).unwrap())
    );
}

/// How long a Legacy-sized collection's index takes, made new and renewed
/// after a reload that read one set again: the shared fixture
/// ([`crate::fixtures::Spec::legacy`], 410 sets of 240 cards), its first set
/// the test's own copy. Run with `cargo test --release -p card
/// renew_tests -- --ignored --nocapture`.
#[test]
#[ignore]
fn time_renewing_a_big_index() {
    let spec = Spec::legacy();
    let big = big_library_with_own(&spec, &[0]);
    let started = Instant::now();
    let pool = Arc::new(Pool::load(&big.sets, &big.codes));
    println!("pool of {} cards read in {:?}", pool.cards.len(), started.elapsed());
    let started = Instant::now();
    let first = FilterIndex::new(pool.clone(), &big.codes, &big.codes);
    let made = started.elapsed();
    first.warm();
    println!("new index: {made:?}, warmed in {:?} in all", started.elapsed());
    let file = crate::card_ids::card_path(&big.roots[0], &crate::card_ids::ids(&big.roots[0])[0].id).unwrap();
    let mut changed = crate::Card::from_toml(&std::fs::read_to_string(&file).unwrap()).unwrap();
    changed.name.push_str(" Again");
    // As the importer writes a Magic set's card: anew, renamed over it.
    let new = file.with_extension("new");
    std::fs::write(&new, changed.to_toml()).unwrap();
    std::fs::rename(&new, &file).unwrap();
    let started = Instant::now();
    let reloaded = Arc::new(pool.reload(&big.sets, &big.codes));
    println!("reload of one set: {:?} ({:?} read)", started.elapsed(), reloaded.read_since(&pool));
    let started = Instant::now();
    let renewed = FilterIndex::renew(Some(&first), reloaded.clone(), &big.codes, &big.codes);
    let made = started.elapsed();
    renewed.warm();
    println!("renewed index: {made:?}, warmed in {:?} in all ({} set made)", started.elapsed(), renewed.made_sets());
    let started = Instant::now();
    let new = FilterIndex::new(reloaded, &big.codes, &big.codes);
    let made = started.elapsed();
    new.warm();
    println!("new index of it, for comparison: {made:?}, warmed in {:?} in all", started.elapsed());
    let started = Instant::now();
    drop((first, renewed, new, pool));
    println!("dropping both pools and three indexes here: {:?}", started.elapsed());
}
