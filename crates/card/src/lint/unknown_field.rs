//! `unknown-field`: a key in a card file the app doesn't know (not in
//! [`crate::fields::known`] at its level, nor one of the card's own,
//! [`crate::fields::is_own`]), at the top level, in a `[[faces]]` table
//! or in a `[lang.<code>]` table. When a known key is close (edit
//! distance, any case, `_` and `-` ignored), it says so, and the fix
//! renames the key in place ([`super::KeyRename`]), unless that key is
//! there already. A card's own key in a face (`lore`, `flag`) says to
//! move it up.

use super::{Fix, KeyRename, Lint, Severity};
use crate::Card;
use crate::fields::{Level, is_own, known};

pub(super) const ID: &str = "unknown-field";

/// The unknown keys of `card`, in the file's order.
pub(super) fn run(card: &Card) -> Vec<Lint> {
    let mut lints = Vec::new();
    lints.extend(check(&card.types, &card.extra, Level::Card, 0, None, &keys_of(card), ""));
    for (code, lang) in &card.lang {
        let prefix = format!("[lang.{code}]: ");
        lints.extend(check(&card.types, &lang.extra, Level::Lang, 0, Some(code), &keys_of(lang), &prefix));
    }
    for (ix, face) in card.faces.iter().enumerate() {
        let name = face.name.trim();
        lints.extend(check(&card.types, &face.extra, Level::Face, ix + 1, None, &keys_of(face), &format!("{name}: ")));
        for (code, lang) in &face.lang {
            let prefix = format!("{name} [faces.lang.{code}]: ");
            lints.extend(check(&card.types, &lang.extra, Level::Lang, ix + 1, Some(code), &keys_of(lang), &prefix));
        }
    }
    lints
}

/// The lints of the unknown keys in `extra` (a table at `level`, in face
/// `face`, a language's when `lang`), `present` the keys the table has,
/// in the table's order.
fn check(
    catalog: &crate::card_types::Catalog,
    extra: &toml::Table,
    level: Level,
    face: usize,
    lang: Option<&str>,
    present: &[String],
    prefix: &str,
) -> Vec<Lint> {
    let mut lints = Vec::new();
    for key in extra.keys().filter(|key| !is_own(key) && (level == Level::Lang || !catalog.has_field(key))) {
        let (message, fix) = match suggest(key, known(level)) {
            Some(to) if present.iter().any(|have| have == to) => (
                format!(
                    "{prefix}Unknown field `{key}`. Did you mean `{to}`? It is there already, so the app reads that one and ignores `{key}`; merge them by hand."
                ),
                None,
            ),
            Some(to) => {
                let rename = KeyRename { lang: lang.map(str::to_string), from: key.clone(), to: to.to_string() };
                let fix = Fix {
                    label: format!("Rename to `{to}`"),
                    face,
                    edits: Vec::new(),
                    rename: None,
                    key: Some(rename),
                };
                (format!("{prefix}Unknown field `{key}`. Did you mean `{to}`?"), Some(fix))
            }
            None if level == Level::Face && known(Level::Card).contains(key) => (
                format!(
                    "{prefix}Unknown field `{key}` in a [[faces]] table: it is the whole card's, so the app ignores it here; move it to the card's top-level fields."
                ),
                None,
            ),
            None => (format!("{prefix}Unknown field `{key}`: the app ignores it."), None),
        };
        lints.push(Lint { id: ID, severity: Severity::Warn, message, fix });
    }
    lints
}

/// The keys `value` (a card, face or translation) has: the known ones
/// set and its unknown ones.
fn keys_of(value: &impl serde::Serialize) -> Vec<String> {
    toml::Table::try_from(value).map(|table| table.keys().cloned().collect()).unwrap_or_default()
}

/// The known key `key` is most likely a typo of: the nearest by edit
/// distance (transpositions count once) after lower-casing and dropping
/// `_` and `-`, when it is at most a fifth of `key`'s length away or two
/// letters swapped (`lnag`), and no other known key is as near. A short
/// key a letter off (`pwer`) gets none: too likely a word of its own.
pub fn suggest<'a>(key: &str, known: &'a [String]) -> Option<&'a str> {
    let key = normal(key);
    let most = key.chars().count() / 5;
    let mut best: Option<(usize, &str)> = None;
    let mut tie = false;
    for candidate in known {
        let distance = distance(&key, &normal(candidate));
        match best {
            Some((nearest, _)) if distance > nearest => {}
            Some((nearest, _)) if distance == nearest => tie = true,
            _ => {
                best = Some((distance, candidate));
                tie = false;
            }
        }
    }
    let (distance, candidate) = best?;
    let swapped = || {
        let sorted = |text: &str| {
            let mut chars: Vec<char> = text.chars().collect();
            chars.sort_unstable();
            chars
        };
        distance == 1 && sorted(&key) == sorted(&normal(candidate))
    };
    ((distance <= most || swapped()) && !tie).then_some(candidate)
}

fn normal(key: &str) -> String {
    key.chars().filter(|c| !matches!(c, '_' | '-')).flat_map(char::to_lowercase).collect()
}

/// The optimal string alignment distance between `a` and `b`.
fn distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut rows = vec![vec![0; b.len() + 1]; a.len() + 1];
    for (i, row) in rows.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, cell) in rows[0].iter_mut().enumerate() {
        *cell = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut best = (rows[i - 1][j] + 1).min(rows[i][j - 1] + 1).min(rows[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                best = best.min(rows[i - 2][j - 2] + 1);
            }
            rows[i][j] = best;
        }
    }
    rows[a.len()][b.len()]
}
