//! A case's task-specific checks: `[[checks]]` tables with a `kind`, each
//! comparing the set before and after the answer ([`Snapshot`]).
//! `docs/agent-evals.md` lists them.

use serde::{Deserialize, Serialize};

use super::snapshot::{CardFile, Snapshot};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Check {
    /// How many new card files the answer made.
    Created {
        #[serde(default)]
        min: Option<usize>,
        #[serde(default)]
        max: Option<usize>,
    },
    /// Every new card is like this (and there is at least one).
    NewCards {
        /// The mana cost's colors as letters in WUBRG order (`R`, `UB`),
        /// or `colorless`.
        #[serde(default)]
        color: Option<String>,
        #[serde(default)]
        rarity: Option<String>,
        #[serde(default)]
        mana_value: Option<u32>,
        #[serde(default)]
        max_mana_value: Option<u32>,
        /// Words the type line has (any case): `Creature`, `Rune`.
        #[serde(default)]
        type_has: Vec<String>,
        /// Fields each has, not empty (`flavor_text`, `lore`, `galder`).
        #[serde(default)]
        has: Vec<String>,
        /// Fields each leaves out or empty (`flavor_text`).
        #[serde(default)]
        lacks: Vec<String>,
        /// Tagged for this archetype pair (`archetype = ["BR"]`).
        #[serde(default)]
        archetype: Option<String>,
        /// Words the rules text has, on any face (any case).
        #[serde(default)]
        rules_has: Vec<String>,
        /// The card's `layout` (`transform`, `planeswalker`).
        #[serde(default)]
        layout: Option<String>,
        /// The front's rules text has at least this many lines.
        #[serde(default)]
        min_rules_lines: Option<usize>,
        /// At least this many new cards are like this, rather than every one.
        #[serde(default)]
        some: Option<usize>,
    },
    /// At least `min` new cards are tagged for `archetype`.
    Tagged { archetype: String, min: usize },
    /// No two cards of the set share a name after the answer (when they
    /// didn't before).
    DistinctNames {},
    /// No card's `field` has any of `absent` (any case, whole words).
    Nowhere { field: String, absent: Vec<String> },
    /// Each of `files` has every field in `has`, not empty.
    Fields { files: Vec<String>, has: Vec<String> },
    /// The lint `lint` is gone from `file` (and the file still parses).
    LintGone { file: String, lint: String },
    /// At least one of the fields `any` of `file` changed.
    Changed { file: String, any: Vec<String> },
    /// `file`'s `field` has each of `contains` and none of `absent`
    /// (any case).
    Text {
        file: String,
        field: String,
        #[serde(default)]
        contains: Vec<String>,
        #[serde(default)]
        absent: Vec<String>,
    },
    /// `file`'s mana value is within these bounds.
    ManaValue {
        file: String,
        #[serde(default)]
        min: Option<u32>,
        #[serde(default)]
        max: Option<u32>,
    },
    /// At least `min` new lore pages.
    LorePages { min: usize },
    /// A new card names a new lore page in its `lore`.
    LinksNewLore {},
    /// `from` was renamed: it is gone, and a card file took its place
    /// with another name.
    Renamed { from: String },
    /// The goal gaps shrank by at least `by` cards (default 1).
    GapsReduced {
        #[serde(default)]
        by: Option<i64>,
    },
    /// At most `max` existing card files changed (no collateral edits).
    MaxChanged { max: usize },
    /// No new or changed card lacks the reminder text the app doesn't
    /// draw: a Saga's, a Class's or a set card type's (a Rune's), the
    /// `type-reminder` lint. The set's keywords' reminders are the app's.
    Reminders {},
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct CheckResult {
    pub check: String,
    pub passed: bool,
    /// What it found, when it failed (or a count when it passed).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub detail: String,
}

fn result(check: String, failures: Vec<String>) -> CheckResult {
    CheckResult { check, passed: failures.is_empty(), detail: failures.join("; ") }
}

fn colors_of(card: &card::Card) -> String {
    let letters: String = card::mana::colors(card.mana_cost.as_deref().unwrap_or_default())
        .into_iter()
        .map(|color| color.letter())
        .collect();
    if letters.is_empty() { "colorless".into() } else { letters }
}

fn mana_value(card: &card::Card) -> u32 {
    card::mana::mana_value(card.mana_cost.as_deref().unwrap_or_default())
}

fn missing_fields(file: &CardFile, has: &[String]) -> Vec<String> {
    has.iter().filter(|field| file.field(field).is_none()).cloned().collect()
}

/// The names more than one card of `snapshot` has (any case).
fn duplicate_names(snapshot: &Snapshot) -> Vec<String> {
    let mut seen = std::collections::BTreeMap::<String, usize>::new();
    for file in snapshot.cards.values() {
        *seen.entry(file.card.name.trim().to_lowercase()).or_default() += 1;
    }
    seen.into_iter().filter(|(_, n)| *n > 1).map(|(name, _)| name).collect()
}

/// `field` of every face of the card, a line each.
fn all_faces(file: &CardFile, field: &str) -> String {
    let mut out = file.field(field).unwrap_or_default();
    for face in file.card.face_cards().iter().skip(1) {
        let value = match field {
            "rules_text" => face.rules_text.clone(),
            "type_line" => face.type_line.clone(),
            "flavor_text" => face.flavor_text.clone(),
            "name" => Some(face.name.clone()),
            _ => None,
        };
        out.push('\n');
        out.push_str(&value.unwrap_or_default());
    }
    out
}

/// Whether `word` (any case) is in `text` (lower case) as a whole word
/// or the start of one ("Spirit" in "Spirits").
fn has_word(text: &str, word: &str) -> bool {
    let word = word.to_lowercase();
    text.match_indices(&word).any(|(at, _)| text[..at].chars().next_back().is_none_or(|c| !c.is_alphanumeric()))
}

impl Check {
    /// What a new card lacks of a `new_cards` check's wants; empty when
    /// it is like that (or for any other check).
    fn unlike(&self, file: &CardFile) -> Vec<String> {
        let Check::NewCards {
            color,
            rarity,
            mana_value: mv,
            max_mana_value,
            type_has,
            has,
            lacks,
            archetype,
            rules_has,
            layout,
            min_rules_lines,
            ..
        } = self
        else {
            return Vec::new();
        };
        let card = &file.card;
        let mut wrong = Vec::new();
        if let Some(color) = color.as_deref().filter(|want| !colors_of(card).eq_ignore_ascii_case(want)) {
            wrong.push(format!("color {} (want {color})", colors_of(card)));
        }
        let got = card.rarity.as_deref().unwrap_or_default();
        if let Some(rarity) = rarity.as_deref().filter(|want| !got.eq_ignore_ascii_case(want)) {
            wrong.push(format!("rarity {got:?} (want {rarity})"));
        }
        if let Some(want) = mv.filter(|want| mana_value(card) != *want) {
            wrong.push(format!("mana value {} (want {want})", mana_value(card)));
        }
        if let Some(max) = max_mana_value.filter(|max| mana_value(card) > *max) {
            wrong.push(format!("mana value {} (max {max})", mana_value(card)));
        }
        let type_line = all_faces(file, "type_line").to_lowercase();
        for word in type_has.iter().filter(|word| !type_line.contains(&word.to_lowercase())) {
            wrong.push(format!("type line has no {word}"));
        }
        for field in missing_fields(file, has) {
            wrong.push(format!("no {field}"));
        }
        for field in lacks.iter().filter(|field| file.field(field).is_some_and(|value| !value.trim().is_empty())) {
            wrong.push(format!("has {field}"));
        }
        if let Some(pair) = archetype.as_deref().filter(|pair| !card::design::tagged_for(card, pair)) {
            wrong.push(format!("not tagged {pair}"));
        }
        let rules = all_faces(file, "rules_text").to_lowercase();
        for word in rules_has.iter().filter(|word| !rules.contains(&word.to_lowercase())) {
            wrong.push(format!("rules have no “{word}”"));
        }
        let got = file.field("layout").unwrap_or_default();
        if let Some(layout) = layout.as_deref().filter(|want| !got.eq_ignore_ascii_case(want)) {
            wrong.push(format!("layout {got:?} (want {layout})"));
        }
        let lines = card.rules_text.as_deref().unwrap_or_default().lines().filter(|l| !l.trim().is_empty()).count();
        if let Some(min) = min_rules_lines.filter(|min| lines < *min) {
            wrong.push(format!("{lines} rules lines (want {min})"));
        }
        wrong
    }

    /// Runs the check on the set `before` and `after` the answer.
    pub fn run(&self, before: &Snapshot, after: &Snapshot) -> CheckResult {
        let name = self.describe();
        match self {
            Check::Created { min, max } => {
                let n = after.created(before).count();
                let mut failures = Vec::new();
                if min.is_some_and(|min| n < min) || max.is_some_and(|max| n > max) {
                    failures.push(format!("made {n}"));
                }
                CheckResult { detail: format!("made {n}"), ..result(name, failures) }
            }
            Check::NewCards { some, .. } => {
                let mut failures = Vec::new();
                let new: Vec<_> = after.created(before).collect();
                if new.is_empty() {
                    failures.push("no new cards".into());
                }
                let mut matching = 0;
                let mut unlike = Vec::new();
                for (path, file) in &new {
                    let wrong = self.unlike(file);
                    if wrong.is_empty() {
                        matching += 1;
                    } else {
                        unlike.push(format!("{path}: {}", wrong.join(", ")));
                    }
                }
                match some {
                    Some(n) if matching >= *n => {}
                    Some(n) => failures.push(format!("{matching} of {n} like this; {}", unlike.join("; "))),
                    None => failures.extend(unlike),
                }
                result(name, failures)
            }
            Check::Tagged { archetype, min } => {
                let n =
                    after.created(before).filter(|(_, file)| card::design::tagged_for(&file.card, archetype)).count();
                let failures = if n < *min { vec![format!("{n} tagged")] } else { Vec::new() };
                CheckResult { detail: format!("{n} tagged"), ..result(name, failures) }
            }
            Check::DistinctNames {} => {
                let failures = duplicate_names(after)
                    .into_iter()
                    .filter(|name| !duplicate_names(before).contains(name))
                    .map(|name| format!("“{name}” twice"))
                    .collect();
                result(name, failures)
            }
            Check::Nowhere { field, absent } => {
                let failures = after
                    .cards
                    .iter()
                    .filter_map(|(path, file)| {
                        let text = all_faces(file, field).to_lowercase();
                        let found: Vec<&String> = absent.iter().filter(|word| has_word(&text, word)).collect();
                        (!found.is_empty()).then(|| {
                            let words: Vec<&str> = found.iter().map(|word| word.as_str()).collect();
                            format!("{path}: {}", words.join(", "))
                        })
                    })
                    .collect();
                result(name, failures)
            }
            Check::Fields { files, has } => {
                let failures = files
                    .iter()
                    .filter_map(|path| match after.cards.get(path) {
                        None => Some(format!("{path}: not there or doesn't parse")),
                        Some(file) => {
                            let missing = missing_fields(file, has);
                            (!missing.is_empty()).then(|| format!("{path}: no {}", missing.join(", ")))
                        }
                    })
                    .collect();
                result(name, failures)
            }
            Check::LintGone { file, lint } => {
                let failures = match after.cards.get(file) {
                    None => vec![format!("{file}: not there or doesn't parse")],
                    Some(now) if now.lints.contains(&lint.as_str()) => vec![format!("{file} still has {lint}")],
                    Some(_) => Vec::new(),
                };
                result(name, failures)
            }
            Check::Changed { file, any } => {
                let failures = match (before.cards.get(file), after.cards.get(file)) {
                    (Some(was), Some(now)) if any.iter().any(|field| was.field(field) != now.field(field)) => {
                        Vec::new()
                    }
                    (Some(_), Some(_)) => vec![format!("none of {} changed", any.join(", "))],
                    _ => vec![format!("{file}: not there or doesn't parse")],
                };
                result(name, failures)
            }
            Check::Text { file, field, contains, absent } => {
                let failures = match after.cards.get(file) {
                    None => vec![format!("{file}: not there or doesn't parse")],
                    Some(now) => {
                        let text = now.field(field).unwrap_or_default().to_lowercase();
                        let lacking = contains.iter().filter(|word| !text.contains(&word.to_lowercase()));
                        let present = absent.iter().filter(|word| text.contains(&word.to_lowercase()));
                        lacking
                            .map(|word| format!("no “{word}”"))
                            .chain(present.map(|word| format!("still “{word}”")))
                            .collect()
                    }
                };
                result(name, failures)
            }
            Check::ManaValue { file, min, max } => {
                let failures = match after.cards.get(file) {
                    None => vec![format!("{file}: not there or doesn't parse")],
                    Some(now) => {
                        let n = mana_value(&now.card);
                        let off = min.is_some_and(|min| n < min) || max.is_some_and(|max| n > max);
                        if off { vec![format!("mana value {n}")] } else { Vec::new() }
                    }
                };
                result(name, failures)
            }
            Check::LorePages { min } => {
                let n = after.lore.difference(&before.lore).count();
                let failures = if n < *min { vec![format!("{n} new pages")] } else { Vec::new() };
                result(name, failures)
            }
            Check::LinksNewLore {} => {
                let pages: Vec<String> = after
                    .lore
                    .difference(&before.lore)
                    .map(|page| page.trim_start_matches("lore/").trim_end_matches(".md").to_lowercase())
                    .collect();
                let linked = after.created(before).any(|(_, file)| {
                    file.card.lore.iter().any(|link| {
                        let link = link.trim_start_matches("lore/").trim_end_matches(".md").to_lowercase();
                        pages.iter().any(|page| *page == link || page.rsplit('/').next() == Some(link.as_str()))
                    })
                });
                let failures = match (pages.is_empty(), linked) {
                    (true, _) => vec!["no new lore page".into()],
                    (false, false) => vec!["no new card links a new page".into()],
                    _ => Vec::new(),
                };
                result(name, failures)
            }
            Check::Renamed { from } => {
                let old_name = before.cards.get(from).map(|file| file.card.name.clone()).unwrap_or_default();
                let failures = if after.cards.contains_key(from) {
                    vec![format!("{from} is still there")]
                } else if !after.created(before).any(|(_, file)| file.card.name != old_name) {
                    vec!["no card took its place under another name".into()]
                } else {
                    Vec::new()
                };
                result(name, failures)
            }
            Check::GapsReduced { by } => {
                let by = by.unwrap_or(1);
                let shrank = before.gap_total - after.gap_total;
                let failures = if shrank < by {
                    vec![format!("gaps {} → {}", before.gap_total, after.gap_total)]
                } else {
                    Vec::new()
                };
                CheckResult {
                    detail: format!("gaps {} → {}", before.gap_total, after.gap_total),
                    ..result(name, failures)
                }
            }
            Check::Reminders {} => {
                let touched = after.created(before).chain(after.changed(before));
                let failures = touched
                    .filter(|(_, file)| file.lints.contains(&"type-reminder"))
                    .map(|(path, _)| format!("{path}: no reminder text"))
                    .collect();
                result(name, failures)
            }
            Check::MaxChanged { max } => {
                let changed: Vec<&String> = after.changed(before).map(|(path, _)| path).collect();
                let failures = if changed.len() > *max {
                    vec![format!(
                        "{} changed: {}",
                        changed.len(),
                        changed.iter().take(5).map(|p| p.as_str()).collect::<Vec<_>>().join(", ")
                    )]
                } else {
                    Vec::new()
                };
                result(name, failures)
            }
        }
    }

    /// One line for the report: "created ≥ 5", "lint etb-wording gone from card/x.toml".
    pub fn describe(&self) -> String {
        match self {
            Check::Created { min, max } => match (min, max) {
                (Some(min), Some(max)) if min == max => format!("created {min}"),
                (Some(min), Some(max)) => format!("created {min}–{max}"),
                (Some(min), None) => format!("created ≥ {min}"),
                (None, Some(max)) => format!("created ≤ {max}"),
                (None, None) => "created".into(),
            },
            Check::NewCards {
                color,
                rarity,
                mana_value,
                max_mana_value,
                type_has,
                has,
                lacks,
                archetype,
                rules_has,
                layout,
                min_rules_lines,
                some,
            } => {
                let mut parts = Vec::new();
                parts.extend(color.iter().cloned());
                parts.extend(rarity.iter().cloned());
                parts.extend(mana_value.map(|n| format!("MV {n}")));
                parts.extend(max_mana_value.map(|n| format!("MV ≤ {n}")));
                parts.extend(type_has.iter().cloned());
                parts.extend(archetype.iter().map(|pair| format!("tagged {pair}")));
                parts.extend(has.iter().map(|field| format!("has {field}")));
                parts.extend(lacks.iter().map(|field| format!("no {field}")));
                parts.extend(rules_has.iter().map(|word| format!("rules “{word}”")));
                parts.extend(layout.iter().map(|layout| format!("layout {layout}")));
                parts.extend(min_rules_lines.map(|n| format!("≥ {n} rules lines")));
                match some {
                    Some(n) => format!("≥ {n} new cards: {}", parts.join(", ")),
                    None => format!("new cards: {}", parts.join(", ")),
                }
            }
            Check::Fields { files, has } => format!("{} cards have {}", files.len(), has.join(", ")),
            Check::LintGone { file, lint } => format!("{lint} gone from {file}"),
            Check::Changed { file, any } => format!("{file}: {} changed", any.join(" or ")),
            Check::Text { file, field, .. } => format!("{file}: {field} wording"),
            Check::ManaValue { file, min, max } => match (min, max) {
                (Some(min), Some(max)) => format!("{file}: MV {min}–{max}"),
                (None, Some(max)) => format!("{file}: MV ≤ {max}"),
                (Some(min), None) => format!("{file}: MV ≥ {min}"),
                (None, None) => format!("{file}: MV"),
            },
            Check::LorePages { min } => format!("≥ {min} new lore pages"),
            Check::LinksNewLore {} => "a new card links the new lore".into(),
            Check::Renamed { from } => format!("{from} renamed"),
            Check::GapsReduced { by } => format!("goal gaps down by ≥ {}", by.unwrap_or(1)),
            Check::MaxChanged { max } => format!("≤ {max} existing cards changed"),
            Check::Tagged { archetype, min } => format!("≥ {min} new cards tagged {archetype}"),
            Check::DistinctNames {} => "no two cards share a name".into(),
            Check::Nowhere { field, absent } => format!("no card's {field} has {}", absent.join(", ")),
            Check::Reminders {} => "Sagas, Classes and set card types have reminder text".into(),
        }
    }
}
