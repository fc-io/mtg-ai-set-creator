//! What you may know of an event ([`Draft::your_side`]): the event as a
//! [`Draft`] with everything the table hides taken out, for what is told
//! outside the table (the agent's requests). The rest of the app works on it
//! as on any draft's deck, and nothing hidden can leak from it, as it isn't
//! there.
use super::*;
use std::collections::{BTreeSet, HashSet};

impl Draft {
    /// The copies you have seen: your pool and what you were offered. All of
    /// them once the table is revealed.
    pub fn seen(&self) -> HashSet<Id> {
        if self.revealed {
            return (0..self.deal.copies.len()).collect();
        }
        let mut seen: HashSet<Id> = self.pool(0).into_iter().collect();
        seen.extend(self.picks.iter().filter(|p| p.seat == 0).flat_map(|p| p.offered.iter().copied()));
        seen.extend(self.turn(0).into_iter().flat_map(|turn| turn.offered));
        seen
    }

    /// The event without what you can't see until the table is revealed: the
    /// other seats' picks and decks, the cards of packs you haven't had in
    /// hand, and the seed they came from. A copy keeps its ID, one you
    /// haven't seen names no card. Your pool, deck and layout are whole; how
    /// far the table is ([`Self::complete`], [`Self::turn`]) isn't told.
    pub fn your_side(&self) -> Draft {
        let mut d = self.clone();
        d.deal.seed = 0;
        d.deal.leftovers = 0;
        d.deal.arena_sampling = None;
        d.deal.extra = Default::default();
        d.extra = Default::default();
        if self.revealed {
            return d;
        }
        let seen = self.seen();
        d.picks.retain(|p| p.seat == 0);
        d.builds.retain(|b| b.seat == 0);
        d.watched.retain(|id| seen.contains(id));
        d.deal.packs.iter_mut().for_each(|pack| pack.retain(|id| seen.contains(id)));
        for (id, stem) in d.deal.copies.iter_mut().enumerate() {
            if !seen.contains(&id) {
                stem.clear();
            }
        }
        let stems: BTreeSet<&String> = d.deal.copies.iter().collect();
        d.deal.cards.retain(|stem, _| stems.contains(stem));
        d.guide.retain(|stem| stems.contains(stem));
        d.deal.runs.clear();
        d
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Eight seats, three packs each of two cards, every copy its own card.
    fn table() -> Draft {
        let mut deal = Deal { seed: 99, leftovers: 5, ..Deal::default() };
        for id in 0..SEATS * ROUNDS * 2 {
            let stem = format!("card-{id}");
            deal.cards.insert(stem.clone(), Card::named(format!("Card {id}")));
            deal.copies.push(stem);
        }
        deal.packs = (0..SEATS * ROUNDS).map(|pack| vec![pack * 2, pack * 2 + 1]).collect();
        let guide = deal.copies.clone();
        Draft { id: "1-a".into(), deal, guide, local: true, ..Draft::default() }
    }

    fn pick(d: &mut Draft, seat: usize) -> Id {
        let turn = d.turn(seat).unwrap();
        let id = turn.offered[0];
        let (source, why) = if seat == 0 { (Source::Human, "") } else { (Source::Local, "Secret plan.") };
        d.lock(seat, turn, id, source, why.into(), why.into()).unwrap();
        id
    }

    #[test]
    fn your_side_names_only_cards_you_had_in_hand() {
        let mut d = table();
        let first = pick(&mut d, 0);
        for seat in 1..SEATS {
            pick(&mut d, seat);
        }
        d.builds.push(Build { seat: 3, assessment: "Secret deck.".into(), ..Build::default() });
        // Your first pack, both its cards, and the next pack's one left.
        let seen = d.seen();
        let now = d.turn(0).unwrap().offered;
        assert_eq!((seen.len(), now.len()), (3, 1));
        let side = d.your_side();
        assert_eq!(side.pool(0), [first]);
        assert_eq!(side.deal.card(first), d.deal.card(first));
        let text = serde_json::to_string(&side).unwrap();
        for id in 0..d.deal.copies.len() {
            assert_eq!(text.contains(&format!("\"Card {id}\"")), seen.contains(&id), "Card {id}");
            assert_eq!(text.contains(&format!("\"card-{id}\"")), seen.contains(&id), "card-{id}");
        }
        assert!(!text.contains("Secret"), "{text}");
        assert_eq!((side.deal.seed, side.deal.leftovers), (0, 0));
        // Revealed, nothing is hidden any more.
        d.revealed = true;
        assert_eq!(d.your_side().picks, d.picks);
    }

    #[test]
    fn the_deck_is_built_alike_on_your_side() {
        let mut d = table();
        for _ in 0..2 {
            for seat in 0..SEATS {
                pick(&mut d, seat);
            }
        }
        d.working.main = d.pool(0);
        d.working.basics = [2, 0, 0, 0, 1];
        d.repair_layout();
        let mut side = d.your_side();
        assert_eq!(side.arranged(), d.arranged());
        for d in [&mut d, &mut side] {
            d.sort_area(true, layout::Sort::Color);
            d.adding(None, |d| d.working.basics = deck::suggest(d, &d.working.main));
        }
        assert_eq!(side.arranged(), d.arranged());
    }

    /// What Arena is still to offer is as hidden as a pack.
    #[test]
    fn arenas_next_offers_are_left_out() {
        let mut deal = Deal { format: Format::Arena, ..Deal::default() };
        for id in 0..ARENA_STEPS * ARENA_CHOICES {
            deal.cards.insert(format!("card-{id}"), Card::named(format!("Card {id}")));
            deal.copies.push(format!("card-{id}"));
        }
        deal.packs = (0..ARENA_STEPS).map(|n| (n * 3..n * 3 + 3).collect()).collect();
        let mut d = Draft { id: "1-a".into(), deal, ..Draft::default() };
        pick(&mut d, 0);
        let text = serde_json::to_string(&d.your_side()).unwrap();
        assert!(text.contains("\"Card 5\"") && !text.contains("\"Card 6\""));
    }
}
