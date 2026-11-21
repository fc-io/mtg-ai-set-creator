//! A rules-text linter: what a card's file gets wrong against modern
//! Oracle templating and the card format, each finding with an id, a
//! severity, a message and, where one is clear, a fix that changes only
//! the fields it names ([`apply_fix`]). The rules are in [`rules`]; the
//! list is in `docs/set-format.md`, "Lints". Lints about art, which
//! read the disk, are in [`art`].

pub mod art;
mod faces;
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
        Fix { label: label.into(), edits: vec![FieldEdit { field, value: Some(value.into()) }] }
    }
}

/// Everything wrong with `card`, errors first: its layout and faces
/// ([`faces`]), then the rules on each face ([`Card::face`]). A later
/// face's findings name the face ("Ice: …") and have no fix, since fixes
/// edit top-level fields.
pub fn lint(card: &Card) -> Vec<Lint> {
    let mut lints = faces::run(card);
    for (ix, face) in card.face_cards().into_iter().enumerate() {
        let found = rules::run(&face);
        if ix == 0 {
            lints.extend(found);
            continue;
        }
        let wants_art = card.face_wants_art(ix);
        lints.extend(found.into_iter().filter(|lint| wants_art || lint.id != "missing-art-prompt").map(|lint| Lint {
            message: format!("{}: {}", face.name.trim(), lint.message),
            fix: None,
            ..lint
        }));
    }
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
                    // Keep the old style: a one-line string stays one line.
                    let repr = old.to_string();
                    let multiline = repr.trim_start().starts_with("\"\"\"") || repr.trim_start().starts_with("'''");
                    let mut new =
                        if multiline { toml_edit::Value::from(value.as_str()) } else { basic_string(value).parse()? };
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

/// `value` as a one-line TOML basic string: `"Flying\nVigilance"`.
fn basic_string(value: &str) -> String {
    let mut out = String::from("\"");
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            ch if ch.is_control() => out.push_str(&format!("\\u{:04X}", ch as u32)),
            ch => out.push(ch),
        }
    }
    out.push('"');
    out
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
