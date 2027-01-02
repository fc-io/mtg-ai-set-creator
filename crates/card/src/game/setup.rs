//! Decks for a table: a draft seat's saved build, or two quick random
//! decks from the set for trying the table out. Cards are frozen as a
//! draft freezes them, so a game replays the same after the set changes.
use super::rng::Rng;
use super::*;
use crate::draft::{Build, Draft, deck::BASICS};
use crate::mana::ManaColor;
use crate::print_run::generate::set_cards_taking;
use crate::{CardLayout, stats};
use anyhow::Context;
use std::path::Path;

const QUICK_LANDS: usize = 17;
const QUICK_SPELLS: usize = 23;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Deck {
    pub name: String,
    /// One stem per physical card.
    pub stems: Vec<String>,
    pub cards: BTreeMap<String, Card>,
    pub brief: String,
}

/// An ordinary basic land outside the set: its synthetic stem and card.
pub fn basic(index: usize) -> (String, Card) {
    let name = BASICS[index % BASICS.len()];
    let card = Card { type_line: Some(format!("Basic Land — {name}")), ..Card::named(name) };
    (format!("{SYNTHETIC}basic/{}", name.to_lowercase()), card)
}

/// Preserve both faces and the rendering fields, not private design metadata.
/// What is left out is let go of, and what is kept holds no spare room (a
/// pool holds tens of thousands of these): a read text may have more room
/// than it needs, and a table emptied keeps its room.
pub(crate) fn freeze(mut card: Card) -> Card {
    card.archetype = Vec::new();
    card.lore = Vec::new();
    card.flag = None;
    card.art_prompt = None;
    card.extra = toml::Table::new();
    for text in [
        &mut card.layout,
        &mut card.split_kind,
        &mut card.meld_with,
        &mut card.melds_into,
        &mut card.mana_cost,
        &mut card.color,
        &mut card.border,
        &mut card.frame_effect,
        &mut card.type_line,
        &mut card.rarity,
        &mut card.set_symbol,
        &mut card.collector_number,
        &mut card.scryfall_id,
        &mut card.art,
        &mut card.card_image,
        &mut card.art_style,
        &mut card.artist,
        &mut card.rules_text,
        &mut card.flavor_text,
        &mut card.power,
        &mut card.toughness,
        &mut card.loyalty,
        &mut card.defense,
    ] {
        tight(text);
    }
    card.name.shrink_to_fit();
    card.printed_art.shrink_to_fit();
    frozen_translations(&mut card.lang);
    for face in &mut card.faces {
        face.art_prompt = None;
        face.extra = toml::Table::new();
        face.name.shrink_to_fit();
        face.printed_art.shrink_to_fit();
        for text in [
            &mut face.scryfall_id,
            &mut face.mana_cost,
            &mut face.color,
            &mut face.type_line,
            &mut face.art,
            &mut face.art_style,
            &mut face.artist,
            &mut face.rules_text,
            &mut face.flavor_text,
            &mut face.power,
            &mut face.toughness,
            &mut face.loyalty,
            &mut face.defense,
        ] {
            tight(text);
        }
        frozen_translations(&mut face.lang);
    }
    card.faces.shrink_to_fit();
    card
}

/// `card` with only its translations into `language` (its set's, when not
/// English), its faces' too: what a pool keeps of a card. Its English text
/// is the card's own and stays; the other languages' are never drawn (a
/// card is drawn in its set's language, [`crate::lang::shown`]) and a pool
/// holds tens of thousands of cards, most of whose files have ten.
pub(crate) fn keep_language(mut card: Card, language: Option<&str>) -> Card {
    // Made anew, not `retain`ed: a map keeps its node (room for eleven)
    // however few it keeps, and one emptied holds nothing.
    let kept = |lang: BTreeMap<String, crate::lang::Translation>| -> BTreeMap<_, _> {
        let keep = |code: &String| language.is_some_and(|language| code.eq_ignore_ascii_case(language));
        lang.into_iter().filter(|(code, _)| keep(code)).collect()
    };
    card.lang = kept(std::mem::take(&mut card.lang));
    for face in &mut card.faces {
        face.lang = kept(std::mem::take(&mut face.lang));
    }
    card
}

/// A card's or face's translations as [`freeze`] keeps them.
fn frozen_translations(lang: &mut BTreeMap<String, crate::lang::Translation>) {
    for translation in lang.values_mut() {
        translation.extra.clear();
        for text in [
            &mut translation.name,
            &mut translation.type_line,
            &mut translation.rules_text,
            &mut translation.flavor_text,
        ] {
            tight(text);
        }
    }
}

fn tight(text: &mut Option<String>) {
    if let Some(text) = text {
        text.shrink_to_fit();
    }
}

/// A draft seat's deck as built: its main deck plus the added basics.
pub fn from_build(d: &Draft, b: &Build, name: &str) -> Result<Deck> {
    let mut deck = Deck { name: name.to_owned(), ..Deck::default() };
    for &id in &b.main {
        let stem = d.deal.copies.get(id).context("That build names a card the draft lacks.")?;
        let card = d.deal.cards.get(stem).context("That build names a card the draft lacks.")?;
        deck.cards.entry(stem.clone()).or_insert_with(|| card.clone());
        deck.stems.push(stem.clone());
    }
    for (index, &count) in b.basics.iter().enumerate() {
        ensure!(count <= MAX_DECK, "Too many added basic lands.");
        // Called as an added one, drawn as the set's own if it has one.
        let (stem, card) = basic(index);
        if count > 0 {
            deck.cards.insert(stem.clone(), d.deal.basic(index).map_or(card, |(_, own)| own.clone()));
        }
        deck.stems.extend(std::iter::repeat_n(stem, count));
    }
    ensure!(!deck.stems.is_empty(), "That build has no cards.");
    deck.brief = [b.assessment.trim(), d.strategy(b.seat).trim()]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n");
    deck.brief.truncate(deck.brief.floor_char_boundary(4 * MAX_TEXT));
    Ok(deck)
}

/// The set's own cards by stem, tokens included, frozen: none from behind
/// a link out of the set nobody allowed, as a game keeps its cards in the
/// Play library and sends them to its AI opponents.
pub fn set(root: &Path) -> BTreeMap<String, Card> {
    #[cfg(test)]
    SET_READS.with(|reads| reads.set(reads.get() + 1));
    set_cards_taking(root, &crate::links::may_take).into_iter().map(|c| (c.name, freeze(c.card))).collect()
}

/// [`set`]'s cards with the ids `wanted` alone: their files read and no
/// other, nor the set's art. What a list of decks needs of a set.
pub fn set_named(root: &Path, wanted: &std::collections::BTreeSet<String>) -> BTreeMap<String, Card> {
    if wanted.is_empty() {
        return BTreeMap::new();
    }
    let ids = crate::card_ids::ids(root).into_iter().filter(|id| wanted.contains(&id.id));
    ids.filter(|id| crate::links::may_take(&id.path))
        .filter_map(|id| {
            #[cfg(test)]
            NAMED_READS.with(|reads| reads.set(reads.get() + 1));
            let card = Card::from_toml(&crate::platform::read_text(&id.path).ok()?).ok()?;
            Some((id.id, freeze(card)))
        })
        .collect()
}

#[cfg(test)]
thread_local! {
    /// Tests only: how many times this thread read a whole set's cards
    /// ([`set`]), and how many card files it read one by one ([`set_named`]).
    pub(crate) static SET_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(crate) static NAMED_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub fn is_token(card: &Card) -> bool {
    card.card_layout() == CardLayout::Token
        || card.type_line.as_deref().is_some_and(|t| t.to_lowercase().starts_with("token"))
}

/// The set's keywords with their reminder text, as a draft keeps them
/// (none from behind a link out of the set nobody allowed, as [`set`]).
pub fn keywords(root: &Path) -> BTreeMap<String, String> {
    let mut keywords = BTreeMap::new();
    let set = crate::project::load_set_taking(root, &crate::links::may_take);
    for keyword in set.map(|s| s.keywords).unwrap_or_default() {
        let text = [keyword.pattern, keyword.reminder]
            .into_iter()
            .filter(|s| !s.trim().is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        keywords.insert(keyword.name, text);
    }
    keywords
}

/// Two 40-card decks, each of two colors, drawn at random from the set:
/// enough to try the table without drafting first. Not a fair match.
pub fn quick(cards: &BTreeMap<String, Card>, seed: u64) -> Result<[Deck; SEATS]> {
    let spells: Vec<_> = cards.iter().filter(|(_, c)| !is_token(c) && !stats::is_land(c)).collect();
    ensure!(!spells.is_empty(), "This set has no cards to play with yet.");
    let mut rng = Rng::new(seed, 0);
    let mut pairs: Vec<(usize, usize)> = (0..5).flat_map(|a| (a + 1..5).map(move |b| (a, b))).collect();
    rng.shuffle(&mut pairs);
    let colors = [ManaColor::White, ManaColor::Blue, ManaColor::Black, ManaColor::Red, ManaColor::Green];
    Ok(std::array::from_fn(|seat| {
        let (a, b) = pairs[seat];
        let fits = |c: &Card| c.colors().iter().all(|x| *x == colors[a] || *x == colors[b]);
        let mut pool: Vec<_> = spells.iter().filter(|(_, c)| fits(c)).collect();
        if pool.is_empty() {
            pool = spells.iter().collect();
        }
        rng.shuffle(&mut pool);
        let mut deck = Deck {
            name: format!("{} / {}", BASICS[a], BASICS[b]),
            brief: "A random two-color deck for trying the table.".into(),
            ..Deck::default()
        };
        for i in 0..QUICK_SPELLS {
            let (stem, card) = pool[i % pool.len()];
            deck.cards.entry((*stem).clone()).or_insert_with(|| (*card).clone());
            deck.stems.push((*stem).clone());
        }
        for i in 0..QUICK_LANDS {
            let (stem, card) = basic(if i % 2 == 0 { a } else { b });
            deck.cards.entry(stem.clone()).or_insert(card);
            deck.stems.push(stem);
        }
        deck
    }))
}

pub struct Seat {
    pub name: String,
    pub control: Control,
    pub deck: Deck,
}

/// Shuffle up. `extra` are cards neither deck holds but the game may
/// need, such as the set's tokens. A deck's own frozen card wins over one of those.
pub fn new_game(
    seed: u64,
    first: usize,
    seats: [Seat; SEATS],
    extra: BTreeMap<String, Card>,
    keywords: BTreeMap<String, String>,
    origin: Option<Origin>,
    at: i64,
) -> Result<Game> {
    let mut game = Game { id: store::new_id(), seed, first, cards: extra, keywords, origin, ..Game::default() };
    let mut dealt = std::collections::HashSet::new();
    for (index, seat) in seats.into_iter().enumerate() {
        // Decks from different drafts may hold different versions of a card.
        let mut renamed = BTreeMap::new();
        for (stem, card) in seat.deck.cards {
            if dealt.contains(&stem) && game.cards.get(&stem) != Some(&card) {
                let other = format!("{SYNTHETIC}seat{index}/{stem}");
                game.cards.insert(other.clone(), card);
                renamed.insert(stem, other);
            } else {
                dealt.insert(stem.clone());
                game.cards.insert(stem, card);
            }
        }
        let deck = seat.deck.stems.into_iter().map(|stem| renamed.get(&stem).cloned().unwrap_or(stem)).collect();
        let (name, control, brief) = (seat.name, seat.control, seat.deck.brief);
        game.players.push(Player { name, control, deck, brief, ..Player::default() });
    }
    Game::start(game, at)
}
