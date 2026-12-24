//! The set as the checks see it, before and after the answer: each card
//! file's text and card, the lints (`card::lint::lint_for_set`), the text
//! that doesn't fit at a readable size (`card_render::fit`), the goal gaps
//! (`card::design`) and the lore pages.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use card::Card;
use card::lint::Severity;

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    /// Card files that parse, by set-relative path.
    pub cards: BTreeMap<String, CardFile>,
    /// Card files that don't parse.
    pub broken: BTreeSet<String>,
    /// How many of each lint `(id, severity)` the set's cards have.
    pub lints: BTreeMap<(String, Severity), usize>,
    /// Missing cards against the goals, summed over every short gap.
    pub gap_total: i64,
    /// The lore pages, set-relative.
    pub lore: BTreeSet<String>,
}

#[derive(Clone, Debug)]
pub struct CardFile {
    pub text: String,
    pub card: Card,
    /// Its lint ids.
    pub lints: Vec<&'static str>,
    /// What of it doesn't fit at a readable size ("rules_text", "name").
    pub overflows: Vec<&'static str>,
}

impl CardFile {
    /// The value at `path` (`flavor_text`, `lang.sv.name`; a number
    /// picks from an array: `faces.0.lang.sv.name`) as text: a string as
    /// is, anything else as TOML; none when absent or empty.
    pub fn field(&self, path: &str) -> Option<String> {
        let table: toml::Table = self.text.parse().ok()?;
        let mut value = toml::Value::Table(table);
        for key in path.split('.') {
            value = match (&value, key.parse::<usize>()) {
                (toml::Value::Array(items), Ok(ix)) => items.get(ix)?.clone(),
                _ => value.get(key)?.clone(),
            };
        }
        let text = match value {
            toml::Value::String(text) => text,
            toml::Value::Array(items) if items.is_empty() => return None,
            other => other.to_string(),
        };
        (!text.trim().is_empty()).then_some(text)
    }
}

/// Lints about the art prompt.
pub fn is_art_prompt_lint(id: &str) -> bool {
    id.contains("art-prompt")
}

impl Snapshot {
    pub fn take(root: &Path) -> anyhow::Result<Snapshot> {
        let set = card::project::load_set(root)?;
        let mut snapshot = Snapshot::default();
        let template = card_render::Template::for_set(root);
        for path in card::project::card_files(root) {
            let file = card::paths::rel(root, &path);
            let text = std::fs::read_to_string(&path)?;
            let Ok(card) = set.parse_card(&text) else {
                snapshot.broken.insert(file);
                continue;
            };
            let lints = card::lint::lint_for_set(&card, &set);
            for lint in &lints {
                *snapshot.lints.entry((lint.id.to_string(), lint.severity)).or_default() += 1;
            }
            let lints = lints.iter().map(|lint| lint.id).collect();
            let overflows = card_render::fit::overflows_with(&card, &set, &template)
                .iter()
                .map(|overflow| overflow.part.field())
                .collect();
            snapshot.cards.insert(file, CardFile { text, card, lints, overflows });
        }
        let report = card::design::Report::of(&set, snapshot.cards.values().map(|file| &file.card));
        snapshot.gap_total = report.gaps().iter().map(|gap| gap.missing().max(0)).sum();
        let lore = root.join("lore");
        if lore.is_dir() {
            walk(&lore, &mut |path| {
                if path.extension().is_some_and(|ext| ext == "md") {
                    snapshot.lore.insert(card::paths::rel(root, path));
                }
            });
        }
        Ok(snapshot)
    }

    /// Lints of `severity` (and art prompt lints, when `art_prompt`) the
    /// set has more of than `before` had, summed per lint id.
    pub fn new_lints(&self, before: &Snapshot, keep: impl Fn(&str, Severity) -> bool) -> Vec<String> {
        let mut out = Vec::new();
        for ((id, severity), &n) in &self.lints {
            let was = before.lints.get(&(id.clone(), *severity)).copied().unwrap_or(0);
            if keep(id, *severity) && n > was {
                out.push(format!("{id} ×{}", n - was));
            }
        }
        out
    }

    /// Card files with more text that doesn't fit than `before` (new ones
    /// with any): "card/x.toml: rules_text".
    pub fn new_overflows(&self, before: &Snapshot) -> Vec<String> {
        self.cards
            .iter()
            .filter(|(path, now)| now.overflows.len() > before.cards.get(*path).map_or(0, |was| was.overflows.len()))
            .map(|(path, now)| format!("{path}: {}", now.overflows.join(", ")))
            .collect()
    }

    /// The card files that are new since `before` (by path).
    pub fn created<'a>(&'a self, before: &'a Snapshot) -> impl Iterator<Item = (&'a String, &'a CardFile)> {
        self.cards.iter().filter(|(file, _)| !before.cards.contains_key(*file) && !before.broken.contains(*file))
    }

    /// The card files whose text changed (not new ones).
    pub fn changed<'a>(&'a self, before: &'a Snapshot) -> impl Iterator<Item = (&'a String, &'a CardFile)> {
        self.cards.iter().filter(|(file, now)| before.cards.get(*file).is_some_and(|was| was.text != now.text))
    }
}

fn walk(dir: &Path, f: &mut dyn FnMut(&Path)) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, f);
        } else {
            f(&path);
        }
    }
}

/// `n` new lints of each kind, counted (`new_lints`' lines).
pub fn count(lines: &[String]) -> usize {
    lines.iter().map(|line| line.rsplit('×').next().and_then(|n| n.trim().parse::<usize>().ok()).unwrap_or(1)).sum()
}
