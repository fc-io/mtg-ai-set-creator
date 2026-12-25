//! The card a draft is recognized by in a list: the most costly card in
//! your pool so far ([`Draft::signature_card`]).
use super::{Draft, Id};
use crate::card::Rarity;

impl Draft {
    /// The copy in seat one's pool (your picks; Sealed: the whole pool)
    /// with the highest mana value, lands counting as zero; a tie goes to
    /// the rarer card, then to the earliest pick. `None` before any pick.
    pub fn signature_card(&self) -> Option<Id> {
        let rarity = |rarity: Rarity| match rarity {
            Rarity::Mythic => 4,
            Rarity::Rare => 3,
            Rarity::Uncommon => 2,
            Rarity::Common => 1,
            Rarity::Special => 0,
        };
        self.pool(0)
            .into_iter()
            .enumerate()
            .filter_map(|(order, id)| {
                let card = self.deal.cards.get(self.deal.copies.get(id)?)?;
                let land = card.type_line.as_deref().is_some_and(|line| line.contains("Land"));
                let value = if land { 0 } else { card.mana_value() };
                Some(((value, rarity(card.rarity()), std::cmp::Reverse(order)), id))
            })
            .max_by_key(|(key, _)| *key)
            .map(|(_, id)| id)
    }
}

#[cfg(test)]
mod tests {
    use crate::Card;
    use crate::draft::{Draft, Format, Pick, SEATS};

    fn card(toml: &str) -> Card {
        Card::from_toml(toml).unwrap()
    }

    /// A booster draft of one copy of each of `cards`, seat one having
    /// picked `picks` (stems) in that order.
    fn booster(cards: &[(&str, &str)], picks: &[&str]) -> Draft {
        let mut d = Draft::default();
        for (stem, toml) in cards {
            d.deal.cards.insert(stem.to_string(), card(toml));
            d.deal.copies.push(stem.to_string());
        }
        for (number, stem) in picks.iter().enumerate() {
            let chosen = d.deal.copies.iter().position(|copy| copy == stem).unwrap();
            d.picks.push(Pick { seat: 0, number, chosen, ..Pick::default() });
        }
        d
    }

    fn stem(d: &Draft) -> &str {
        &d.deal.copies[d.signature_card().unwrap()]
    }

    #[test]
    fn the_most_costly_card_picked_identifies_a_draft() {
        let cards = [
            ("bear", "name='Bear'\nmana_cost='{1}{G}'\nrarity='common'"),
            ("dragon", "name='Dragon'\nmana_cost='{4}{R}{R}'\nrarity='rare'"),
            ("giant", "name='Giant'\nmana_cost='{5}{R}'\nrarity='uncommon'"),
            ("angel", "name='Angel'\nmana_cost='{4}{W}{W}'\nrarity='mythic'"),
            ("field", "name='Field'\ntype_line='Land'\nmana_cost='{9}'\nrarity='rare'"),
        ];
        // No picks yet: nothing to show.
        assert_eq!(booster(&cards, &[]).signature_card(), None);
        // The highest mana value; a land counts as zero, whatever its cost.
        assert_eq!(stem(&booster(&cards, &["bear", "field"])), "bear");
        // Lands only: still a card to show.
        assert_eq!(stem(&booster(&cards, &["field"])), "field");
        // A tie of mana value 6: the rarer card.
        assert_eq!(stem(&booster(&cards, &["giant", "dragon"])), "dragon");
        assert_eq!(stem(&booster(&cards, &["dragon", "angel", "giant"])), "angel");
    }

    #[test]
    fn a_tie_goes_to_the_earliest_pick_and_sealed_uses_the_whole_pool() {
        let twins = [("a", "name='A'\nmana_cost='{3}'"), ("b", "name='B'\nmana_cost='{3}'")];
        // B was picked first, A after: B stays the draft's card.
        assert_eq!(stem(&booster(&twins, &["b", "a"])), "b");
        assert_eq!(stem(&booster(&twins, &["a", "b"])), "a");

        let mut sealed = Draft::default();
        sealed.deal.format = Format::Sealed;
        sealed.deal.cards.insert("small".into(), card("name='Small'\nmana_cost='{1}'"));
        sealed.deal.cards.insert("big".into(), card("name='Big'\nmana_cost='{7}'"));
        for pack in 0..SEATS * 6 {
            sealed.deal.packs.push(vec![2 * pack, 2 * pack + 1]);
            sealed.deal.copies.extend(["small".to_string(), if pack == 8 { "big" } else { "small" }.to_string()]);
        }
        // Seat one's pool is packs 0, 8, 16, …: no picks, the whole pool.
        assert!(sealed.picks.is_empty());
        assert_eq!(sealed.deal.copies[sealed.signature_card().unwrap()], "big");
    }
}
