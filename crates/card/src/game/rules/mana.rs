//! Mana as the hints count it: what a tapped permanent makes, and whether
//! some mana pays a cost. Best effort from a card's type line and text.
use crate::Card;
use crate::draft::deck::BASICS;
use crate::mana::{self, ManaColor, SymbolKind};
use crate::stats;

/// Most mana one tapped permanent is counted for, and in one pool.
const MAX_MADE: usize = 10;
pub(super) const MAX_POOL: usize = 64;
/// Costs with more colored symbols than this aren't worked out.
const MAX_NEEDS: usize = 64;

/// The kinds one mana may be: bits for W, U, B, R, G, then colorless.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Colors(pub u8);

impl Colors {
    pub const NONE: Colors = Colors(0);
    /// Mana of any one color.
    pub const ANY_COLOR: Colors = Colors(0b1_1111);
    pub const COLORLESS: Colors = Colors(1 << 5);
    /// Any mana at all, as a generic cost takes it.
    pub const ANY: Colors = Colors(0b11_1111);
    /// The letters of [`Colors::has`]'s indexes.
    pub const LETTERS: [char; 6] = ['W', 'U', 'B', 'R', 'G', 'C'];

    pub fn of(color: ManaColor) -> Colors {
        Colors(1 << color as u8)
    }

    /// Index 0 to 4 is WUBRG, 5 colorless.
    pub fn has(self, index: usize) -> bool {
        index < 6 && self.0 & (1 << index) != 0
    }

    /// Whether one mana of `self` can be spent as `other`.
    pub fn meets(self, other: Colors) -> bool {
        self.0 & other.0 != 0
    }

    pub fn union(self, other: Colors) -> Colors {
        Colors(self.0 | other.0)
    }

    /// How many kinds it may be.
    pub fn width(self) -> u32 {
        self.0.count_ones()
    }

    /// As a mana symbol: `{G}`, `{C}`, `{R/G}`, `{any}`.
    pub fn symbol(self) -> String {
        if self.0 & Self::ANY_COLOR.0 == Self::ANY_COLOR.0 {
            return "{any}".into();
        }
        let letters: Vec<String> = (0..6).filter(|&i| self.has(i)).map(|i| Self::LETTERS[i].to_string()).collect();
        format!("{{{}}}", letters.join("/"))
    }
}

fn word_at(text: &str, word: &str) -> Option<usize> {
    text.match_indices(word).map(|(at, _)| at).find(|&at| {
        let before = text[..at].chars().next_back().is_none_or(|c| !c.is_alphanumeric());
        let after = text[at + word.len()..].chars().next().is_none_or(|c| !c.is_alphanumeric());
        before && after
    })
}

/// Whether `word` appears in `text` as a word of its own.
pub(super) fn has_word(text: &str, word: &str) -> bool {
    word_at(text, word).is_some()
}

fn amount(text: &str) -> usize {
    const WORDS: [&str; 5] = ["one", "two", "three", "four", "five"];
    let words: Vec<&str> = text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    for pair in words.windows(2) {
        if pair[1] == "mana" {
            if let Some(n) = WORDS.iter().position(|w| *w == pair[0]) {
                return n + 1;
            }
            if let Ok(n) = pair[0].parse::<usize>() {
                return n.clamp(1, MAX_MADE);
            }
        }
    }
    1
}

/// One choice of output, `{B}{R}`: a mana per symbol.
fn symbols_made(text: &str) -> Vec<Colors> {
    let mut made = Vec::new();
    for symbol in mana::symbols(text) {
        match symbol.kind() {
            SymbolKind::Color(c) => made.push(Colors::of(c)),
            SymbolKind::Colorless => made.push(Colors::COLORLESS),
            SymbolKind::Generic(n) => made.extend(std::iter::repeat_n(Colors::COLORLESS, (n as usize).min(MAX_MADE))),
            SymbolKind::Hybrid(a, b) => made.push(Colors::of(a).union(Colors::of(b))),
            _ => {}
        }
    }
    made
}

/// Mana that alternatives make: each position may be what any of them
/// has there, so `{R} or {G}` is one mana, red or green.
fn merge(into: &mut Vec<Colors>, made: Vec<Colors>) {
    for (i, colors) in made.into_iter().enumerate() {
        match into.get_mut(i) {
            Some(slot) => *slot = slot.union(colors),
            None => into.push(colors),
        }
    }
}

/// What an "Add …" ability's output makes, from the text after "add".
fn output(text: &str) -> Vec<Colors> {
    if text.contains("any color") || text.contains("any one color") || text.contains("any combination of colors") {
        return vec![Colors::ANY_COLOR; amount(text)];
    }
    if text.contains("any type") {
        return vec![Colors::ANY; amount(text)];
    }
    let mut made = Vec::new();
    for choice in text.split(" or ").flat_map(|part| part.split(',')) {
        merge(&mut made, symbols_made(choice));
    }
    made
}

/// What a permanent adds when tapped for mana, one entry per mana: a
/// basic land type gives its color, and a `{T}: Add …` ability gives what
/// it says (`{R} or {G}` is one mana that may be either, "two mana of any
/// one color" two of any color). Several abilities count as one that may
/// make any of their outputs. Empty for a card that doesn't make mana.
pub fn mana_sources(card: &Card) -> Vec<Colors> {
    let mut made = Vec::new();
    if stats::is_land(card) {
        let types = card.type_line.as_deref().unwrap_or_default();
        let mut basic = Colors::NONE;
        for (i, name) in BASICS.iter().enumerate() {
            if types.split(|c: char| !c.is_alphanumeric()).any(|t| t.eq_ignore_ascii_case(name))
                || card.name.eq_ignore_ascii_case(name)
            {
                basic = basic.union(Colors(1 << i));
            }
        }
        if basic != Colors::NONE {
            made.push(basic);
        }
    }
    let text = card.rules_text.as_deref().unwrap_or_default().to_lowercase();
    for sentence in text.split(['.', '\n']) {
        let Some(at) = word_at(sentence, "add") else { continue };
        if sentence[..at].contains("{t}") {
            merge(&mut made, output(&sentence[at + 3..]));
        }
    }
    made.truncate(MAX_MADE);
    made
}

/// A cost as the hints count it: mana that must be of a kind, and generic.
#[derive(Debug, Default)]
struct Cost {
    needs: Vec<Colors>,
    generic: usize,
}

fn cost(text: &str) -> Cost {
    let mut c = Cost::default();
    for symbol in mana::symbols(text) {
        match symbol.kind() {
            SymbolKind::Generic(n) => c.generic = c.generic.saturating_add(n as usize),
            SymbolKind::Color(color) => c.needs.push(Colors::of(color)),
            SymbolKind::Hybrid(a, b) => c.needs.push(Colors::of(a).union(Colors::of(b))),
            SymbolKind::Colorless => c.needs.push(Colors::COLORLESS),
            // Two generic or one colored: one mana pays it either way.
            SymbolKind::TwoHybrid(_) | SymbolKind::Snow => c.generic = c.generic.saturating_add(1),
            // {X} is zero, Phyrexian mana may be paid with life.
            _ => {}
        }
    }
    c
}

fn assign(
    need: usize,
    needs: &[Colors],
    pool: &[Colors],
    order: &[usize],
    owner: &mut [Option<usize>],
    seen: &mut [bool],
) -> bool {
    for &unit in order {
        if seen[unit] || !pool[unit].meets(needs[need]) {
            continue;
        }
        seen[unit] = true;
        if owner[unit].is_none_or(|other| assign(other, needs, pool, order, owner, seen)) {
            owner[unit] = Some(need);
            return true;
        }
    }
    false
}

/// Which mana in `pool` pays each colored need, or `None`. Mana that may
/// be fewer kinds is tried first.
fn matching(needs: &[Colors], pool: &[Colors]) -> Option<Vec<Option<usize>>> {
    if needs.len() > pool.len().min(MAX_NEEDS) {
        return None;
    }
    let mut order: Vec<usize> = (0..pool.len()).collect();
    order.sort_by_key(|&i| pool[i].width());
    let mut by_width: Vec<usize> = (0..needs.len()).collect();
    by_width.sort_by_key(|&i| needs[i].width());
    let mut owner = vec![None; pool.len()];
    for need in by_width {
        let mut seen = vec![false; pool.len()];
        if !assign(need, needs, pool, &order, &mut owner, &mut seen) {
            return None;
        }
    }
    Some(owner)
}

/// What's left of `pool` after paying `cost`, or `None` when it can't:
/// each colored, hybrid or `{C}` symbol takes one mana that can be it, and
/// generic mana takes any. `{X}` counts as zero, Phyrexian mana as paid
/// with life, `{2/W}` and snow as one generic. The mana left is the most
/// flexible.
pub fn pay(cost_text: &str, pool: &[Colors]) -> Option<Vec<Colors>> {
    let c = cost(cost_text);
    let owner = matching(&c.needs, pool)?;
    let mut left: Vec<Colors> = pool.iter().zip(&owner).filter(|(_, o)| o.is_none()).map(|(m, _)| *m).collect();
    if left.len() < c.generic {
        return None;
    }
    left.sort_by_key(|m| m.width());
    left.drain(..c.generic);
    Some(left)
}

/// The mana costs a card may be cast for: each face's that has one.
pub(super) fn costs(card: &Card) -> Vec<String> {
    let mut costs: Vec<String> = card
        .mana_cost
        .iter()
        .chain(card.faces.iter().filter_map(|f| f.mana_cost.as_ref()))
        .filter(|c| !mana::symbols(c).is_empty())
        .cloned()
        .collect();
    costs.dedup();
    costs
}

/// [`pay`] for any of the card's faces. A card with no mana cost isn't
/// checked: what's left is the whole pool.
pub(super) fn pay_card(card: &Card, pool: &[Colors]) -> Option<Vec<Colors>> {
    let costs = costs(card);
    if costs.is_empty() {
        return Some(pool.to_vec());
    }
    costs.iter().find_map(|c| pay(c, pool))
}

/// Which of `sources` (a permanent and what it makes) to tap for `cost`:
/// the fewest-color ones first, so the flexible ones stay untapped. `None`
/// when they can't pay it.
pub fn tap_for<Id: Copy>(cost_text: &str, sources: &[(Id, Vec<Colors>)]) -> Option<Vec<Id>> {
    let c = cost(cost_text);
    let mut order: Vec<usize> = (0..sources.len()).filter(|&i| !sources[i].1.is_empty()).collect();
    let width = |i: usize| sources[i].1.iter().fold(Colors::NONE, |a, m| a.union(*m)).width();
    order.sort_by_key(|&i| (width(i), sources[i].1.len()));
    let mut units: Vec<(usize, Colors)> =
        order.iter().flat_map(|&i| sources[i].1.iter().map(move |m| (i, *m))).collect();
    units.truncate(4 * MAX_POOL);
    let pool: Vec<Colors> = units.iter().map(|(_, m)| *m).collect();
    let owner = matching(&c.needs, &pool)?;
    let mut chosen: Vec<usize> = Vec::new();
    for (unit, o) in owner.iter().enumerate() {
        if o.is_some() && !chosen.contains(&units[unit].0) {
            chosen.push(units[unit].0);
        }
    }
    let made = |chosen: &[usize]| chosen.iter().map(|&i| sources[i].1.len()).sum::<usize>();
    for &i in &order {
        if made(&chosen) >= c.needs.len() + c.generic {
            break;
        }
        if !chosen.contains(&i) {
            chosen.push(i);
        }
    }
    let pool: Vec<Colors> = chosen.iter().flat_map(|&i| sources[i].1.iter().copied()).collect();
    pay(cost_text, &pool)?;
    Some(chosen.into_iter().map(|i| sources[i].0).collect())
}

/// A pool as symbols: `{G}{G}{R/G}`, or "nothing".
pub(super) fn describe(pool: &[Colors]) -> String {
    if pool.is_empty() {
        return "nothing".into();
    }
    pool.iter().map(|m| m.symbol()).collect()
}
