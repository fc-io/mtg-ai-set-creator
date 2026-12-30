//! Scryfall's answers, as much of them as a set needs. Fields it adds or
//! leaves out are no error; an error it answers with is
//! ([`Page::parse`]).

use anyhow::{Context as _, Result, bail};
use serde::{Deserialize, Serialize};

/// A set, as the list of sets has it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetInfo {
    pub code: String,
    pub name: String,
    /// Often shared between related sets, not necessarily named after this code.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_svg_uri: Option<String>,
    #[serde(default)]
    pub released_at: String,
    #[serde(default)]
    pub set_type: String,
    /// How many printings it has: a card in three frames counts thrice.
    #[serde(default)]
    pub card_count: usize,
    /// How many cards are numbered in it, where Scryfall says so.
    #[serde(default)]
    pub printed_size: Option<usize>,
    #[serde(default)]
    pub digital: bool,
}

impl SetInfo {
    /// The year it came out.
    pub fn year(&self) -> &str {
        self.released_at.get(..4).unwrap_or_default()
    }

    /// Whether it is a set of cards to play with, on paper: not tokens,
    /// art cards, or an online game's.
    pub fn is_playable(&self) -> bool {
        !self.digital && self.card_count > 0 && !matches!(self.set_type.as_str(), "token" | "memorabilia" | "minigame")
    }

    /// Which part of the list it is in.
    pub fn group(&self) -> Group {
        if !self.is_playable() {
            return Group::Other;
        }
        match self.set_type.as_str() {
            "masters" => Group::Masters,
            _ if self.is_regular() => Group::Regular,
            "commander" => Group::Commander,
            _ => Group::Extras,
        }
    }

    /// Whether it is still to come out on `today` (`2026-12-27`): Scryfall
    /// has only the cards shown so far.
    pub fn is_coming(&self, today: &str) -> bool {
        self.released_at.as_str() > today
    }

    /// Whether it is a regular set, not a product beside them: a Commander
    /// deck, a box, promos, a masterpiece series.
    pub fn is_regular(&self) -> bool {
        matches!(self.set_type.as_str(), "core" | "expansion" | "masters" | "draft_innovation" | "starter")
    }

    /// Its kind, as shown: "Expansion", "Draft innovation".
    pub fn kind(&self) -> String {
        let words = self.set_type.replace('_', " ");
        let mut letters = words.chars();
        letters.next().map_or_else(String::new, |first| first.to_uppercase().chain(letters).collect())
    }

    /// How many cards it has, where that is known: its printings are more.
    pub fn cards(&self) -> Option<usize> {
        self.printed_size.filter(|&size| size > 0 && size <= self.card_count)
    }

    /// Its size and download, as shown: "276 cards · about 17 MB", or by
    /// its printings, "417 printings · up to 26 MB". A card's art and text
    /// are about 62 KB (Duskmourn's 276: 17 MB).
    pub fn size(&self) -> (String, String) {
        let mb = |cards: usize| (cards * 62_000 / 1_000_000).max(1);
        match self.cards() {
            Some(cards) => (format!("{cards} cards"), format!("about {} MB", mb(cards))),
            None => (format!("{} printings", self.card_count), format!("up to {} MB", mb(self.card_count))),
        }
    }
}

/// The parts of the list of sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Group {
    /// Core sets, expansions and draft innovations.
    Regular,
    Masters,
    Commander,
    /// Promos, boxes and other products beside the sets.
    Extras,
    /// Tokens, art cards, minigames and online-only sets.
    Other,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ImageUris {
    #[serde(default)]
    pub art_crop: Option<String>,
}

/// A card's face.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CardFace {
    #[serde(default)]
    pub printed_name: Option<String>,
    #[serde(default)]
    pub printed_type_line: Option<String>,
    #[serde(default)]
    pub printed_text: Option<String>,
    #[serde(default)]
    pub illustration_id: Option<String>,
    /// Matched printings in the local catalog, not fields of a remote card.
    #[serde(skip)]
    pub translations: std::collections::BTreeMap<String, crate::lang::Translation>,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub mana_cost: Option<String>,
    #[serde(default)]
    pub type_line: Option<String>,
    #[serde(default)]
    pub oracle_text: Option<String>,
    #[serde(default)]
    pub flavor_text: Option<String>,
    #[serde(default)]
    pub power: Option<String>,
    #[serde(default)]
    pub toughness: Option<String>,
    #[serde(default)]
    pub loyalty: Option<String>,
    #[serde(default)]
    pub defense: Option<String>,
    #[serde(default)]
    pub colors: Option<Vec<String>>,
    #[serde(default)]
    pub artist: Option<String>,
    #[serde(default)]
    pub image_uris: Option<ImageUris>,
}

/// Another card one goes with: a token it makes, a card it melds with.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Part {
    #[serde(default)]
    pub component: String,
    #[serde(default)]
    pub name: String,
}

/// A card: its own fields are a face's, or its faces are in `card_faces`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ScryCard {
    #[serde(default)]
    pub lang: String,
    #[serde(default)]
    pub games: Vec<String>,
    #[serde(skip)]
    pub references: toml::Table,
    /// The printing's, whichever side; its `card_faces` have none.
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub oracle_id: Option<String>,
    #[serde(flatten)]
    pub whole: CardFace,
    #[serde(default)]
    pub layout: String,
    #[serde(default)]
    pub rarity: String,
    #[serde(default)]
    pub collector_number: String,
    #[serde(default)]
    pub set: String,
    #[serde(default)]
    pub set_name: String,
    #[serde(default)]
    pub released_at: String,
    #[serde(default)]
    pub card_faces: Vec<CardFace>,
    #[serde(default)]
    pub all_parts: Vec<Part>,
}

/// A page of a list: of sets, or of cards found.
#[derive(Clone, Debug, PartialEq)]
pub struct Page<T> {
    pub data: Vec<T>,
    /// Where the next page is, unless this is the last.
    pub next: Option<String>,
    /// How many there are in all, when it says so.
    pub total: Option<usize>,
}

/// The only place a page or a file is fetched from.
pub const API: &str = "https://api.scryfall.com/";
/// Where the images are.
pub const IMAGES: &str = "https://cards.scryfall.io/";

impl<T: serde::de::DeserializeOwned> Page<T> {
    /// Reads an answer: a list, or none for a search that found nothing.
    /// Entries that don't read are an error, so that a set is never taken
    /// for whole without them.
    pub fn parse(json: &str) -> Result<Page<T>> {
        let mut answer: serde_json::Value = serde_json::from_str(json).context("Scryfall's answer doesn't read")?;
        match answer["object"].as_str() {
            Some("list") => {}
            Some("error") if answer["code"] == "not_found" => {
                return Ok(Page { data: Vec::new(), next: None, total: None });
            }
            Some("error") => bail!("Scryfall says: {}", answer["details"].as_str().unwrap_or("something went wrong")),
            _ => bail!("Scryfall's answer isn't a list"),
        }
        let data = serde_json::from_value(answer["data"].take()).context("Scryfall's answer doesn't read")?;
        let next = answer["next_page"].as_str().filter(|_| answer["has_more"] == true).map(str::to_owned);
        if let Some(next) = &next
            && !next.starts_with(API)
        {
            bail!("Scryfall's next page isn't at Scryfall");
        }
        Ok(Page { data, next, total: answer["total_cards"].as_u64().map(|n| n as usize) })
    }
}
