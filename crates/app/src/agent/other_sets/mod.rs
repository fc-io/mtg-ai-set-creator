//! Other sets the agent may read and copy cards from (`docs/agent.md`,
//! "Other sets"): the sets in the app's Recent list whose folders are
//! still there, and the app's copy of the Sample Set, but not the open set
//! ([`discover`]). Nothing is cloned or downloaded for them.
//!
//! They are read-only sources. The request names each in one line
//! ([`summary_section`]) and lists a set's cards only when the message is
//! about it ([`wanted`], [`cards_section`]); `@SWE:card/x.toml` references
//! one of their cards ([`refs`]), and `copy_card_from_set` brings one over
//! ([`copy`]). Only their `card/`, `card art/`, `keywords/` and
//! `art styles/` folders are read, never `.mtg/` or `.git/`, and only paths
//! that stay inside the set's folder ([`safe_path`]): no `..`, no symlink
//! out.

pub mod copy;
pub mod refs;

use std::fmt::Write as _;
use std::path::{Component, Path, PathBuf};

use anyhow::{Context as _, bail};
use card::{Card, folders, project};

use super::AgentContext;

/// The most card lines of one other set the request lists.
pub const MAX_LISTED: usize = 150;
/// The most card lines of all other sets together.
pub const MAX_LISTED_TOTAL: usize = 400;

/// Another set on disk.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OtherSet {
    pub root: PathBuf,
    pub name: String,
    pub code: String,
    /// Its language code: `sv`, `en`.
    pub language: String,
    /// How many card files it has.
    pub cards: usize,
}

impl OtherSet {
    /// Reads the set at `root`; `None` when it isn't a set.
    pub fn read(root: &Path) -> Option<Self> {
        if !root.join(project::SET_FILE).is_file() {
            return None;
        }
        let set = super::linked::load_set(root).ok()?;
        let language = if set.locale.is_english() { "en".to_string() } else { set.locale.code.clone() };
        let name = match set.name.trim() {
            "" => root.file_name()?.to_string_lossy().into_owned(),
            name => name.to_string(),
        };
        Some(Self {
            root: root.to_path_buf(),
            name,
            code: set.code.trim().to_string(),
            language,
            cards: card_files(root).len(),
        })
    }

    /// What `@` and actions call it: its code, else its name.
    pub fn key(&self) -> &str {
        if self.code.is_empty() { &self.name } else { &self.code }
    }

    /// "Swedish Folk Tales (SWE, sv, 201 cards)".
    pub fn line(&self) -> String {
        let code = if self.code.is_empty() { String::new() } else { format!("{}, ", self.code) };
        let s = if self.cards == 1 { "" } else { "s" };
        format!("{} ({code}{}, {} card{s})", self.name, self.language, self.cards)
    }

    /// Whether `wanted` (from an action or a reference) names this set: its
    /// code or its name, ignoring case.
    pub fn is(&self, wanted: &str) -> bool {
        let wanted = wanted.trim();
        !wanted.is_empty()
            && ((!self.code.is_empty() && self.code.eq_ignore_ascii_case(wanted))
                || self.name.to_lowercase() == wanted.to_lowercase())
    }
}

/// The other sets: [`list`] of the Recent list and the Sample Set's copy.
pub fn discover(open: &Path) -> Vec<OtherSet> {
    // Unit tests never read the user's sets.
    if cfg!(test) && std::env::var_os("MTG_RECENT_FILE").is_none() {
        return Vec::new();
    }
    let recent: Vec<PathBuf> = crate::recent::RecentSets::load().sets.into_iter().map(|set| set.path).collect();
    let sample = crate::project::sample_copy();
    list(open, &recent, sample.as_deref())
}

/// The sets at `recent` (newest first) and `sample` that are still sets,
/// once each, without the open set `open`.
pub fn list(open: &Path, recent: &[PathBuf], sample: Option<&Path>) -> Vec<OtherSet> {
    let same = |a: &Path, b: &Path| match (card::platform::canonical(a), card::platform::canonical(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    };
    let mut out: Vec<OtherSet> = Vec::new();
    for root in recent.iter().map(PathBuf::as_path).chain(sample) {
        if same(root, open) || out.iter().any(|set| same(&set.root, root)) {
            continue;
        }
        out.extend(OtherSet::read(root));
    }
    out
}

/// The set of `sets` that `wanted` (a code or a name) names.
pub fn find<'a>(sets: &'a [OtherSet], wanted: &str) -> anyhow::Result<&'a OtherSet> {
    sets.iter().find(|set| set.is(wanted)).with_context(|| {
        let known: Vec<String> = sets.iter().map(|set| set.key().to_string()).collect();
        match known.is_empty() {
            true => format!("There is no other set “{wanted}” (no other sets are known)"),
            false => format!("There is no other set “{wanted}” (the other sets: {})", known.join(", ")),
        }
    })
}

/// The folders of another set that may be read.
fn readable_dir(rel: &str) -> bool {
    let top = rel.split('/').next().unwrap_or_default();
    [
        folders::CARDS_DIR,
        folders::LEGACY_CARDS_DIR,
        folders::ART_DIR,
        folders::LEGACY_ART_DIR,
        folders::KEYWORDS_DIR,
        folders::ART_STYLES_DIR,
    ]
    .contains(&top)
}

/// The file `rel` (with `/`) of the other set at `root`, when it may be
/// read: in its card, art, keyword or art style folder, without `..`, a
/// hidden part or an absolute path, and inside `root` once symlinks are
/// followed.
pub fn safe_path(root: &Path, rel: &str) -> anyhow::Result<PathBuf> {
    let rel = rel.trim();
    let parts = Path::new(rel).components();
    let plain = parts
        .into_iter()
        .all(|part| matches!(part, Component::Normal(name) if !name.to_string_lossy().starts_with('.')));
    if rel.is_empty() || rel.contains('\\') || !plain || !readable_dir(rel) {
        bail!("“{rel}” isn't a file another set's cards, art, keywords or art styles may be read from");
    }
    let path = root.join(rel);
    let (Ok(real), Ok(real_root)) = (card::platform::canonical(&path), card::platform::canonical(root)) else {
        bail!("There is no file {rel} in that set");
    };
    if !real.starts_with(&real_root) {
        bail!("{rel} leads out of its set");
    }
    Ok(path)
}

/// Reads another set's file `path` (found by listing its folders): its
/// text when it is inside `root` ([`safe_path`]).
fn read_inside(root: &Path, path: &Path) -> Option<String> {
    let rel = card::paths::try_rel(root, path)?;
    std::fs::read_to_string(safe_path(root, &rel).ok()?).ok()
}

/// The card files of the set at `root` that may be read ([`safe_path`]).
pub fn card_files(root: &Path) -> Vec<PathBuf> {
    project::card_files(root)
        .into_iter()
        .filter(|path| card::paths::try_rel(root, path).is_some_and(|rel| safe_path(root, &rel).is_ok()))
        .collect()
}

/// Another set's cards that parse: each card's file (as actions name it,
/// inside `card/`) and the card.
pub fn cards(set: &OtherSet) -> Vec<(String, Card)> {
    let dir = folders::cards_dir(&set.root);
    let mut out: Vec<(String, Card)> = card_files(&set.root)
        .into_iter()
        .filter_map(|path| {
            let card = Card::from_toml(&read_inside(&set.root, &path)?).ok()?;
            Some((card::paths::try_rel(&dir, &path)?, card))
        })
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// The card of `set` that `wanted` names: its file (`x`, `x.toml`,
/// `card/x.toml`) or its English or translated name, accents folded.
pub fn find_card(set: &OtherSet, wanted: &str) -> anyhow::Result<(String, Card)> {
    let key = super::new_cards::key(wanted);
    let cards = cards(set);
    let by_file = cards.iter().find(|(file, _)| super::new_cards::key(file) == key);
    let by_name = || {
        cards.iter().find(|(_, card)| {
            std::iter::once(&card.name)
                .chain(card.lang.values().filter_map(|lang| lang.name.as_ref()))
                .any(|name| project::slug(name) == key)
        })
    };
    by_file.or_else(by_name).cloned().with_context(|| format!("{} has no card “{wanted}”", set.key()))
}

/// The request's line of other sets; empty without any. AI prompt: agent-request
pub fn summary_section(context: &AgentContext) -> String {
    if context.other_sets.is_empty() {
        return String::new();
    }
    let sets: Vec<String> = context.other_sets.iter().map(OtherSet::line).collect();
    format!(
        "\n# Other sets (read-only; their cards are listed when the message names a set or asks to copy from \
         another set)\n{}\n",
        sets.join("; ")
    )
}

/// The other sets whose cards the request lists for `message`: those it
/// names (by name, or by code as a word), those its `@` references are
/// in, or all of them when it asks to copy or borrow from another set.
pub fn wanted<'a>(context: &'a AgentContext, message: &str) -> Vec<&'a OtherSet> {
    let lower = message.to_lowercase();
    let any = ["another set", "other set", "different set", "annat set", "andra set", "en annan uppsättning"]
        .iter()
        .any(|phrase| lower.contains(phrase));
    let words: Vec<&str> = message.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let referenced = |set: &OtherSet| {
        context
            .references
            .iter()
            .any(|reference| refs::split(reference.rel.as_str()).is_some_and(|(key, _)| set.is(key)))
    };
    context
        .other_sets
        .iter()
        .filter(|set| {
            any || (!set.name.trim().is_empty() && lower.contains(&set.name.to_lowercase()))
                || (!set.code.is_empty() && words.contains(&set.code.as_str()))
                || referenced(set)
        })
        .collect()
}

/// The card lists of the other sets [`wanted`] for `message`: a line per
/// card (file, name, translated name, type, cost), at most
/// [`MAX_LISTED`] a set and [`MAX_LISTED_TOTAL`] in all, with a note for
/// the rest. AI prompt: agent-request
pub fn cards_section(context: &AgentContext, message: &str) -> String {
    let mut out = String::new();
    let mut left = MAX_LISTED_TOTAL;
    for set in wanted(context, message) {
        let cards = cards(set);
        let _ = writeln!(
            out,
            "\n# Cards of {} ({}), another set: file | name | translated name | type | cost",
            set.name,
            set.key()
        );
        let shown = cards.len().min(MAX_LISTED).min(left);
        for (file, card) in &cards[..shown] {
            let translated = card.lang.get(&set.language).and_then(|lang| lang.name.clone()).unwrap_or_default();
            let field = |value: &Option<String>| value.clone().unwrap_or_default();
            let _ = writeln!(
                out,
                "{file} | {} | {translated} | {} | {}",
                card.name,
                field(&card.type_line),
                field(&card.mana_cost)
            );
        }
        left -= shown;
        if shown < cards.len() {
            let _ = writeln!(out, "…and {} more; ask by name", cards.len() - shown);
        }
    }
    out
}

#[cfg(test)]
pub(crate) mod tests;
