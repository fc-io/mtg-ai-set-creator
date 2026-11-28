//! What's worth saying about a print run or booster file ([`check`]): not
//! generated, out of date, edited by hand, missing cards, and for
//! boosters the runs they were collated from: changed since, missing,
//! too few copies for the boosters asked for (shortfalls), copies left
//! over, and copies used that no run printed. The tabs' warnings strips,
//! `runs check`, `boosters check` and `print` show these.

use std::collections::{HashMap, HashSet};
use std::fmt;

use super::boosters::{self, Class, Slot, slot_counts};
use super::content::RunContent;
use super::{Extra, Problem, Run, SetCard};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Warning {
    /// No `[generated]` yet: nothing to print.
    NotGenerated,
    /// The recipe changed after the print was generated.
    OutOfDate,
    /// The generated print was changed by hand.
    Edited,
    /// A print run's cards its sheet holds but its generated print doesn't
    /// (cards added to the set since it was generated, or removed by hand).
    Unprinted(Vec<String>),
    /// Generated cards with no card file (or one that doesn't read):
    /// skipped when printing.
    Missing(Vec<String>),
    /// Generated cards named by a file name that several card files in
    /// subfolders share: each name with the ids to write instead
    /// ([`crate::card_ids`]). Skipped when printing, as missing ones.
    Ambiguous(Vec<(String, Vec<String>)>),
    /// Boosters with fewer cards than their slots: label, cards, slots.
    Short(Vec<(String, u32, u32)>),
    /// A run the boosters were collated from changed since: its stem and name.
    RunChanged { run: String, title: String },
    /// A run the boosters use has no file (or isn't a print run).
    RunMissing { run: String, reason: String },
    /// A slot's runs have fewer copies than the boosters asked for need.
    Shortfall { slot: &'static str, runs: String, have: u32, need: u32, boosters: u32 },
    /// Copies of a run no booster took, by class.
    Leftover { title: String, counts: Vec<(Class, u32)> },
    /// Cards the boosters hold more copies of than their runs printed
    /// (added or replaced by hand): card, copies over.
    NotFromRuns(Vec<(String, u32)>),
    /// A value in the file that doesn't read.
    Problem(Problem),
}

impl Warning {
    /// Whether `check` fails on it, and `print` refuses (out of date and
    /// changed runs unless `--stale-ok`).
    pub fn blocks(&self) -> bool {
        matches!(
            self,
            Warning::NotGenerated
                | Warning::OutOfDate
                | Warning::Missing(_)
                | Warning::Ambiguous(_)
                | Warning::RunChanged { .. }
        )
    }

    /// Whether it says the boosters should be regenerated.
    pub fn stale(&self) -> bool {
        matches!(self, Warning::OutOfDate | Warning::RunChanged { .. })
    }
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

impl fmt::Display for Warning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Warning::NotGenerated => write!(f, "Not generated yet: Generate to make the print."),
            Warning::OutOfDate => write!(f, "Out of date: the recipe changed after this print was generated."),
            Warning::Edited => write!(f, "Edited by hand since it was generated; Regenerate discards the edits."),
            Warning::Unprinted(cards) => write!(
                f,
                "{} on the sheet but not in the generated print (Regenerate to add): {}",
                plural(cards.len(), "card", "cards"),
                cards.join(", ")
            ),
            Warning::Missing(cards) => write!(
                f,
                "Missing: {} with no card file, skipped when printing: {}",
                plural(cards.len(), "card", "cards"),
                cards.join(", ")
            ),
            Warning::Ambiguous(cards) => {
                let list: Vec<String> =
                    cards.iter().map(|(name, ids)| format!("{name} (write {})", ids.join(" or "))).collect();
                write!(
                    f,
                    "Ambiguous: {} that several card files share, skipped when printing: {}",
                    plural(cards.len(), "name", "names"),
                    list.join(", ")
                )
            }
            Warning::Short(boosters) => {
                let list: Vec<String> =
                    boosters.iter().map(|(label, have, want)| format!("{label} ({have} of {want})")).collect();
                write!(
                    f,
                    "Short: {} with fewer cards than slots: {}",
                    plural(boosters.len(), "booster", "boosters"),
                    list.join(", ")
                )
            }
            Warning::RunChanged { title, .. } => {
                write!(f, "Print run {title} changed: regenerate the boosters to use it.")
            }
            Warning::RunMissing { reason, .. } => write!(f, "{reason}."),
            Warning::Shortfall { slot, runs, have, need, boosters } => write!(
                f,
                "{runs} {} {have} {} for the {slot} slot; {boosters} boosters need {need}.",
                if runs.contains(" + ") { "have" } else { "has" },
                if *have == 1 { "copy" } else { "copies" }
            ),
            Warning::Leftover { title, counts } => {
                let parts: Vec<String> = counts.iter().map(|(class, n)| format!("{n} {}", class.plural())).collect();
                write!(f, "{} from {title} unused.", parts.join(", "))
            }
            Warning::NotFromRuns(cards) => {
                let list: Vec<String> = cards.iter().map(|(card, n)| format!("{card} ×{n}")).collect();
                write!(
                    f,
                    "{} in the boosters that no run printed (added by hand?): {}",
                    plural(cards.iter().map(|(_, n)| *n as usize).sum(), "copy", "copies"),
                    list.join(", ")
                )
            }
            Warning::Problem(problem) => write!(f, "{problem}"),
        }
    }
}

/// The warnings for `run` (with the file's `problems`), given the set's
/// cards that read and, for boosters, the runs [`super::Recipe::runs_used`]
/// names, in that order, each read or why not.
pub fn check(run: &Run, problems: &[Problem], cards: &[SetCard], runs: &[Result<RunContent, String>]) -> Vec<Warning> {
    let mut warnings: Vec<Warning> = problems.iter().cloned().map(Warning::Problem).collect();
    let mut first = Vec::new();
    let recipe = &run.recipe;
    let stems = recipe.runs_used();
    if recipe.kind.boosters() {
        for (stem, content) in stems.iter().zip(runs) {
            if let Err(reason) = content {
                first.push(Warning::RunMissing { run: stem.clone(), reason: reason.clone() });
            }
        }
    }
    let Some(generated) = &run.generated else {
        first.insert(0, Warning::NotGenerated);
        first.extend(shortfalls(run, cards, runs));
        first.extend(warnings);
        return first;
    };
    if run.out_of_date() {
        first.push(Warning::OutOfDate);
    }
    if recipe.kind.boosters() {
        for (stem, content) in stems.iter().zip(runs) {
            let Ok(content) = content else { continue };
            let then = generated.runs.iter().find(|(r, _)| r == stem).map(|(_, hash)| hash);
            if then != Some(&content.hash) {
                first.push(Warning::RunChanged { run: stem.clone(), title: content.title.clone() });
            }
        }
    }
    if generated.edited {
        first.push(Warning::Edited);
    }
    let names: HashSet<&str> = cards.iter().map(|c| c.name.as_str()).collect();
    let used: HashSet<&str> = generated.groups.iter().flat_map(|g| g.cards.iter().map(|l| l.card.as_str())).collect();
    let mut missing: Vec<String> = used.iter().filter(|c| !names.contains(*c)).map(|c| c.to_string()).collect();
    missing.sort();
    let mut ambiguous = Vec::new();
    missing.retain(|name| {
        let ids: Vec<String> = cards
            .iter()
            .filter(|c| c.name.contains('/') && crate::card_ids::stem(&c.name) == name)
            .map(|c| c.name.clone())
            .collect();
        let unique = ids.len() <= 1;
        if !unique {
            ambiguous.push((name.clone(), ids));
        }
        unique
    });
    if !missing.is_empty() {
        first.push(Warning::Missing(missing));
    }
    if !ambiguous.is_empty() {
        first.push(Warning::Ambiguous(ambiguous));
    }
    if recipe.kind.boosters() {
        let want = boosters::slots_for(recipe.kind, &recipe.booster).len() as u32;
        let short: Vec<(String, u32, u32)> = generated
            .groups
            .iter()
            .map(|g| (g.label.clone(), g.cards.iter().filter(|l| l.extra.is_none()).map(|l| l.count).sum::<u32>()))
            .filter(|(_, have)| *have < want)
            .map(|(label, have)| (label, have, want))
            .collect();
        if !short.is_empty() {
            first.push(Warning::Short(short));
        }
        first.extend(shortfalls(run, cards, runs));
        first.extend(accounting(run, runs, cards));
    } else {
        let mut notes = Vec::new();
        let on_sheet = super::runs::copies(recipe, cards, &mut notes);
        let unprinted: Vec<String> = on_sheet
            .iter()
            .map(|(ix, _)| cards[*ix].name.clone())
            .filter(|name| !used.contains(name.as_str()))
            .collect();
        if !unprinted.is_empty() {
            first.push(Warning::Unprinted(unprinted));
        }
    }
    first.extend(warnings.drain(..));
    first
}

/// The fixed slots whose runs have fewer copies of their rarity than the
/// boosters asked for need (not for `count = "fill"`).
fn shortfalls(run: &Run, cards: &[SetCard], runs: &[Result<RunContent, String>]) -> Vec<Warning> {
    let recipe = &run.recipe;
    let Some(n) = recipe.booster_count() else { return Vec::new() };
    let class_of: HashMap<&str, Class> = cards.iter().map(|c| (c.name.as_str(), Class::of(&c.card))).collect();
    let stems = recipe.runs_used();
    let content = |stem: &String| stems.iter().position(|s| s == stem).and_then(|ix| runs.get(ix)?.as_ref().ok());
    let slots = boosters::slots_for(recipe.kind, &recipe.booster);
    let mut out = Vec::new();
    for (slot, k) in slot_counts(&slots) {
        if slot.varies() {
            continue;
        }
        let from: Vec<&RunContent> = super::collate::sources_for(recipe, slot).iter().filter_map(content).collect();
        if from.is_empty() {
            continue;
        }
        let count = |classes: &[Class]| {
            from.iter()
                .flat_map(|run| run.copies.iter())
                .filter(|copy| class_of.get(copy.card.as_str()).is_some_and(|c| classes.contains(c)))
                .count() as u32
        };
        let mut have = count(slot.takes());
        if slot == Slot::Land && have == 0 {
            // No basic lands: the land slot takes commons.
            have = count(&[Class::Common]);
        }
        let need = n * k as u32;
        if have < need {
            let runs = from.iter().map(|run| run.title.as_str()).collect::<Vec<_>>().join(" + ");
            out.push(Warning::Shortfall { slot: slot_name(slot), runs, have, need, boosters: n });
        }
    }
    out
}

fn slot_name(slot: Slot) -> &'static str {
    slot.key()
}

/// The runs' copies against the boosters' cards: each run's copies no
/// booster took, by class, and copies the boosters hold that no run
/// printed. A card on several runs is taken from them in order.
fn accounting(run: &Run, runs: &[Result<RunContent, String>], cards: &[SetCard]) -> Vec<Warning> {
    let Some(generated) = &run.generated else { return Vec::new() };
    let extras = &run.recipe.extras;
    let mut used: HashMap<&str, u32> = HashMap::new();
    for line in generated.groups.iter().flat_map(|g| g.cards.iter()) {
        let counts = match line.extra {
            None => true,
            Some(Extra::Land) => extras.lands_run.is_some(),
            Some(Extra::Proxy) => extras.proxy_run.is_some(),
        };
        if counts {
            *used.entry(line.card.as_str()).or_default() += line.count;
        }
    }
    let class_of: HashMap<&str, Class> = cards.iter().map(|c| (c.name.as_str(), Class::of(&c.card))).collect();
    let mut out = Vec::new();
    for run in runs.iter().flatten() {
        let mut left: Vec<(Class, u32)> = Vec::new();
        let mut supply: Vec<(&str, u32)> = Vec::new();
        for copy in &run.copies {
            match supply.iter_mut().find(|(card, _)| *card == copy.card) {
                Some((_, n)) => *n += 1,
                None => supply.push((copy.card.as_str(), 1)),
            }
        }
        for (card, have) in supply {
            let want = used.entry(card).or_default();
            let take = (*want).min(have);
            *want -= take;
            if have > take
                && let Some(&class) = class_of.get(card)
            {
                match left.iter_mut().find(|(c, _)| *c == class) {
                    Some((_, n)) => *n += have - take,
                    None => left.push((class, have - take)),
                }
            }
        }
        if !left.is_empty() {
            left.sort();
            out.push(Warning::Leftover { title: run.title.clone(), counts: left });
        }
    }
    let mut over: Vec<(String, u32)> = used
        .into_iter()
        .filter(|(card, n)| *n > 0 && class_of.contains_key(card))
        .map(|(c, n)| (c.to_string(), n))
        .collect();
    over.sort();
    if !over.is_empty() {
        out.push(Warning::NotFromRuns(over));
    }
    out
}
