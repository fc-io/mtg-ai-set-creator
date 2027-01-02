//! Card identity is independent of a set's path and display name. Native
//! deck references carry only source IDs and rules digests, never card data.
use super::{Format, Library, Pool, Sets};
use crate::decks::{DeckFile, Part, split_key};
use crate::magic_set::{
    self,
    managed::{
        self,
        rules::{Receipt, Stamp},
    },
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const PINS: &str = "card_sources";

impl Sets {
    /// Resolve *for this collection only*. Never rewrite sets.toml or
    /// substitute an editable copy because it has the desired code.
    pub fn for_format(mut self, format: Option<&Format>) -> Self {
        let Some(format) = format else { return self };
        if !format.extra.contains_key("magic_sets") {
            return self;
        }
        let mut sources = BTreeMap::<String, Vec<_>>::new();
        for set in self.list() {
            let Ok(text) = crate::platform::read_text(&set.path.join(crate::project::SET_FILE)) else { continue };
            let Ok(meta) = crate::SetMeta::from_toml(&text) else { continue };
            if let Some(id) = magic_set::scryfall_code(&meta) {
                sources.entry(id.to_ascii_lowercase()).or_default().push(set.clone());
            }
        }
        for code in &format.sets {
            let Some(id) = format.magic_set(code) else { continue };
            let choices = sources.get(&id.to_ascii_lowercase()).map(Vec::as_slice).unwrap_or_default();
            if choices.iter().any(|s| s.code == *code) {
                continue;
            }
            self.sets.retain(|s| s.code != *code);
            if let [only] = choices {
                let mut local = only.clone();
                local.code = code.clone();
                self.sets.push(local);
            }
        }
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub(super) struct Sources {
    original: BTreeMap<String, Option<Receipt>>,
    copies: BTreeMap<String, String>,
}

/// Where a set's cards came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Source {
    /// A downloaded Magic original, with its receipt when there is one for
    /// the set its `set.toml` names.
    Original(Option<Receipt>),
    /// An editable copy of one, by the copy's id.
    Copy(String),
}

/// Where the cards of the set at `root` came from, by its `set.toml`
/// (`None` when that doesn't read) and whether the set is registered as
/// an original ([`managed::registered`]); `None` for a set of one's own.
pub(crate) fn source_of(root: &std::path::Path, meta: Option<&crate::SetMeta>, registered: bool) -> Option<Source> {
    let Some(meta) = meta else { return registered.then_some(Source::Original(None)) };
    if registered || meta.extra.contains_key(magic_set::MARK) {
        let receipt = Receipt::load(root).filter(|r| Some(r.set.as_str()) == magic_set::scryfall_code(meta));
        return Some(Source::Original(receipt));
    }
    managed::copy_id(meta).map(|id| Source::Copy(id.to_owned()))
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Pin {
    source: String,
    #[serde(flatten)]
    card: Stamp,
}

fn used(deck: &DeckFile) -> BTreeSet<String> {
    [Part::Main, Part::Sideboard]
        .into_iter()
        .flat_map(|part| deck.lines(part).0)
        .filter(|l| l.set.is_some())
        .map(|l| l.key())
        .collect()
}

impl Sources {
    pub(super) fn of(sets: &Sets, codes: &[String]) -> Self {
        let mut sources = Self::default();
        for (code, root) in sets.roots_of(codes) {
            let text = crate::platform::read_text(&root.join(crate::project::SET_FILE));
            let meta = text.ok().map(|text| crate::SetMeta::from_toml(&text).unwrap_or_default());
            match source_of(&root, meta.as_ref(), managed::registered(&root)) {
                Some(Source::Original(receipt)) => drop(sources.original.insert(code, receipt)),
                Some(Source::Copy(id)) => drop(sources.copies.insert(code, id)),
                None => {}
            }
        }
        sources
    }
}

impl Library {
    /// Add new references on save. Do not silently bless a change or an
    /// unknown schema on a deck another person sent us.
    pub fn pin_sources(&self, key: &str, deck: &mut DeckFile) {
        let keys = used(deck);
        if keys.is_empty() && !deck.extra.contains_key(PINS) {
            return;
        }
        let mut pins = match deck.extra.get(PINS) {
            Some(value) => match value.as_table() {
                Some(pins) => pins.clone(),
                None => return,
            },
            None => toml::Table::new(),
        };
        pins.retain(|key, _| keys.contains(key));
        let codes: Vec<_> = keys
            .iter()
            .filter(|key| !pins.contains_key(key.as_str()))
            .filter_map(|key| split_key(key).map(|(code, _)| code.to_owned()))
            .collect();
        if !codes.is_empty() {
            let collection = super::split_key(key).and_then(|(folder, _)| self.collection(folder).ok());
            let sets = self.sets().0.for_format(collection.as_ref().map(|c| &c.format));
            let sources = Sources::of(&sets, &codes);
            for key in keys {
                if pins.contains_key(&key) {
                    continue;
                }
                let Some((code, id)) = split_key(&key) else { continue };
                let pin = if let Some(Some(receipt)) = sources.original.get(code) {
                    let Some(stamp) = receipt.cards.get(id) else { continue };
                    Pin { source: format!("scryfall:{}", receipt.set), card: stamp.clone() }
                } else if let Some(copy) = sources.copies.get(code) {
                    let Some(file) = sets.get(code).and_then(|s| crate::card_ids::card_path(&s.path, id)) else {
                        continue;
                    };
                    let Some(card) =
                        crate::platform::read_text(&file).ok().and_then(|s| crate::Card::from_toml(&s).ok())
                    else {
                        continue;
                    };
                    Pin { source: format!("copy:{copy}"), card: Stamp::of(&card) }
                } else {
                    continue;
                };
                if let Ok(value) = toml::Value::try_from(&pin) {
                    pins.insert(key, value);
                }
            }
        }
        if pins.is_empty() {
            deck.extra.remove(PINS);
        } else {
            deck.extra.insert(PINS.into(), pins.into());
        }
    }
}

impl Pool {
    /// The receipt of the Magic original with `code`, as read with its
    /// cards: `Some(None)` for an original without one.
    fn original(&self, code: &str) -> Option<Option<&Receipt>> {
        match self.source(code)? {
            Source::Original(receipt) => Some(receipt.as_ref()),
            Source::Copy(_) => None,
        }
    }

    /// The id of the copy of a Magic set with `code`.
    fn copy_of(&self, code: &str) -> Option<&String> {
        match self.source(code)? {
            Source::Copy(id) => Some(id),
            Source::Original(_) => None,
        }
    }

    /// What an explicit review can accept. Never offer to trust different
    /// local content or to substitute a copy for a downloaded set.
    pub fn source_update(&self, deck: &DeckFile, format: Option<&Format>) -> Option<(Vec<String>, DeckFile)> {
        let mut next = deck.clone();
        if !self.has_sources() {
            return None;
        }
        let pins =
            next.extra.entry(PINS.into()).or_insert_with(|| toml::Value::Table(toml::Table::new())).as_table_mut()?;
        let mut names = Vec::new();
        for key in used(deck) {
            let (code, id) = split_key(&key)?;
            let Some(saved) = pins.get(&key) else {
                if let Some(Some(local)) = self.original(code) {
                    let stamp = local.cards.get(id)?;
                    let card = self.get(&key)?;
                    if !stamp.agrees(card) {
                        return None;
                    }
                    names.push(format!("{} ({key}) · no previous reference", card.name));
                    pins.insert(
                        key,
                        toml::Value::try_from(Pin { source: format!("scryfall:{}", local.set), card: stamp.clone() })
                            .ok()?,
                    );
                }
                continue;
            };
            let old: Pin = saved.clone().try_into().ok()?;
            let card = self.get(&key)?;
            let stamp = if let Some(Some(local)) = self.original(code) {
                if old.source != format!("scryfall:{}", local.set) {
                    return None;
                }
                let new = local.cards.get(id)?;
                if !new.agrees(card)
                    || (new.printing != old.card.printing
                        && (old.card.oracle.is_empty() || old.card.oracle != new.oracle))
                {
                    return None;
                }
                new.clone()
            } else {
                let copy = self.copy_of(code)?;
                if old.source != format!("copy:{copy}") {
                    return None;
                }
                Stamp::of(card)
            };
            if old.card != stamp {
                names.push(format!("{} ({key})", card.name));
                pins.insert(key, toml::Value::try_from(Pin { source: old.source, card: stamp }).ok()?);
            }
        }
        (!names.is_empty() && self.source_problems(&next, format).is_empty()).then_some((names, next))
    }

    /// Called on the pool actually going into a new game, not a previous
    /// inspection of the same files. Equivalent art-only differences pass.
    pub fn source_problems(&self, deck: &DeckFile, format: Option<&Format>) -> Vec<String> {
        let mut out = Vec::new();
        let pins = deck.extra.get(PINS);
        if format.is_some_and(|f| f.official.is_some() || f.sets.iter().any(|code| f.magic_set(code).is_some()))
            && [Part::Main, Part::Sideboard].iter().any(|&part| deck.lines(part).0.iter().any(|l| l.set.is_none()))
        {
            out.push("An unresolved card has no source. Match it to a printing before playing.".into());
        }
        if pins.is_some_and(|p| !p.is_table()) {
            return vec!["Unrecognized card source data. Update the app before playing.".into()];
        }
        for key in used(deck) {
            let Some((code, id)) = split_key(&key) else { continue };
            let expected = format.and_then(|f| f.magic_set(code));
            let original = self.original(code);
            let copy = self.copy_of(code);
            let pin = match pins.and_then(|t| t.get(&key)).cloned().map(toml::Value::try_into::<Pin>) {
                Some(Ok(p)) => Some(p),
                Some(Err(_)) => {
                    out.push(format!("{key}: unknown card source. Update the app."));
                    continue;
                }
                None => None,
            };
            if original.is_none() && expected.is_none() && pin.is_none() && copy.is_none() {
                continue;
            }
            let Some(card) = self.get(&key) else {
                out.push(format!("{key} is missing. Download or relink the correct set."));
                continue;
            };
            let problem = match (original, copy) {
                (Some(Some(local)), _) => {
                    let same = expected.is_none_or(|s| s.eq_ignore_ascii_case(&local.set));
                    if !same || pin.as_ref().is_some_and(|p| p.source != format!("scryfall:{}", local.set)) {
                        Some("different source set")
                    } else if !local.cards.get(id).is_some_and(|stamp| stamp.agrees(card)) {
                        Some("local rules or printing differ from Scryfall")
                    } else if pin.is_none() {
                        Some("unverified deck reference; review the current card")
                    } else if pin.as_ref().is_some_and(|p| {
                        !p.card.agrees(card)
                            || local
                                .cards
                                .get(id)
                                .is_some_and(|actual| !p.card.oracle.is_empty() && p.card.oracle != actual.oracle)
                    }) {
                        Some("the deck expects a different printing or rules revision")
                    } else {
                        None
                    }
                }
                (Some(None), _) => Some("original not verified; open the set and check against Scryfall"),
                (None, Some(fork))
                    if expected.is_none()
                        && pin
                            .as_ref()
                            .is_none_or(|p| p.source == format!("copy:{fork}") && p.card == Stamp::of(card)) =>
                {
                    None
                }
                _ => Some("this is not the source set the deck expects"),
            };
            if let Some(why) = problem {
                out.push(format!("{} ({key}): {why}. Check the set or use an editable copy.", card.name));
            }
        }
        out
    }
}
