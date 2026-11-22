//! What's worth saying about a run ([`check`]): not generated, out of
//! date, edited by hand, cards unused or missing, short boosters, and
//! values in the file that don't read. The Print Run tab's warnings strip,
//! `run check` and `print` show these.

use std::collections::HashSet;
use std::fmt;

use super::rarity::is_basic_land;
use super::{Kind, Problem, Run, SetCard, boosters};
use crate::faces::CardLayout;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Warning {
    /// No `[generated]` yet: nothing to print.
    NotGenerated,
    /// The recipe changed after the print was generated.
    OutOfDate,
    /// The generated print was changed by hand.
    Edited,
    /// Pool cards in no group. `note`: a booster run, which can't be
    /// expected to hold every card, so shown collapsed.
    Unused { cards: Vec<String>, note: bool },
    /// Generated cards with no card file (or one that doesn't read):
    /// skipped when printing.
    Missing(Vec<String>),
    /// Boosters with fewer cards than their slots: label, cards, slots.
    Short(Vec<(String, u32, u32)>),
    /// A value in the file that doesn't read.
    Problem(Problem),
}

impl Warning {
    /// Whether `run check` fails on it, and `print` refuses (out of date
    /// unless `--stale-ok`).
    pub fn blocks(&self) -> bool {
        matches!(self, Warning::NotGenerated | Warning::OutOfDate | Warning::Missing(_))
    }
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

impl fmt::Display for Warning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Warning::NotGenerated => write!(f, "Not generated yet: Generate to make the print."),
            Warning::OutOfDate => write!(f, "Out of date: the run changed after this print was generated."),
            Warning::Edited => write!(f, "Edited by hand since it was generated; Regenerate discards the edits."),
            Warning::Unused { cards, note } => write!(
                f,
                "{} {}: {}",
                plural(cards.len(), "card", "cards"),
                if *note { "not in any booster" } else { "not printed" },
                cards.join(", ")
            ),
            Warning::Missing(cards) => {
                write!(
                    f,
                    "Missing: {} with no card file, skipped when printing: {}",
                    plural(cards.len(), "card", "cards"),
                    cards.join(", ")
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
            Warning::Problem(problem) => write!(f, "{problem}"),
        }
    }
}

/// The warnings for `run` (with the file's `problems`), given the set's
/// cards that read.
pub fn check(run: &Run, problems: &[Problem], cards: &[SetCard]) -> Vec<Warning> {
    let mut warnings: Vec<Warning> = problems.iter().cloned().map(Warning::Problem).collect();
    let Some(generated) = &run.generated else {
        warnings.insert(0, Warning::NotGenerated);
        return warnings;
    };
    let mut first = Vec::new();
    if run.out_of_date() {
        first.push(Warning::OutOfDate);
    }
    if generated.edited {
        first.push(Warning::Edited);
    }
    let names: HashSet<&str> = cards.iter().map(|c| c.name.as_str()).collect();
    let used: HashSet<&str> = generated.groups.iter().flat_map(|g| g.cards.iter().map(|l| l.card.as_str())).collect();
    let mut missing: Vec<String> = used.iter().filter(|c| !names.contains(*c)).map(|c| c.to_string()).collect();
    missing.sort();
    if !missing.is_empty() {
        first.push(Warning::Missing(missing));
    }
    let recipe = &run.recipe;
    if recipe.kind.boosters() {
        let want = boosters::slots_for(recipe.booster_kind(), &recipe.booster).len() as u32;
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
    }
    // The cards the run means to print: for playset and pool those with
    // copies, for proxies with `all` every card, for boosters every card
    // but basic lands.
    let intended = |card: &SetCard| -> bool {
        if recipe.exclude.contains(&card.name) || card.card.card_layout() == CardLayout::Token {
            return false;
        }
        let basic = is_basic_land(&card.card);
        let default = match recipe.kind {
            Kind::Playset if basic => recipe.playset.basic_lands,
            Kind::Playset => recipe.playset.copies,
            Kind::Pool => recipe.pool.counts.of(&card.card),
            Kind::Proxies => recipe.proxies.all,
            _ => u32::from(!basic),
        };
        recipe.count_of(&card.name).unwrap_or(default) > 0
    };
    let unused: Vec<String> =
        cards.iter().filter(|c| intended(c) && !used.contains(c.name.as_str())).map(|c| c.name.clone()).collect();
    let covers =
        matches!(recipe.kind, Kind::Playset | Kind::Pool) || (recipe.kind == Kind::Proxies && recipe.proxies.all > 0);
    if !unused.is_empty() && (covers || recipe.kind.boosters()) {
        first.push(Warning::Unused { cards: unused, note: !covers });
    }
    first.extend(warnings);
    first
}
