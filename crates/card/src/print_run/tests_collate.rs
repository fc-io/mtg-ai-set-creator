//! Collation from print runs, sizing runs for N boosters, stale runs and
//! the `print/` migration.

use std::collections::HashMap;

use super::content::{RunContent, run_content};
use super::tests::{card, set, template};
use super::*;

/// Generated texts of `runs` (stem, run text), as boosters read them.
fn contents(runs: &[(&str, String)], cards: &[SetCard]) -> HashMap<String, RunContent> {
    runs.iter()
        .map(|(stem, text)| {
            let (text, _) = generate::generate_text_with(text, cards, &|_, _| Err(String::new())).unwrap();
            (stem.to_string(), run_content(stem, &text, cards).unwrap())
        })
        .collect()
}

/// Collates the booster file `text` from `runs`, written into it.
fn collate_text(text: &str, cards: &[SetCard], runs: &HashMap<String, RunContent>) -> String {
    let read = |stem: &str, _: &[SetCard]| runs.get(stem).cloned().ok_or(format!("no print run {stem}"));
    generate::generate_text_with(text, cards, &read).unwrap().0
}

fn file_check(text: &str, cards: &[SetCard], runs: &HashMap<String, RunContent>) -> Vec<Warning> {
    let (run, problems) = Run::parse(text).unwrap();
    let read: Vec<Result<RunContent, String>> =
        run.recipe.runs_used().iter().map(|s| runs.get(s).cloned().ok_or(format!("no print run {s}"))).collect();
    check(&run, &problems, cards, &read)
}

fn standard_runs(sheets: u32) -> Vec<(&'static str, String)> {
    vec![
        ("rare-sheet", template(Template::RareMythic, sheets)),
        ("uncommon-sheet", template(Template::Uncommon, sheets * 2)),
        ("common-a", template(Template::CommonA, sheets * 4)),
        ("common-b", template(Template::CommonB, sheets * 4)),
        ("basic-lands", template(Template::BasicLands, sheets * 4)),
    ]
}

fn sources() -> Vec<(String, Vec<String>)> {
    [
        ("rare", vec!["rare-sheet"]),
        ("uncommon", vec!["uncommon-sheet"]),
        ("common", vec!["common-a", "common-b"]),
        ("land", vec!["basic-lands"]),
    ]
    .into_iter()
    .map(|(k, runs)| (k.to_string(), runs.into_iter().map(String::from).collect()))
    .collect()
}

fn boosters_text(kind: Kind, count: Option<u32>) -> String {
    templates::booster_text("Night", kind, 36591, count, &sources(), &PrintSettings::default())
}

/// Every copy of the generated print, counted per card.
fn tally<'a>(groups: impl Iterator<Item = &'a Group>) -> HashMap<String, u32> {
    let mut out = HashMap::new();
    for line in groups.flat_map(|g| g.cards.iter()) {
        *out.entry(line.card.clone()).or_default() += line.count;
    }
    out
}

#[test]
fn collation_uses_each_copy_once_and_conserves_counts() {
    let cards = set(6, 12, 20, 40, true);
    let runs = contents(&standard_runs(2), &cards);
    let text = collate_text(&boosters_text(Kind::DraftBooster, Some(20)), &cards, &runs);
    let (file, _) = Run::parse(&text).unwrap();
    let generated = file.generated.unwrap();
    assert_eq!(generated.groups.len(), 20);
    // The rarities in slot order, no card twice.
    for group in &generated.groups {
        let classes: Vec<boosters::Class> = group
            .cards
            .iter()
            .map(|l| boosters::Class::of(&cards.iter().find(|c| c.name == l.card).unwrap().card))
            .collect();
        assert!(matches!(classes[0], boosters::Class::Rare | boosters::Class::Mythic));
        assert_eq!(&classes[1..4], [boosters::Class::Uncommon; 3]);
        assert_eq!(&classes[4..14], [boosters::Class::Common; 10]);
        assert_eq!(classes[14], boosters::Class::Basic);
        let mut names: Vec<&str> = group.cards.iter().map(|l| l.card.as_str()).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), 15, "{:?}", group.cards);
    }
    // Boosters + leftovers = what the runs printed, card by card.
    let used = tally(generated.groups.iter());
    let mut printed: HashMap<String, u32> = HashMap::new();
    for run in runs.values() {
        for copy in &run.copies {
            *printed.entry(copy.card.clone()).or_default() += 1;
        }
    }
    let warnings = file_check(&text, &cards, &runs);
    let mut left: u32 = 0;
    for warning in &warnings {
        match warning {
            Warning::Leftover { counts, .. } => left += counts.iter().map(|(_, n)| n).sum::<u32>(),
            other => panic!("unexpected {other}"),
        }
    }
    for (card, n) in &used {
        assert!(printed[card] >= *n, "{card}: used {n} of {}", printed[card]);
    }
    assert_eq!(used.values().sum::<u32>() + left, printed.values().sum::<u32>());
    // Commons A and B take turns: both run out about together.
    let from_a = |name: &str| runs["common-a"].copies.iter().any(|c| c.card == name);
    let commons = generated.groups.iter().flat_map(|g| g.cards[4..14].iter());
    let a = commons.clone().filter(|l| from_a(&l.card)).count();
    assert!((a as i32 - 100).abs() <= 2, "{a} of 200 from A");
    // The same seed collates the same; another doesn't.
    assert_eq!(collate_text(&boosters_text(Kind::DraftBooster, Some(20)), &cards, &runs), text);
    let other = edit::set_value(&boosters_text(Kind::DraftBooster, Some(20)), &["seed"], edit::int(9)).unwrap();
    assert_ne!(Run::parse(&collate_text(&other, &cards, &runs)).unwrap().0.generated.unwrap().groups, generated.groups);
}

#[test]
fn fill_makes_as_many_complete_boosters_as_the_runs_hold() {
    let cards = set(2, 4, 6, 10, true);
    // One sheet each: 10 rare copies, 12 uncommons, 10 commons (A + B), 5 lands.
    let runs = contents(
        &standard_runs(1)
            .into_iter()
            .map(|(s, t)| (s, t.replace("sheets = 2 ", "sheets = 1 ").replace("sheets = 4 ", "sheets = 1 ")))
            .collect::<Vec<_>>(),
        &cards,
    );
    let text = collate_text(&boosters_text(Kind::ClassicBooster, None), &cards, &runs);
    let generated = Run::parse(&text).unwrap().0.generated.unwrap();
    // Classic: 1 R, 3 U, 11 C; 4 sheets of commons (A 4×5, B 4×5 = 40) fill 3 boosters.
    let commons: u32 = runs["common-a"].copies.len() as u32 + runs["common-b"].copies.len() as u32;
    let uncommons = runs["uncommon-sheet"].copies.len() as u32;
    let expect = (commons / 11).min(uncommons / 3).min(runs["rare-sheet"].copies.len() as u32);
    assert_eq!(generated.groups.len() as u32, expect);
    assert!(generated.groups.iter().all(|g| g.copies() == 15));
}

#[test]
fn sizing_fills_n_boosters_exactly_for_each_type() {
    let cards = set(5, 15, 20, 30, true);
    for kind in Kind::BOOSTERS {
        for n in [1, 24, 37] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path();
            let text = templates::booster_text("Night", kind, 4, Some(n), &[], &PrintSettings::default());
            let sized = sizing::size(root, &text, n, &cards).unwrap();
            // Rare sheet, uncommon sheet, commons A and B, basic lands (classic: no land).
            let made: Vec<&str> = sized.sizing.runs.iter().map(|r| r.stem.as_str()).collect();
            let mut want = vec!["rare-sheet", "uncommon-sheet", "common-sheet-a", "common-sheet-b"];
            if kind != Kind::ClassicBooster {
                want.push("basic-lands");
            }
            let mut sorted = made.clone();
            sorted.sort();
            want.sort();
            assert_eq!(sorted, want, "{kind:?}");
            let runs: HashMap<String, RunContent> = sized
                .runs
                .iter()
                .map(|(path, text)| {
                    let stem = path.file_stem().unwrap().to_string_lossy().into_owned();
                    let content = run_content(&stem, text, &cards).unwrap();
                    (stem, content)
                })
                .collect();
            for size in &sized.sizing.runs {
                assert_eq!(runs[&size.stem].copies.len() as u32, size.need, "{kind:?} {n}: {size:?}");
            }
            let (file, _) = Run::parse(&sized.boosters).unwrap();
            let generated = file.generated.as_ref().unwrap();
            let slots = boosters::slots_for(kind, &file.recipe.booster).len() as u32;
            assert_eq!(generated.groups.len() as u32, n, "{kind:?}");
            assert!(generated.groups.iter().all(|g| g.copies() == slots), "{kind:?} {n}");
            let warnings = file_check(&sized.boosters, &cards, &runs);
            assert_eq!(warnings, [], "{kind:?} {n}: nothing left over, nothing short");
        }
    }
    // 24 draft boosters: 24 rare slots, 72 uncommons, 240 commons, 24 lands.
    let dir = tempfile::tempdir().unwrap();
    let text = templates::booster_text("Night", Kind::DraftBooster, 4, Some(24), &[], &PrintSettings::default());
    let sized = sizing::size(dir.path(), &text, 24, &cards).unwrap();
    let need: HashMap<&str, u32> = sized.sizing.runs.iter().map(|r| (r.stem.as_str(), r.need)).collect();
    assert_eq!(need["rare-sheet"], 24);
    assert_eq!(need["uncommon-sheet"], 72);
    assert_eq!(need["common-sheet-a"] + need["common-sheet-b"], 240);
    assert_eq!(need["basic-lands"], 24);
    // Rare sheet: 2 × 15 + 5 = 35 a sheet, so one sheet cut short at 24.
    let rare = sized.sizing.runs.iter().find(|r| r.stem == "rare-sheet").unwrap();
    assert_eq!((rare.per_sheet, rare.sheets, rare.total), (35, 1, 24));
}

#[test]
fn a_changed_run_makes_the_boosters_stale() {
    let cards = set(6, 12, 20, 40, true);
    let mut runs = contents(&standard_runs(2), &cards);
    let text = collate_text(&boosters_text(Kind::PlayBooster, Some(10)), &cards, &runs);
    let (file, _) = Run::parse(&text).unwrap();
    let hashes = &file.generated.as_ref().unwrap().runs;
    assert_eq!(hashes.len(), 5);
    assert!(file_check(&text, &cards, &runs).iter().all(|w| !w.stale()));
    // A rare sheet printed with another seed: other copies in another order.
    let other = edit::set_value(&template(Template::RareMythic, 2), &["seed"], edit::int(99)).unwrap();
    runs.extend(contents(&[("rare-sheet", other)], &cards));
    let warnings = file_check(&text, &cards, &runs);
    assert!(warnings.contains(&Warning::RunChanged { run: "rare-sheet".into(), title: "Rare sheet".into() }));
    assert_eq!(
        warnings.iter().find(|w| w.stale()).unwrap().to_string(),
        "Print run Rare sheet changed: regenerate the boosters to use it."
    );
    // Regenerating takes it in.
    let again = collate_text(&text, &cards, &runs);
    assert!(file_check(&again, &cards, &runs).iter().all(|w| !w.stale()));
    // A run gone.
    runs.remove("basic-lands");
    let warnings = file_check(&again, &cards, &runs);
    assert!(warnings.iter().any(|w| matches!(w, Warning::RunMissing { run, .. } if run == "basic-lands")));
}

#[test]
fn shortfalls_and_leftovers_are_counted() {
    let cards = set(2, 4, 6, 10, true);
    // 10 rare copies for 24 boosters.
    let runs = contents(&standard_runs(1), &cards);
    let text = collate_text(&boosters_text(Kind::DraftBooster, Some(24)), &cards, &runs);
    let warnings = file_check(&text, &cards, &runs);
    let shortfall = warnings.iter().find(|w| matches!(w, Warning::Shortfall { slot: "rare", .. })).unwrap();
    assert_eq!(shortfall.to_string(), "Rare sheet has 10 copies for the rare slot; 24 boosters need 24.");
    assert!(warnings.iter().any(|w| matches!(w, Warning::Short(_))));
    // Plenty: the rest left over, by run.
    let runs = contents(&standard_runs(3), &cards);
    let text = collate_text(&boosters_text(Kind::DraftBooster, Some(2)), &cards, &runs);
    let warnings = file_check(&text, &cards, &runs);
    let left: Vec<String> =
        warnings.iter().filter(|w| matches!(w, Warning::Leftover { .. })).map(|w| w.to_string()).collect();
    assert!(
        left.contains(&"28 rares, 2 mythics from Rare sheet unused.".to_string())
            || left.iter().any(|l| l.ends_with("from Rare sheet unused.")),
        "{left:?}"
    );
    assert_eq!(left.len(), 5, "{left:?}");
    // A card added by hand is no run's.
    let edited = edit::edit_generated(&text, |g| hand::add(g, 0, "r00")).unwrap();
    let warnings = file_check(&edited, &cards, &runs);
    assert!(warnings.iter().any(|w| matches!(w, Warning::Edited)));
}

#[test]
fn old_print_runs_migrate_keeping_their_boosters() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("set.toml"), "name = \"T\"\ncode = \"T\"\n").unwrap();
    std::fs::create_dir_all(root.join("card")).unwrap();
    std::fs::create_dir_all(root.join("print")).unwrap();
    let cards = set(1, 2, 3, 6, true);
    for c in &cards {
        let types = c.card.type_line.clone().unwrap_or_default();
        let rarity = crate::filter::rarity_key(c.card.rarity());
        std::fs::write(
            root.join(format!("card/{}.toml", c.name)),
            format!("name = \"{}\"\ntype_line = \"{types}\"\nrarity = \"{rarity}\"\n", c.card.name),
        )
        .unwrap();
    }
    let old = "name = \"Draft night\"\nkind = \"play-booster\"\nseed = 3\n[booster]\ncount = 2\n[extras]\nbasic_lands = 1\n[print]\npaper = \"letter\"\n";
    let hash = recipe_hash(old).unwrap();
    let boosters = [
        [
            "r00",
            "u00",
            "u01",
            "u02",
            "c00",
            "c01",
            "c02",
            "c03",
            "c04",
            "c05",
            "c01",
            "island",
            "u00",
            "c00 foil",
            "forest +land",
        ],
        [
            "m00",
            "u01",
            "u02",
            "u00",
            "c01",
            "c02",
            "c03",
            "c04",
            "c05",
            "c00",
            "c03",
            "plains",
            "r01",
            "u02 foil",
            "island +land",
        ],
    ];
    let mut text = format!("{old}\n[generated]\nrecipe = \"{hash}\"\nedited = false\n");
    for (ix, b) in boosters.iter().enumerate() {
        let lines: Vec<String> = b.iter().map(|l| format!("\"{l}\"")).collect();
        text.push_str(&format!(
            "\n[[generated.group]]\nlabel = \"Booster {}\"\ncards = [{}]\n",
            ix + 1,
            lines.join(", ")
        ));
    }
    std::fs::write(root.join("print/draft-night.toml"), &text).unwrap();
    std::fs::write(
        root.join("print/playset.toml"),
        "kind = \"playset\"\n[playset]\ncopies = 2\n[generated]\nrecipe = \"x\"\nedited = false\n[[generated.group]]\nlabel = \"Playset\"\ncards = [\"2 c00\"]\n",
    )
    .unwrap();
    assert!(layout_migrate::needed(root));
    let migrated = layout_migrate::migrate(root).unwrap().unwrap();
    assert_eq!(migrated.archived.len(), 2);
    assert!(!root.join("print").exists());
    assert!(!layout_migrate::needed(root));
    // The boosters as they were.
    let path = super::path(root, Folder::Boosters, "draft-night");
    let text = std::fs::read_to_string(&path).unwrap();
    let (file, problems) = Run::parse(&text).unwrap();
    assert!(problems.is_empty(), "{problems:?}\n{text}");
    assert_eq!(
        (file.recipe.kind, file.print.paper, file.recipe.extras.basic_lands),
        (Kind::PlayBooster, Paper::Letter, 1)
    );
    let generated = file.generated.as_ref().unwrap();
    assert!(!file.out_of_date());
    assert_eq!(generated.groups[1].cards[0].to_string(), "m00");
    // Runs holding exactly their copies: nothing stale, short or left over.
    let set_cards = generate::set_cards(root);
    let read = content::read_runs(root, &file.recipe.runs_used(), &set_cards);
    assert_eq!(
        file.recipe.runs_used(),
        ["draft-night-rares", "draft-night-uncommons", "draft-night-commons", "draft-night-lands"]
    );
    assert_eq!(check(&file, &problems, &set_cards, &read), []);
    let rares = read[0].as_ref().unwrap();
    assert_eq!(rares.copies.len(), 3);
    // The playset: a print run printing the same.
    let (run, problems) = Run::parse(&std::fs::read_to_string(run_path(root, "playset")).unwrap()).unwrap();
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!((run.recipe.template, run.recipe.sheet.copies.common), (Template::All, 2));
    assert_eq!(run.generated.unwrap().groups[0].cards, [CopyLine::new("c00").times(2)]);
    let _ = card;
}
