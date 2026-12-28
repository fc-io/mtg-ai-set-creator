//! The odds of what a deck draws, counted exactly (the hypergeometric
//! distribution, over every condition asked for together), and cards drawn
//! at random from it: what the deck builder's Draw Seven and the agent's
//! `draw_odds` and `sample_hands` (`docs/agent.md`, "Decks") give.

use std::collections::BTreeMap;

use crate::decks::{DeckFile, Part, Slot};

/// The cards of an opening hand.
pub const HAND: usize = 7;

/// How many cards a player has seen by their turn `turn` (0: the opening
/// hand), having drawn for turn one when `draw` (they didn't start).
pub fn seen_by(turn: usize, draw: bool) -> usize {
    match turn {
        0 => HAND,
        turn => HAND + turn - usize::from(!draw),
    }
}

/// How many of the cards seen must be of a kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Want {
    pub at_least: usize,
    pub at_most: Option<usize>,
}

/// The probability that `seen` cards of a deck meet every one of `wants`.
/// `kinds`: for each card of the deck, which of them it counts for (a bit
/// each, the first want the lowest). A deck with fewer cards is seen whole.
pub fn chance(kinds: &[u32], wants: &[Want], seen: usize) -> f64 {
    let seen = seen.min(kinds.len());
    let mut groups: BTreeMap<u32, usize> = BTreeMap::new();
    for kind in kinds {
        *groups.entry(*kind).or_default() += 1;
    }
    // Ways to draw so many cards with so many of each kind, a group at a
    // time: each term is a count, so nothing is lost by subtracting.
    let mut ways: BTreeMap<(usize, Vec<usize>), f64> = BTreeMap::from([((0, vec![0; wants.len()]), 1.0)]);
    for (kind, held) in groups {
        let mut next: BTreeMap<(usize, Vec<usize>), f64> = BTreeMap::new();
        for ((drawn, counts), way) in &ways {
            for take in 0..=held.min(seen - drawn) {
                let mut counts = counts.clone();
                for (at, (count, want)) in counts.iter_mut().zip(wants).enumerate() {
                    if kind & (1 << at) != 0 {
                        // More than asked for is all the same.
                        let most = want.at_most.map_or(want.at_least, |most| most.saturating_add(1).max(want.at_least));
                        *count = (*count + take).min(most);
                    }
                }
                *next.entry((drawn + take, counts)).or_default() += way * choose(held, take);
            }
        }
        ways = next;
    }
    let meets = |counts: &[usize]| {
        let mut both = counts.iter().zip(wants);
        both.all(|(count, want)| *count >= want.at_least && want.at_most.is_none_or(|most| *count <= most))
    };
    let good: f64 =
        ways.iter().filter(|((drawn, counts), _)| *drawn == seen && meets(counts)).map(|(_, way)| way).sum();
    (good / choose(kinds.len(), seen)).clamp(0.0, 1.0)
}

/// How many ways there are to choose `k` of `n`.
fn choose(n: usize, k: usize) -> f64 {
    let k = k.min(n - k);
    (0..k).fold(1.0, |ways, i| ways * (n - i) as f64 / (i + 1) as f64)
}

/// Every copy in the main deck of `deck`, its added basic lands too.
pub fn copies(deck: &DeckFile) -> Vec<Slot> {
    let mut copies: Vec<Slot> = Vec::new();
    for line in deck.lines(Part::Main).0 {
        copies.extend(std::iter::repeat_n(Slot::Card(line.key()), line.count as usize));
    }
    for (index, count) in deck.basics.counts().into_iter().enumerate() {
        copies.extend(std::iter::repeat_n(Slot::Basic(index), count as usize));
    }
    copies
}

/// `n` cards at random from the main deck of `deck`, others each time.
pub fn draw(deck: &DeckFile, n: usize) -> Vec<Slot> {
    let mut copies = copies(deck);
    let n = n.min(copies.len());
    // A partial Fisher–Yates shuffle, new on every call.
    let rng = std::hash::RandomState::new();
    for i in 0..n {
        let j = i + std::hash::BuildHasher::hash_one(&rng, i) as usize % (copies.len() - i);
        copies.swap(i, j);
    }
    copies.truncate(n);
    copies
}

#[cfg(test)]
mod tests {
    use super::*;

    fn least(at_least: usize) -> Want {
        Want { at_least, at_most: None }
    }

    /// A deck of `n` cards, the first `of[0]` of the first kind, ….
    fn deck(n: usize, of: &[usize]) -> Vec<u32> {
        let mut kinds: Vec<u32> = of.iter().enumerate().flat_map(|(at, n)| std::iter::repeat_n(1 << at, *n)).collect();
        kinds.resize(n, 0);
        kinds
    }

    fn close(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-9, "{a} isn't {b}");
    }

    #[test]
    fn cards_seen_by_a_turn_on_the_play_and_on_the_draw() {
        assert_eq!([seen_by(0, false), seen_by(0, true)], [7, 7]);
        assert_eq!([seen_by(1, false), seen_by(1, true)], [7, 8]);
        assert_eq!([seen_by(4, false), seen_by(4, true)], [10, 11]);
    }

    #[test]
    fn the_odds_are_the_known_ones() {
        // C(n, k) by whole numbers, against which each is checked.
        let c = |n: u128, k: u128| (0..k).fold(1u128, |ways, i| ways * (n - i) / (i + 1));
        // One of four copies in the opening seven of 60: 39.9%.
        close(chance(&deck(60, &[4]), &[least(1)], 7), 1.0 - c(56, 7) as f64 / c(60, 7) as f64);
        assert_eq!(format!("{:.4}", chance(&deck(60, &[4]), &[least(1)], 7)), "0.3995");
        // Two lands of 24 or more in 8 cards.
        let none = c(36, 8) + 24 * c(36, 7);
        close(chance(&deck(60, &[24]), &[least(2)], 8), 1.0 - none as f64 / c(60, 8) as f64);
        // Exactly three.
        let exact = Want { at_least: 3, at_most: Some(3) };
        close(chance(&deck(60, &[24]), &[exact], 7), (c(24, 3) * c(36, 4)) as f64 / c(60, 7) as f64);
    }

    #[test]
    fn conditions_together_count_a_card_for_each_it_meets() {
        // 24 lands and 4 of a card: every hand of 7 with 2 and 1 or more.
        let (deck, c) = (deck(60, &[24, 4]), choose);
        let mut ways = 0.0;
        for lands in 2..=6 {
            for card in 1..=(7 - lands).min(4) {
                ways += c(24, lands) * c(4, card) * c(32, 7 - lands - card);
            }
        }
        close(chance(&deck, &[least(2), least(1)], 7), ways / c(60, 7));
        // A card of both kinds (a creature land) counts for each.
        let both = [0b11, 0, 0, 0];
        close(chance(&both, &[least(1), least(1)], 1), 0.25);
        close(chance(&[0b01, 0b10, 0, 0], &[least(1), least(1)], 1), 0.0);
    }

    #[test]
    fn a_small_deck_is_seen_whole_and_impossible_is_never() {
        close(chance(&deck(5, &[2]), &[least(2)], 7), 1.0);
        close(chance(&deck(60, &[1]), &[least(2)], 7), 0.0);
        close(chance(&deck(60, &[4]), &[Want { at_least: 0, at_most: Some(0) }], 60), 0.0);
        close(chance(&[], &[least(0)], 7), 1.0);
        close(chance(&deck(60, &[]), &[], 7), 1.0);
        // As big as a deck gets.
        let big = chance(&deck(250, &[100]), &[least(2)], 40);
        assert!(big > 0.999 && big <= 1.0, "{big}");
    }

    #[test]
    fn cards_drawn_are_the_decks_own_copies() {
        let mut deck = DeckFile { main: vec!["3 ALP:bolt".into()], ..Default::default() };
        deck.basics.island = 2;
        deck.sideboard = vec!["4 ALP:bear".into()];
        let all = draw(&deck, HAND);
        assert_eq!(all.len(), 5);
        assert_eq!(all.iter().filter(|slot| **slot == Slot::Card("ALP:bolt".into())).count(), 3);
        assert_eq!(draw(&deck, 2).len(), 2);
        assert!(draw(&DeckFile::default(), 7).is_empty());
    }
}
