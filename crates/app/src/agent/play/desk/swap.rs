//! A card swapped for another in many decks at once (`swap_card`), and cards
//! that could take one's place (the `suggest_swaps` tool), by what it does
//! for its deck (`card::roles`), its cost, colors and type. A swap stays
//! within each deck's format, its copies' limit and its section; over more
//! than one deck the app first says what changes where, and only the
//! player's yes to that ([`Question`]) makes it.

use std::fmt::Write as _;

use anyhow::{Context as _, ensure};
use card::Card;
use card::decks::{MAX_COPIES, Part, Slot};
use card::play::{DeckOp, Pool, slot_of, split_key};
use card::roles::{self, Role};
use serde_json::{Value, json};

use super::{Desk, name_in, text_of};
use crate::agent::play::{Listed, PlayContext, describe};
use crate::agent::tools::{For, some_of};
use crate::ui::count;

/// The question a swap over several decks starts and ends with.
const ASKS: &str = "Nothing is changed yet. Swapping ";
const YES: &str = "Make these swaps? Answer yes or no.";

/// The app's question its last answer ended with: the swap it is about.
#[derive(Clone, Debug, PartialEq)]
pub struct Question {
    /// Both by name, with its set's when several cards have it ("Bolt of
    /// Alpha").
    pub out: String,
    pub into: String,
    /// The decks it named, as the chat calls them ("Aggro/Burn in Modern").
    pub decks: Vec<String>,
}

impl Question {
    /// The question an answer's text ends with, if it asks one.
    pub fn in_answer(text: &str) -> Option<Question> {
        let from = text.rfind(ASKS)?;
        let asked = text[from..].trim_end().strip_suffix(YES)?;
        let (first, lines) = asked.split_once('\n')?;
        // "Shock for Bolt of Alpha in 2 decks:"
        let (cards, _) = first.strip_prefix(ASKS)?.rsplit_once(" in ")?;
        let (out, into) = cards.split_once(" for ")?;
        // "- Burn in Modern: Main Deck: 4 Shock → 4 Bolt"
        let deck = |line: &str| {
            let line = line.strip_prefix("- ")?;
            let ends = Part::ALL.iter().filter_map(|part| line.find(&format!(": {}: ", part.title())));
            Some(line[..ends.min()?].to_owned())
        };
        let decks: Vec<String> = lines.lines().filter_map(deck).collect();
        (!decks.is_empty()).then_some(Question { out: out.to_owned(), into: into.to_owned(), decks })
    }

    /// For a request: what the player may be answering.
    pub fn facts(&self) -> String {
        format!(
            "\n# The app's last question, which the player may be answering now\nWhether to swap {} for {} in {} decks. \
             Only if they say yes, answer with {{\"type\": \"swap_card\", \"confirmed\": true}}; if they say no, change \
             nothing; if they want other decks or cards, give swap_card anew.\n",
            self.out,
            self.into,
            self.decks.len()
        )
    }
}

/// One deck's part of a swap.
struct Planned {
    at: usize,
    ops: Vec<DeckOp>,
    /// What it says: "Main Deck: 4 Shock → 4 Bolt".
    line: String,
}

/// What a person is told the card `key` is called: its name, with its set's
/// when another card of the pool has it too.
fn called(play: &PlayContext, pool: &Pool, key: &str) -> String {
    let name = name_in(pool, &slot_of(key));
    let same = pool.iter().filter(|card| !card.is_token() && card.card.full_name() == name).count();
    let set = key.split_once(':').and_then(|(code, _)| play.sets.get(code)).filter(|_| same > 1);
    set.map_or(name.clone(), |set| format!("{name} of {}", set.name))
}

/// A card as [`called`] says it, as an action names it: "Bolt of Alpha" is
/// `ALP:Bolt`.
fn named_card(play: &PlayContext, label: &str) -> String {
    let set = play.sets.list().iter().find_map(|set| {
        let name = label.strip_suffix(&format!(" of {}", set.name))?;
        Some(format!("{}:{name}", set.code))
    });
    set.unwrap_or_else(|| label.to_owned())
}

impl Desk<'_> {
    /// `swap_card`: {"out": "SWE:shock", "in": "SWE:bolt", "decks": ["Burn"] or
    /// "all", "count": 2}.
    pub(super) fn swap_card(&mut self, action: &Value) -> anyhow::Result<()> {
        let confirmed = action.get("confirmed").and_then(Value::as_bool).unwrap_or(false);
        let asked = self.context.swap.clone().filter(|_| confirmed);
        let given = |key: &str| text_of(action, key).map(str::to_owned);
        let out = given("out")
            .or_else(|| asked.as_ref().map(|asked| named_card(self.context, &asked.out)))
            .context("no card to take out")?;
        let into = given("in")
            .or_else(|| asked.as_ref().map(|asked| named_card(self.context, &asked.into)))
            .context("no card to put in")?;
        let named = crate::agent::tools::names(action.get("decks").or_else(|| action.get("deck")));
        let every = named.iter().any(|name| name.eq_ignore_ascii_case("all"));
        let mut skipped = Vec::new();
        let decks: Vec<usize> = match () {
            _ if every => {
                let keys: Vec<String> = self.context.decks.iter().map(|deck| deck.key.clone()).collect();
                keys.iter().filter_map(|key| self.take(key).ok()).collect()
            }
            _ if named.is_empty() && asked.is_some() => {
                let titles = asked.as_ref().map(|asked| asked.decks.clone()).unwrap_or_default();
                let key = |title: &String| {
                    let own = self.context.decks.iter().find(|deck| self.context.key_name(&deck.key) == *title);
                    own.map(|deck| deck.key.clone()).with_context(|| format!("{title} isn't there any more"))
                };
                let keys: Vec<String> = titles.iter().map(key).collect::<anyhow::Result<_>>()?;
                keys.iter().map(|key| self.take(key)).collect::<anyhow::Result<_>>()?
            }
            _ if named.is_empty() => vec![self.deck(action)?],
            _ => named.iter().map(|name| self.deck_called(name)).collect::<anyhow::Result<_>>()?,
        };
        let most = match action.get("count").filter(|count| !count.is_null()) {
            Some(count) => Some(count.as_u64().and_then(|n| u32::try_from(n).ok()).context("count isn't a number")?),
            None => None,
        };
        let mut plans: Vec<Planned> = Vec::new();
        let mut names: Option<(String, String)> = None;
        for at in decks {
            let (key, deck) = self.deck_at(at);
            let title = self.context.key_name(&key);
            // A deck without the card isn't about it.
            let Ok(old) = self.card(at, &out, true) else {
                if !every {
                    skipped.push(format!("{title} has no {out}."));
                }
                continue;
            };
            let slot = slot_of(&old);
            if Part::ALL.iter().all(|&part| deck.stack_count(part, &slot) == 0) {
                if !every {
                    skipped.push(format!("{title} has no {out}."));
                }
                continue;
            }
            let new = match self.card(at, &into, false) {
                Ok(new) => new,
                Err(why) => {
                    skipped.push(format!("{title} stays as it is: {why}."));
                    continue;
                }
            };
            ensure!(new != old, "both are {old}");
            let folder = split_key(&key).map_or("", |(folder, _)| folder).to_owned();
            let pool = self.pool(&folder, &deck);
            let (out_name, in_name) = (called(self.context, &pool, &old), called(self.context, &pool, &new));
            let plan = planned(at, &deck, (&old, &out_name), (&new, &in_name), most, &pool);
            names.get_or_insert((out_name, in_name));
            match plan {
                Ok(plan) => plans.push(Planned { line: format!("{title}: {}", plan.line), ..plan }),
                Err(why) => skipped.push(format!("{title} stays as it is: {why}.")),
            }
        }
        let Some((out_name, in_name)) = names.filter(|_| !plans.is_empty()) else {
            let why = if skipped.is_empty() { format!("no deck has {out}") } else { skipped.join(" ") };
            self.said.push(format!("Nothing is swapped: {}", why.trim_end_matches('.').to_owned() + "."));
            return Ok(());
        };
        let agreed = asked.is_some_and(|asked| {
            let own = |plan: &Planned| asked.decks.contains(&self.context.key_name(&self.deck_at(plan.at).0));
            (asked.out == out_name && asked.into == in_name) && plans.iter().all(own)
        });
        if plans.len() > 1 && !agreed {
            let mut question = format!("{ASKS}{out_name} for {in_name} in {} decks:\n\n", plans.len());
            for plan in &plans {
                let _ = writeln!(question, "- {}", plan.line);
            }
            if !skipped.is_empty() {
                let _ = writeln!(question, "\n{}", skipped.join(" "));
            }
            self.said.push(format!("{question}\n{YES}"));
            return Ok(());
        }
        let decks = count(plans.len(), "deck", "decks");
        for plan in plans {
            plan.ops.into_iter().for_each(|op| self.make(plan.at, op));
        }
        let left = if skipped.is_empty() { String::new() } else { format!(" {}", skipped.join(" ")) };
        self.said.push(format!("Swapped {out_name} for {in_name} in {decks}.{left}"));
        Ok(())
    }
}

/// The steps that swap `old` for `new` in `deck`, `most` copies at the most
/// (every one for `None`), main deck first.
fn planned(
    at: usize,
    deck: &card::decks::DeckFile,
    (old, old_name): (&str, &str),
    (new, new_name): (&str, &str),
    most: Option<u32>,
    pool: &Pool,
) -> Result<Planned, String> {
    let (out, into) = (slot_of(old), slot_of(new));
    let played = |slot: &Slot| deck.stack_count(Part::Main, slot) + deck.stack_count(Part::Sideboard, slot);
    let basic = matches!(into, Slot::Basic(_)) || pool.get(new).is_some_and(card::stats::is_basic_land);
    // No more than four copies in main deck and sideboard together.
    let mut room = if basic { u32::MAX } else { MAX_COPIES.saturating_sub(played(&into)) };
    let mut left = most.unwrap_or(u32::MAX);
    let (mut ops, mut said, mut kept) = (Vec::new(), Vec::new(), 0);
    for part in Part::ALL {
        let held = deck.stack_count(part, &out).min(left);
        let n = if part == Part::Interest { held } else { held.min(room) };
        kept += held - n;
        if n == 0 {
            continue;
        }
        left -= n;
        if part != Part::Interest {
            room -= n;
        }
        ops.push(DeckOp::Remove { part, card: old.to_owned(), count: Some(n) });
        ops.push(DeckOp::Add { part, card: new.to_owned(), count: n });
        said.push(format!("{}: {n} {old_name} → {n} {new_name}", part.title()));
    }
    if ops.is_empty() {
        return Err(format!("it already plays {MAX_COPIES} {new_name}"));
    }
    if kept > 0 {
        said.push(format!("{kept} {old_name} stay, for {MAX_COPIES} {new_name} at the most"));
    }
    Ok(Planned { at, ops, line: said.join("; ") })
}

// ---- What could take a card's place ----

/// How well `card` could take the place of `old`: shared roles most, then a
/// cost and a type like its own; `None` for one of colors it hasn't.
fn fit(old: &Card, card: &Card) -> Option<(i32, Vec<Role>)> {
    let colors = |card: &Card| card::mana::colors(&card.colour_costs());
    let own = colors(old);
    if !colors(card).iter().all(|color| own.contains(color)) {
        return None;
    }
    let (wanted, have) = (roles::of(old), roles::of(card));
    let shared: Vec<Role> = wanted.iter().copied().filter(|role| have.contains(role)).collect();
    if shared.is_empty() && !wanted.is_empty() {
        return None;
    }
    let creature = card::stats::is_creature(old) == card::stats::is_creature(card);
    let (mv, theirs) = (old.mana_value() as i32, card.mana_value() as i32);
    if wanted.is_empty() && !(creature && (mv - theirs).abs() <= 1) {
        return None;
    }
    Some((10 * shared.len() as i32 - 2 * (mv - theirs).abs() + 3 * i32::from(creature), shared))
}

/// The `suggest_swaps` tool: cards of the deck's format that could take the
/// place of `name`, best first; `cheaper`, only those that cost less.
pub fn suggestions(
    play: &PlayContext,
    deck: &str,
    name: &str,
    cheaper: bool,
    most: usize,
    reader: For,
) -> anyhow::Result<String> {
    let mut desk = Desk::on(play);
    let at = desk.deck_called(deck)?;
    let (key, file) = desk.deck_at(at);
    let old_key = desk.card(at, name, true).map_err(|why| anyhow::anyhow!(why))?;
    let folder = split_key(&key).map_or("", |(folder, _)| folder).to_owned();
    let pool = desk.pool(&folder, &file);
    let title = play.key_name(&key);
    let old =
        pool.get(&old_key).with_context(|| format!("{name} is in no set on this computer, so its role isn't known"))?;
    ensure!(!card::stats::is_land(old), "{} is a land: suggest_lands sees to those", old.full_name());
    let collection = play.collection_in(&folder);
    let mut found: Vec<(i32, Vec<Role>, &str, &Card)> = pool
        .iter()
        .filter(|card| card.key != old_key && !card.is_token() && !card::stats::is_land(card.card))
        .filter(|card| collection.is_none_or(|collection| collection.format.allows(card.key)))
        .filter(|card| !cheaper || card.card.mana_value() < old.mana_value())
        .filter_map(|card| fit(old, card.card).map(|(score, shared)| (score, shared, card.key, card.card)))
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.2.cmp(b.2)));
    let labels = |roles: &[Role]| match roles {
        [] => "no role its text tells".to_owned(),
        roles => roles.iter().map(|role| role.label()).collect::<Vec<_>>().join(", "),
    };
    let person = reader == For::Person;
    let names = ["white", "blue", "black", "red", "green"];
    let colors: Vec<&str> =
        card::mana::colors(&old.colour_costs()).into_iter().map(|color| names[color as usize]).collect();
    let mut out = match person {
        true => {
            // What was looked for, so that finding none says something.
            let like = match roles::of(old).as_slice() {
                [] => format!("cost about as much as {}", called(play, &pool, &old_key)),
                roles => format!("do the same as {} (role: {})", called(play, &pool, &old_key), labels(roles)),
            };
            let colors = if colors.is_empty() { "colorless".to_owned() } else { colors.join(" or ") };
            let cheaper = if cheaper { ", for less mana" } else { "" };
            let format = collection.map_or("the format", |collection| &collection.name);
            format!("Looked in {format} for {colors} cards that {like}{cheaper}.\n\n")
        }
        false => format!(
            "In {title}, {} is {} ({}). Cards of its format that could take its place, by role, cost, color and type (a \
             guess from their text: the player chooses):\n",
            old.full_name(),
            labels(&roles::of(old)),
            describe(old, 160),
        ),
    };
    match (found.is_empty(), person) {
        (true, true) => out.push_str("**There are no others.**\n"),
        (true, false) => out.push_str("None.\n"),
        (false, true) => out.push_str("**These could take its place:**\n\n"),
        (false, false) => {}
    }
    for (_, shared, key, card) in found.iter().take(most) {
        let held = file.stack_count(Part::Main, &slot_of(key)) + file.stack_count(Part::Sideboard, &slot_of(key));
        let held = if held > 0 { format!("; the deck has {held}") } else { String::new() };
        let _ = match person {
            true => {
                let cost = card.mana_cost.as_deref().unwrap_or_default();
                writeln!(out, "- **{}** {cost}: {}{held}", called(play, &pool, key), labels(shared))
            }
            false => writeln!(out, "- {key} | {} | {}{held}", describe(card, 160), labels(shared)),
        };
    }
    // The other decks that hold it, for a swap in all of them.
    let has = |deck: &&Listed| {
        deck.key != key
            && desk
                .library
                .deck(&deck.key)
                .is_ok_and(|other| Part::ALL.iter().any(|&part| other.stack_count(part, &slot_of(&old_key)) > 0))
    };
    let others: Vec<String> = play.decks.iter().filter(has).map(|deck| play.key_name(&deck.key)).collect();
    if !others.is_empty() {
        let _ = writeln!(out, "{}Also in: {}.", if person { "\n" } else { "" }, some_of(&others, 12));
    }
    Ok(out)
}

/// For the stub: "swap Shock for Bolt", "… in all my decks", "… in Burn",
/// "byt Shock mot Bolt i alla lekar"; yes or no to the app's question.
pub fn request(play: &PlayContext, message: &str) -> Option<Value> {
    let text = message.trim().trim_end_matches(['.', '?', '!', ' ']);
    if play.swap.is_some() && crate::agent::archiving::yes_or_no(text) == Some(true) {
        return Some(json!({"type": "swap_card", "confirmed": true}));
    }
    let after = |starts: &[&str]| {
        starts.iter().find_map(|start| {
            let head = text.get(..start.len())?;
            (head.to_lowercase() == **start).then(|| text[start.len()..].trim())
        })
    };
    let rest = after(&["swap ", "replace ", "byt ut ", "byt "])?;
    let (out, rest) = [" for ", " with ", " mot "].iter().find_map(|between| rest.split_once(between))?;
    let all = [" in all my decks", " in all decks", " in every deck", " i alla mina lekar", " i alla lekar"];
    if let Some(into) = all.iter().find_map(|end| rest.strip_suffix(end)) {
        return Some(json!({"type": "swap_card", "out": out.trim(), "in": into.trim(), "decks": "all"}));
    }
    let deck =
        [" in ", " i "].iter().find_map(|between| rest.rsplit_once(between)).filter(|(_, deck)| play.has_deck(deck));
    let (into, decks) = deck.map_or((rest, None), |(into, deck)| (into, Some(vec![deck])));
    Some(json!({"type": "swap_card", "out": out.trim(), "in": into.trim(), "decks": decks}))
}

#[cfg(test)]
#[path = "swap_tests.rs"]
mod tests;
