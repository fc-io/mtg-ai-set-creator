use std::collections::{HashMap, HashSet};

use super::boosters::{self, Slot};
use super::*;
use crate::card::Card;

fn card(name: &str, rarity: &str, types: &str) -> Card {
    Card::from_toml(&format!(
        "name = \"{name}\"\ntype_line = \"{types}\"\nrarity = \"{rarity}\"\nmana_cost = \"{{R}}\"\n"
    ))
    .unwrap()
}

/// A set: `m` mythics, `r` rares, `u` uncommons, `c` commons, and the
/// five basic lands when `basics`; file names `m0`, `r3`, … by name.
fn set(m: usize, r: usize, u: usize, c: usize, basics: bool) -> Vec<SetCard> {
    let mut cards = Vec::new();
    for (prefix, rarity, n) in [("m", "mythic", m), ("r", "rare", r), ("u", "uncommon", u), ("c", "common", c)] {
        for i in 0..n {
            let name = format!("{prefix}{i:02}");
            cards.push(SetCard::new(name.clone(), card(&name, rarity, "Instant")));
        }
    }
    if basics {
        for land in ["Plains", "Island", "Swamp", "Mountain", "Forest"] {
            cards.push(SetCard::new(land.to_lowercase(), card(land, "common", &format!("Basic Land — {land}"))));
        }
    }
    cards.sort_by(|a, b| a.name.cmp(&b.name));
    cards
}

fn recipe(text: &str) -> Recipe {
    let (run, problems) = Run::parse(text).unwrap();
    assert_eq!(problems, [], "{text}");
    run.recipe
}

fn rarity_of<'a>(cards: &'a [SetCard], name: &str) -> &'a str {
    let card = &cards.iter().find(|c| c.name == name).unwrap().card;
    if super::rarity::is_basic_land(card) { "land" } else { crate::filter::rarity_key(card.rarity()) }
}

fn rarities(cards: &[SetCard], group: &Group) -> Vec<String> {
    group.cards.iter().map(|line| rarity_of(cards, &line.card).to_string()).collect()
}

#[test]
fn every_booster_kind_has_its_slots() {
    let cards = set(10, 30, 40, 80, true);
    let play = generate(&recipe("kind = \"play-booster\"\nseed = 3\n[booster]\ncount = 5\n"), &cards);
    assert_eq!(play.groups.len(), 5);
    for group in &play.groups {
        assert_eq!(group.cards.len(), 14);
        let r = rarities(&cards, group);
        assert!(r[0] == "rare" || r[0] == "mythic");
        assert_eq!(&r[1..4], ["uncommon"; 3]);
        assert_eq!(&r[4..10], ["common"; 6]);
        assert_eq!(r[11], "land");
        assert!(group.cards[13].foil && group.cards.iter().filter(|l| l.foil).count() == 1);
    }
    let draft = generate(&recipe("kind = \"draft-booster\"\n[booster]\ncount = 4\n"), &cards);
    for group in &draft.groups {
        let r = rarities(&cards, group);
        assert_eq!(r.len(), 15);
        assert_eq!(&r[1..4], ["uncommon"; 3]);
        assert_eq!(&r[4..14], ["common"; 10]);
        assert_eq!(r[14], "land");
        // Foils are off by default.
        assert!(group.cards.iter().all(|l| !l.foil));
    }
    let classic =
        generate(&recipe("kind = \"classic-booster\"\n[booster]\ncount = 4\nmythics = \"exclude\"\n"), &cards);
    for group in &classic.groups {
        let r = rarities(&cards, group);
        assert_eq!(r.len(), 15);
        assert_eq!(r[0], "rare");
        assert_eq!(&r[4..], ["common"; 11]);
    }
    // Time Spiral: a special slot after the rare.
    let mut ts = set(0, 10, 20, 40, false);
    for i in 0..10 {
        ts.push(SetCard::new(format!("t{i}"), card(&format!("T{i}"), "special", "Instant")));
    }
    let spiral = generate(&recipe("kind = \"classic-booster\"\n[booster]\ncount = 3\nspecial_slot = true\n"), &ts);
    for group in &spiral.groups {
        let r = rarities(&ts, group);
        assert_eq!(r.len(), 15);
        assert_eq!(&r[..2], ["rare", "special"]);
        assert_eq!(&r[5..], ["common"; 10]);
    }
    // A slots override for any kind.
    let custom =
        recipe("kind = \"draft-booster\"\n[booster]\ncount = 2\nslots = [\"rare\", \"uncommon 2\", \"common 3\"]\n");
    assert_eq!(
        custom.booster.slots,
        [Slot::RareOrMythic, Slot::Uncommon, Slot::Uncommon, Slot::Common, Slot::Common, Slot::Common]
    );
    for group in &generate(&custom, &cards).groups {
        assert_eq!(rarities(&cards, group).len(), 6);
    }
}

#[test]
fn no_card_twice_in_a_booster() {
    let cards = set(3, 6, 8, 12, true);
    let run = recipe(
        "kind = \"play-booster\"\nseed = 9\n[booster]\ncount = 50\n[extras]\nproxies = 2\nproxy_cards = \"rare+\"\n",
    );
    for group in generate(&run, &cards).groups {
        let names: Vec<&str> = group.cards.iter().map(|l| l.card.as_str()).collect();
        let distinct: HashSet<&&str> = names.iter().collect();
        assert_eq!(distinct.len(), names.len(), "{names:?}");
    }
}

#[test]
fn mythics_come_as_on_a_rare_sheet() {
    // 60 rares and 20 mythics: a mythic 20 / (120 + 20) = 1 in 7.
    let cards = set(20, 60, 10, 20, true);
    let mut run = recipe("kind = \"draft-booster\"\nseed = 1\n");
    run.booster.count = 4000;
    let mythics =
        generate(&run, &cards).groups.iter().filter(|g| rarity_of(&cards, &g.cards[0].card) == "mythic").count();
    let rate = mythics as f64 / 4000.;
    assert!((rate - 1. / 7.).abs() < 0.015, "{rate}");
    // Classic boosters draw mythics as rares: 20 / 80.
    let mut classic = recipe("kind = \"classic-booster\"\nseed = 1\n");
    classic.booster.count = 4000;
    let mythics =
        generate(&classic, &cards).groups.iter().filter(|g| rarity_of(&cards, &g.cards[0].card) == "mythic").count();
    assert!((mythics as f64 / 4000. - 0.25).abs() < 0.02);
}

#[test]
fn generation_is_deterministic_per_seed() {
    let cards = set(4, 10, 15, 30, true);
    for text in [
        "kind = \"play-booster\"\nseed = 77\n",
        "kind = \"sealed\"\nseed = 77\n[sealed]\nplayers = 2\nboosters = 3\nbooster = \"draft-booster\"\n",
        "kind = \"pool\"\nseed = 77\n",
    ] {
        let run = recipe(text);
        assert_eq!(generate(&run, &cards), generate(&run, &cards));
        let other = Recipe { seed: 78, ..run.clone() };
        assert_ne!(generate(&run, &cards), generate(&other, &cards), "{text}");
    }
}

#[test]
fn sealed_groups_boosters_by_player() {
    let cards = set(4, 10, 15, 30, true);
    let run = recipe("kind = \"sealed\"\n[sealed]\nplayers = 3\nboosters = 2\nbooster = \"draft-booster\"\n");
    let groups = generate(&run, &cards).groups;
    assert_eq!(groups.len(), 6);
    assert_eq!(groups[3].label, "Player 2 · Booster 2");
    assert!(groups.iter().all(|g| g.cards.len() == 15));
}

#[test]
fn extras_spread_evenly() {
    let cards = set(4, 10, 15, 30, true);
    let run = recipe(
        "kind = \"play-booster\"\n[booster]\ncount = 10\n[extras]\nbasic_lands = 1\nproxies = 1\nproxy_cards = [\"m00\", \"m01\"]\n",
    );
    let groups = generate(&run, &cards).groups;
    let mut lands: HashMap<String, usize> = HashMap::new();
    let mut proxies: HashMap<String, usize> = HashMap::new();
    for group in &groups {
        assert_eq!(group.cards.len(), 16);
        let land = &group.cards[14];
        assert_eq!(land.extra, Some(Extra::Land));
        *lands.entry(land.card.clone()).or_default() += 1;
        let proxy = &group.cards[15];
        assert_eq!(proxy.extra, Some(Extra::Proxy));
        *proxies.entry(proxy.card.clone()).or_default() += 1;
    }
    assert_eq!(lands.len(), 5);
    assert!(lands.values().all(|&n| n == 2));
    assert_eq!(proxies, HashMap::from([("m00".into(), 5), ("m01".into(), 5)]));
    // A filter draws from the rarities it names.
    let rare =
        recipe("kind = \"play-booster\"\n[booster]\ncount = 20\n[extras]\nproxies = 2\nproxy_cards = \"mythic\"\n");
    for group in generate(&rare, &cards).groups {
        let extras: Vec<&CopyLine> = group.cards.iter().filter(|l| l.extra.is_some()).collect();
        assert_eq!(extras.len(), 2);
        assert!(extras.iter().all(|l| rarity_of(&cards, &l.card) == "mythic"));
    }
    // No basics: a note, and none added.
    let none = set(4, 10, 15, 30, false);
    let generation =
        generate(&recipe("kind = \"play-booster\"\n[booster]\ncount = 2\n[extras]\nbasic_lands = 2\n"), &none);
    assert!(generation.groups.iter().all(|g| g.cards.iter().all(|l| l.extra.is_none())));
    assert!(generation.notes[0].contains("no"));
}

#[test]
fn playset_pool_and_proxies_print_their_copies() {
    let cards = set(1, 2, 2, 3, true);
    let playset = generate(&recipe("kind = \"playset\"\n[counts]\nm00 = 1\n"), &cards);
    assert_eq!(playset.groups.len(), 1);
    let lines: Vec<String> = playset.groups[0].cards.iter().map(|l| l.to_string()).collect();
    assert_eq!(lines, ["4 c00", "4 c01", "4 c02", "m00", "4 r00", "4 r01", "4 u00", "4 u01"]);
    let with_lands = generate(&recipe("kind = \"playset\"\n[playset]\nbasic_lands = 2\norder = \"rarity\"\n"), &cards);
    let lines: Vec<String> = with_lands.groups[0].cards.iter().map(|l| l.to_string()).collect();
    assert_eq!(&lines[..3], ["4 m00", "4 r00", "4 r01"]);
    assert_eq!(lines.len(), 13);
    let pool = generate(&recipe("kind = \"pool\"\nseed = 4\n"), &cards);
    assert_eq!(pool.groups[0].copies(), 1 + 2 + 2 * 2 + 3 * 6);
    let proxies = generate(&recipe("kind = \"proxies\"\n[proxies]\ncards = [\"2 u00\", \"r01\"]\n"), &cards);
    let lines: Vec<String> = proxies.groups[0].cards.iter().map(|l| l.to_string()).collect();
    assert_eq!(lines, ["2 u00", "r01"]);
    let all = generate(&recipe("kind = \"proxies\"\n[proxies]\nall = 1\n"), &cards);
    assert_eq!(all.groups[0].copies(), 13);
}

#[test]
fn art_versions_cycle_and_are_written_out() {
    let mut cards = set(0, 0, 0, 2, false);
    cards[0].arts = vec![vec![1, 3]];
    let playset = generate(&recipe("kind = \"playset\"\n[playset]\ncopies = 3\n"), &cards);
    let lines: Vec<String> = playset.groups[0].cards.iter().map(|l| l.to_string()).collect();
    // A run of copies from the first: one compact line, cycling.
    assert_eq!(lines, ["3 c00", "3 c01"]);
    let striped = generate(&recipe("kind = \"pool\"\n[pool]\ncommon = 3\n"), &cards);
    let c00: Vec<String> = striped.groups[0].cards.iter().filter(|l| l.card == "c00").map(|l| l.to_string()).collect();
    assert_eq!(c00, ["c00 v1", "c00 v3", "c00 v1"]);
    let boosters = generate(&recipe("kind = \"play-booster\"\n[booster]\ncount = 1\n"), &cards);
    assert!(boosters.groups[0].cards.iter().any(|l| l.card == "c00" && l.art == Some(1)));
}

const RUN: &str = "# Draft night\nname = \"Draft night\"\nkind = \"play-booster\" # comment\nseed = 5\n\n[booster]\ncount = 2\n\n[print]\npaper = \"letter\"\n";

#[test]
fn files_round_trip_and_keep_comments() {
    let cards = set(2, 4, 6, 12, true);
    let (run, problems) = Run::parse(RUN).unwrap();
    assert!(problems.is_empty());
    assert_eq!((run.recipe.kind, run.recipe.booster.count, run.print.paper), (Kind::PlayBooster, 2, Paper::Letter));
    assert!(run.generated.is_none());
    let generation = generate(&run.recipe, &cards);
    let generated = Generated { recipe: run.hash.clone(), edited: false, groups: generation.groups };
    let text = edit::set_generated(RUN, &generated).unwrap();
    assert!(text.starts_with(RUN.trim_end()));
    let (again, problems) = Run::parse(&text).unwrap();
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(again.generated.as_ref(), Some(&generated));
    assert!(!again.out_of_date());
    // [print] doesn't change the recipe; the rest does.
    let paper = edit::set_print(&text, &PrintSettings::default()).unwrap();
    assert!(!Run::parse(&paper).unwrap().0.out_of_date());
    assert!(paper.contains("# comment"));
    let more = edit::set_value(&text, &["booster", "count"], edit::int(3)).unwrap();
    let (more, _) = Run::parse(&more).unwrap();
    assert!(more.out_of_date());
    assert_eq!(more.generated, Some(generated.clone()));
    // Comments and key order don't change the hash.
    let reordered = "seed = 5\nkind = \"play-booster\"\nname = \"Draft night\"\n[booster]\ncount = 2 # two\n";
    assert_eq!(recipe_hash(reordered), Some(run.hash.clone()));
    // A hand edit marks the print edited.
    let edited = edit::edit_generated(&text, |g| _ = g.groups[0].cards.remove(0)).unwrap();
    let (edited, _) = Run::parse(&edited).unwrap();
    assert!(edited.generated.unwrap().edited);
}

#[test]
fn kinds_switch_and_new_runs_parse() {
    for kind in Kind::ALL {
        let text = edit::new_run_text("Test", kind, 1, 24, &PrintSettings::default());
        let (run, problems) = Run::parse(&text).unwrap();
        assert!(problems.is_empty(), "{kind:?}: {problems:?}");
        assert_eq!(run.recipe.kind, kind);
        let switched = edit::set_kind(RUN, kind).unwrap();
        let (run, problems) = Run::parse(&switched).unwrap();
        assert!(problems.is_empty(), "{kind:?}: {problems:?}");
        assert_eq!(run.recipe.kind, kind);
        // [print] stays last of the recipe.
        assert!(switched.trim_end().ends_with("paper = \"letter\""), "{switched}");
    }
}

#[test]
fn renames_and_deletions_reach_every_list() {
    let text = "kind = \"proxies\"\nexclude = [\"bolt\"]\n[proxies]\ncards = [\"2 bolt\", # good\n \"elf\"]\n\
                [counts]\nbolt = 1\n[extras]\nproxy_cards = [\"bolt\"]\n";
    let cards = vec![
        SetCard::new("bolt", card("Bolt", "common", "Instant")),
        SetCard::new("elf", card("Elf", "common", "Creature")),
    ];
    let (run, _) = Run::parse(text).unwrap();
    let generated = Generated { recipe: run.hash, edited: false, groups: generate(&run.recipe, &cards).groups };
    let text = edit::set_generated(text, &generated).unwrap();
    let renamed = edit::rename_card(&text, "bolt", "shock").unwrap();
    assert!(!renamed.contains("bolt"), "{renamed}");
    assert!(renamed.contains("\"2 shock\", # good"));
    assert_eq!(Run::parse(&renamed).unwrap().0.recipe.counts, [("shock".to_string(), 1)]);
    let removed = edit::remove_card(&renamed, "shock").unwrap();
    assert!(!removed.contains("shock"), "{removed}");
    assert!(edit::remove_card(&removed, "shock").is_none());
}

#[test]
fn checks_say_what_is_wrong() {
    let cards = set(1, 2, 2, 3, true);
    let text = "kind = \"playset\"\n";
    let (run, problems) = Run::parse(text).unwrap();
    assert_eq!(check(&run, &problems, &cards), [Warning::NotGenerated]);
    let generated = Generated { recipe: run.hash.clone(), edited: false, groups: generate(&run.recipe, &cards).groups };
    let text = edit::set_generated(text, &generated).unwrap();
    let (run, problems) = Run::parse(&text).unwrap();
    assert_eq!(check(&run, &problems, &cards), []);
    // A card gone, one added, the recipe changed.
    let mut changed = cards.clone();
    changed.retain(|c| c.name != "u00");
    changed.push(SetCard::new("u09", card("New", "uncommon", "Instant")));
    let text = edit::set_value(&text, &["playset", "copies"], edit::int(2)).unwrap();
    let (run, problems) = Run::parse(&text).unwrap();
    let warnings = check(&run, &problems, &changed);
    assert_eq!(warnings[0], Warning::OutOfDate);
    assert_eq!(warnings[1], Warning::Missing(vec!["u00".into()]));
    assert_eq!(warnings[2], Warning::Unused { cards: vec!["u09".into()], note: false });
    assert!(warnings.iter().all(|w| w.to_string().len() > 5));
    // Short boosters, and boosters' unused cards as a note.
    let tiny = set(0, 1, 1, 3, false);
    let text = "kind = \"play-booster\"\n[booster]\ncount = 1\n";
    let (run, _) = Run::parse(text).unwrap();
    let generated = Generated { recipe: run.hash.clone(), edited: false, groups: generate(&run.recipe, &tiny).groups };
    let (run, problems) = Run::parse(&edit::set_generated(text, &generated).unwrap()).unwrap();
    let warnings = check(&run, &problems, &tiny);
    assert_eq!(warnings, [Warning::Short(vec![("Booster 1".into(), 5, 14)])]);
    // Bad values are reported.
    let (_, problems) = Run::parse("kind = \"cube\"\n[booster]\ncount = 0\n").unwrap();
    assert_eq!(problems.len(), 2);
}

#[test]
fn slot_specs_read() {
    assert_eq!(Slot::parse_spec("common 3").unwrap(), vec![Slot::Common; 3]);
    assert!(Slot::parse_spec("bonus").is_err());
    assert_eq!(boosters::play_booster().len(), 14);
    assert_eq!(boosters::draft_booster().len(), 15);
    assert_eq!(boosters::classic_booster(false).len(), 15);
}

#[test]
fn a_pick_order_migrates_to_the_same_cards() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("set.toml"), "name = \"T\"\ncode = \"T\"\n").unwrap();
    std::fs::create_dir_all(root.join("card")).unwrap();
    for (name, rarity) in [("bolt", "common"), ("angel", "rare"), ("elf", "common"), ("ox", "uncommon")] {
        std::fs::write(root.join(format!("card/{name}.toml")), format!("name = \"{name}\"\nrarity = \"{rarity}\"\n"))
            .unwrap();
    }
    std::fs::write(
        root.join("pickorder.toml"),
        "cards = [\"4 bolt\", \"1 angel\", \"0 elf\", \"2 ox\"]\n[print]\npaper = \"letter\"\norder = \"sheets\"\nseed = 12\n",
    )
    .unwrap();
    assert!(migrate::needed(root));
    let migrated = migrate::migrate(root).unwrap().unwrap();
    assert!(!root.join("pickorder.toml").exists());
    assert_eq!(crate::archive::Archive::new(root).list().len(), 1);
    let (run, problems) = Run::parse(&std::fs::read_to_string(&migrated.run).unwrap()).unwrap();
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(
        (run.recipe.kind, run.recipe.proxies.order, run.print.paper),
        (Kind::Proxies, Order::Sheets, Paper::Letter)
    );
    let generated = run.generated.unwrap();
    // The same copies the old print sheets printed, in the same order.
    let list = [(4, card("bolt", "common", "")), (1, card("angel", "rare", "")), (2, card("ox", "uncommon", ""))];
    let items: Vec<(u32, Option<&Card>)> = list.iter().map(|(n, c)| (*n, Some(c))).collect();
    let old: Vec<&str> = sheets::sequence(&items, true, 12).into_iter().map(|ix| ["bolt", "angel", "ox"][ix]).collect();
    let new: Vec<&str> =
        generated.groups[0].cards.iter().flat_map(|l| std::iter::repeat_n(l.card.as_str(), l.count as usize)).collect();
    assert_eq!(new, old);
    assert!(!migrate::needed(root));
    assert!(migrate::migrate(root).unwrap().is_none());
}

#[test]
fn print_settings_read_quality_and_splitting() {
    let (run, problems) =
        Run::parse("[print]\nquality = \"high\"\njpeg_quality = 90\nsplit_every = 24\nsplit_pages = 30\n").unwrap();
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(run.print.quality, super::Quality::High);
    assert_eq!((run.print.jpeg(), run.print.split_every, run.print.split_pages), (90, 24, 30));
    // Missing: standard, its JPEG default, one file.
    let (run, _) = Run::parse("").unwrap();
    assert_eq!((run.print.quality, run.print.jpeg(), run.print.split_every), (super::Quality::Standard, 85, 0));
    let (_, problems) = Run::parse("[print]\nquality = \"ultra\"\njpeg_quality = 0\nsplit_every = -1\n").unwrap();
    assert_eq!(problems.len(), 3, "{problems:?}");
    // Written by set_print; the split key only once used, jpeg_quality only when set.
    let print = PrintSettings { quality: super::Quality::Draft, split_every: 12, ..Default::default() };
    let text = edit::set_print("[print]\npaper = \"a4\"\njpeg_quality = 70\n", &print).unwrap();
    assert!(text.contains("quality = \"draft\"") && text.contains("split_every = 12"), "{text}");
    assert!(!text.contains("jpeg_quality") && !text.contains("split_pages"), "{text}");
    // A new run says its quality and how it splits.
    let text = edit::new_run_text("T", super::Kind::Sealed, 1, 24, &PrintSettings::default());
    assert!(text.contains("quality = \"standard\"") && text.contains("split_every = 0"), "{text}");
    let text = edit::new_run_text("T", super::Kind::Pool, 1, 24, &PrintSettings::default());
    assert!(text.contains("split_pages = 0"), "{text}");
}
