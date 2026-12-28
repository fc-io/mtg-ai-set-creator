use super::*;
use crate::print_run::generate::generate_text;
use std::fs;

const FORMATS: [Format; 3] = [Format::Booster, Format::Sealed, Format::Arena];

/// A set of so many rares, uncommons and commons, and nothing else.
fn set(rares: usize, uncommons: usize, commons: usize) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for folder in ["card", "print runs", "boosters"] {
        fs::create_dir(dir.path().join(folder)).unwrap();
    }
    fs::write(dir.path().join("set.toml"), "name='Test'\ncode='TST'").unwrap();
    for (rarity, n) in [("rare", rares), ("uncommon", uncommons), ("common", commons)] {
        for i in 0..n {
            card(dir.path(), &format!("{rarity}{i}"), &format!("name='{rarity} {i}'\nrarity='{rarity}'"));
        }
    }
    dir
}

fn card(root: &Path, stem: &str, text: &str) {
    fs::write(root.join(format!("card/{stem}.toml")), text).unwrap();
}

fn run(root: &Path, stem: &str, name: &str, cards: &str) {
    let text = format!("kind='print-run'\nname='{name}'\n[sheet]\norder='list'\ncards=[{cards}]");
    fs::write(print_run::run_path(root, stem), text).unwrap();
}

fn booster(root: &Path, slots: &str, sources: &str) {
    let text =
        format!("kind='draft-booster'\nname='Night'\n[booster]\ncount=24\nslots=[{slots}]\n[sources]\n{sources}");
    fs::write(print_run::path(root, Folder::Boosters, "night"), text).unwrap();
}

const NIGHT: Option<(&str, bool)> = Some(("night", true));
const PILE: Option<(&str, bool)> = Some((ALL_RUNS, false));

/// The reasons, checked: none exactly when the deal works, and each in
/// plain words with something to do.
fn why(root: &Path, source: Option<(&str, bool)>, size: usize, format: Format) -> Vec<Blocker> {
    let found = blockers(root, source, None, size, format);
    let works = source.is_some_and(|(name, recipe)| {
        supply::deal_from(root, supply::set_cards(root), name, recipe, None, size, format).is_ok()
    });
    assert_eq!(found.is_empty(), works, "{format:?}: {found:?}");
    let folder = root.file_name().unwrap().to_string_lossy();
    for reason in &found {
        for text in [reason.what(), reason.todo()] {
            assert!(text.ends_with('.') && text.starts_with(char::is_uppercase), "{text}");
            for raw in [".toml", "TomlError", "print runs/", "boosters/", "TOML", "[sources]", "eligible", &*folder] {
                assert!(!text.contains(raw), "{raw} in {text}");
            }
        }
    }
    found
}

fn one(found: Vec<Blocker>) -> Blocker {
    assert_eq!(found.len(), 1, "{found:?}");
    found.into_iter().next().unwrap()
}

#[test]
fn a_set_that_is_gone_unreadable_or_empty_says_so() {
    let dir = set(0, 0, 0);
    let root = dir.path();
    for format in FORMATS {
        let found = why(root, None, 15, format);
        assert_eq!(found, [Blocker::NoCards { tokens: 0, unreadable: 0 }, Blocker::NoPrintRuns]);
        assert_eq!(found[0].what(), "The set has no cards yet.");
        assert_eq!((found[0].fix(), found[1].fix()), (Fix::SetPage, Fix::NewBoosters));
    }
    card(root, "t", "name='T'\nlayout='token'");
    assert_eq!(why(root, None, 15, Format::Sealed)[0].what(), "The set has no cards to put in packs, only 1 token.");
    card(root, "bad", "name=");
    assert_eq!(why(root, None, 15, Format::Sealed)[0].what(), "None of the set's cards can be read (1 file).");
    run(root, "all", "All", "'bad'");
    let found = why(root, PILE, 15, Format::Booster);
    assert!(matches!(found[..], [Blocker::NoCards { .. }]), "{found:?}");

    card(root, "a", "name='A'");
    fs::write(root.join("set.toml"), "name=").unwrap();
    let found = why(root, None, 15, Format::Arena);
    assert_eq!(found[0].what(), "The set's settings can't be read: line 1: “name” has no value after its “=”.");
    assert_eq!(found[0].fix(), Fix::OpenSettings(root.join("set.toml"), Some(1)));
    fs::remove_file(root.join("set.toml")).unwrap();
    let gone = one(why(root, None, 15, Format::Arena));
    assert_eq!((&gone, gone.fix()), (&Blocker::SetGone, Fix::OpenSet));
    assert!(instead(root, None, None, 15, Format::Arena).is_empty());
}

#[test]
fn cards_without_print_runs_need_boosters() {
    let dir = set(1, 1, 1);
    let found = one(why(dir.path(), None, 15, Format::Booster));
    assert_eq!((&found, found.fix()), (&Blocker::NoPrintRuns, Fix::NewBoosters));
}

#[test]
fn too_few_of_a_rarity_says_how_many_and_sizing_the_runs_is_enough() {
    let dir = set(3, 6, 12);
    let root = dir.path();
    run(root, "r", "Rares", "'8 rare0','8 rare1','8 rare2'");
    run(root, "u", "Uncommons", "'uncommon0','uncommon1','uncommon2','uncommon3','uncommon4','uncommon5'");
    let commons: Vec<String> = (0..12).map(|i| format!("'5 common{i}'")).collect();
    run(root, "c", "Commons", &commons.join(","));
    booster(root, "'rare','uncommon 3','common 10'", "rare='r'\nuncommon='u'\ncommon='c'");

    // Both rarities short, each with its own numbers.
    let found = why(root, NIGHT, 15, Format::Booster);
    let words: Vec<String> = found.iter().map(Blocker::what).collect();
    assert_eq!(
        words,
        [
            "Too few uncommons: a Booster draft opens 24 packs (3 for each of 8 players) with 3 uncommons in each, so \
             it needs 72 copies. The print run u has 6.",
            "Too few commons: a Booster draft opens 24 packs (3 for each of 8 players) with 10 commons in each, so \
             it needs 240 copies. The print run c has 60.",
        ]
    );
    let sealed = one(why(root, NIGHT, 15, Format::Sealed));
    assert_eq!(
        sealed.what(),
        "Too few uncommons: Sealed opens 6 packs with 3 uncommons in each, so it needs 18 copies. The print run u has 6."
    );
    // One button for both, with what it does said once.
    let together = answers(&found);
    assert_eq!((together.len(), together[0].what.len()), (1, 2), "{together:?}");
    assert_eq!(together[0].todo, found[0].todo());
    let Fix::SizeRuns(file, 24) = found[0].fix() else { panic!("{:?}", found[0].fix()) };
    assert_eq!(file.name, "night");
    assert!(why(root, NIGHT, 15, Format::Arena).is_empty(), "Arena needs only three different cards");
    // Sealed doesn't work either; a pile in smaller packs, and Arena, do.
    let other = instead(root, NIGHT, None, 15, Format::Booster);
    let offered: Vec<_> = other.iter().map(|i| (i.format, i.source.0.as_str(), i.size)).collect();
    assert_eq!(offered, [(Format::Arena, "night", 15)], "90 copies are too few for a pile of 24 packs");
    let other = instead(root, NIGHT, None, 15, Format::Sealed);
    let offered: Vec<_> = other.iter().map(|i| (i.format, i.source.0.as_str(), i.size)).collect();
    assert_eq!(offered, [(Format::Sealed, ALL_RUNS, 15), (Format::Arena, "night", 15)]);

    // What the button does: then it starts, with no new card.
    let text = fs::read_to_string(&file.path).unwrap();
    let sized = print_run::sizing::size(root, &text, 24, &print_run::generate::set_cards(root)).unwrap();
    for (path, text) in &sized.runs {
        fs::write(path, text).unwrap();
    }
    fs::write(&file.path, &sized.boosters).unwrap();
    for format in FORMATS {
        assert!(why(root, NIGHT, 15, format).is_empty(), "{format:?}");
    }
}

#[test]
fn a_rarity_the_set_lacks_needs_cards_before_copies() {
    let dir = set(3, 0, 12);
    let root = dir.path();
    run(root, "all", "Everything", "'24 rare0','90 common0','90 common1','90 common2'");
    booster(root, "'rare','uncommon 3','common 10'", "rare='all'\ncommon='all'");
    let found = one(why(root, NIGHT, 15, Format::Booster));
    assert!(found.what().contains("so it needs 72 uncommons"), "{}", found.what());
    assert!(found.todo().starts_with("The set has no uncommons yet"), "{}", found.todo());
    assert_eq!(found.fix(), Fix::SetPage);
    // A run chosen for them that has none: sizing would print nothing, so
    // the way is to choose another.
    card(root, "u", "name='U'\nrarity='uncommon'");
    booster(root, "'rare','uncommon 3','common 10'", "rare='all'\ncommon='all'\nuncommon='all'");
    let found = one(why(root, NIGHT, 15, Format::Booster));
    assert!(found.what().ends_with("The print run all has 0."), "{}", found.what());
    assert_eq!(found.todo(), "Open night and choose a print run that has uncommons under Sources.");
    assert!(matches!(found.fix(), Fix::Open(..)));
    // Two of them: one sentence for both.
    booster(root, "'rare','uncommon 3','common 10'", "rare='none'\ncommon='all'\nuncommon='none'");
    run(root, "none", "None", "'9 common0'");
    let both = answers(&why(root, NIGHT, 15, Format::Booster));
    assert_eq!(both.len(), 1, "{both:?}");
    assert_eq!(
        both[0].todo,
        "Open night and choose print runs with enough rares/mythics and uncommons under Sources, or print more \
         sheets of those it has."
    );
    booster(root, "'rare','uncommon 3','common 10'", "rare='all'\ncommon='all'");
    // With uncommons in the set, the missing run is made.
    let found = one(why(root, NIGHT, 15, Format::Booster));
    assert!(matches!(found.fix(), Fix::SizeRuns(..)), "{found:?}");
}

#[test]
fn slots_that_share_a_run_and_run_it_out_say_at_which_pack() {
    let dir = set(1, 1, 4);
    let root = dir.path();
    run(root, "all", "Everything", "'60 common0','60 common1'");
    booster(root, "'common 4','wildcard 2'", "common='all'\nwildcard='all'");
    let found = one(why(root, NIGHT, 15, Format::Booster));
    assert_eq!(
        found.what(),
        "The print runs of the booster file night run out of cards: a Booster draft opens 24 packs (3 for each of 8 \
         players), and pack 21 gets only 0 of its 6. Several kinds of card in a pack share the same print runs."
    );
    assert!(matches!(found.fix(), Fix::SizeRuns(..)), "{found:?}");
}

#[test]
fn a_pile_too_small_offers_smaller_packs_then_other_formats() {
    let dir = set(0, 0, 4);
    let root = dir.path();
    run(root, "all", "Everything", "'100 common0','100 common1','50 common2'");
    let found = one(why(root, PILE, 15, Format::Booster));
    assert_eq!(
        found.what(),
        "Too few cards: a Booster draft opens 24 packs (3 for each of 8 players) of 15 cards, so it needs 360 copies. \
         The set's print runs have 250, basic lands not counted."
    );
    assert_eq!(found.fix(), Fix::NewBoosters);
    let other = instead(root, PILE, None, 15, Format::Booster);
    let offered: Vec<_> = other.iter().map(|i| (i.format, i.size)).collect();
    assert_eq!(offered, [(Format::Booster, 9), (Format::Sealed, 15), (Format::Arena, 15)]);
    assert!(why(root, PILE, 9, Format::Booster).is_empty());
}

#[test]
fn arena_needs_three_different_cards() {
    let dir = set(0, 0, 2);
    let root = dir.path();
    run(root, "all", "Everything", "'400 common0','400 common1'");
    let found = one(why(root, PILE, 15, Format::Arena));
    assert_eq!(
        found.what(),
        "Too few different cards: Arena offers 3 different cards at a time, and the print runs have 2."
    );
    let offered: Vec<_> = instead(root, PILE, None, 15, Format::Arena).iter().map(|i| i.format).collect();
    assert_eq!(offered, [Format::Booster, Format::Sealed]);
}

#[test]
fn files_gone_broken_or_out_of_date_are_named_and_opened() {
    let dir = set(1, 1, 1);
    let root = dir.path();
    let gone = one(why(root, NIGHT, 15, Format::Booster));
    assert_eq!(gone.what(), "The booster file night isn't there any more.");
    booster(root, "'common'", "common=['c','d']");
    run(root, "d", "Second sheet", "'99 common0'");
    let gone = one(why(root, NIGHT, 15, Format::Arena));
    assert_eq!(gone.what(), "The booster file night takes cards from the print run c, which isn't there.");
    assert!(matches!(gone.fix(), Fix::Open(file, _) if file.name == "night"));

    // Every broken file is said at once, not the first alone.
    fs::write(print_run::run_path(root, "c"), "kind='print-run'\n[sheet").unwrap();
    let text = "kind='print-run'\nname='Second sheet'\n[sheet]\norder='list'\ncards=['99 common0']";
    let (stale, _) = generate_text(root, text).unwrap();
    fs::write(print_run::run_path(root, "d"), stale.replace("99 common0'", "98 common0'")).unwrap();
    let found = why(root, NIGHT, 15, Format::Sealed);
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(found[0].what(), "The print run c can't be read: line 2: “[sheet” has no closing “]”.");
    assert_eq!(found[1].what(), "The print run d is out of date: it changed after its copies were generated.");
    assert!(matches!(found[1].fix(), Fix::Open(file, _) if file.path == print_run::run_path(root, "d")));

    fs::write(print_run::path(root, Folder::Boosters, "night"), "kind=").unwrap();
    let found = one(why(root, NIGHT, 15, Format::Sealed));
    assert_eq!(found.what(), "The booster file night can't be read: line 1: “kind” has no value after its “=”.");
}

#[test]
fn a_pack_of_too_many_cards_says_the_most() {
    let dir = set(0, 0, 1);
    let root = dir.path();
    run(root, "c", "Commons", "'999 common0'");
    booster(root, "'common 30','common 30','common 30','common 11'", "common='c'");
    let found = one(why(root, NIGHT, 15, Format::Sealed));
    assert_eq!(found.what(), "A pack of the booster file night has 101 cards. A pack can have at most 100.");
    assert!(matches!(found.fix(), Fix::Open(..)));
}

#[test]
fn cards_gone_broken_shared_or_behind_a_link_are_named() {
    let dir = set(0, 0, 1);
    let root = dir.path();
    card(root, "broken", "name=");
    for folder in ["one", "two"] {
        fs::create_dir(root.join("card").join(folder)).unwrap();
        fs::write(root.join("card").join(folder).join("twin.toml"), "name='Twin'").unwrap();
    }
    run(root, "all", "Everything", "'400 common0','gone','lost','broken','twin'");
    let found = why(root, PILE, 15, Format::Booster);
    let words: Vec<String> = found.iter().map(Blocker::what).collect();
    assert_eq!(
        words,
        [
            "The card broken on the print run all can't be read: line 1: “name” has no value after its “=”.",
            "The print run all has 2 cards that aren't in the set any more: gone, lost.",
            "The print run all names 1 card that several cards share, so it isn't clear which is meant: twin.",
        ]
    );
    assert_eq!(found[0].fix(), Fix::OpenCard(root.join("card/broken.toml"), Some(1)));
    run(root, "all", "Everything", "'400 common0'");
    assert!(why(root, PILE, 15, Format::Booster).is_empty(), "a card on no print run blocks nothing");
}

#[cfg(unix)]
#[test]
fn a_card_behind_a_link_nobody_allowed_says_where_to_allow_it() {
    let dir = set(0, 0, 1);
    let root = dir.path();
    crate::links::opened(root);
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("secret.toml"), "name='Secret'").unwrap();
    std::os::unix::fs::symlink(outside.path(), root.join("card/shared")).unwrap();
    run(root, "all", "Everything", "'400 common0','secret'");
    let found = one(why(root, PILE, 15, Format::Booster));
    assert_eq!(
        found.what(),
        "The print run all has 1 card kept outside the set, behind a link you haven't allowed: secret."
    );
    assert_eq!(found.fix(), Fix::SetPage);
}

/// The sample set starts everything; asking why costs nothing noticeable.
#[test]
fn the_sample_set_has_nothing_in_the_way() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sample-set");
    for format in FORMATS {
        assert!(why(&root, Some(("draft-night", true)), 15, format).is_empty());
        assert!(why(&root, PILE, 15, format).is_empty());
    }
}
