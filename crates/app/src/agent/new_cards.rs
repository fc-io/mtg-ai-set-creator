//! The cards an answer creates, as its other actions name them. A
//! `create_card` isn't written until the answer is, so a `set_fields`,
//! `update_card`, `generate_art`, `copy_art` or `open` later (or earlier)
//! in the same answer can't find its file on disk: it finds the new card
//! here instead, by the create's `filename`, the file the app names it
//! (the slug of its English name), or the slug of a translated name, with
//! or without `.toml`, accents folded (`norrbärke` is `norrbarke`). Those
//! actions then change the [`super::AgentAction::CreateCard`] itself, so
//! the card is written once, as the answer left it ([`super::actions`]).
//!
//! An action that still names no card gets the closest names in its error
//! ([`did_you_mean`]).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use card::{Card, art_versions, folders, project};
use serde_json::Value;

use super::AgentContext;
use super::rename::Renames;

/// The actions that name a card file, and the key holding it.
const REFERRING: [(&str, &str); 5] = [
    ("set_fields", "filename"),
    ("update_card", "filename"),
    ("generate_art", "filename"),
    ("open", "filename"),
    ("copy_art", "to"),
];

/// The card file an action of kind `kind` names.
pub(super) fn target<'a>(kind: &str, action: &'a Value) -> &'a str {
    let key = REFERRING.iter().find(|(k, _)| *k == kind).map_or("filename", |(_, key)| key);
    action.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// A card reference as a slug to compare: `card/red/Det lutande tornet i
/// Norrbärke.toml` is `det_lutande_tornet_i_norrbarke`.
pub(super) fn key(reference: &str) -> String {
    let name = reference.trim();
    let name = folders::strip_cards_dir(name).unwrap_or(name);
    let name = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let name = name.strip_suffix(".toml").unwrap_or(name);
    project::slug(name)
}

/// The answer's `create_card`s: each one's index, the key of its own
/// `filename` and the keys of its names.
pub(super) struct NewCards(Vec<(usize, String, Vec<String>)>);

impl NewCards {
    pub fn scan(actions: &[Value]) -> Self {
        let field = |action: &Value, key: &str| action.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
        let creates = actions.iter().enumerate().filter(|(_, action)| field(action, "type") == "create_card");
        Self(
            creates
                .map(|(ix, action)| {
                    let filename = field(action, "filename");
                    let own = if filename.trim().is_empty() { String::new() } else { key(&filename) };
                    let names = Card::from_toml(&field(action, "toml")).map(|card| names(&card)).unwrap_or_default();
                    (ix, own, names.iter().map(|name| project::slug(name)).collect())
                })
                .collect(),
        )
    }

    /// The create whose `filename` is `reference`.
    fn by_filename(&self, reference: &str) -> Option<usize> {
        let key = key(reference);
        self.0.iter().find(|(_, own, _)| !own.is_empty() && *own == key).map(|(ix, _, _)| *ix)
    }

    /// The create whose `filename` or one of whose names is `reference`.
    fn by_any_name(&self, reference: &str) -> Option<usize> {
        let key = key(reference);
        self.by_filename(reference)
            .or_else(|| self.0.iter().find(|(_, _, names)| names.contains(&key)).map(|(ix, _, _)| *ix))
    }

    /// The file names other actions may give the new cards (for
    /// [`did_you_mean`]): each create's `filename`, else its slug.
    fn files(&self) -> impl Iterator<Item = String> + '_ {
        self.0.iter().filter_map(|(_, own, names)| {
            let stem = if own.is_empty() { names.first()? } else { own };
            Some(format!("{stem}.toml"))
        })
    }

    /// Each action that names a card the answer creates, with that
    /// create's index: one naming the create's own `filename` always (the
    /// agent named the new card so), one naming the card by its name only
    /// when no card on disk (nor a rename's new name) has it.
    pub fn refs(&self, context: &AgentContext, renames: &Renames, actions: &[Value]) -> BTreeMap<usize, usize> {
        actions
            .iter()
            .enumerate()
            .filter_map(|(ix, action)| {
                let kind = action.get("type").and_then(Value::as_str).unwrap_or_default();
                if !REFERRING.iter().any(|(k, _)| *k == kind) {
                    return None;
                }
                let reference = target(kind, action);
                if reference.trim().is_empty() {
                    return None;
                }
                let create = match self.by_filename(reference) {
                    Some(create) => create,
                    None if renames.card_path(context, reference).is_ok() => return None,
                    None => self.by_any_name(reference)?,
                };
                (create != ix).then_some((ix, create))
            })
            .collect()
    }
}

/// A card's names: its English name and its translations'.
fn names(card: &Card) -> Vec<String> {
    let translated = card.lang.values().filter_map(|lang| lang.name.clone());
    std::iter::once(card.name.clone()).chain(translated).filter(|name| !name.trim().is_empty()).collect()
}

/// The set's card files (as actions name them: `bolt.toml`,
/// `red/bolt.toml`), each with the slugs of its file and names.
fn set_cards(context: &AgentContext) -> Vec<(String, Vec<String>)> {
    let cards_dir = folders::cards_dir(&context.root);
    let entry = |path: &Path, card: Option<&Card>| {
        let file = card::paths::try_rel(&cards_dir, path)?;
        let mut keys = vec![key(&file)];
        keys.extend(card.into_iter().flat_map(names).map(|name| project::slug(&name)));
        Some((file, keys))
    };
    // The request's cards, borrowed; without them, the files.
    if !context.cards.is_empty() {
        return context.cards.iter().filter_map(|(path, card)| entry(path, Some(card))).collect();
    }
    project::card_files(&context.root)
        .into_iter()
        .filter_map(|path| {
            let card = std::fs::read_to_string(&path).ok().and_then(|text| Card::from_toml(&text).ok());
            entry(&path, card.as_ref())
        })
        .collect()
}

/// The set's card file whose name, or English or translated card name, is
/// `reference` with accents folded (`Norrbärke.toml` for
/// `norrbarke.toml`), when only one is.
pub(super) fn folded_match(context: &AgentContext, reference: &str) -> Option<PathBuf> {
    let key = key(reference);
    let cards_dir = folders::cards_dir(&context.root);
    let mut found = set_cards(context).into_iter().filter(|(_, keys)| keys.contains(&key));
    let (file, _) = found.next()?;
    found.next().is_none().then(|| cards_dir.join(file))
}

/// " Did you mean a.toml or b.toml?": the card files (the set's and
/// those `new` creates) closest to `reference`, by file or card name,
/// when any is close; else "".
pub(super) fn did_you_mean(context: &AgentContext, new: Option<&NewCards>, reference: &str) -> String {
    let wanted = key(reference);
    let mut cards = set_cards(context);
    cards.extend(new.into_iter().flat_map(NewCards::files).map(|file| {
        let keys = vec![key(&file)];
        (file, keys)
    }));
    let mut close: Vec<(usize, String)> = cards
        .into_iter()
        .filter_map(|(file, keys)| {
            let best = keys.iter().map(|key| distance(&wanted, key)).min()?;
            let longest = keys.iter().map(String::len).max().unwrap_or(0).max(wanted.len());
            // Close: within a third of the name, or one name inside the other.
            let inside = keys
                .iter()
                .any(|key| key.len() >= 4 && wanted.len() >= 4 && (key.contains(&wanted) || wanted.contains(key)));
            (best * 3 <= longest || inside).then_some((best, file))
        })
        .collect();
    close.sort();
    close.dedup_by(|a, b| a.1 == b.1);
    let files: Vec<String> = close.into_iter().take(3).map(|(_, file)| file).collect();
    match files.as_slice() {
        [] => String::new(),
        [one] => format!(". Did you mean {one}?"),
        [rest @ .., last] => format!(". Did you mean {} or {last}?", rest.join(", ")),
    }
}

/// The edit distance between `a` and `b` (Levenshtein, by character).
fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let next = (row[j + 1] + 1).min(row[j] + 1).min(prev + usize::from(ca != *cb));
            prev = row[j + 1];
            row[j + 1] = next;
        }
    }
    row[b.len()]
}

/// An action names a card file that isn't in the set, `filename` as it
/// wrote it ([`super::actions::card_path`]).
#[derive(Debug)]
pub struct NoCard(pub String);

impl std::fmt::Display for NoCard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "There is no card file {}", self.0)
    }
}

impl std::error::Error for NoCard {}

/// `err` as the reply's error: a missing card's with the closest card
/// files, the set's and those the answer creates (`new`), after it.
pub(super) fn describe(context: &AgentContext, new: &NewCards, err: &anyhow::Error) -> String {
    let text = format!("{err:#}");
    match err.downcast_ref::<NoCard>() {
        Some(NoCard(filename)) => format!("{text}{}", did_you_mean(context, Some(new), filename)),
        None => text,
    }
}

/// The image a `copy_art`'s `from` names, relative to the set: a card's
/// art as it shows (its `art`, else its lowest version by name), or an
/// image file in the art folder.
pub(super) fn art_source(context: &AgentContext, renames: &Renames, from: &str) -> anyhow::Result<String> {
    let image = from.trim().trim_start_matches("./");
    if art_versions::is_image(Path::new(image)) {
        let path = context.root.join(image);
        let inside = folders::strip_art_dir(image).is_some() && card::paths::is_inside(image);
        if !inside || !path.is_file() || card::image_file::real_file_extension(&path).is_none() {
            anyhow::bail!("copy_art: there is no image {from} in the art folder");
        }
        if let Some(link) = card::links::taking_through(&path) {
            anyhow::bail!("copy_art: {}", link.refusal());
        }
        return Ok(image.to_string());
    }
    let path = renames.card_path(context, from)?;
    let card = Card::from_toml(&std::fs::read_to_string(&path)?)
        .map_err(|err| anyhow::anyhow!("copy_art: {from} doesn't parse: {err}"))?;
    if let Some(link) = art_versions::art_link(&context.root, &card) {
        anyhow::bail!("copy_art: {}", link.refusal());
    }
    // Only an image inside the set: never a file its `art` names outside it.
    match (art_versions::primary_art(&context.root, &card), art_versions::copyable_art(&context.root, &card)) {
        (_, Some(art)) => Ok(art),
        (Some(art), None) => match card::paths::device_part(&art) {
            Some(name) => {
                anyhow::bail!("copy_art: {from}'s art {art} is named {name}, a name Windows keeps for a device")
            }
            None => anyhow::bail!("copy_art: {from}'s art {art} isn't an image inside this set"),
        },
        (None, None) => anyhow::bail!("copy_art: {from} has no art to copy"),
    }
}

#[cfg(test)]
#[path = "new_cards_tests.rs"]
mod tests;
