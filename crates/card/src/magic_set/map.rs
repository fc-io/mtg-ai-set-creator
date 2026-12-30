//! A card of Scryfall's as one of a set's files. Its layouts are nearly the
//! app's own; a card of one the app has no layout for (a plane, a scheme)
//! is a normal card with all its text, and says so ([`Mapped::note`]).

use std::collections::BTreeMap;

use super::scryfall::{CardFace, IMAGES, ScryCard};
use crate::frame_color::{color_name, print_order};
use crate::mana::{self, ManaColor};
use crate::{Card, Face};

/// An image to fetch for a card's face.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Art {
    /// The card's file in `card/`, without `.toml`.
    pub card: String,
    /// 0 the front, else a `[[faces]]` entry, from 1.
    pub face: usize,
    pub url: String,
    /// Where the pictures of a split card's halves meet in the image, of
    /// 1024 parts across: the front's is left of it, the other half's
    /// right. `None` for an image that is all this face's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seam: Option<u32>,
}

/// Where the two pictures of a split card or a Room meet, and an aftermath
/// card's, whose halves have windows of their own sizes: the same on every
/// card (27 of 7 sets measured, 2026).
const SEAM: u32 = 512;
const AFTERMATH_SEAM: u32 = 628;

/// A card ready to be written.
#[derive(Clone, Debug, PartialEq)]
pub struct Mapped {
    /// Its file in `card/`, without `.toml`.
    pub file: String,
    pub card: Card,
    pub art: Vec<Art>,
    /// What of it the app has no place for.
    pub note: Option<String>,
}

fn text(value: &Option<String>) -> Option<String> {
    value.as_deref().map(str::trim).filter(|text| !text.is_empty()).map(str::to_owned)
}

/// Flavor text without the marks Scryfall puts around a stressed word
/// (`*need*`), which are not on the card.
fn without_emphasis(text: &str) -> String {
    let parts: Vec<&str> = text.split('*').collect();
    // Only marks in pairs: a lone one is the text's own.
    if parts.len() % 2 == 1 { parts.concat() } else { text.to_owned() }
}

/// `card` with its ability words (`Landfall — …`) in italics, as printed:
/// what the lint for them would change.
fn in_italics(mut card: Card) -> Card {
    let fix = crate::lint::lint(&card).into_iter().find(|lint| lint.id == "ability-word").and_then(|lint| lint.fix);
    if let Some(text) = fix.and_then(|fix| fix.edits.into_iter().find(|edit| edit.field == "rules_text")) {
        card.rules_text = text.value;
    }
    card
}

/// The frame color for a face whose mana cost doesn't tell its color: its
/// colors (a transformed side's, Dryad Arbor's, a Pact's for {0}), each
/// named, which is where [`Card::colors`] finds them.
fn color(face: &CardFace) -> Option<String> {
    if !mana::colors(face.mana_cost.as_deref().unwrap_or("")).is_empty() {
        return None;
    }
    let letters = face.colors.iter().flatten().filter_map(|color| color.chars().next());
    let colors: Vec<ManaColor> = letters.filter_map(ManaColor::of_letter).collect();
    let names: Vec<&str> = print_order(&colors).into_iter().map(color_name).collect();
    let land = face.type_line.as_deref().is_some_and(|types| types.contains("Land"));
    match names.as_slice() {
        [] => None,
        [one] if land => Some(format!("land, {one}")),
        [one] => Some((*one).to_owned()),
        several => Some(format!("{}, multicolor", several.join(", "))),
    }
}

fn front(face: &CardFace) -> Card {
    in_italics(Card {
        name: face.name.trim().to_owned(),
        mana_cost: text(&face.mana_cost),
        color: color(face),
        type_line: text(&face.type_line),
        rules_text: text(&face.oracle_text),
        flavor_text: text(&face.flavor_text).map(|text| without_emphasis(&text)),
        power: text(&face.power),
        toughness: text(&face.toughness),
        loyalty: text(&face.loyalty),
        defense: text(&face.defense),
        lang: face.translations.clone(),
        ..Card::default()
    })
}

fn back(face: &CardFace) -> Face {
    let card = front(face);
    Face {
        name: card.name,
        mana_cost: card.mana_cost,
        color: card.color,
        type_line: card.type_line,
        rules_text: card.rules_text,
        flavor_text: card.flavor_text,
        power: card.power,
        toughness: card.toughness,
        loyalty: card.loyalty,
        defense: card.defense,
        lang: card.lang,
        ..Face::default()
    }
}

/// The ID of the card's printing, if it is one.
fn id(card: &ScryCard) -> Option<String> {
    super::is_id(&card.id).then(|| card.id.clone())
}

/// A face's art, if it is where Scryfall keeps images.
fn art(face: &CardFace) -> Option<&str> {
    let url = face.image_uris.as_ref()?.art_crop.as_deref()?;
    url.starts_with(IMAGES).then_some(url)
}

/// The `layout` a card's file has, for those its type line and text don't
/// tell, and whether the app has one at all.
fn layout(card: &ScryCard) -> (Option<&'static str>, bool) {
    match card.layout.as_str() {
        "split" => {
            let aftermath = card.card_faces.get(1).and_then(|face| face.oracle_text.as_deref());
            let aftermath = aftermath.is_some_and(|text| text.starts_with("Aftermath"));
            (Some(if aftermath { "aftermath" } else { "split" }), true)
        }
        "flip" => (Some("flip"), true),
        // A battle's back is a transformed side too, but its front is a
        // battle's by its type line.
        "transform" => {
            let battle = card.card_faces.first().and_then(|face| face.type_line.as_deref());
            (if battle.is_some_and(|types| types.contains("Battle")) { None } else { Some("transform") }, true)
        }
        "modal_dfc" => (Some("modal_dfc"), true),
        "adventure" => (Some("adventure"), true),
        "meld" => (Some("meld"), true),
        "token" | "double_faced_token" | "emblem" => (Some("token"), true),
        "normal" | "leveler" | "class" | "saga" | "case" | "mutate" | "prototype" | "host" | "augment"
        | "reversible_card" => (None, true),
        _ => (None, false),
    }
}

/// `cards` as the files of a set: one each, but a melded card, which is a
/// face of one of the two that meld into it.
pub fn mapped(cards: &[ScryCard]) -> Vec<Mapped> {
    // The melded cards, by name.
    let is_result = |card: &ScryCard| {
        card.all_parts.iter().any(|part| part.component == "meld_result" && part.name == card.whole.name)
    };
    let melded: BTreeMap<&str, &ScryCard> =
        cards.iter().filter(|card| is_result(card)).map(|card| (card.whole.name.as_str(), card)).collect();
    let mut files = std::collections::HashSet::new();
    let mut out = Vec::new();
    for scry in cards.iter().filter(|card| !is_result(card)) {
        let first = scry.card_faces.first();
        let mut card = front(first.unwrap_or(&scry.whole));
        if card.name.is_empty() {
            continue;
        }
        let (layout, known) = layout(scry);
        card.layout = layout.map(str::to_owned);
        card.rarity = Some(match scry.rarity.as_str() {
            "bonus" => "special".to_owned(),
            rarity => rarity.to_owned(),
        })
        .filter(|rarity| !rarity.is_empty());
        card.collector_number = Some(scry.collector_number.clone()).filter(|number| !number.is_empty());
        card.scryfall_id = id(scry);
        card.extra.extend(scry.references.clone());
        if let Some(oracle) = scry.oracle_id.as_ref().filter(|id| super::is_id(id)) {
            card.extra.insert("scryfall_oracle_id".into(), oracle.clone().into());
        }
        // Always there: whoever shows the art names its artist.
        let artist = text(&scry.whole.artist).or_else(|| first.and_then(|face| text(&face.artist)));
        card.artist = Some(artist.unwrap_or_else(|| "Unknown artist".to_owned()));
        // A card with the same name on both sides is one side.
        if known && scry.layout != "reversible_card" {
            card.faces = scry.card_faces.iter().skip(1).map(back).collect();
        }
        if !known {
            // Everything it says, in its text.
            for face in scry.card_faces.iter().skip(1) {
                let name = [Some(face.name.trim().to_owned()), text(&face.mana_cost)];
                let name = name.into_iter().flatten().collect::<Vec<_>>().join(" ");
                let lines = [text(&card.rules_text), Some(name), text(&face.type_line), text(&face.oracle_text)];
                card.rules_text = Some(lines.into_iter().flatten().collect::<Vec<_>>().join("\n"));
            }
        }

        let base = crate::project::slug(&card.name);
        let mut file = base.clone();
        let mut n = 2;
        while !files.insert(file.clone()) {
            file = format!("{base}_{n}");
            n += 1;
        }
        // Double-faced cards have an image per side, others one, in which a
        // split card's halves lie side by side.
        let art_of = |face: usize, url: &str, seam| Art { card: file.clone(), face, url: url.to_owned(), seam };
        let fronts = art(&scry.whole).or_else(|| first.and_then(art));
        let seam = (card.card_layout() == crate::CardLayout::Split && card.faces.len() == 1)
            .then(|| if layout == Some("aftermath") { AFTERMATH_SEAM } else { SEAM });
        let mut arts: Vec<Art> = fronts.map(|url| art_of(0, url, seam)).into_iter().collect();
        if let (Some(url), Some(_)) = (fronts, seam) {
            arts.push(art_of(1, url, seam));
        } else if art(&scry.whole).is_none() {
            let backs = scry.card_faces.iter().enumerate().skip(1).take(card.faces.len());
            arts.extend(backs.filter_map(|(face, of)| Some(art_of(face, art(of)?, None))));
        }

        let mut note = (!known).then(|| format!("{}: a {} card, added as plain text", card.name, scry.layout));
        if scry.layout == "meld" {
            let part = |component: &str| {
                let own = &scry.whole.name;
                scry.all_parts.iter().find(|part| part.component == component && part.name != *own)
            };
            card.meld_with = part("meld_part").map(|part| part.name.clone());
            let result = part("meld_result").and_then(|part| melded.get(part.name.as_str()));
            match result {
                Some(result) => {
                    // The bottom half's number is the melded card's (14a,
                    // 14b): the other card has it as its back.
                    let digits = |number: &str| number.trim_end_matches(|c: char| !c.is_ascii_digit()).to_owned();
                    if digits(&scry.collector_number) == digits(&result.collector_number) {
                        card.melds_into = Some(result.whole.name.clone());
                    } else {
                        card.faces = vec![Face { scryfall_id: id(result), ..back(&result.whole) }];
                        let url = art(&result.whole).map(str::to_owned);
                        arts.extend(url.map(|url| Art { card: file.clone(), face: 1, url, seam: None }));
                    }
                }
                None => {
                    card.layout = None;
                    note = Some(format!("{}: the card it melds into wasn't found", card.name));
                }
            }
        }
        out.push(Mapped { file, card, art: arts, note });
    }
    out
}
