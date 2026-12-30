//! Dated Constructed presets. The release includes the data, not a network
//! dependency. A collection remembers which sets came from the picker so
//! applying the next snapshot doesn't remove unrelated sets or edit decks.
//! See script/update-formats.py and docs/magic-sets.md.

use std::collections::{BTreeMap, HashMap};
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use super::{Format, Illegal};
use crate::deck_list::matching::normal;
use crate::decks::{self, DeckFile, Part};
use crate::magic_set::scryfall::SetInfo;

/// Which version of the set list was applied. Card checks always use the
/// installed catalog. Unknown ids survive a round trip on an older app.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Applied {
    pub id: String,
    #[serde(default)]
    pub updated: String,
    /// Scryfall codes added by the preset, not the person's other choices.
    #[serde(default)]
    pub managed: Vec<String>,
}

impl Applied {
    pub fn preset(&self) -> Option<&'static Preset> {
        catalog().get(&self.id)
    }

    pub fn update_available(&self) -> bool {
        self.preset().is_some_and(|preset| self.updated < preset.updated)
    }
}

impl Format {
    pub fn preset(&self) -> Option<&'static Preset> {
        self.official.as_ref()?.preset()
    }
}

#[derive(Debug, Deserialize)]
pub struct Catalog {
    /// Date of the legality snapshot packaged with the app, not today's date.
    pub updated: String,
    pub formats: Vec<Preset>,
    pub sets: BTreeMap<String, SetInfo>,
}

#[derive(Debug, Deserialize)]
pub struct Preset {
    pub id: String,
    pub name: String,
    /// Last change to this preset, independent of other formats' updates.
    pub updated: String,
    pub arena: bool,
    /// Last edit to this format's section of Wizards' banned/restricted list.
    pub wizards: Option<String>,
    /// Scryfall codes, not necessarily the codes in the person's library.
    pub sets: Vec<String>,
    pub banned: Vec<String>,
    #[serde(default)]
    pub restricted: Vec<String>,
    #[serde(default)]
    pub commander_only: Vec<String>,
    #[serde(skip)]
    bit: u32,
    #[serde(skip)]
    rules: HashMap<String, Status>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Status {
    Banned,
    Restricted,
    CommanderOnly,
    NotLegal,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Self::Banned => "Banned",
            Self::Restricted => "Restricted · 1 copy",
            Self::CommanderOnly => "Banned as commander",
            Self::NotLegal => "Not legal",
        }
    }
}

impl Catalog {
    pub fn get(&self, id: &str) -> Option<&Preset> {
        self.formats.iter().find(|f| f.id == id)
    }
}

/// A bit per format, indexed by front name: a legal reprint in a second
/// set is the same card. A banned or restricted card also has its bit set.
static MEMBERSHIP: LazyLock<HashMap<&'static str, u32>> = LazyLock::new(|| {
    include_str!("cards.tsv")
        .lines()
        .map(|line| {
            let (mask, name) = line.split_once('\t').expect("generated card membership");
            (name, u32::from_str_radix(mask, 16).expect("generated format mask"))
        })
        .collect()
});

pub fn catalog() -> &'static Catalog {
    static DATA: LazyLock<Catalog> = LazyLock::new(|| {
        let mut data: Catalog = serde_json::from_str(include_str!("catalog.json")).expect("generated formats");
        for (index, format) in data.formats.iter_mut().enumerate() {
            format.bit = 1 << index;
            for (list, status) in [
                (&format.banned, Status::Banned),
                (&format.restricted, Status::Restricted),
                (&format.commander_only, Status::CommanderOnly),
            ] {
                format.rules.extend(list.iter().map(|name| (normal(name), status)));
            }
        }
        data
    });
    &DATA
}

fn front(name: &str) -> &str {
    name.split('/').next().unwrap_or(name).trim()
}

impl Preset {
    /// Unknown names may be custom cards. Don't claim a rule for those.
    pub fn status(&self, name: &str) -> Option<Status> {
        let name = front(name);
        self.rules
            .get(&normal(name))
            .copied()
            .or_else(|| MEMBERSHIP.get(name).filter(|mask| **mask & self.bit == 0).map(|_| Status::NotLegal))
    }

    pub fn applied(&self, managed: Vec<String>) -> Applied {
        Applied { id: self.id.clone(), updated: self.updated.clone(), managed }
    }

    /// Main deck plus sideboard share a single limit. Interest is not
    /// registered. Count by name, including pasted names and other printings.
    pub(super) fn check(&self, deck: &DeckFile, names: &impl Fn(&str) -> Option<String>) -> Vec<Illegal> {
        let mut totals = BTreeMap::new();
        for part in [Part::Main, Part::Sideboard] {
            for line in deck.lines(part).0 {
                let key = line.key();
                let Some(name) = decks::name_of(&key).map(str::to_owned).or_else(|| names(&key)) else { continue };
                let Some(status) = self.status(&name) else { continue };
                let entry = totals.entry(normal(front(&name))).or_insert((part, key, name, status, 0_u64));
                entry.4 += u64::from(line.count);
            }
        }
        let mut issues = Vec::new();
        for (part, key, name, status, count) in totals.into_values() {
            let format = &self.name;
            let message = match status {
                Status::Banned => format!("{name} is banned in {format}."),
                Status::Restricted if count > 1 => format!(
                    "{name} is restricted in {format}: {count} copies. Only 1 is allowed across main deck and sideboard."
                ),
                Status::NotLegal => format!("{name} isn't legal in {format}."),
                // No commander slot in a deck file. Don't call a card in the 99 banned.
                Status::CommanderOnly | Status::Restricted => continue,
            };
            issues.push(Illegal { part, key, message });
        }
        issues
    }
}

#[cfg(test)]
mod tests;
