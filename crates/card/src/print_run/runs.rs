//! A print run's physical cards: which cards its sheet holds and how
//! often ([`copies`]), times its sheets, cut short by `total`, in its
//! order ([`sequence`]). Generation writes the result as the run's one
//! group ([`super::generate`]).

use crate::card::Card;
use crate::faces::CardLayout;

use super::rarity::rank;
use super::{Order, Recipe, SetCard, boosters, sheets};

/// Each card on the run (an index into `cards`) and its copies over all
/// its sheets, in the run's base order (listed cards first, then by
/// name), with what generation couldn't do.
pub fn copies(recipe: &Recipe, cards: &[SetCard], notes: &mut Vec<String>) -> Vec<(usize, u32)> {
    let sheet = &recipe.sheet;
    let in_pool = |c: &SetCard| !recipe.exclude.contains(&c.name) && c.card.card_layout() != CardLayout::Token;
    // Cards its rarities select (or its [counts] name), per sheet.
    let mut by_rarity: Vec<usize> = (0..cards.len())
        .filter(|&ix| in_pool(&cards[ix]) && recipe.count_of(&cards[ix].name).is_none())
        .filter(|&ix| sheet.copies.of(&cards[ix].card) > 0)
        .collect();
    if sheet.parts > 1 {
        sort_by_rarity(cards, &mut by_rarity);
        let (part, parts) = (sheet.part as usize - 1, sheet.parts as usize);
        by_rarity = by_rarity.into_iter().enumerate().filter(|(i, _)| i % parts == part).map(|(_, ix)| ix).collect();
    }
    let mut per_sheet: Vec<(usize, u32)> =
        by_rarity.into_iter().map(|ix| (ix, sheet.copies.of(&cards[ix].card))).collect();
    for (name, n) in &recipe.counts {
        match cards.iter().position(|c| &c.name == name) {
            Some(ix) if *n > 0 && in_pool(&cards[ix]) => per_sheet.push((ix, *n)),
            Some(_) => {}
            None => notes.push(format!("[counts] {name}: no such card, skipped.")),
        }
    }
    sort_by_name(cards, &mut per_sheet);
    let mut listed: Vec<(usize, u32)> = Vec::new();
    for line in &sheet.cards {
        match cards.iter().position(|c| c.name == line.card) {
            Some(ix) => match listed.iter_mut().find(|(i, _)| *i == ix) {
                Some((_, n)) => *n += line.count,
                None => listed.push((ix, line.count)),
            },
            None => notes.push(format!("{}: no such card, skipped.", line.card)),
        }
    }
    // A listed card also on the sheet by rarity gets both.
    for (ix, n) in &mut listed {
        if let Some(pos) = per_sheet.iter().position(|(i, _)| i == ix) {
            *n += per_sheet.remove(pos).1;
        }
    }
    listed.extend(per_sheet);
    let mut items: Vec<(usize, u32)> = listed.into_iter().map(|(ix, n)| (ix, n * sheet.sheets)).collect();
    let all: u32 = items.iter().map(|(_, n)| n).sum();
    if sheet.total > 0 && sheet.total < all {
        let shares: Vec<u32> = items.iter().map(|(_, n)| *n).collect();
        for ((_, n), cut) in items.iter_mut().zip(boosters::apportion(sheet.total, &shares)) {
            *n = cut;
        }
        items.retain(|(_, n)| *n > 0);
    } else if sheet.total > all {
        notes.push(format!(
            "total = {} is more than the {} sheet{} hold ({all}): printing {all}.",
            sheet.total,
            sheet.sheets,
            if sheet.sheets == 1 { "" } else { "s" }
        ));
    }
    if items.is_empty() {
        notes.push("Nothing on the sheet: no card has copies (check the rarities' copies and exclude).".into());
    }
    items
}

/// Cards by card name, then file name.
fn sort_by_name(cards: &[SetCard], items: &mut [(usize, u32)]) {
    items.sort_by(|&(a, _), &(b, _)| name_key(cards, a).cmp(&name_key(cards, b)));
}

fn name_key(cards: &[SetCard], ix: usize) -> (String, &str) {
    (cards[ix].card.name.to_lowercase(), cards[ix].name.as_str())
}

/// Rarity, colour, then name.
fn sort_by_rarity(cards: &[SetCard], ixs: &mut [usize]) {
    ixs.sort_by(|&a, &b| {
        rank(&cards[a].card).cmp(&rank(&cards[b].card)).then_with(|| name_key(cards, a).cmp(&name_key(cards, b)))
    });
}

/// The run's copies in print order, as card indices, and whether each
/// card's copies are together (so compact lines read best).
pub fn sequence(recipe: &Recipe, cards: &[SetCard], notes: &mut Vec<String>) -> (Vec<usize>, bool) {
    let mut items = copies(recipe, cards, notes);
    match recipe.sheet.order {
        Order::Sheets => {
            let list: Vec<(u32, Option<&Card>)> = items.iter().map(|&(ix, n)| (n, Some(&cards[ix].card))).collect();
            (sheets::sequence(&list, true, recipe.seed).into_iter().map(|item| items[item].0).collect(), false)
        }
        order => {
            match order {
                Order::Name => sort_by_name(cards, &mut items),
                Order::Rarity => {
                    sort_by_name(cards, &mut items);
                    items.sort_by_key(|&(ix, _)| rank(&cards[ix].card));
                }
                _ => {}
            }
            (items.into_iter().flat_map(|(ix, n)| std::iter::repeat_n(ix, n as usize)).collect(), true)
        }
    }
}

/// The copies one sheet holds, per class of card (for sizing): each card
/// and its copies on a sheet, before `sheets` and `total`.
pub fn per_sheet(recipe: &Recipe, cards: &[SetCard]) -> Vec<(usize, u32)> {
    let mut one = recipe.clone();
    one.sheet.sheets = 1;
    one.sheet.total = 0;
    copies(&one, cards, &mut Vec::new())
}
