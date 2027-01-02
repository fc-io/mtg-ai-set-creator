//! A pool kept a set at a time: each card file read once, a reload that
//! reads only the sets that changed, each set checked by its own stamp.

use super::*;
use crate::play::pool::{CARD_READS, CONTENT_READS};
use crate::{Card, CardMap as _};

fn card_reads() -> usize {
    CARD_READS.with(std::cell::Cell::get)
}

fn content_reads() -> usize {
    CONTENT_READS.with(std::cell::Cell::get)
}

/// A library knowing SWE (three cards) and NOR (one), own sets both.
fn two_sets() -> (tempfile::TempDir, Sets) {
    let (dir, library) = library();
    let swe = make_set(
        &dir.path().join("swe"),
        "Swedish Tales",
        "SWE",
        "",
        &[
            ("shock", card("Shock", "Instant", "{R}")),
            ("bear", card("Bear", "Creature", "{1}{G}")),
            ("goblin", card("Goblin", "Token Creature — Goblin", "")),
        ],
    );
    let nor = make_set(&dir.path().join("nor"), "Norse", "NOR", "", &[("troll", card("Troll", "Creature", "{B}"))]);
    let (sets, ..) =
        library.register(&[candidate(&swe, "Swedish Tales", "SWE"), candidate(&nor, "Norse", "NOR")]).unwrap();
    (dir, sets)
}

/// Writes `text` to `path` with a time a minute ahead, so the change
/// shows by its time whatever the disk's grain.
fn write_later(path: &Path, text: &str) {
    std::fs::write(path, text).unwrap();
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(60);
    std::fs::File::options().write(true).open(path).unwrap().set_modified(later).unwrap();
}

/// Whether two pools share the card with `key`: the same set, not read again.
fn shared(a: &Pool, b: &Pool, key: &str) -> bool {
    std::ptr::eq(a.get(key).unwrap(), b.get(key).unwrap())
}

/// A pool read with a stamp or without reads each card file once: the
/// stamp's hash is taken as the cards are read, not by reading them again.
#[test]
fn a_pool_reads_each_card_file_once_stamped_or_not() {
    let (_dir, sets) = two_sets();
    let both = codes(&["SWE", "NOR"]);
    let (cards, contents) = (card_reads(), content_reads());
    let once = Pool::load_unstamped(&sets, &both);
    assert_eq!(card_reads() - cards, 4);
    let stamped = Pool::load(&sets, &both);
    assert_eq!(card_reads() - cards, 8, "each card once more");
    assert_eq!(content_reads(), contents, "none read again for the stamp");
    assert_eq!(once.cards, stamped.cards);
    assert!(once.is_stale(&sets), "can't tell: always stale");
    assert!(!stamped.is_stale(&sets));
}

/// A reload reads the sets that changed and the sets new to the pool, and
/// shares the rest with the pool it was reloaded from; a set no longer
/// asked for is left out.
#[test]
fn a_reload_reads_only_the_sets_that_changed() {
    let (dir, sets) = two_sets();
    let swe = Pool::load(&sets, &codes(&["SWE"]));
    let before = card_reads();
    let both = swe.reload(&sets, &codes(&["SWE", "NOR"]));
    assert_eq!(card_reads() - before, 1, "NOR's one card");
    assert!(shared(&swe, &both, "SWE:shock"));
    assert_eq!(both.codes(), ["SWE", "NOR"]);
    assert_eq!(both.cards, Pool::load(&sets, &codes(&["SWE", "NOR"])).cards);

    write_later(&dir.path().join("nor/card/troll.toml"), &card("Troll", "Creature", "{1}{B}"));
    assert!(both.is_stale(&sets));
    assert_eq!(both.stale_sets(&sets), ["NOR"]);
    let before = card_reads();
    let again = both.reload(&sets, both.codes());
    assert_eq!(card_reads() - before, 1, "NOR again, SWE not");
    assert_eq!(again.get("NOR:troll").unwrap().mana_cost.as_deref(), Some("{1}{B}"));
    assert!(shared(&both, &again, "SWE:bear"));
    assert!(!again.is_stale(&sets));

    let nor = again.reload(&sets, &codes(&["NOR"]));
    assert!(nor.get("SWE:shock").is_none(), "SWE no longer asked for");
    assert!(shared(&again, &nor, "NOR:troll"));
    // A pool without a stamp can't tell what changed: all read.
    let before = card_reads();
    Pool::load_unstamped(&sets, &codes(&["SWE"])).reload(&sets, &codes(&["SWE"]));
    assert_eq!(card_reads() - before, 6);
}

/// A reload keeps a set whose card folder is gone out, and reads one that
/// came back.
#[test]
fn a_reload_follows_a_set_folder_going_and_coming() {
    let (dir, sets) = two_sets();
    let pool = Pool::load(&sets, &codes(&["SWE", "NOR"]));
    std::fs::rename(dir.path().join("nor/card"), dir.path().join("nor/away")).unwrap();
    assert!(pool.is_stale(&sets));
    let without = pool.reload(&sets, pool.codes());
    assert!(without.get("NOR:troll").is_none());
    std::fs::rename(dir.path().join("nor/away"), dir.path().join("nor/card")).unwrap();
    assert!(without.is_stale(&sets));
    assert!(without.reload(&sets, pool.codes()).get("NOR:troll").is_some());
}

/// A pool lists its cards in key order and finds each, whatever its
/// sets' codes: `A1:` before `A:` (a digit before the colon), as one map
/// of them would.
#[test]
fn a_pools_cards_are_in_key_order_across_its_sets() {
    let (dir, library) = library();
    let mut candidates = Vec::new();
    for code in ["A", "A1", "B", "A-"] {
        let root = make_set(&dir.path().join(code), code, code, "", &[("x", card("X", "Instant", "{R}"))]);
        candidates.push(candidate(&root, code, code));
    }
    let (sets, ..) = library.register(&candidates).unwrap();
    let pool = Pool::load(&sets, &codes(&["A", "A1", "B", "A-"]));
    let keys: Vec<&String> = pool.cards.keys().collect();
    let mut sorted = keys.clone();
    sorted.sort();
    assert_eq!(keys, sorted);
    assert_eq!(keys.len(), 4);
    for key in ["A:x", "A1:x", "B:x", "A-:x"] {
        assert!(pool.get(key).is_some(), "{key}");
    }
    assert!(pool.get("C:x").is_none() && pool.get("A").is_none());
    // Read from no files: any keys, in order.
    let of = Pool::of(pool.cards.to_map().into_iter().chain([("\"Bolt\"".to_owned(), Card::named("Bolt"))]).collect());
    assert_eq!(of.cards.keys().next().map(String::as_str), Some("\"Bolt\""));
    assert!(of.get("A1:x").is_some() && of.get("\"Bolt\"").is_some());
}

/// A card file that is a link out of the set nobody allowed isn't in the
/// pool, nor one in a folder linked in from outside; a link to a card of
/// the set is.
#[cfg(unix)]
#[test]
fn a_pool_takes_no_card_from_behind_a_link_out_of_the_set() {
    let (dir, sets) = two_sets();
    let outside = dir.path().join("elsewhere");
    std::fs::create_dir_all(outside.join("more")).unwrap();
    std::fs::write(outside.join("wolf.toml"), card("Wolf", "Creature", "{G}")).unwrap();
    std::fs::write(outside.join("more/elk.toml"), card("Elk", "Creature", "{G}")).unwrap();
    let cards = dir.path().join("swe/card");
    std::os::unix::fs::symlink(outside.join("wolf.toml"), cards.join("wolf.toml")).unwrap();
    std::os::unix::fs::symlink(outside.join("more"), cards.join("more")).unwrap();
    std::os::unix::fs::symlink(cards.join("bear.toml"), cards.join("bruin.toml")).unwrap();
    let pool = Pool::load(&sets, &codes(&["SWE"]));
    let keys: Vec<&String> = pool.cards.keys().collect();
    assert_eq!(keys, ["SWE:bear", "SWE:bruin", "SWE:goblin", "SWE:shock"]);
}

/// A Magic set from Scryfall (marked in its `set.toml`, with a receipt).
#[cfg(unix)]
fn magic_sets() -> (tempfile::TempDir, Sets, PathBuf) {
    let big = crate::fixtures::big_library_with_own(&crate::fixtures::Spec::of(1, 5), &[0]);
    let root = big.roots[0].clone();
    (big.dir, big.sets, root)
}

/// A Magic set is checked by its card folder's listing, inodes and all,
/// and its `set.toml` and receipt: a card written anew and renamed over the
/// old one (as the importer's updates write them), one added or taken
/// away, and a new receipt, each show with every time put back; and no
/// card file is read to check, in the window after a read or past it.
#[cfg(unix)]
#[test]
fn a_magic_set_is_checked_by_its_listing_not_its_cards() {
    use crate::folders::test_clock::{ahead, pin};
    let (_dir, sets, root) = magic_sets();
    let codes = codes(&["M000"]);
    let cards = root.join("card");
    let files = crate::project::card_files(&root);
    let tick = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
    let put_back = || {
        crate::folders::test_clock::set_folder_times(&cards, tick);
        for file in crate::project::card_files(&root) {
            std::fs::File::options().write(true).open(&file).unwrap().set_modified(tick).unwrap();
        }
    };
    pin();
    put_back();
    let pool = Pool::load(&sets, &codes);
    assert_eq!(pool.cards.len(), 5);
    let before = content_reads();
    assert!(!pool.is_stale(&sets));
    ahead(crate::folders::COARSE_WINDOW);
    assert!(!pool.is_stale(&sets));
    assert_eq!(content_reads(), before, "no card file read to check");

    // Written anew, the same bytes even, and renamed over the old one.
    let new = cards.join(".update.toml");
    std::fs::copy(&files[0], &new).unwrap();
    std::fs::rename(&new, &files[0]).unwrap();
    put_back();
    assert!(pool.is_stale(&sets), "a card written anew");
    let pool = pool.reload(&sets, &codes);
    assert!(!pool.is_stale(&sets));

    std::fs::remove_file(&files[1]).unwrap();
    put_back();
    assert!(pool.is_stale(&sets), "a card taken away");
    let pool = pool.reload(&sets, &codes);

    let receipt = crate::magic_set::managed::private_file(&root);
    let bytes = std::fs::read(&receipt).unwrap();
    crate::project::atomic_write_bytes(&receipt, &bytes).unwrap();
    std::fs::File::options().write(true).open(&receipt).unwrap().set_modified(tick).unwrap();
    assert!(pool.is_stale(&sets), "the receipt written anew");
}

/// A person's own set checked in the window after a read hashes its card
/// files again (the times can't tell yet); a Magic set's doesn't.
#[cfg(unix)]
#[test]
fn only_own_sets_are_read_again_in_the_window() {
    crate::folders::test_clock::pin();
    let (_dir, sets) = two_sets();
    let pool = Pool::load(&sets, &codes(&["SWE", "NOR"]));
    let before = content_reads();
    assert!(!pool.is_stale(&sets));
    assert_eq!(content_reads() - before, 2, "both own sets, once each");
}

/// A set whose cards are read the window after its times (as a big pool's
/// are) is settled as it is read: no check reads its cards again, in the
/// window or past it. One read sooner is checked once past it, as before.
#[cfg(unix)]
#[test]
fn a_set_read_the_window_after_its_times_reads_nothing_again_to_check() {
    use crate::folders::test_clock::{ahead, pin};
    use crate::play::pool::READ_LATE;
    let (dir, sets) = two_sets();
    pin();
    READ_LATE.with(|late| late.set(crate::folders::COARSE_WINDOW));
    let pool = Pool::load(&sets, &codes(&["SWE", "NOR"]));
    READ_LATE.with(|late| late.set(std::time::Duration::ZERO));
    let before = content_reads();
    assert!(!pool.is_stale(&sets));
    ahead(crate::folders::COARSE_WINDOW);
    assert!(!pool.is_stale(&sets));
    assert_eq!(content_reads(), before, "nothing read again");
    write_later(&dir.path().join("swe/card/shock.toml"), &card("Shock", "Instant", "{G}"));
    assert!(pool.is_stale(&sets), "a change still shows by its time");
}

/// A double-faced card in English with Swedish and German translations of
/// both sides.
fn in_three_languages(name: &str, sv: &str, de: &str) -> String {
    format!(
        "name = \"{name}\"\ntype_line = \"Creature\"\nlayout = \"transform\"\n\n[lang.de]\nname = \"{de}\"\n\n\
         [lang.sv]\nname = \"{sv}\"\n\n[[faces]]\nname = \"{name} Back\"\n\n[faces.lang.de]\nname = \"{de} Rücken\"\n\n\
         [faces.lang.sv]\nname = \"{sv} Baksida\"\n"
    )
}

/// SWE in Swedish (a bear in Swedish and German, a shock in German only)
/// and NOR in English (a troll in Swedish and German).
fn sets_in_swedish_and_english() -> (tempfile::TempDir, Sets) {
    let (dir, library) = library();
    let shock = format!("{}\n[lang.de]\nname = \"Schock\"\n", card("Shock", "Instant", "{R}"));
    let swe_cards = [("bear", in_three_languages("Bear", "Björn", "Bär")), ("shock", shock)];
    let swe = make_set(&dir.path().join("swe"), "Swedish Tales", "SWE", "language = \"sv\"\n", &swe_cards);
    let troll = in_three_languages("Troll", "Troll på svenska", "Troll auf Deutsch");
    let nor = make_set(&dir.path().join("nor"), "Norse", "NOR", "", &[("troll", troll)]);
    let (sets, ..) =
        library.register(&[candidate(&swe, "Swedish Tales", "SWE"), candidate(&nor, "Norse", "NOR")]).unwrap();
    (dir, sets)
}

fn languages(lang: &std::collections::BTreeMap<String, crate::lang::Translation>) -> Vec<&str> {
    lang.keys().map(String::as_str).collect()
}

/// A pool's card keeps its English text and its translation into its set's
/// language, on each face, and no other; without one in that language,
/// English alone; in a set in English, no translation. The files keep them
/// all. So a search finds a card of the Swedish set by its English or
/// Swedish name, never by its German one.
#[test]
fn a_pool_keeps_each_cards_translation_into_its_sets_language_only() {
    use crate::filter::{CardFilter, Facts};
    let (dir, sets) = sets_in_swedish_and_english();
    for pool in [Pool::load(&sets, &codes(&["SWE", "NOR"])), Pool::load_unstamped(&sets, &codes(&["SWE", "NOR"]))] {
        let bear = pool.get("SWE:bear").unwrap();
        assert_eq!((languages(&bear.lang), languages(&bear.faces[0].lang)), (vec!["sv"], vec!["sv"]));
        assert_eq!(bear.lang["sv"].name.as_deref(), Some("Björn"));
        assert_eq!(bear.faces[0].lang["sv"].name.as_deref(), Some("Björn Baksida"));
        assert!(pool.get("SWE:shock").unwrap().lang.is_empty(), "no Swedish: English only");
        let troll = pool.get("NOR:troll").unwrap();
        assert!(troll.lang.is_empty() && troll.faces[0].lang.is_empty(), "a set in English");
        let finds =
            |text: &str| CardFilter { text: text.into(), ..CardFilter::default() }.matches(bear, Facts::default());
        assert!(finds("Björn") && finds("Bear") && finds("baksida"));
        assert!(!finds("Bär") && !finds("Rücken"), "German is gone");
    }
    let file = std::fs::read_to_string(dir.path().join("swe/card/bear.toml")).unwrap();
    assert!(file.contains("[lang.de]") && file.contains("[faces.lang.de]"), "the file keeps them");
}

/// A set's language changed (its `set.toml`) makes the pool stale for that
/// set alone, and a reload keeps its cards' translations into the new one.
#[test]
fn a_sets_language_changed_reads_its_cards_again_in_it() {
    let (dir, sets) = sets_in_swedish_and_english();
    let pool = Pool::load(&sets, &codes(&["SWE", "NOR"]));
    assert!(!pool.is_stale(&sets));
    write_later(&dir.path().join("swe/set.toml"), "name = \"Swedish Tales\"\ncode = \"SWE\"\nlanguage = \"de\"\n");
    assert!(pool.is_stale(&sets));
    assert_eq!(pool.stale_sets(&sets), ["SWE"]);
    let again = pool.reload(&sets, pool.codes());
    assert_eq!(languages(&again.get("SWE:bear").unwrap().lang), ["de"]);
    assert_eq!(again.get("SWE:shock").unwrap().lang["de"].name.as_deref(), Some("Schock"));
    assert!(shared(&pool, &again, "NOR:troll"), "the other set as it was");
    assert!(!again.is_stale(&sets));
}
