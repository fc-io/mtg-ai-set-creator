//! Print runs: sheets, files, edits, checks and the pick order migration.
//! Collation, sizing and the `print/` migration: `tests_collate.rs`.

use super::boosters::{self, Slot};
use super::*;
use crate::card::Card;

pub(super) fn card(name: &str, rarity: &str, types: &str) -> Card {
    Card::from_toml(&format!(
        "name = \"{name}\"\ntype_line = \"{types}\"\nrarity = \"{rarity}\"\nmana_cost = \"{{R}}\"\n"
    ))
    .unwrap()
}

/// A set: `m` mythics, `r` rares, `u` uncommons, `c` commons, and the
/// five basic lands when `basics`; file names `m0`, `r3`, … by name.
pub(super) fn set(m: usize, r: usize, u: usize, c: usize, basics: bool) -> Vec<SetCard> {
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

pub(super) fn recipe(text: &str) -> Recipe {
    let (run, problems) = Run::parse(text).unwrap();
    assert_eq!(problems, [], "{text}");
    run.recipe
}

/// A template's run text with `sheets` sheets.
pub(super) fn template(template: Template, sheets: u32) -> String {
    templates::run_text(template.name(), template, 7, sheets, &PrintSettings::default())
}

pub(super) fn lines(group: &Group) -> Vec<String> {
    group.cards.iter().map(ToString::to_string).collect()
}

fn copies_of(generation: &generate::Generation) -> u32 {
    generation.groups.iter().map(Group::copies).sum()
}

#[test]
fn templates_put_their_cards_on_the_sheet() {
    let cards = set(2, 4, 6, 10, true);
    let made = |text: &str| generate(&recipe(text), &cards, &[]);
    // Rare sheet: each rare ×2, each mythic ×1, per sheet.
    let rare = made(&template(Template::RareMythic, 3));
    assert_eq!(copies_of(&rare), 3 * (4 * 2 + 2));
    assert!(rare.groups[0].cards.iter().all(|l| l.card.starts_with('r') || l.card.starts_with('m')));
    // Striped: no card twice in a row.
    let flat: Vec<&str> = rare.groups[0].cards.iter().map(|l| l.card.as_str()).collect();
    assert!(flat.windows(2).all(|w| w[0] != w[1]), "{flat:?}");
    assert_eq!(copies_of(&made(&template(Template::Uncommon, 2))), 12);
    assert_eq!(copies_of(&made(&template(Template::BasicLands, 4))), 20);
    // Commons A and B split the commons between them, all of them once.
    let a = made(&template(Template::CommonA, 1));
    let b = made(&template(Template::CommonB, 1));
    let mut both: Vec<String> = a.groups[0].cards.iter().chain(&b.groups[0].cards).map(|l| l.card.clone()).collect();
    assert_eq!((a.groups[0].copies(), b.groups[0].copies()), (5, 5));
    both.sort();
    assert_eq!(both, (0..10).map(|i| format!("c{i:02}")).collect::<Vec<_>>());
    // All cards 4×, by name, compact; basics not on it.
    let all = made(&template(Template::All, 1));
    assert_eq!(all.groups[0].copies(), 4 * 22);
    assert!(lines(&all.groups[0]).iter().all(|l| l.starts_with("4 ")));
    // A cube: 1 · 1 · 2 · 6.
    assert_eq!(copies_of(&made(&template(Template::Cube, 1))), 2 + 4 + 12 + 60);
}

#[test]
fn sheets_counts_and_a_partial_last_sheet() {
    let cards = set(2, 4, 0, 0, false);
    // 10 a sheet; 3 sheets cut short at 25: shared out 2 : 1.
    let text = template(Template::RareMythic, 3);
    let cut = edit::set_value(&text, &["sheet", "total"], edit::int(25)).unwrap();
    let made = generate(&recipe(&cut), &cards, &[]);
    assert_eq!(copies_of(&made), 25);
    let count = |name: &str| made.groups[0].cards.iter().filter(|l| l.card == name).map(|l| l.count).sum::<u32>();
    assert!(
        (count("r00") as i32 - 5).abs() <= 1 && (count("m00") as i32 - 2).abs() <= 1,
        "{:?}",
        lines(&made.groups[0])
    );
    // A per-card override: copies on one sheet.
    let more = edit::set_value(&text, &["counts", "m01"], edit::int(4)).unwrap();
    let made = generate(&recipe(&more), &cards, &[]);
    assert_eq!(made.groups[0].cards.iter().filter(|l| l.card == "m01").count(), 12);
    // A listed card, any rarity, in list order.
    let custom = template(Template::Custom, 2);
    let listed = edit::set_value(&custom, &["sheet", "cards"], edit::strings(&["2 r01".into(), "m00".into()])).unwrap();
    let made = generate(&recipe(&listed), &cards, &[]);
    assert_eq!(lines(&made.groups[0]), ["4 r01", "2 m00"]);
}

#[test]
fn art_versions_cycle_and_are_written_out() {
    let mut cards = set(0, 0, 0, 2, false);
    cards[0].arts = vec![vec![1, 3]];
    let all = edit::set_value(&template(Template::All, 1), &["sheet", "common"], edit::int(3)).unwrap();
    let made = generate(&recipe(&all), &cards, &[]);
    // A run of copies from the first: one compact line, cycling.
    assert_eq!(lines(&made.groups[0]), ["3 c00", "3 c01"]);
    let striped = edit::set_value(&template(Template::Common, 3), &["sheet", "order"], "sheets").unwrap();
    let made = generate(&recipe(&striped), &cards, &[]);
    let c00: Vec<String> = made.groups[0].cards.iter().filter(|l| l.card == "c00").map(|l| l.to_string()).collect();
    assert_eq!(c00, ["c00 v1", "c00 v3", "c00 v1"]);
}

const BOOSTERS: &str = "# Draft night\nname = \"Draft night\"\nkind = \"draft-booster\" # comment\nseed = 5\n\n[booster]\ncount = 2\n\n[sources]\nrare = [\"rare-sheet\"]\n\n[print]\npaper = \"letter\"\n";

#[test]
fn files_round_trip_and_keep_comments() {
    let (run, problems) = Run::parse(BOOSTERS).unwrap();
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(
        (run.recipe.kind, run.recipe.booster.count, run.print.paper),
        (Kind::DraftBooster, BoosterCount::Count(2), Paper::Letter)
    );
    assert_eq!(run.recipe.listed_sources("rare"), Some(&["rare-sheet".to_string()][..]));
    let generated = Generated {
        recipe: run.hash.clone(),
        edited: false,
        runs: vec![("rare-sheet".into(), "0badcafe".into())],
        groups: vec![Group { label: "Booster 1".into(), cards: vec![CopyLine::new("r00")] }],
    };
    let text = edit::set_generated(BOOSTERS, &generated).unwrap();
    assert!(text.starts_with(BOOSTERS.trim_end()));
    let (again, problems) = Run::parse(&text).unwrap();
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(again.generated.as_ref(), Some(&generated));
    assert!(!again.out_of_date());
    // [print] doesn't change the recipe; the rest does.
    let paper = edit::set_print(&text, &PrintSettings::default()).unwrap();
    assert!(!Run::parse(&paper).unwrap().0.out_of_date());
    assert!(paper.contains("# comment"));
    let more = edit::set_sources(&text, "common", &["common-a".into(), "common-b".into()]).unwrap();
    let (more, _) = Run::parse(&more).unwrap();
    assert!(more.out_of_date());
    assert_eq!(more.recipe.runs_used(), ["rare-sheet", "common-a", "common-b"]);
    assert!(Run::parse(&edit::set_sources(&text, "rare", &[]).unwrap()).unwrap().0.recipe.sources.is_empty());
    // Comments and key order don't change the hash.
    let reordered = "seed = 5\nkind = \"draft-booster\"\nname = \"Draft night\"\n[booster]\ncount = 2 # two\n[sources]\nrare = [\"rare-sheet\"]\n";
    assert_eq!(recipe_hash(reordered), Some(run.hash.clone()));
    // A hand edit marks the print edited.
    let edited = edit::edit_generated(&text, |g| _ = g.groups[0].cards.remove(0)).unwrap();
    assert!(Run::parse(&edited).unwrap().0.generated.unwrap().edited);
    // Fill, sealed and extras from runs read.
    let (run, problems) = Run::parse(
        "kind = \"play-booster\"\n[booster]\ncount = \"fill\"\n[sealed]\nplayers = 4\nboosters = 3\n\
         [extras]\nbasic_lands = 1\nlands_run = \"basic-lands\"\nproxy_run = \"\"\n",
    )
    .unwrap();
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(run.recipe.booster.count, BoosterCount::Fill);
    assert_eq!(run.recipe.booster_count(), Some(12), "sealed sets the count");
    assert_eq!(run.recipe.booster_label(4), "Player 2 · Booster 2");
    assert_eq!(
        (run.recipe.extras.lands_run.as_deref(), run.recipe.extras.proxy_run.as_deref()),
        (Some("basic-lands"), None)
    );
}

#[test]
fn new_files_parse_and_templates_switch() {
    for t in Template::ALL {
        let (run, problems) = Run::parse(&template(t, 2)).unwrap();
        assert!(problems.is_empty(), "{t:?}: {problems:?}");
        assert_eq!((run.recipe.kind, run.recipe.template, run.recipe.sheet.sheets), (Kind::PrintRun, t, 2));
        assert_eq!(run.recipe.sheet.copies, t.copies());
        let switched = edit::set_template(&template(Template::Custom, 1), t).unwrap();
        let (run, problems) = Run::parse(&switched).unwrap();
        assert!(problems.is_empty(), "{t:?}: {problems:?}");
        assert_eq!((run.recipe.template, run.recipe.sheet.copies), (t, t.copies()));
        assert_eq!(run.recipe.sheet.part, t.part().map_or(1, |p| p.0));
        // [print] stays last of the recipe.
        assert!(switched.trim_end().ends_with("split_pages = 0     # a PDF per this many pages; 0: one PDF"));
    }
    for kind in Kind::BOOSTERS {
        let sources = vec![("rare".to_string(), vec!["rare-sheet".to_string()])];
        for count in [Some(24), None] {
            let text = templates::booster_text("T", kind, 1, count, &sources, &PrintSettings::default());
            let (run, problems) = Run::parse(&text).unwrap();
            assert!(problems.is_empty(), "{kind:?}: {problems:?}\n{text}");
            assert_eq!((run.recipe.kind, run.recipe.booster_count()), (kind, count));
            assert!(text.contains("quality = \"standard\"") && text.contains("split_every = 0"), "{text}");
        }
    }
    // Old kinds say how to move on; bad values are reported.
    let (_, problems) = Run::parse("kind = \"pool\"\n[booster]\ncount = 0\n").unwrap();
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(problems[0].reason.contains("migrate"));
    let (_, problems) = Run::parse("[sources]\nbonus = [\"x\"]\n[sheet]\npart = 3\nparts = 2\n").unwrap();
    assert_eq!(problems.len(), 2, "{problems:?}");
}

#[test]
fn renames_and_deletions_reach_every_list() {
    let text = "kind = \"print-run\"\nexclude = [\"bolt\"]\n[sheet]\ncards = [\"2 bolt\", # good\n \"elf\"]\n\
                [counts]\nbolt = 1\n";
    let cards = vec![
        SetCard::new("bolt", card("Bolt", "common", "Instant")),
        SetCard::new("elf", card("Elf", "common", "Creature")),
    ];
    let (run, _) = Run::parse(text).unwrap();
    let generated =
        Generated { recipe: run.hash, groups: generate(&run.recipe, &cards, &[]).groups, ..Default::default() };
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
fn a_run_says_what_is_wrong() {
    let cards = set(1, 2, 2, 3, true);
    let text = template(Template::All, 1);
    let (run, problems) = Run::parse(&text).unwrap();
    assert_eq!(check(&run, &problems, &cards, &[]), [Warning::NotGenerated]);
    let generated =
        Generated { recipe: run.hash.clone(), groups: generate(&run.recipe, &cards, &[]).groups, ..Default::default() };
    let text = edit::set_generated(&text, &generated).unwrap();
    let (run, problems) = Run::parse(&text).unwrap();
    assert_eq!(check(&run, &problems, &cards, &[]), []);
    // A card gone, one added, the recipe changed.
    let mut changed = cards.clone();
    changed.retain(|c| c.name != "u00");
    changed.push(SetCard::new("u09", card("New", "uncommon", "Instant")));
    let text = edit::set_value(&text, &["sheet", "sheets"], edit::int(2)).unwrap();
    let (run, problems) = Run::parse(&text).unwrap();
    let warnings = check(&run, &problems, &changed, &[]);
    assert_eq!(warnings[0], Warning::OutOfDate);
    assert_eq!(warnings[1], Warning::Missing(vec!["u00".into()]));
    assert_eq!(warnings[2], Warning::Unprinted(vec!["u09".into()]));
    assert!(warnings.iter().all(|w| w.to_string().len() > 5));
}

#[test]
fn slot_specs_read() {
    assert_eq!(Slot::parse_spec("common 3").unwrap(), vec![Slot::Common; 3]);
    assert!(Slot::parse_spec("bonus").is_err());
    assert_eq!(boosters::play_booster().len(), 14);
    assert_eq!(boosters::draft_booster().len(), 15);
    assert_eq!(boosters::classic_booster(false).len(), 15);
    assert_eq!(boosters::classic_booster(true)[1], Slot::Special);
    assert_eq!(boosters::apportion(24, &[333, 541, 126]), [8, 13, 3]);
    assert_eq!(boosters::apportion(7, &[1, 1, 1]).iter().sum::<u32>(), 7);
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
    assert_eq!(migrated.run, run_path(root, "default"));
    assert_eq!(crate::archive::Archive::new(root).list().len(), 1);
    let (run, problems) = Run::parse(&std::fs::read_to_string(&migrated.run).unwrap()).unwrap();
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(
        (run.recipe.kind, run.recipe.sheet.order, run.print.paper),
        (Kind::PrintRun, Order::Sheets, Paper::Letter)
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
}

/// `i` as letters only (`ba`, `bb`, …), since a name's digits don't count
/// for matching art.
fn letters(mut i: usize) -> String {
    let mut out = String::new();
    loop {
        out.insert(0, (b'a' + (i % 26) as u8) as char);
        i /= 26;
        if i == 0 {
            return format!("b{out}");
        }
    }
}

#[test]
fn set_cards_reads_the_art_folder_once_for_a_whole_set() {
    use crate::art_match::SCANS;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("set.toml"), "name = \"Big\"\ncode = \"BIG\"\n").unwrap();
    std::fs::create_dir_all(root.join("card")).unwrap();
    std::fs::create_dir_all(root.join("card art")).unwrap();
    let art = |file: &str| std::fs::write(root.join("card art").join(file), b"png").unwrap();
    // 300 cards, 670 images: a third matched by name and printing two
    // versions; a third whose `art` doesn't match its name (the older rule,
    // the slow path: its versions are that file's); a third showing its
    // version 2 by name. Every tenth is double-faced, its back by name.
    for i in 0..300 {
        let key = letters(i);
        let mut text = format!("name = \"Card {key}\"\ntype_line = \"Creature\"\nrarity = \"common\"\n");
        match i % 3 {
            0 => {
                art(&format!("card_{key}.png"));
                art(&format!("Card {key} – 2.png"));
                text.push_str("printed_art = [1, 2]\n");
            }
            1 => {
                art(&format!("old_{key}.png"));
                art(&format!("old_{key}-3.jpg"));
                text.push_str(&format!("art = \"card art/old_{key}.png\"\nprinted_art = [1, 3, 7]\n"));
            }
            _ => {
                art(&format!("card_{key}.png"));
                art(&format!("card_{key}-2.png"));
                text.push_str(&format!("art = \"card art/card_{key}-2.png\"\n"));
            }
        }
        if i % 10 == 0 {
            art(&format!("back_{key}.png"));
            art(&format!("back_{key}-2.png"));
            text.push_str(&format!("layout = \"transform\"\n\n[[faces]]\nname = \"Back {key}\"\nprinted_art = [2]\n"));
        }
        std::fs::write(root.join(format!("card/c{i:03}.toml")), text).unwrap();
    }
    for i in 0..10 {
        art(&format!("unused {}.png", letters(i)));
    }
    assert_eq!(std::fs::read_dir(root.join("card art")).unwrap().count(), 670);

    SCANS.with(|scans| scans.set(0));
    let cards = generate::set_cards(root);
    let shared = SCANS.with(|scans| scans.get());
    assert_eq!(cards.len(), 300);
    // The set's art folder by name and the folder `art` names: once each.
    assert!(shared <= 2, "{shared} scans");

    // The same as reading each card on its own, which doesn't read the
    // set's art folder again either while it is unchanged.
    SCANS.with(|scans| scans.set(0));
    for card in &cards {
        assert_eq!(card.arts, generate::printed_numbers(root, &card.card), "{}", card.name);
    }
    assert_eq!(SCANS.with(|scans| scans.get()), 0, "the older rule's folder is the set's art folder, kept");
    let arts = |name: &str| cards.iter().find(|c| c.name == name).unwrap().arts.clone();
    assert_eq!(arts("c000"), [vec![1, 2], vec![2]]);
    assert_eq!(arts("c001"), [vec![1, 3]]);
    assert_eq!(arts("c002"), [vec![2]]);
    assert_eq!(arts("c010"), [vec![1, 3], vec![2]]);
}

#[test]
fn file_stems_fold_accented_letters() {
    assert_eq!(super::slug("Draft night 2"), "draft-night-2");
    assert_eq!(super::slug("Draftkväll på Åsen"), "draftkvall-pa-asen");
    assert_eq!(super::slug("Größe"), "grosse");
    // Other scripts stay as they were.
    assert_eq!(super::slug("竜 draft"), "竜-draft");
}
