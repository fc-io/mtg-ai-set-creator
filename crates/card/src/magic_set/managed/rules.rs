//! Local receipts come from the downloaded objects, never from mutable
//! card files. Decks carry just stable identities and gameplay fingerprints.
use super::private_file;
use crate::{Card, magic_set::Mapped, platform, project};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::Path};

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Stamp {
    pub printing: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub oracle: String,
    pub rules: String,
}
impl Stamp {
    pub fn of(card: &Card) -> Self {
        let faces: Vec<_> = std::iter::once(card.clone())
            .chain(card.faces.iter().enumerate().filter_map(|(i, _)| card.face(i + 1)))
            .map(|c| {
                (c.name, c.mana_cost, c.color, c.type_line, c.rules_text, c.power, c.toughness, c.loyalty, c.defense)
            })
            .collect();
        let data = (&card.layout, &card.split_kind, &card.meld_with, &card.melds_into, &card.rarity, faces);
        let bytes = serde_json::to_vec(&data).expect("card rules contain only text");
        Self {
            printing: card.scryfall_id.clone().unwrap_or_default(),
            oracle: card.extra.get("scryfall_oracle_id").and_then(|v| v.as_str()).unwrap_or_default().into(),
            rules: blake3::hash(&bytes).to_string(),
        }
    }

    pub fn agrees(&self, card: &Card) -> bool {
        let actual = Self::of(card);
        !self.printing.is_empty()
            && self.printing == actual.printing
            && self.rules == actual.rules
            && (actual.oracle.is_empty() || self.oracle.is_empty() || self.oracle == actual.oracle)
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Receipt {
    pub version: u32,
    pub set: String,
    pub cards: BTreeMap<String, Stamp>,
}
impl Receipt {
    pub fn downloaded(code: &str, mapped: &[Mapped]) -> Self {
        Self {
            version: 1,
            set: code.to_ascii_lowercase(),
            cards: mapped.iter().map(|item| (item.file.clone(), Stamp::of(&item.card))).collect(),
        }
    }
    pub fn save(&self, root: &Path) -> Result<()> {
        ensure!(self.version == 1 && !self.cards.is_empty(), "No complete Magic set to verify");
        let file = private_file(root);
        project::atomic_write_bytes(&file, &serde_json::to_vec(self)?)?;
        Ok(())
    }
    pub fn load(root: &Path) -> Option<Self> {
        let bytes = platform::read_regular_head(&private_file(root), 8 << 20).ok()?;
        let receipt: Self = serde_json::from_slice(&bytes).ok()?;
        (receipt.version == 1).then_some(receipt)
    }
    pub fn revision(&self) -> String {
        blake3::hash(&serde_json::to_vec(self).expect("receipt")).to_string()
    }
    /// Read-only inventory, also used to explain why an old install
    /// should be duplicated before a clean download.
    pub fn differences(&self, root: &Path) -> Vec<String> {
        let mut missing: std::collections::BTreeSet<_> = self.cards.keys().cloned().collect();
        let mut changed = Vec::new();
        for entry in crate::card_ids::ids(root) {
            missing.remove(&entry.id);
            let actual = platform::read_text(&entry.path).ok().and_then(|s| Card::from_toml(&s).ok());
            if !self.cards.get(&entry.id).zip(actual).is_some_and(|(stamp, c)| stamp.agrees(&c)) {
                changed.push(entry.id);
            }
        }
        changed.extend(missing);
        changed
    }
}
