//! Offline balance probes. Only the aggregate escapes; no store, provider, or human decisions.
use super::{Deal, Draft, Format, Pick, SEATS, Source, deck, insights};
use anyhow::{Result, ensure};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default, Debug, PartialEq)]
pub struct Tally {
    pub offers: usize,
    pub picked: usize,
    pub main: usize,
    pub copies: usize,
}
#[derive(Default, Debug, PartialEq)]
pub struct Report {
    pub tables: usize,
    pub cards: BTreeMap<String, Tally>,
    pub decks: BTreeMap<String, usize>,
}
impl Report {
    /// A synthetic seat zero is a local bot, too. Scratch turns deliberately
    /// cannot pass store validation as a human draft. Use the same pack rotation.
    pub fn simulate(&mut self, deal: Deal) -> Result<()> {
        ensure!(deal.format == Format::Booster, "Balance tests require Booster packs.");
        let mut d = Draft { deal, local: true, excluded: true, ..Draft::default() };
        super::validate(&d)?;
        for _ in 0..d.deal.picks_per_seat() {
            for seat in 0..SEATS {
                let turn = d.turn(seat).expect("validated deal, one turn per seat");
                let (chosen, _, _) = deck::local_pick(&d, seat, &turn.offered);
                let stems: BTreeSet<_> = turn.offered.iter().map(|&id| &d.deal.copies[id]).collect();
                if stems.len() > 1 {
                    for stem in stems {
                        self.cards.entry(stem.clone()).or_default().offers += 1;
                    }
                    self.cards.get_mut(&d.deal.copies[chosen]).unwrap().picked += 1;
                }
                self.cards.entry(d.deal.copies[chosen].clone()).or_default().copies += 1;
                d.picks.push(Pick {
                    seat,
                    chosen,
                    source: Source::Local,
                    pack: turn.pack,
                    number: turn.number,
                    round: turn.round,
                    offered: turn.offered,
                    ..Default::default()
                });
            }
        }
        for seat in 0..SEATS {
            let b = deck::local_build(&d, seat);
            deck::validate_pool(&d, &b)?;
            for &id in &b.main {
                self.cards.get_mut(&d.deal.copies[id]).unwrap().main += 1;
            }
            let key = insights::colors(&d, &b.main, 1);
            *self.decks.entry(if key.is_empty() { "Colorless".into() } else { key }).or_default() += 1;
        }
        self.tables += 1;
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn complete_offline_tables_are_repeatable_and_count_all_copies() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sample-set");
        let run = || {
            let mut r = Report::default();
            for seed in [10, 11] {
                r.simulate(crate::draft::supply::deal(&root, "draft-night", true, Some(seed), 15).unwrap()).unwrap();
            }
            r
        };
        let r = run();
        assert_eq!(r, run());
        assert_eq!(r.tables, 2);
        assert_eq!(r.decks.values().sum::<usize>(), 16);
        assert_eq!(r.cards.values().map(|c| c.copies).sum::<usize>(), 720);
        assert!(r.cards.values().all(|c| c.main <= c.copies && c.picked <= c.offers));
    }
}
