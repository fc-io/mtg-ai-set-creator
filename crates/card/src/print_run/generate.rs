//! Generation: a recipe and the set's cards to the generated print, the
//! same on every machine for the same recipe, cards and seed.
//!
//! - Booster kinds and sealed: boosters filled slot by slot
//!   ([`super::boosters`]), each followed by its extras.
//! - Playset, pool, proxies: one group, the copies in the kind's order.
//!
//! Each copy's art is written out (`v2`) when its card prints more than
//! one art version: copies of a card cycle through its printed art in run
//! order, as the PDF did before runs. Runs of one card's copies with the
//! cycle starting afresh are written as one compact line (`4 counterspell`).

use std::collections::HashMap;
use std::path::Path;

use crate::card::{Card, Rarity};
use crate::faces::CardLayout;

use super::boosters::{self, Pools, pick_from};
use super::rarity::{is_basic_land, rank};
use super::sheets::{self, Rng};
use super::{CopyLine, Extra, Generated, Group, Kind, Order, ProxyCards, ProxyFilter, Recipe, Run};

/// One of the set's cards, as generation sees it.
#[derive(Clone, Debug)]
pub struct SetCard {
    /// Its file name in `card/` without `.toml`.
    pub name: String,
    pub card: Card,
    /// Each side's printed art versions by number ([`printed_numbers`]),
    /// the front's first.
    pub arts: Vec<Vec<u32>>,
}

impl SetCard {
    /// A card with no art versions to choose from.
    pub fn new(name: impl Into<String>, card: Card) -> Self {
        SetCard { name: name.into(), card, arts: Vec::new() }
    }
}

/// What generation made, and what it couldn't do.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Generation {
    pub groups: Vec<Group>,
    pub notes: Vec<String>,
}

/// The set's cards that read, by file name, with their printed art.
pub fn set_cards(root: &Path) -> Vec<SetCard> {
    super::card_names(root)
        .into_iter()
        .filter_map(|name| {
            let path = crate::folders::cards_dir(root).join(format!("{name}.toml"));
            let card = Card::from_toml(&std::fs::read_to_string(path).ok()?).ok()?;
            let arts = printed_numbers(root, &card);
            Some(SetCard { name, card, arts })
        })
        .collect()
}

/// The version numbers each side of `card` prints
/// ([`crate::art_versions::printed_art`]); art outside the numbered
/// versions counts as none.
pub fn printed_numbers(root: &Path, card: &Card) -> Vec<Vec<u32>> {
    (0..card.sides())
        .map(|side| {
            let Some(face) = card.face(side) else { return Vec::new() };
            let versions = crate::art_versions::card_versions(root, &face);
            crate::art_versions::printed_art(root, &face)
                .iter()
                .filter_map(|path| versions.iter().find(|v| &v.path == path).map(|v| v.number))
                .collect()
        })
        .collect()
}

/// A copy before its art is chosen: the card, foil, extra.
type Pick = (usize, bool, Option<Extra>);

/// Generates `recipe` from `cards` (sorted by file name, as [`set_cards`]).
pub fn generate(recipe: &Recipe, cards: &[SetCard]) -> Generation {
    let mut notes = Vec::new();
    let excluded = |card: &SetCard| recipe.exclude.contains(&card.name);
    // The pool: every card but tokens and the excluded.
    let in_pool: Vec<Option<&Card>> =
        cards.iter().map(|c| (!excluded(c) && c.card.card_layout() != CardLayout::Token).then_some(&c.card)).collect();
    let groups: Vec<(String, Vec<Pick>)> = if recipe.kind.boosters() {
        booster_groups(recipe, cards, &in_pool, &mut notes)
    } else {
        let sequence = flat_sequence(recipe, cards, &in_pool, &mut notes);
        vec![(recipe.kind.label().to_string(), sequence.into_iter().map(|card| (card, false, None)).collect())]
    };
    let compact = !recipe.kind.boosters();
    let mut seen: HashMap<usize, usize> = HashMap::new();
    let groups = groups
        .into_iter()
        .map(|(label, picks)| Group { label, cards: lines(&picks, cards, &mut seen, compact) })
        .collect();
    Generation { groups, notes }
}

fn version(card: &SetCard, side: usize, copy: usize) -> Option<u32> {
    let arts = card.arts.get(side)?;
    (arts.len() > 1).then(|| arts[copy % arts.len()])
}

fn multi_art(card: &SetCard) -> bool {
    card.arts.iter().any(|arts| arts.len() > 1)
}

/// The picks as copy lines, the art chosen by each card's copies so far.
fn lines(picks: &[Pick], cards: &[SetCard], seen: &mut HashMap<usize, usize>, compact: bool) -> Vec<CopyLine> {
    let mut out = Vec::new();
    let mut ix = 0;
    while ix < picks.len() {
        let (card, foil, extra) = picks[ix];
        let run = if compact { picks[ix..].iter().take_while(|p| **p == picks[ix]).count() } else { 1 };
        let first = *seen.get(&card).unwrap_or(&0);
        let set_card = &cards[card];
        let plain = CopyLine { foil, extra, ..CopyLine::new(set_card.name.clone()) };
        if run > 1 && (first == 0 || !multi_art(set_card)) {
            out.push(plain.times(run as u32));
        } else {
            for copy in first..first + run {
                out.push(CopyLine {
                    art: version(set_card, 0, copy),
                    back_art: version(set_card, 1, copy),
                    ..plain.clone()
                });
            }
        }
        seen.insert(card, first + run);
        ix += run;
    }
    out
}

fn booster_groups(
    recipe: &Recipe,
    cards: &[SetCard],
    in_pool: &[Option<&Card>],
    notes: &mut Vec<String>,
) -> Vec<(String, Vec<Pick>)> {
    let kind = recipe.booster_kind();
    let pools = Pools::of(in_pool, kind, recipe.booster.mythics);
    if pools.is_empty() {
        notes.push("No cards to draw from: the set has none (or all are tokens or excluded).".into());
        return Vec::new();
    }
    let slots = boosters::slots_for(kind, &recipe.booster);
    let extras = &recipe.extras;
    if extras.basic_lands > 0 && pools.basics().is_empty() {
        notes.push("Extras ask for basic lands, but the set has none: none added.".into());
    }
    let proxy_list: Vec<usize> = match &extras.proxy_cards {
        ProxyCards::List(names) => names
            .iter()
            .filter_map(|name| {
                let found = cards.iter().position(|c| &c.name == name);
                if found.is_none() {
                    notes.push(format!("Proxy card {name}: no such card."));
                }
                found
            })
            .collect(),
        ProxyCards::Filter(_) => Vec::new(),
    };
    let proxy_pool: Vec<usize> = match &extras.proxy_cards {
        ProxyCards::Filter(filter) => in_pool
            .iter()
            .enumerate()
            .filter(|(_, card)| card.is_some_and(|card| !is_basic_land(card) && passes(*filter, card.rarity())))
            .map(|(ix, _)| ix)
            .collect(),
        ProxyCards::List(_) => Vec::new(),
    };
    if extras.proxies > 0 && proxy_list.is_empty() && proxy_pool.is_empty() {
        notes.push("Extras ask for proxies, but there are no proxy cards to choose from: none added.".into());
    }
    let mut rng = Rng::new(recipe.seed);
    let count = recipe.booster_count() as usize;
    (0..count)
        .map(|b| {
            let mut picks: Vec<Pick> = boosters::booster(&pools, &slots, recipe.booster.foil_one_in, &mut rng)
                .into_iter()
                .map(|pick| (pick.card, pick.foil, None))
                .collect();
            let basics = pools.basics();
            if !basics.is_empty() {
                let n = extras.basic_lands as usize;
                picks.extend((0..n).map(|i| (basics[(b * n + i) % basics.len()], false, Some(Extra::Land))));
            }
            let n = extras.proxies as usize;
            for i in 0..n {
                let card = if !proxy_list.is_empty() {
                    Some(proxy_list[(b * n + i) % proxy_list.len()])
                } else {
                    let used: Vec<usize> = picks.iter().map(|p| p.0).collect();
                    pick_from(&proxy_pool, &used, &mut rng)
                };
                picks.extend(card.map(|card| (card, false, Some(Extra::Proxy))));
            }
            let label = if recipe.kind == Kind::Sealed {
                let per = recipe.sealed.boosters as usize;
                format!("Player {} · Booster {}", b / per + 1, b % per + 1)
            } else {
                format!("Booster {}", b + 1)
            };
            (label, picks)
        })
        .collect()
}

fn passes(filter: ProxyFilter, rarity: Rarity) -> bool {
    match filter {
        ProxyFilter::All => true,
        ProxyFilter::UncommonPlus => rarity != Rarity::Common,
        ProxyFilter::RarePlus => matches!(rarity, Rarity::Rare | Rarity::Mythic),
        ProxyFilter::Mythic => rarity == Rarity::Mythic,
    }
}

/// Cards in name order: by card name, then file name.
fn by_name(cards: &[SetCard], ixs: &mut [usize]) {
    ixs.sort_by(|&a, &b| {
        cards[a]
            .card
            .name
            .to_lowercase()
            .cmp(&cards[b].card.name.to_lowercase())
            .then_with(|| cards[a].name.cmp(&cards[b].name))
    });
}

fn by_rarity(cards: &[SetCard], ixs: &mut [usize]) {
    by_name(cards, ixs);
    ixs.sort_by_key(|&ix| rank(&cards[ix].card));
}

/// The copies of a non-booster run in order, as card indices.
fn flat_sequence(recipe: &Recipe, cards: &[SetCard], in_pool: &[Option<&Card>], notes: &mut Vec<String>) -> Vec<usize> {
    let pool: Vec<usize> = (0..cards.len()).filter(|&ix| in_pool[ix].is_some()).collect();
    let counted = |ix: usize, default: u32| recipe.count_of(&cards[ix].name).unwrap_or(default);
    // (card, copies) in order, then laid out.
    let (items, order): (Vec<(usize, u32)>, Order) = match recipe.kind {
        Kind::Playset => {
            let mut ixs = pool.clone();
            if recipe.playset.order == Order::Rarity {
                by_rarity(cards, &mut ixs)
            } else {
                by_name(cards, &mut ixs)
            }
            let p = &recipe.playset;
            let items = ixs
                .into_iter()
                .map(|ix| (ix, counted(ix, if is_basic_land(&cards[ix].card) { p.basic_lands } else { p.copies })))
                .collect();
            (items, Order::List)
        }
        Kind::Pool => {
            let mut ixs = pool.clone();
            if recipe.pool.order == Order::Rarity {
                by_rarity(cards, &mut ixs);
            }
            let items = ixs.into_iter().map(|ix| (ix, counted(ix, recipe.pool.counts.of(&cards[ix].card)))).collect();
            (items, if recipe.pool.order == Order::Sheets { Order::Sheets } else { Order::List })
        }
        _ if recipe.proxies.all > 0 => {
            let mut ixs = pool.clone();
            by_name(cards, &mut ixs);
            (ixs.into_iter().map(|ix| (ix, counted(ix, recipe.proxies.all))).collect(), Order::List)
        }
        _ => {
            let mut items = Vec::new();
            for line in &recipe.proxies.cards {
                match cards.iter().position(|c| c.name == line.card) {
                    Some(ix) => items.push((ix, counted(ix, line.count))),
                    None => notes.push(format!("{}: no such card, skipped.", line.card)),
                }
            }
            (items, recipe.proxies.order)
        }
    };
    if order == Order::Sheets {
        let list: Vec<(u32, Option<&Card>)> = items.iter().map(|&(ix, n)| (n, Some(&cards[ix].card))).collect();
        sheets::sequence(&list, true, recipe.seed).into_iter().map(|item| items[item].0).collect()
    } else {
        items.into_iter().flat_map(|(ix, n)| std::iter::repeat_n(ix, n as usize)).collect()
    }
}

/// Generates the run in `text` from the set at `root` and returns the
/// file with its `[generated]` section replaced, and generation's notes.
pub fn generate_text(root: &Path, text: &str) -> Result<(String, Vec<String>), String> {
    let (run, _) = Run::parse(text)?;
    let generation = generate(&run.recipe, &set_cards(root));
    let generated = Generated { recipe: run.hash.clone(), edited: false, groups: generation.groups };
    Ok((super::edit::set_generated(text, &generated)?, generation.notes))
}

/// [`generate_text`] on the run file at `path`, written back.
pub fn generate_file(root: &Path, path: &Path) -> anyhow::Result<Vec<String>> {
    let text = std::fs::read_to_string(path)?;
    let (text, notes) = generate_text(root, &text).map_err(anyhow::Error::msg)?;
    crate::project::atomic_write(path, &text)?;
    Ok(notes)
}
