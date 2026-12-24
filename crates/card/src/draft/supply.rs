//! Make a deal from physical print copies without generating or editing any files.

use std::collections::HashMap;
use std::path::Path;

use anyhow::{Context, Result, anyhow, bail, ensure};

use super::{Deal, SEATS};
use crate::Card;
use crate::faces::CardLayout;
use crate::print_run::content::{RunContent, copies_of};
use crate::print_run::{self, BoosterCount, Folder, Generated, Run, SetCard, Warning, boosters, collate, sheets};

const PACKS: usize = 3 * SEATS;

/// Deal three rounds from a booster recipe or a single shuffled print run.
/// `name` is the file stem in the corresponding folder. Only a cube uses
/// `size`; a recipe sets its own pack size. By default use the file's seed.
pub fn deal(root: &Path, name: &str, recipe: bool, seed: Option<u64>, size: usize) -> Result<Deal> {
    let mut file = read(root, if recipe { Folder::Boosters } else { Folder::Runs }, name)?;
    let mut deal = Deal {
        name: file.title(name),
        seed: seed.unwrap_or(file.recipe.seed),
        translations_frozen: true,
        ..Deal::default()
    };
    let cards = print_run::generate::set_cards(root);
    let by_name: HashMap<_, _> = cards.iter().map(|c| (c.name.as_str(), &c.card)).collect();
    let pack_size = if recipe {
        // Start from the recipe, never its saved (possibly hand-edited) boosters.
        file.generated = None;
        file.recipe.seed = deal.seed;
        file.recipe.sealed = None;
        file.recipe.booster.count = BoosterCount::Count(PACKS as u32);
        file.recipe.extras = Default::default();
        let slots = boosters::slots_for(file.recipe.kind, &file.recipe.booster);
        // runs_used keeps sheet order and de-duplicates a run feeding several slots.
        let mut runs = Vec::new();
        for stem in file.recipe.runs_used() {
            let run = read(root, Folder::Runs, &stem)?;
            let content = supply(&stem, run, &cards, &by_name)?;
            deal.leftovers += content.copies.len();
            deal.runs.insert(stem, content.hash.clone());
            runs.push(Ok(content));
        }
        let result = collate::collate(&file.recipe, &cards, &runs);
        ensure!(result.groups.len() == PACKS, "Expected {PACKS} packs, got {}.", result.groups.len());
        if let Some(short) = result.groups.iter().find(|g| g.cards.len() != slots.len()) {
            // Check the actual collation first: a foil can replace a common,
            // and varying slots can share a pile or take another rarity.
            if let Some(warning) =
                print_run::check(&file, &[], &cards, &runs).into_iter().find(|w| matches!(w, Warning::Shortfall { .. }))
            {
                bail!("{warning}");
            }
            let mut needs = Vec::new();
            for (slot, count) in boosters::slot_counts(&slots) {
                let key = slot.key();
                let need = count * PACKS;
                ensure!(
                    !collate::sources_for(&file.recipe, slot).is_empty(),
                    "No print run feeds the {key} slot ({need} copies needed)."
                );
                needs.push(format!("{need} {key}"));
            }
            bail!(
                "{} has only {} of {} cards. Check the runs feeding these slots for {PACKS} packs: {}.",
                short.label,
                short.cards.len(),
                slots.len(),
                needs.join(", ")
            );
        }
        deal.copies = result.groups.into_iter().flat_map(|g| g.cards.into_iter().map(|line| line.card)).collect();
        slots.len()
    } else {
        ensure!(size > 0, "A pack needs at least one card.");
        let need = size.checked_mul(PACKS).context("Pack size is too large.")?;
        let mut run = supply(name, file, &cards, &by_name)?;
        let have = run.copies.len();
        ensure!(have >= need, "{} has {have} eligible copies; {PACKS} packs of {size} need {need}.", run.title);
        sheets::Rng::new(deal.seed).shuffle(&mut run.copies);
        deal.copies = run.copies.into_iter().take(need).map(|copy| copy.card).collect();
        deal.runs.insert(name.to_string(), run.hash);
        deal.leftovers = have;
        size
    };
    deal.leftovers -= deal.copies.len();
    deal.packs = (0..PACKS).map(|i| (i * pack_size..(i + 1) * pack_size).collect()).collect();
    for stem in &deal.copies {
        deal.cards.entry(stem.clone()).or_insert_with(|| freeze(by_name[stem.as_str()].clone()));
    }
    for keyword in crate::project::load_set(root)?.keywords {
        let text = [keyword.pattern, keyword.reminder]
            .into_iter()
            .filter(|s| !s.trim().is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        deal.keywords.insert(keyword.name, text);
    }
    Ok(deal)
}

fn read(root: &Path, folder: Folder, stem: &str) -> Result<Run> {
    ensure!(
        !stem.contains(['\\', ':']) && stem.split('/').all(|part| !matches!(part, "" | "." | "..")),
        "Invalid file stem: {stem}"
    );
    let path = print_run::path(root, folder, stem);
    let label = crate::paths::rel(root, &path);
    let text = std::fs::read_to_string(path).with_context(|| format!("Can't read {label}"))?;
    let (run, problems) = Run::parse(&text).map_err(|why| anyhow!("{label}: {why}"))?;
    for problem in problems {
        if folder != Folder::Boosters || !problem.key.starts_with("generated.") {
            bail!("{label}: {problem}");
        }
    }
    ensure!(Folder::of(run.recipe.kind) == folder, "{label}: wrong kind for {}.", folder.name());
    ensure!(folder == Folder::Boosters || !run.out_of_date(), "{label}: {}", Warning::OutOfDate);
    Ok(run)
}

/// Like `content::read_run`, but use the already checked file and remove
/// extras before `copies_of` expands compact lines and drops their marks.
fn supply(stem: &str, mut run: Run, cards: &[SetCard], by_name: &HashMap<&str, &Card>) -> Result<RunContent> {
    let title = run.title(stem);
    let saved = run.generated.is_some();
    let check_card =
        |name: &str| by_name.get(name).with_context(|| format!("{title}: missing or unreadable card {name}."));
    let mut generated = match run.generated {
        Some(print) => print,
        None => {
            run.recipe.sheet.cards.retain(|line| line.extra.is_none());
            for line in &run.recipe.sheet.cards {
                check_card(&line.card)?;
            }
            for (name, count) in &run.recipe.counts {
                if *count > 0 {
                    check_card(name)?;
                }
            }
            Generated { groups: print_run::generate(&run.recipe, cards, &[]).groups, ..Default::default() }
        }
    };
    let hash = print_run::content_hash(&generated);
    for group in &mut generated.groups {
        group.cards.retain(|line| line.extra.is_none());
        for line in &group.cards {
            check_card(&line.card)?;
        }
        group.cards.retain(|line| by_name[line.card.as_str()].card_layout() != CardLayout::Token);
    }
    Ok(RunContent { stem: stem.to_string(), title, copies: copies_of(&generated, cards), hash, saved })
}

/// Preserve both faces and the rendering fields, not private design metadata.
fn freeze(mut card: Card) -> Card {
    card.archetype.clear();
    card.lore.clear();
    card.flag = None;
    card.art_prompt = None;
    for translation in card.lang.values_mut() {
        translation.extra.clear();
    }
    card.extra.clear();
    for face in &mut card.faces {
        face.art_prompt = None;
        for translation in face.lang.values_mut() {
            translation.extra.clear();
        }
        face.extra.clear();
    }
    card
}

/// Older logs dropped every translation. Match the entire frozen card
/// (including every face) before borrowing text from the set for display.
/// Never put it in the deal: saving a pick must preserve the original log.
#[derive(Default)]
pub struct LegacyTranslations(HashMap<String, (Card, Card)>);

impl LegacyTranslations {
    pub fn load<'a>(root: &Path, deals: impl Iterator<Item = &'a Deal>) -> Self {
        let missing: std::collections::HashSet<_> =
            deals.filter(|deal| !deal.translations_frozen).flat_map(|deal| deal.cards.keys()).collect();
        let mut matches = HashMap::new();
        if !missing.is_empty() {
            let ids = crate::card_ids::ids(root);
            for stem in missing {
                let crate::card_ids::Lookup::Found(id) = crate::card_ids::lookup(&ids, stem) else { continue };
                let Ok(text) = std::fs::read_to_string(&id.path) else { continue };
                let Ok(card) = Card::from_toml(&text) else { continue };
                if !card.lang.is_empty() || card.faces.iter().any(|f| !f.lang.is_empty()) {
                    let shown = freeze(card);
                    let mut original = shown.clone();
                    original.lang.clear();
                    for face in &mut original.faces {
                        face.lang.clear();
                    }
                    matches.insert(stem.clone(), (original, shown));
                }
            }
        }
        Self(matches)
    }

    pub fn card<'a>(&'a self, deal: &'a Deal, stem: &str) -> &'a Card {
        let frozen = &deal.cards[stem];
        match self.0.get(stem) {
            Some((original, shown)) if !deal.translations_frozen && frozen == original => shown,
            _ => frozen,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn draft_night_matches_all_saved_packs() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sample-set");
        let expected = read(&root, Folder::Boosters, "draft-night").unwrap().generated.unwrap();
        let draft = deal(&root, "draft-night", true, None, 0).unwrap();
        assert_eq!((draft.seed, draft.packs.len(), draft.size()), (36591, 24, 15));
        assert_eq!((draft.copies.len(), draft.leftovers), (360, 0));
        assert_eq!(draft.runs, expected.runs.into_iter().collect());
        assert_eq!(expected.groups.len(), 24);
        for (pack, saved) in draft.packs.iter().zip(expected.groups) {
            let names: Vec<_> = pack.iter().map(|&id| draft.copies[id].as_str()).collect();
            assert_eq!(names, saved.cards.iter().map(|line| line.card.as_str()).collect::<Vec<_>>(), "{}", saved.label);
        }
    }

    fn set() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for folder in ["card", "print runs", "keywords"] {
            fs::create_dir(root.join(folder)).unwrap();
        }
        fs::write(root.join("card/a.toml"), "name='A'\nrarity='rare'\narchetype=['aggro']\nnotes='secret'").unwrap();
        fs::write(root.join("card/b.toml"), "name='B'\nrarity='common'\nrules_text='Bounce'").unwrap();
        fs::write(root.join("card/t.toml"), "name='T'\nlayout='token'").unwrap();
        fs::write(
            root.join("keywords/bounce.toml"),
            "name='Bounce'\nreminder='Return this to hand.'\nrules='private design note'",
        )
        .unwrap();
        dir
    }

    #[test]
    fn freeze_preserves_printed_translations_not_design_notes_or_gameplay_changes() {
        use crate::draft::{Draft, ranking, store};
        let dir = set();
        let root = dir.path();
        let path = root.join("card/a.toml");
        let source = r#"name='Day'
layout='transform'
rules_text='Draw a card.'
[lang.sv]
name='Dag'
rules_text='Dra ett kort.'
notes='private'
[[faces]]
name='Night'
[faces.lang.sv]
name='Natt'
flavor_text='Mörker'
notes='private'"#;
        fs::write(&path, source).unwrap();
        fs::write(print_run::run_path(root, "cube"), "kind='print-run'\n[sheet]\norder='list'\ncards=['24 a']")
            .unwrap();
        let deal = deal(root, "cube", false, None, 1).unwrap();
        let d = Draft { id: store::new_id(), deal, ..Draft::default() };
        store::save(root, &d).unwrap();
        fs::remove_file(path).unwrap();
        let saved = store::read(root, &d.id).unwrap();
        assert_eq!(saved, d);
        assert!(saved.deal.translations_frozen);
        let card = saved.deal.card(0);
        assert_eq!(crate::lang::full_name_in(card, "sv"), "Dag // Natt");
        assert_eq!(card.lang["sv"].field("rules_text"), Some("Dra ett kort."));
        assert_eq!(card.faces[0].lang["sv"].field("flavor_text"), Some("Mörker"));
        assert!(card.lang["sv"].extra.is_empty() && card.faces[0].lang["sv"].extra.is_empty());
        let mut english = card.clone();
        english.lang.clear();
        english.faces[0].lang.clear();
        let keys = &saved.deal.keywords;
        assert_eq!(ranking::revision(card, keys), ranking::revision(&english, keys));
    }

    #[test]
    fn cube_previews_without_writing_or_replacing_copies() {
        let dir = set();
        let root = dir.path();
        let path = print_run::run_path(root, "cube");
        let text = "kind='print-run'\nseed=7\n[sheet]\norder='list'\ncards=['24 a','24 b','10 t','2 b +proxy']";
        fs::write(&path, text).unwrap();
        let draft = deal(root, "cube", false, None, 2).unwrap();
        assert_eq!(draft, deal(root, "cube", false, Some(7), 2).unwrap());
        assert_ne!(draft.copies, deal(root, "cube", false, Some(8), 2).unwrap().copies);
        assert_eq!((draft.packs.len(), draft.size(), draft.leftovers), (24, 2, 0));
        for stem in ["a", "b"] {
            assert_eq!(draft.copies.iter().filter(|s| *s == stem).count(), 24);
        }
        assert!(draft.cards["a"].archetype.is_empty() && draft.cards["a"].extra.is_empty());
        assert_eq!(draft.keywords["Bounce"], "Return this to hand.");
        assert!(deal(root, "cube", false, None, 0).is_err());
        let error = deal(root, "cube", false, None, 3).unwrap_err().to_string();
        assert!(error.contains("48") && error.contains("72"), "{error}");
        assert_eq!(fs::read_to_string(path).unwrap(), text);
    }

    #[test]
    fn one_saved_pile_feeds_both_slots_and_not_the_extras() {
        let dir = set();
        let root = dir.path();
        fs::create_dir(root.join("boosters")).unwrap();
        let text = "kind='draft-booster'\n[booster]\ncount='fill'\nslots=['rare','common']\n\
            [sources]\nrare='both'\ncommon='both'\n[extras]\nproxies=2\nproxy_run='not-a-source'\n\
            [sealed]\nplayers=2\nboosters=6\n[[generated.group]]\ncards=['unrelated']";
        fs::write(root.join("boosters/game.toml"), text).unwrap();
        let recipe = "kind='print-run'\n";
        let hash = print_run::recipe_hash(recipe).unwrap();
        let sheet = format!(
            "{recipe}[generated]\nrecipe='{hash}'\nedited=true\n[[generated.group]]\n\
            cards=['24 a','27 b','5 t','10 a +proxy','1 b +land']"
        );
        let path = print_run::run_path(root, "both");
        fs::write(&path, &sheet).unwrap();
        let draft = deal(root, "game", true, Some(87), 15).unwrap();
        assert_eq!((draft.seed, draft.runs.len(), draft.leftovers), (87, 1, 3));
        assert_eq!(draft.copies, ["a", "b"].repeat(24));
        assert_eq!(fs::read_to_string(&path).unwrap(), sheet);
        fs::write(&path, sheet.replace("24 a", "20 a")).unwrap();
        let error = deal(root, "game", true, None, 15).unwrap_err().to_string();
        assert!(error.contains("rare") && error.contains("20") && error.contains("24"), "{error}");
        fs::write(&path, sheet.replace(&hash, "old")).unwrap();
        assert!(deal(root, "game", true, None, 15).unwrap_err().to_string().contains("Out of date"));
        fs::write(&path, sheet.replace("24 a", "24 gone")).unwrap();
        assert!(deal(root, "game", true, None, 15).unwrap_err().to_string().contains("gone"));
    }
}
