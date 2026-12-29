//! A rules-text linter: what a card's file gets wrong against modern
//! Oracle templating and the card format, each finding with an id, a
//! severity, a message and, where one is clear, a fix that changes only
//! the fields it names ([`apply_fix`]). The rules are in [`rules`]; the
//! list is in `docs/set-format.md`, "Lints". Lints about art, which
//! read the disk, are in [`art`]; an art prompt not in English in
//! [`art_prompt`], one with style words in [`art_prompt_style`]; keys the
//! app doesn't know in [`unknown_field`]; a Saga, Class or set card type
//! without its reminder text in [`type_reminder`]. The rules that make
//! sense in any language also run on each translation (`[lang.<code>]`),
//! and an English fix changes the translation the same way where it can
//! ([`translated`]).

pub mod art;
pub mod art_prompt;
pub mod art_prompt_style;
mod faces;
pub mod fix_many;
pub mod reminders;
mod rename_key;
mod rules;
mod translated;
pub mod words;
pub(crate) use rules::KEYWORD_ORDER;
pub(crate) use rules::reserved_type;
pub mod type_reminder;
pub mod unknown_field;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod translated_tests;
#[cfg(test)]
mod unknown_field_tests;

use crate::Card;
use toml_edit::Item;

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

/// A change that resolves a lint: fields of one face set to new values
/// or removed.
#[derive(Clone, Debug, PartialEq)]
pub struct Fix {
    /// What the fix does, for a button: `Use "enters"`.
    pub label: String,
    /// The face it edits: 0 the top-level fields, `n` the `n`th
    /// `[[faces]]` table ([`crate::face_edit::table_mut`]).
    pub face: usize,
    pub edits: Vec<FieldEdit>,
    /// A file of the set to rename first ([`apply_rename`]), its fields'
    /// lines naming it changed by `edits`.
    pub rename: Option<FileRename>,
    /// A key of the face renamed, its value kept ([`apply_fix`]).
    pub key: Option<KeyRename>,
}

/// A key in a card file renamed (`rules_txt` → `rules_text`), in the
/// fix's face or that face's `[lang.<code>]` table.
#[derive(Clone, Debug, PartialEq)]
pub struct KeyRename {
    pub lang: Option<String>,
    pub from: String,
    pub to: String,
}

/// A file renamed, both paths relative to the set.
#[derive(Clone, Debug, PartialEq)]
pub struct FileRename {
    pub from: String,
    pub to: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FieldEdit {
    /// A field of the face: `rules_text`.
    pub field: &'static str,
    /// The new value; `None` removes the field.
    pub value: Option<String>,
    /// The translation it edits: `sv` for the face's `[lang.sv]`
    /// (`[faces.lang.sv]`); `None` for the face's own (English) field.
    pub lang: Option<String>,
}

impl Fix {
    fn set(label: impl Into<String>, field: &'static str, value: impl Into<String>) -> Fix {
        Fix {
            label: label.into(),
            face: 0,
            edits: vec![FieldEdit { field, value: Some(value.into()), lang: None }],
            rename: None,
            key: None,
        }
    }

    pub(crate) fn remove(label: impl Into<String>, fields: &[&'static str]) -> Fix {
        let edits = fields.iter().map(|&field| FieldEdit { field, value: None, lang: None }).collect();
        Fix { label: label.into(), face: 0, edits, rename: None, key: None }
    }
}

/// The fields a `[[faces]]` table holds itself ([`Card::face`]); a later
/// face's fix may only edit these, the rest being the front's.
const FACE_FIELDS: &[&str] = &[
    "name",
    "mana_cost",
    "color",
    "type_line",
    "art_prompt",
    "rules_text",
    "flavor_text",
    "power",
    "toughness",
    "loyalty",
    "defense",
];

/// Everything wrong with `card`, errors first: its layout and faces
/// ([`faces`]), keys the app doesn't know ([`unknown_field`]), then the rules on each face ([`Card::face`]). A later
/// face's findings name the face ("Ice: …") and fix that face's
/// `[[faces]]` table; a fix that would touch a field the face takes from
/// the front is left out.
pub fn lint(card: &Card) -> Vec<Lint> {
    lint_in_set(card, &[])
}

/// [`lint`] with the set's own keywords: check their parameters and don't
/// suggest a built-in reminder where the set defines its own mechanic.
pub fn lint_in_set(card: &Card, keywords: &[crate::keywords::Keyword]) -> Vec<Lint> {
    lint_with_policy(card, keywords, &reminders::Policy::default())
}

fn lint_with_policy(card: &Card, keywords: &[crate::keywords::Keyword], policy: &reminders::Policy) -> Vec<Lint> {
    let mut lints = faces::run(card);
    lints.extend(unknown_field::run(card));
    for (ix, face) in card.face_cards().into_iter().enumerate() {
        let mut found = rules::run(&face);
        reminders::check(&face, keywords, policy, None, &mut found);
        if ix == 0 {
            lints.extend(found);
            continue;
        }
        let wants_art = card.face_wants_art(ix);
        let art_prompt = |id| matches!(id, "missing-art-prompt" | "art-prompt-language" | "art-prompt-style");
        lints.extend(found.into_iter().filter(|lint| wants_art || !art_prompt(lint.id)).map(|lint| {
            Lint {
                message: format!("{}: {}", face.name.trim(), lint.message),
                fix: lint
                    .fix
                    .filter(|fix| fix.edits.iter().all(|edit| FACE_FIELDS.contains(&edit.field)))
                    .map(|fix| Fix { face: ix, ..fix }),
                ..lint
            }
        }));
    }
    if !keywords.is_empty() {
        lints.extend(crate::keywords::lint(card, keywords));
    }
    lints.sort_by_key(|lint| lint.severity);
    lints
}

/// [`lint_in_set`] with the set's keywords, the set's own checks
/// ([`crate::checks`], `checks.toml`), the rules that make sense in any
/// language run on each of the card's translations, in every language
/// it has (an English lint's fix then changes the translation too where
/// it can; [`translated`]), and, when the set's language isn't English,
/// `translation-missing` for each face whose text has no translation
/// ([`crate::lang::missing`]) and `keyword-translation` for a set keyword
/// its translation leaves out ([`crate::lang::keyword_lint`]).
pub fn lint_for_set(card: &Card, set: &crate::SetMeta) -> Vec<Lint> {
    let card = &*set.bind(card);
    let mut lints = lint_with_policy(card, &set.keywords, &set.reminder_lints);
    // A real Magic card has its art, so none is to be drawn from a prompt,
    // and calls itself as it was printed.
    if crate::magic_set::scryfall_code(set).is_some() {
        lints.retain(|lint| !matches!(lint.id, "missing-art-prompt" | "self-name"));
    }
    let found = translated::run(card, set);
    if !found.is_empty() {
        lints = translated::fold(card, lints, found);
        lints.sort_by_key(|lint| lint.severity);
    }
    if !set.checks.checks.is_empty() {
        lints.extend(crate::checks::lint(card, &set.checks, &set.keywords));
        lints.sort_by_key(|lint| lint.severity);
    }
    if !set.locale.is_english() {
        lints.extend(crate::lang::missing::lint(card, &set.locale, &set.keywords));
        lints.extend(crate::lang::keyword_lint::lint(card, &set.locale, &set.keywords));
        lints.extend(crate::lang::terms::card_lints(card, &set.locale));
        lints.sort_by_key(|lint| lint.severity);
    }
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

/// `text` (a card file) with `fix` applied: its key renamed, then each
/// named field of its face replaced in place, keeping its comments, or
/// added at the end of that face's table; every other line stays as it
/// was.
pub fn apply_fix(text: &str, fix: &Fix) -> anyhow::Result<String> {
    let renamed;
    let text = match &fix.key {
        Some(key) => {
            renamed = rename_key::apply(text, fix.face, key)?;
            renamed.as_str()
        }
        None => text,
    };
    if fix.edits.is_empty() {
        return Ok(text.to_string());
    }
    let mut doc: toml_edit::DocumentMut = text.parse()?;
    let table = crate::face_edit::table_mut(&mut doc, fix.face)?;
    for edit in &fix.edits {
        let Some(code) = &edit.lang else {
            set_field(table, edit.field, edit.value.as_deref())?;
            continue;
        };
        // The face's `[lang.<code>]`, made when the card has none.
        let path = format!("lang.{code}.{}", edit.field);
        let own = table.get_mut("lang").and_then(|lang| lang.get_mut(code.as_str())).and_then(Item::as_table_mut);
        match (own, edit.value.as_deref()) {
            (Some(own), value) => set_field(own, edit.field, value)?,
            (None, Some(value)) => crate::face_edit::set_path(table, &path, value)?,
            (None, None) => {}
        }
    }
    Ok(doc.to_string())
}

/// Sets `field` of `table` to `value` in place, keeping its comments and
/// its style (a one-line string stays one line), or adds it at the end;
/// `None` removes it.
fn set_field(table: &mut toml_edit::Table, field: &str, value: Option<&str>) -> anyhow::Result<()> {
    let Some(value) = value else {
        table.remove(field);
        return Ok(());
    };
    match table.get_mut(field) {
        Some(Item::Value(old)) => {
            let decor = old.decor().clone();
            let repr = old.to_string();
            let multiline = repr.trim_start().starts_with("\"\"\"") || repr.trim_start().starts_with("'''");
            let mut new = if multiline { toml_edit::Value::from(value) } else { basic_string(value).parse()? };
            *new.decor_mut() = decor;
            *old = new;
        }
        _ => {
            table.insert(field, toml_edit::value(value));
        }
    }
    Ok(())
}

/// Renames the file `fix` renames, if any, under the set at `root`; never
/// over another file. Before [`apply_fix`], which changes the lines.
pub fn apply_rename(root: &std::path::Path, fix: &Fix) -> anyhow::Result<()> {
    let Some(rename) = &fix.rename else { return Ok(()) };
    let to = root.join(&rename.to);
    anyhow::ensure!(!to.exists(), "{} exists", rename.to);
    crate::links::rename(&root.join(&rename.from), &to)?;
    Ok(())
}

/// `text` (a card file of the set at `root`) with every fix of the lint
/// `id` applied, linted again after each (a card may have one per face,
/// or fixes of the same field), as Issues' one-click fixes do: the
/// card's translations included ([`lint_for_set`]); renames the files
/// they rename. None when no lint of that kind on it has a fix (a fix is
/// per occurrence: `self-name` has none where the name is part of another
/// word).
pub fn fix_all_of(
    root: &std::path::Path,
    text: &str,
    id: &str,
    set: &crate::SetMeta,
) -> anyhow::Result<Option<String>> {
    let mut text = text.to_string();
    let mut fixed = false;
    // Each pass fixes one; a few fixes per card at most, the cap only
    // guards against a fix that brings its lint back.
    for _ in 0..16 {
        let card = set.parse_card(&text)?;
        let mut lints = lint_for_set(&card, set);
        lints.extend(art::card_art_lints(root, &card));
        let Some(fix) = lints.into_iter().filter(|lint| lint.id == id).find_map(|lint| lint.fix) else { break };
        apply_rename(root, &fix)?;
        let next = apply_fix(&text, &fix)?;
        if next == text {
            break;
        }
        text = next;
        fixed = true;
    }
    Ok(fixed.then_some(text))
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
