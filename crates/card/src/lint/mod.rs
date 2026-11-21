//! A rules-text linter: what a card's file gets wrong against modern
//! Oracle templating and the card format, each finding with an id, a
//! severity, a message and, where one is clear, a fix that changes only
//! the fields it names ([`apply_fix`]). The rules are in [`rules`]; the
//! list is in `docs/set-format.md`, "Lints".

mod rules;
#[cfg(test)]
mod tests;

use crate::Card;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    /// The card is wrong: a broken cost, P/T on a sorcery.
    Error,
    /// Out of date or likely wrong templating.
    Warn,
    /// A suggestion.
    Info,
}

impl Severity {
    pub fn name(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warn => "warn",
            Severity::Info => "info",
        }
    }
}

/// One finding.
#[derive(Clone, Debug, PartialEq)]
pub struct Lint {
    /// Stable and kebab-case: `etb-wording`.
    pub id: &'static str,
    pub severity: Severity,
    pub message: String,
    pub fix: Option<Fix>,
}

/// A change that resolves a lint: fields set to new values or removed.
#[derive(Clone, Debug, PartialEq)]
pub struct Fix {
    /// What the fix does, for a button: `Use "enters"`.
    pub label: String,
    pub edits: Vec<FieldEdit>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FieldEdit {
    /// A top-level field of the card: `rules_text`.
    pub field: &'static str,
    /// The new value; `None` removes the field.
    pub value: Option<String>,
}

impl Fix {
    fn set(label: impl Into<String>, field: &'static str, value: impl Into<String>) -> Fix {
        Fix {
            label: label.into(),
            edits: vec![FieldEdit {
                field,
                value: Some(value.into()),
            }],
        }
    }
}

/// Everything wrong with `card`, errors first.
pub fn lint(card: &Card) -> Vec<Lint> {
    let mut lints = rules::run(card);
    lints.sort_by_key(|lint| lint.severity);
    lints
}

/// How many errors, warnings and infos.
pub fn counts(lints: &[Lint]) -> [usize; 3] {
    let mut counts = [0; 3];
    for lint in lints {
        counts[lint.severity as usize] += 1;
    }
    counts
}

/// `text` (a card file) with `fix` applied: each named field replaced in
/// place, keeping its comments, or added at the end of the top-level
/// fields; every other line stays as it was.
pub fn apply_fix(text: &str, fix: &Fix) -> anyhow::Result<String> {
    let mut doc: toml_edit::DocumentMut = text.parse()?;
    for edit in &fix.edits {
        match &edit.value {
            None => {
                doc.remove(edit.field);
            }
            Some(value) => match doc.get_mut(edit.field) {
                Some(toml_edit::Item::Value(old)) => {
                    let decor = old.decor().clone();
                    let mut new = toml_edit::Value::from(value.as_str());
                    *new.decor_mut() = decor;
                    *old = new;
                }
                _ => {
                    doc.insert(edit.field, toml_edit::value(value.as_str()));
                }
            },
        }
    }
    Ok(doc.to_string())
}

/// The lines of `lints` for a prompt or a log: `error pt-missing: …`.
pub fn summary(lints: &[Lint]) -> String {
    lints
        .iter()
        .map(|lint| {
            let fix = match &lint.fix {
                Some(fix) => format!(" (fix: {})", fix.label),
                None => String::new(),
            };
            format!("{} {}: {}{fix}", lint.severity.name(), lint.id, lint.message)
        })
        .collect::<Vec<_>>()
        .join("\n")
}
