//! Which Magic sets to add for the cards of a deck no set here has: the
//! set a line names, and for the rest the fewest sets that have them all
//! ([`proposed`]); and every set that has any of them, the best first
//! ([`ranked`]). Where several do as well, a regular set is before a
//! Commander deck's, a box or promos, then the newest.

use std::collections::{BTreeMap, BTreeSet};

use super::scryfall::{ScryCard, SetInfo};
use crate::deck_list::matching::normal;

/// A card looked for: its name, and the set its line names.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Wanted {
    pub name: String,
    pub set: Option<String>,
}

/// The sets each card wanted is printed in, by code; those of `prints`
/// that `sets` (all of them) has. A card found in none has no
/// entry of its own: an empty set.
pub fn printings(wanted: &[Wanted], prints: &[ScryCard], sets: &[SetInfo]) -> Vec<BTreeSet<String>> {
    let known: BTreeSet<&str> = sets.iter().map(|set| set.code.as_str()).collect();
    let mut by_name: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for card in prints.iter().filter(|card| known.contains(card.set.as_str())) {
        // `Fire // Ice` compares as `fire/ice`; either face is it too.
        let faces = card.card_faces.iter().map(|face| normal(&face.name));
        for name in faces.chain([normal(&card.whole.name)]) {
            by_name.entry(name).or_default().insert(card.set.clone());
        }
    }
    wanted.iter().map(|card| by_name.get(&normal(&card.name)).cloned().unwrap_or_default()).collect()
}

/// `sets`' codes, regular ones first, then the newest.
fn in_order(sets: &[SetInfo]) -> Vec<&str> {
    let mut order: Vec<&SetInfo> = sets.iter().collect();
    order.sort_by(|a, b| b.is_regular().cmp(&a.is_regular()).then_with(|| b.released_at.cmp(&a.released_at)));
    order.into_iter().map(|set| set.code.as_str()).collect()
}

/// Every set that has any of the cards, with their places in `printings`:
/// those with most of them first, then as [`in_order`].
pub fn ranked(printings: &[BTreeSet<String>], sets: &[SetInfo]) -> Vec<(String, Vec<usize>)> {
    let having = |code: &str| (0..printings.len()).filter(|&ix| printings[ix].contains(code)).collect::<Vec<_>>();
    let mut out: Vec<(String, Vec<usize>)> =
        in_order(sets).into_iter().map(|code| (code.to_owned(), having(code))).collect();
    out.retain(|(_, cards)| !cards.is_empty());
    out.sort_by_key(|(_, cards)| std::cmp::Reverse(cards.len()));
    out
}

/// How many ways are tried for fewer sets than the quick way finds.
const MAX_TRIES: usize = 20_000;

/// The sets proposed, each with the places in `wanted` of the cards it is
/// for (each card once): `printings` are [`printings`]' of them, `sets`
/// every set.
pub fn proposed(wanted: &[Wanted], printings: &[BTreeSet<String>], sets: &[SetInfo]) -> Vec<(String, Vec<usize>)> {
    let mut chosen: Vec<String> = Vec::new();
    for (card, prints) in wanted.iter().zip(printings) {
        let named = card.set.as_deref().map(str::to_lowercase).filter(|code| prints.contains(code));
        if let Some(code) = named.filter(|code| !chosen.contains(code)) {
            chosen.push(code);
        }
    }
    // The cards left, and the sets that have any, the better first.
    let left: Vec<&BTreeSet<String>> =
        printings.iter().filter(|prints| !prints.is_empty() && !prints.iter().any(|p| chosen.contains(p))).collect();
    let order: Vec<&str> = in_order(sets).into_iter().filter(|code| left.iter().any(|p| p.contains(*code))).collect();

    // The quick way: again and again the set with most of them.
    let mut best: Vec<&str> = Vec::new();
    let mut open: Vec<&&BTreeSet<String>> = left.iter().collect();
    while !open.is_empty() {
        let count = |code: &str| open.iter().filter(|prints| prints.contains(code)).count();
        let Some(code) = order.iter().copied().min_by_key(|code| std::cmp::Reverse(count(code))) else { break };
        best.push(code);
        open.retain(|prints| !prints.contains(code));
    }
    // Then whether fewer do, or as few newer ones.
    let mut tries = 0;
    for size in 1..=best.len() {
        let mut picked = Vec::new();
        if cover(&left, &order, size, &mut picked, &mut tries) {
            best = picked;
            break;
        }
        if tries >= MAX_TRIES {
            break;
        }
    }
    chosen.extend(best.into_iter().map(str::to_owned));

    // Each card with the set its line names, else the first that has it.
    let mut out: Vec<(String, Vec<usize>)> = chosen.into_iter().map(|code| (code, Vec::new())).collect();
    for (ix, (card, prints)) in wanted.iter().zip(printings).enumerate() {
        let named = card.set.as_deref().map(str::to_lowercase);
        let of = out
            .iter()
            .position(|(code, _)| named.as_deref() == Some(code) && prints.contains(code))
            .or_else(|| out.iter().position(|(code, _)| prints.contains(code)));
        if let Some(of) = of {
            out[of].1.push(ix);
        }
    }
    out.retain(|(_, cards)| !cards.is_empty());
    out
}

/// Whether `size` sets have every card of `left`: branching on the card
/// with the fewest sets to choose from.
fn cover<'s>(
    left: &[&BTreeSet<String>],
    order: &[&'s str],
    size: usize,
    picked: &mut Vec<&'s str>,
    tries: &mut usize,
) -> bool {
    let has = |prints: &BTreeSet<String>, picked: &[&str]| picked.iter().any(|code| prints.contains(*code));
    let Some(hardest) = left.iter().filter(|prints| !has(prints, picked)).min_by_key(|prints| prints.len()) else {
        return true;
    };
    if picked.len() >= size || *tries >= MAX_TRIES {
        return false;
    }
    for code in order.iter().copied().filter(|code| hardest.contains(*code)) {
        *tries += 1;
        picked.push(code);
        if cover(left, order, size, picked, tries) {
            return true;
        }
        picked.pop();
    }
    false
}
