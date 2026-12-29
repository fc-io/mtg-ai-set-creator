//! Deal from print runs without generating or editing any files on disk.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use anyhow::{Context, Result, anyhow, bail, ensure};

use super::{ARENA_CHOICES, ARENA_STEPS, Deal, Draft, Format, MAX_PACK_SIZE, SEATS, ranking};
use crate::Card;
use crate::faces::CardLayout;
use crate::print_run::content::{RunContent, copies_of};
use crate::print_run::{
    self, BoosterCount, Folder, Generated, Run, SetCard, Template, Warning, boosters, collate, sheets,
};
use serde::{Deserialize, Serialize};

/// As `name`, with `recipe` false: every print run of the set shuffled
/// together as one pile, its basic-land runs left out. What a set with no
/// booster file drafts from, so nobody has to choose a run. `*` can't be
/// a file stem on Windows, and the set's runs are never named that.
pub const ALL_RUNS: &str = "*";

/// Deal three rounds from a booster recipe or a shuffled pile: one print
/// run, or all of them ([`ALL_RUNS`]). `name` is the file stem in the
/// corresponding folder. Only a pile uses `size`; a recipe sets its own
/// pack size. By default use the file's seed.
pub fn deal(root: &Path, name: &str, recipe: bool, seed: Option<u64>, size: usize) -> Result<Deal> {
    boosters_for(root, set_cards(root), name, recipe, seed, size, Format::Booster, SEATS)
}

/// Your six packs, from a fresh copy of the runs. There are no opponents
/// while you build ([`Deal::seats`]).
pub fn sealed(root: &Path, name: &str, recipe: bool, seed: Option<u64>, size: usize) -> Result<Deal> {
    boosters_for(root, set_cards(root), name, recipe, seed, size, Format::Sealed, 1)
}

/// Sealed as it was dealt before it was solo: each of the eight seats
/// opens six packs from its own fresh copy of the same runs. Saved events
/// dealt so still read; only tests deal new ones.
#[doc(hidden)]
pub fn sealed_table(root: &Path, name: &str, recipe: bool, seed: Option<u64>, size: usize) -> Result<Deal> {
    boosters_for(root, set_cards(root), name, recipe, seed, size, Format::Sealed, SEATS)
}

/// The set's cards as an event deals them. Kept in the Play library and
/// sent to the AI opponents: nothing from behind a link out of the set
/// nobody allowed.
pub(super) fn set_cards(root: &Path) -> Vec<SetCard> {
    print_run::generate::set_cards_taking(root, &crate::links::may_take)
}

/// The event `format` deals, from `cards` ([`set_cards`]) already read:
/// what [`super::why`] tries, without weighing Arena's offers.
pub(super) fn deal_from(
    root: &Path,
    cards: Vec<SetCard>,
    name: &str,
    recipe: bool,
    seed: Option<u64>,
    size: usize,
    format: Format,
) -> Result<Deal> {
    match format {
        Format::Arena => arena_for_seats(root, cards, name, recipe, seed, &[], ranking::Filter::Human, 100, 1),
        Format::Booster => boosters_for(root, cards, name, recipe, seed, size, format, SEATS),
        Format::Sealed => boosters_for(root, cards, name, recipe, seed, size, format, 1),
    }
}

struct Supply {
    cards: Vec<SetCard>,
    booster: Option<Run>,
    runs: Vec<RunContent>,
}

/// The runs of the one pile [`ALL_RUNS`] names, in file order. A set
/// whose only runs are basic lands still drafts from those.
fn all_runs(root: &Path) -> Result<Vec<(String, Run)>> {
    let mut files = Vec::new();
    for stem in print_run::runs(root) {
        let run = read(root, Folder::Runs, &stem)?;
        files.push((stem, run));
    }
    ensure!(!files.is_empty(), "Create a print run in this set to start drafting.");
    if files.iter().any(|(_, run)| run.recipe.template != Template::BasicLands) {
        files.retain(|(_, run)| run.recipe.template != Template::BasicLands);
    }
    Ok(files)
}

/// Read each pile once, even when it feeds several slots or independent pools.
fn load(
    root: &Path,
    cards: Vec<SetCard>,
    name: &str,
    recipe: bool,
    seed: Option<u64>,
    format: Format,
) -> Result<(Deal, Supply)> {
    let pile = if !recipe && name == ALL_RUNS { Some(all_runs(root)?) } else { None };
    let mut file = match &pile {
        // Only its seed is used: the first run's, so a preview is stable.
        Some(files) => files[0].1.clone(),
        None => read(root, if recipe { Folder::Boosters } else { Folder::Runs }, name)?,
    };
    let mut deal = Deal {
        format,
        name: if pile.is_some() { "All print runs".to_owned() } else { file.title(name) },
        seed: seed.unwrap_or(file.recipe.seed),
        translations_frozen: true,
        ..Deal::default()
    };
    let by_name: HashMap<_, _> = cards.iter().map(|c| (c.name.as_str(), &c.card)).collect();
    let mut runs = Vec::new();
    let booster = if let Some(files) = pile {
        for (stem, run) in files {
            runs.push(supply(&stem, run, &cards, &by_name)?);
        }
        None
    } else if recipe {
        // Start from the recipe, never its saved (possibly hand-edited) boosters.
        file.generated = None;
        file.recipe.sealed = None;
        file.recipe.extras = Default::default();
        for stem in file.recipe.runs_used() {
            let run = read(root, Folder::Runs, &stem)?;
            runs.push(supply(&stem, run, &cards, &by_name)?);
        }
        Some(file)
    } else {
        runs.push(supply(name, file, &cards, &by_name)?);
        None
    };
    deal.runs = runs.iter().map(|run| (run.stem.clone(), run.hash.clone())).collect();
    for keyword in crate::project::load_set_taking(root, &crate::links::may_take)?.keywords {
        let text = [keyword.pattern, keyword.reminder]
            .into_iter()
            .filter(|s| !s.trim().is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        deal.keywords.insert(keyword.name, text);
    }
    Ok((deal, Supply { cards, booster, runs }))
}

fn snapshot<'a>(cards: Vec<SetCard>, stems: impl Iterator<Item = &'a String>) -> BTreeMap<String, Card> {
    let keep: HashSet<_> = stems.collect();
    cards.into_iter().filter(|c| keep.contains(&c.name)).map(|c| (c.name, freeze(c.card))).collect()
}

/// The set's first printing of each basic land it has.
fn own_basics(cards: &[SetCard]) -> Vec<(String, Card)> {
    let firsts = crate::decks::first_printings(cards.iter().map(|c| (c.name.as_str(), &c.card)));
    firsts.into_iter().flatten().map(|(stem, card)| (stem.to_owned(), freeze(card.clone()))).collect()
}

impl Deal {
    /// Keeps those of `basics` of which the deal has no card.
    fn keep_basics(&mut self, basics: Vec<(String, Card)>) {
        let dealt =
            |card: &Card| self.cards.values().any(|own| own.name == card.name && crate::stats::is_basic_land(own));
        self.basics = basics.into_iter().filter(|(_, card)| !dealt(card)).collect();
    }

    /// The set's own card for the added basic `index`, by stem: one that was
    /// dealt, else the set's. `None` for a set without one: the preset.
    pub fn basic(&self, index: usize) -> Option<(&String, &Card)> {
        self.cards.iter().chain(&self.basics).find(|(_, card)| crate::decks::basic_index(card) == Some(index))
    }
}

#[allow(clippy::too_many_arguments)]
fn boosters_for(
    root: &Path,
    cards: Vec<SetCard>,
    name: &str,
    recipe: bool,
    seed: Option<u64>,
    size: usize,
    format: Format,
    seats: usize,
) -> Result<Deal> {
    let (mut deal, Supply { cards, booster, runs }) = load(root, cards, name, recipe, seed, format)?;
    let batches = if format == Format::Sealed { seats } else { 1 };
    let count = format.packs_per_seat() * seats / batches;
    // Seat zero uses the file's seed. Vary high bits so reshuffling by one
    // doesn't just move seven unchanged pools around the table.
    let seed_for = |batch: usize| deal.seed ^ ((batch as u64) << 32);
    let mut pools = Vec::new();
    deal.leftovers = runs.iter().map(|r| r.copies.len()).sum::<usize>() * batches;
    let pack_size = if let Some(mut file) = booster {
        file.recipe.booster.count = BoosterCount::Count(count as u32);
        let slots = boosters::slots_for(file.recipe.kind, &file.recipe.booster);
        ensure!((1..=MAX_PACK_SIZE).contains(&slots.len()), "A booster needs between 1 and {MAX_PACK_SIZE} cards.");
        let runs: Vec<_> = runs.into_iter().map(Ok).collect();
        for batch in 0..batches {
            file.recipe.seed = seed_for(batch);
            pools.push(collated(&file, &cards, &runs, &slots, count)?.into_iter());
        }
        slots.len()
    } else {
        ensure!((1..=MAX_PACK_SIZE).contains(&size), "A pack needs between 1 and {MAX_PACK_SIZE} cards.");
        let need = size * count;
        let have = runs.iter().map(|r| r.copies.len()).sum::<usize>();
        let title = if let [run] = runs.as_slice() { &run.title } else { &deal.name };
        ensure!(have >= need, "{title} has {have} eligible copies; {count} packs of {size} need {need}.");
        for batch in 0..batches {
            let mut copies: Vec<_> = runs.iter().flat_map(|r| r.copies.iter()).collect();
            sheets::Rng::new(seed_for(batch)).shuffle(&mut copies);
            let pool: Vec<_> = copies.into_iter().take(need).map(|copy| copy.card.clone()).collect();
            pools.push(pool.into_iter());
        }
        size
    };
    // Interleave independent pools to keep the same round-then-seat layout.
    for _ in 0..count {
        for pool in &mut pools {
            deal.copies.extend(pool.by_ref().take(pack_size));
        }
    }
    deal.leftovers -= deal.copies.len();
    deal.packs = (0..deal.copies.len()).step_by(pack_size).map(|i| (i..i + pack_size).collect()).collect();
    let basics = own_basics(&cards);
    deal.cards = snapshot(cards, deal.copies.iter());
    deal.keep_basics(basics);
    Ok(deal)
}

fn collated(
    file: &Run,
    cards: &[SetCard],
    runs: &[Result<RunContent, String>],
    slots: &[boosters::Slot],
    count: usize,
) -> Result<Vec<String>> {
    let result = collate::collate(&file.recipe, cards, runs);
    ensure!(result.groups.len() == count, "Expected {count} packs, got {}.", result.groups.len());
    if let Some(short) = result.groups.iter().find(|g| g.cards.len() != slots.len()) {
        // A foil can replace a common, and varying slots can share a pile
        // or take another rarity. Diagnose only after actual collation.
        if let Some(warning) =
            print_run::check(file, &[], cards, runs).into_iter().find(|w| matches!(w, Warning::Shortfall { .. }))
        {
            bail!("{warning}");
        }
        let mut needs = Vec::new();
        for (slot, copies) in boosters::slot_counts(slots) {
            let key = slot.key();
            let need = copies * count;
            ensure!(
                !collate::sources_for(&file.recipe, slot).is_empty(),
                "No print run feeds the {key} slot ({need} copies needed)."
            );
            needs.push(format!("{need} {key}"));
        }
        bail!(
            "{} has only {} of {} cards. Check the runs feeding these slots for {count} packs: {}.",
            short.label,
            short.cards.len(),
            slots.len(),
            needs.join(", ")
        );
    }
    Ok(result.groups.into_iter().flat_map(|g| g.cards.into_iter().map(|line| line.card)).collect())
}

/// Freeze all offers up front. The run selects eligible stems, not their
/// frequency: neither duplicate print copies nor slot counts are weights.
pub fn arena(
    root: &Path,
    name: &str,
    recipe: bool,
    seed: Option<u64>,
    history: &[Draft],
    filter: ranking::Filter,
) -> Result<Deal> {
    arena_with_strength(root, name, recipe, seed, history, filter, 100)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArenaSampling {
    pub strength: u8,
    pub evidence: BTreeMap<String, Offer>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Offer {
    /// Tickets per 1,000 neutral tickets, not the probability of inclusion in a trio.
    pub tickets: usize,
    pub samples: usize,
    pub counts: ranking::ArenaCounts,
}

/// Interpolate toward a uniform deal without changing the pool or the seed.
pub fn arena_with_strength(
    root: &Path,
    name: &str,
    recipe: bool,
    seed: Option<u64>,
    history: &[Draft],
    filter: ranking::Filter,
    strength: u8,
) -> Result<Deal> {
    arena_for_seats(root, set_cards(root), name, recipe, seed, history, filter, strength, 1)
}

/// Arena as it was dealt before it was solo: offers for all eight seats.
/// Saved events dealt so still read; only tests deal new ones.
#[doc(hidden)]
pub fn arena_table(
    root: &Path,
    name: &str,
    recipe: bool,
    seed: Option<u64>,
    history: &[Draft],
    filter: ranking::Filter,
) -> Result<Deal> {
    arena_for_seats(root, set_cards(root), name, recipe, seed, history, filter, 100, SEATS)
}

#[allow(clippy::too_many_arguments)]
fn arena_for_seats(
    root: &Path,
    cards: Vec<SetCard>,
    name: &str,
    recipe: bool,
    seed: Option<u64>,
    history: &[Draft],
    filter: ranking::Filter,
    strength: u8,
    seats: usize,
) -> Result<Deal> {
    ensure!(strength <= 100, "Arena history strength must be between 0 and 100%.");
    let (mut deal, Supply { cards, runs, .. }) = load(root, cards, name, recipe, seed, Format::Arena)?;
    let basics = own_basics(&cards);
    deal.cards = snapshot(cards, runs.iter().flat_map(|r| r.copies.iter().map(|c| &c.card)));
    ensure!(deal.cards.len() >= ARENA_CHOICES, "Arena needs at least three distinct eligible cards.");
    deal.keep_basics(basics);
    deal.arena_filter = Some(filter);
    let mut evidence = BTreeMap::new();
    for row in ranking::arena_scores(history, filter) {
        if let Some(card) = deal.cards.get(&row.stem)
            && ranking::revision(card, &deal.keywords) == row.revision
        {
            let full = weight(row.score, row.samples);
            let tickets = (NEUTRAL * (100 - strength as usize) + full * strength as usize + 50) / 100;
            evidence.insert(row.stem, Offer { tickets, samples: row.samples, counts: row.counts });
        }
    }
    deal.arena_ranked = evidence.len();
    // Stable stem order, independent of file order and hash iteration.
    let pool: Vec<_> =
        deal.cards.keys().map(|stem| (stem, evidence.get(stem).map_or(NEUTRAL, |o| o.tickets))).collect();
    let total: usize = pool.iter().map(|(_, weight)| weight).sum();
    let mut rng = sheets::Rng::new(deal.seed);
    for _ in 0..ARENA_STEPS * seats {
        let start = deal.copies.len();
        // Remove the winner's tickets for this trio only.
        let mut remaining = total;
        for _ in 0..ARENA_CHOICES {
            let mut ticket = rng.below(remaining);
            for &(stem, weight) in &pool {
                if deal.copies[start..].contains(stem) {
                    continue;
                }
                if ticket < weight {
                    deal.copies.push(stem.clone());
                    remaining -= weight;
                    break;
                }
                ticket -= weight;
            }
        }
        deal.packs.push((start..deal.copies.len()).collect());
    }
    deal.arena_sampling = Some(ArenaSampling { strength, evidence });
    Ok(deal)
}

const NEUTRAL: usize = 1000;

/// A dozen neutral observations pull sparse scores toward even odds.
/// Even at full confidence weights stay between half and one and a half
/// times the unranked weight.
fn weight(score: f64, samples: usize) -> usize {
    let n = samples as f64;
    let confidence = n / (n + 12.0);
    (NEUTRAL as f64 * (1.0 + (score - 0.5) * confidence)).round() as usize
}

pub(super) fn read(root: &Path, folder: Folder, stem: &str) -> Result<Run> {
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
pub(super) fn supply(
    stem: &str,
    mut run: Run,
    cards: &[SetCard],
    by_name: &HashMap<&str, &Card>,
) -> Result<RunContent> {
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
/// What a deal keeps of a card: compare a current file's card through this
/// with the deal's to see whether it was edited since.
pub fn freeze(mut card: Card) -> Card {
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
    use crate::draft::ranking::Filter;
    use crate::draft::{Source, store, validate};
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

    #[test]
    fn an_added_basic_is_the_sets_own_where_it_has_one() {
        let dir = set();
        let root = dir.path();
        let land = |file: &str, name: &str, number: u32| {
            let text =
                format!("name='{name}'\ntype_line='Basic Land — {name}'\ncollector_number='{number}'\nart='a.png'");
            fs::write(root.join(format!("card/{file}.toml")), text).unwrap();
        };
        land("island-b", "Island", 21);
        land("island-a", "Island", 22);
        let text = "[sheet]\ntotal=120\ncards=['120 b']\n";
        fs::write(root.join("print runs/commons.toml"), format!("template='custom'\n{text}")).unwrap();
        let dealt = sealed(root, "commons", false, Some(1), 15).unwrap();
        // None was dealt: it is beside the cards that were, not among them.
        assert_eq!(dealt.cards.keys().collect::<Vec<_>>(), ["b"]);
        assert_eq!(dealt.basic(1).map(|(stem, _)| stem.as_str()), Some("island-b"));
        assert_eq!(dealt.basic(0), None, "the preset");
        // A deal keeps it in its file, one without any is written as before.
        let text = toml::to_string(&dealt).unwrap();
        assert_eq!(toml::from_str::<Deal>(&text).unwrap().basics, dealt.basics);
        assert!(!toml::to_string(&Deal { basics: BTreeMap::new(), ..dealt.clone() }).unwrap().contains("[basics"));
        // A game plays it, as the added land it is.
        let d = Draft { deal: dealt, ..Draft::default() };
        let build = crate::draft::Build { main: vec![0], basics: [2, 3, 0, 0, 0], ..Default::default() };
        let deck = crate::game::setup::from_build(&d, &build, "Blue").unwrap();
        assert_eq!(deck.stems.len(), 6);
        assert_eq!(deck.cards["~basic/island"].art.as_deref(), Some("a.png"));
        assert_eq!(deck.cards["~basic/plains"], crate::game::setup::basic(0).1);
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

    /// Play Mode keeps its drafts and games in its library and sends their
    /// cards and keywords to its AI opponents: none from behind a link out
    /// of the set nobody allowed (someone's cards in `card/shared`, their
    /// keyword linked into `keywords/`).
    #[cfg(unix)]
    #[test]
    fn nothing_behind_a_link_nobody_allowed_is_dealt_or_played() {
        let dir = set();
        let root = dir.path();
        crate::links::opened(root);
        let outside = tempfile::tempdir().unwrap();
        fs::create_dir(outside.path().join("cards")).unwrap();
        fs::write(outside.path().join("cards/secret.toml"), "name='Secret'\nrarity='common'\nrules_text='Mine'")
            .unwrap();
        fs::write(outside.path().join("hidden.toml"), "name='Hidden'\nreminder='Not to be sent.'").unwrap();
        std::os::unix::fs::symlink(outside.path().join("cards"), root.join("card/shared")).unwrap();
        std::os::unix::fs::symlink(outside.path().join("hidden.toml"), root.join("keywords/hidden.toml")).unwrap();
        fs::write(
            print_run::run_path(root, "cube"),
            "kind='print-run'\nseed=7\n[sheet]\norder='list'\ncards=['12 a','12 b']",
        )
        .unwrap();
        let dealt = deal(root, "cube", false, None, 1).unwrap();
        assert!(
            dealt.keywords.contains_key("Bounce") && !dealt.keywords.contains_key("Hidden"),
            "{:?}",
            dealt.keywords
        );
        let cards = crate::game::setup::set(root);
        assert!(cards.contains_key("a"), "{:?}", cards.keys());
        assert!(!cards.values().any(|card| card.name == "Secret"), "{:?}", cards.keys());
        let keywords = crate::game::setup::keywords(root);
        assert!(keywords.contains_key("Bounce") && !keywords.contains_key("Hidden"), "{keywords:?}");
    }

    #[test]
    fn freeze_preserves_printed_translations_not_design_notes_or_gameplay_changes() {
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
    fn all_print_runs_deal_as_one_pile_without_the_basic_land_runs() {
        let dir = set();
        let root = dir.path();
        assert!(deal(root, ALL_RUNS, false, None, 2).unwrap_err().to_string().contains("Create a print run"));
        let run = |seed: u32, template: &str, cards: &str| {
            format!("kind='print-run'\ntemplate='{template}'\nseed={seed}\n[sheet]\norder='list'\ncards=[{cards}]")
        };
        fs::write(print_run::run_path(root, "lands"), run(1, "basic-lands", "'40 b'")).unwrap();
        // Only basic lands so far: better those than no draft at all.
        assert_eq!(deal(root, ALL_RUNS, false, None, 1).unwrap().runs.len(), 1);
        fs::write(print_run::run_path(root, "rares"), run(5, "custom", "'24 a'")).unwrap();
        fs::write(print_run::run_path(root, "commons"), run(9, "custom", "'30 b', '4 t'")).unwrap();
        let draft = deal(root, ALL_RUNS, false, None, 2).unwrap();
        assert_eq!(
            (draft.name.as_str(), draft.packs.len(), draft.size(), draft.leftovers),
            ("All print runs", 24, 2, 6)
        );
        assert_eq!(draft.runs.keys().collect::<Vec<_>>(), ["commons", "rares"]);
        let count = |stem: &str| draft.copies.iter().filter(|s| *s == stem).count();
        assert_eq!((count("a") + count("b"), count("t")), (48, 0));
        assert!(count("a") > 0 && count("b") > 0, "both runs feed the pile");
        // The first run's seed by default, so a preview doesn't change by itself.
        assert_eq!(draft, deal(root, ALL_RUNS, false, Some(9), 2).unwrap());
        assert_ne!(draft.copies, deal(root, ALL_RUNS, false, Some(10), 2).unwrap().copies);
        let error = deal(root, ALL_RUNS, false, None, 3).unwrap_err().to_string();
        assert!(error.contains("All print runs has 54") && error.contains("72"), "{error}");
        // Sealed and Arena take the same pile.
        let pools = sealed(root, ALL_RUNS, false, None, 1).unwrap();
        assert_eq!(pools.packs.len(), 6, "your six packs alone");
        assert_eq!(sealed_table(root, ALL_RUNS, false, None, 1).unwrap().packs.len(), 48);
        let offers = arena(root, ALL_RUNS, false, None, &[], ranking::Filter::Both);
        assert!(offers.unwrap_err().to_string().contains("three distinct"));
        // One named run still deals only itself.
        assert_eq!(deal(root, "rares", false, None, 1).unwrap().runs.len(), 1);
    }

    #[test]
    fn sealed_shuffles_one_fresh_cube_per_seat_without_replacing_cards_within_a_pool() -> Result<()> {
        let dir = set();
        let root = dir.path();
        fs::write(
            print_run::run_path(root, "cube"),
            "kind='print-run'\nseed=7\n[sheet]\norder='list'\ncards=['6 a','6 b','5 t']",
        )?;
        // A new event: your six packs, no opponents.
        let solo = sealed(root, "cube", false, None, 2)?;
        assert_eq!((solo.packs.len(), solo.size(), solo.seats()), (6, 2, 1));
        let d = Draft { deal: solo, ..Draft::default() };
        validate(&d)?;
        assert_eq!((d.pool(0).len(), d.pool(1).len(), d.complete(), d.has_opponents()), (12, 0, true, false));
        // As dealt before, for eight seats: still read as dealt.
        let deal = sealed_table(root, "cube", false, None, 2)?;
        assert_eq!(deal, sealed_table(root, "cube", false, Some(7), 2)?);
        assert_ne!(deal.copies, sealed_table(root, "cube", false, Some(8), 2)?.copies);
        assert_eq!((deal.packs.len(), deal.size(), deal.leftovers, deal.seats()), (48, 2, 0, SEATS));
        assert!(sealed_table(root, "cube", false, None, 3).is_err());
        let d = Draft { deal, ..Draft::default() };
        validate(&d)?;
        let mut orders = HashSet::new();
        for seat in 0..SEATS {
            let pool: Vec<_> = d.pool(seat).into_iter().map(|id| &d.deal.copies[id]).collect();
            assert_eq!(pool.len(), 12);
            assert_eq!(pool.iter().filter(|s| s.as_str() == "a").count(), 6);
            orders.insert(pool);
        }
        assert!(orders.len() > 1);
        Ok(())
    }

    #[test]
    fn arena_uses_distinct_eligible_stems_not_slot_counts_or_print_frequency() -> Result<()> {
        let dir = set();
        let root = dir.path();
        let run = |name, cards| {
            fs::write(
                print_run::run_path(root, name),
                format!("kind='print-run'\n[sheet]\norder='list'\ncards=[{cards}]"),
            )
        };
        run("left", "'2 a','b','t','c +proxy'")?;
        fs::write(root.join("card/c.toml"), "name='C'")?;
        assert!(arena(root, "left", false, None, &[], Filter::Both).is_err());
        run("right", "'c'")?;
        run("all", "'a','b','c'")?;
        fs::create_dir(root.join("boosters"))?;
        fs::write(
            root.join("boosters/game.toml"),
            "kind='draft-booster'\nseed=8\n[sources]\nrare='left'\ncommon=['left','right']\n[extras]\nproxy_run='not-a-source'\n",
        )?;
        let from_recipe = arena(root, "game", true, None, &[], Filter::Both)?;
        let from_cube = arena(root, "all", false, Some(8), &[], Filter::Both)?;
        assert_eq!(from_recipe.runs.len(), 2);
        assert_eq!(from_recipe.cards.len(), 3);
        assert_eq!(from_recipe.copies, from_cube.copies);
        assert_ne!(from_cube.copies, arena(root, "all", false, Some(9), &[], Filter::Both)?.copies);
        validate(&Draft { deal: from_recipe, ..Draft::default() })?;
        Ok(())
    }

    #[test]
    fn sparse_votes_stay_near_neutral_and_even_strong_preferences_are_bounded() {
        assert_eq!(weight(0.5, 400), NEUTRAL);
        assert!((NEUTRAL..1100).contains(&weight(1.0, 1)));
        assert_eq!(weight(1.0, 12), 1250);
        assert!((1400..=1500).contains(&weight(1.0, 900)));
        assert!((500..600).contains(&weight(0.0, 900)));
    }

    #[test]
    fn arena_bias_matches_filtered_gameplay_revisions_and_never_rerolls_a_saved_offer() -> Result<()> {
        let dir = set();
        let root = dir.path();
        fs::write(root.join("card/c.toml"), "name='C'")?;
        fs::write(root.join("card/d.toml"), "name='D'")?;
        fs::write(
            print_run::run_path(root, "tiny"),
            "kind='print-run'\n[sheet]\norder='list'\ncards=['a','b','c','d']",
        )?;
        let sample = |history: &[Draft], filter| arena(root, "tiny", false, Some(82), history, filter);
        // The history: an Arena event as dealt before it was solo, with
        // bots that favor another card.
        let table = |history: &[Draft], filter| arena_table(root, "tiny", false, Some(82), history, filter);
        let deal = table(&[], Filter::Both)?;
        assert_eq!(deal.arena_ranked, 0);
        let mut d = Draft { deal, id: store::new_id(), ..Default::default() };
        for _ in 0..45 {
            for seat in 0..SEATS {
                let turn = d.turn(seat).unwrap();
                let (source, favorite) = if seat == 0 { (Source::Human, "a") } else { (Source::Local, "d") };
                let id =
                    turn.offered.iter().copied().find(|&id| d.deal.copies[id] == favorite).unwrap_or(turn.offered[0]);
                d.lock(seat, turn, id, source, "Favorite".into(), "Stay open".into())?;
            }
        }
        validate(&d)?;
        let history = std::slice::from_ref(&d);
        let human = sample(history, Filter::Human)?;
        assert_eq!(human.arena_ranked, 4);
        assert_eq!(human, sample(history, Filter::Human)?);
        assert_eq!(human.copies, sample(history, Filter::Both)?.copies);
        assert_eq!(d.deal.copies, table(history, Filter::Llm)?.copies);
        let neutral = sample(&[], Filter::Both)?;
        assert_eq!((neutral.packs.len(), neutral.seats()), (45, 1), "a new event: your offers alone");
        let local = table(history, Filter::Local)?;
        let count = |deal: &Deal, stem: &str| deal.copies.iter().filter(|&s| s == stem).count();
        assert!(count(&human, "a") > count(&neutral, "a"));
        assert!(count(&local, "d") > count(&d.deal, "d"));
        let tuned = |n| arena_with_strength(root, "tiny", false, Some(82), history, Filter::Human, n);
        assert_eq!(tuned(100)?, human);
        assert_eq!(tuned(0)?.copies, neutral.copies);
        let offer = |n| tuned(n).unwrap().arena_sampling.unwrap().evidence["a"].clone();
        assert_eq!(offer(0).tickets, NEUTRAL);
        assert!(offer(50).tickets > NEUTRAL && offer(50).tickets < offer(100).tickets);
        assert_eq!(offer(0).counts, offer(100).counts);
        assert_eq!(offer(100).counts.picked, offer(100).counts.offered);
        assert!(tuned(101).is_err());
        let weighted = Draft { deal: human, id: store::new_id(), ..Default::default() };
        store::save(root, &weighted)?;
        fs::write(root.join("card/a.toml"), "name='A'\nmana_cost='{2}'")?;
        fs::write(root.join("keywords/bounce.toml"), "name='Bounce'\nreminder='New meaning.'")?;
        assert_eq!(sample(history, Filter::Human)?.arena_ranked, 2);
        assert_eq!(store::read(root, &weighted.id)?, weighted);
        Ok(())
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
