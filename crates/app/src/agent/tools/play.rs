//! The tools that look in the Play library itself (`docs/agent.md`,
//! "Decks"): any deck read or several compared ([`read_decks`]), the odds of
//! what one draws ([`draw_odds`]) and opening hands of it
//! ([`sample_hands`]). They only read; the sums are the app's
//! ([`card::odds`]).

use std::fmt::Write as _;
use std::path::Path;

use anyhow::{Context as _, bail, ensure};
use card::Card;
use card::decks::{Slot, basic_name};
use card::odds::{HAND, Want, chance, copies, draw, seen_by};
use card::play::Library;
use serde_json::{Value, json};

use super::calls::{Filter, str_arg};
use super::server::MakeTool;
use crate::agent::play::PlayContext;
use crate::agent::play::reading::{self, Drawn};

/// The most hands drawn at a time, and conditions weighed together.
const MOST_HANDS: usize = 20;
const MOST_WANTS: usize = 4;
/// The last turn odds are given for.
const LAST_TURN: usize = 30;

fn library(root: &Path, folder: Option<&str>) -> anyhow::Result<PlayContext> {
    PlayContext::of_library(&Library::at(root), folder)
}

/// The names in `value`: a list of them, or one.
pub(crate) fn names(value: Option<&Value>) -> Vec<String> {
    let name = |value: &Value| value.as_str().map(|name| name.trim().to_owned()).filter(|name| !name.is_empty());
    match value {
        Some(Value::Array(list)) => list.iter().filter_map(name).collect(),
        Some(one) => name(one).into_iter().collect(),
        None => Vec::new(),
    }
}

pub(super) fn read_decks(root: &Path, folder: Option<&str>, args: &Value) -> anyhow::Result<String> {
    let play = library(root, folder)?;
    let decks = names(args.get("decks").or_else(|| args.get("deck")));
    match decks.is_empty() {
        true => reading::every(&play, str_arg(args, "collection")),
        false => reading::decks(&play, &decks),
    }
}

fn whole(args: &Value, key: &str) -> anyhow::Result<Option<usize>> {
    let Some(value) = args.get(key).filter(|value| !value.is_null()) else { return Ok(None) };
    let n = value.as_u64().or_else(|| value.as_str()?.trim().parse().ok());
    n.and_then(|n| usize::try_from(n).ok()).map(Some).with_context(|| format!("{key} isn't a whole number"))
}

fn deck_of(play: &PlayContext, args: &Value) -> anyhow::Result<Drawn> {
    let name = str_arg(args, "deck").context("Give a deck.")?;
    let deck = reading::drawn(play, name)?;
    ensure!(deck.deck.main_count() > 0, "{} has no cards in its main deck.", deck.title);
    Ok(deck)
}

/// An ordinary basic land, for the filters.
fn basic(index: usize) -> Card {
    let name = basic_name(index).to_owned();
    Card { type_line: Some(format!("Basic Land — {name}")), name, ..Default::default() }
}

/// What the odds are of, in words: "2 or more: type land".
fn described(want: &Want, asked: &Value) -> String {
    let count = match (want.at_least, want.at_most) {
        (least, None) => format!("{least} or more"),
        (least, Some(most)) if least == most => format!("exactly {least}"),
        (least, Some(most)) => format!("{least} to {most}"),
    };
    let of: Vec<String> = asked
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(key, value)| !["at_least", "at_most"].contains(&key.as_str()) && !value.is_null())
        .map(|(key, value)| match value {
            Value::Array(_) => names(Some(value)).join(" / "),
            Value::String(text) => format!("{} {text}", key.replace('_', " ")),
            other => format!("{} {other}", key.replace('_', " ")),
        })
        .collect();
    format!("{count}: {}", if of.is_empty() { "any card".into() } else { of.join(", ") })
}

/// "39.9%", more digits where it would read as never or always.
pub(crate) fn percent(chance: f64) -> String {
    let percent = chance * 100.0;
    match percent {
        p if p <= 0.0 => "0%".into(),
        p if p >= 100.0 => "100%".into(),
        p if p < 0.05 => "less than 0.1%".into(),
        p if p > 99.95 => "more than 99.9%".into(),
        p => format!("{p:.1}%"),
    }
}

pub(super) fn draw_odds(root: &Path, folder: Option<&str>, args: &Value) -> anyhow::Result<String> {
    let play = library(root, folder)?;
    let deck = deck_of(&play, args)?;
    let asked: Vec<Value> = match args.get("want") {
        Some(Value::Array(list)) => list.clone(),
        Some(one @ Value::Object(_)) => vec![one.clone()],
        _ => bail!("Give what is wanted: [{{\"type\": \"land\", \"at_least\": 2}}]."),
    };
    ensure!((1..=MOST_WANTS).contains(&asked.len()), "One to {MOST_WANTS} things can be wanted together.");
    let slots = copies(&deck.deck);
    let mut kinds = vec![0u32; slots.len()];
    let (mut wants, mut said) = (Vec::new(), Vec::new());
    for (bit, value) in asked.iter().enumerate() {
        let least = whole(value, "at_least")?;
        let want = Want {
            // "No more than two" alone is not "at least one".
            at_least: least.unwrap_or(usize::from(value.get("at_most").is_none_or(Value::is_null))),
            at_most: whole(value, "at_most")?,
        };
        ensure!(want.at_most.is_none_or(|most| most >= want.at_least), "at_most is less than at_least.");
        let cards = names(value.get("cards"));
        let keys: Vec<String> = cards.iter().map(|name| deck.held(name)).collect::<anyhow::Result<_>>()?;
        let filter = Filter::of(value);
        // "A one-drop" is a spell, whatever a land's mana value is.
        let spells = value.get("mana_value").is_some_and(|mv| !mv.is_null());
        let takes = |card: &Card| filter.takes(card) && !(spells && card::stats::is_land(card));
        for (kind, slot) in kinds.iter_mut().zip(&slots) {
            let matches = match slot {
                Slot::Card(key) => (keys.is_empty() || keys.contains(key)) && deck.pool.get(key).is_some_and(takes),
                Slot::Basic(index) => {
                    (keys.is_empty() || keys.iter().any(|key| key == basic_name(*index))) && takes(&basic(*index))
                }
            };
            *kind |= u32::from(matches) << bit;
        }
        let held = kinds.iter().filter(|kind| *kind & (1 << bit) != 0).count();
        said.push(format!("{} ({held} in the deck)", described(&want, value)));
        wants.push(want);
    }
    let unknown = slots.iter().filter(|slot| matches!(slot, Slot::Card(key) if deck.pool.get(key).is_none())).count();
    let turn = whole(args, "by_turn")?;
    let turn = turn.unwrap_or(0);
    ensure!(turn <= LAST_TURN, "by_turn is at most {LAST_TURN}.");
    let mut out = format!(
        "{}: main deck of {} cards. Counted exactly by the app, not simulated; a mulligan isn't counted in.\nThe \
         chance of {}\n",
        deck.title,
        slots.len(),
        said.join(", and "),
    );
    let _ = writeln!(out, "- in the opening hand of {HAND}: {}", percent(chance(&kinds, &wants, HAND)));
    let starts = args.get("on_the_draw").and_then(Value::as_bool);
    for by in 1..=turn {
        // The turn asked for, and those before it while they are few.
        if by != turn && turn > 6 {
            continue;
        }
        let odds = [(false, "on the play"), (true, "on the draw")]
            .into_iter()
            .filter(|(draw, _)| starts.is_none_or(|asked| asked == *draw))
            .map(|(draw, how)| {
                let seen = seen_by(by, draw);
                format!("{how} ({seen} cards) {}", percent(chance(&kinds, &wants, seen)))
            });
        let _ = writeln!(out, "- by turn {by}: {}", odds.collect::<Vec<_>>().join(", "));
    }
    if unknown > 0 {
        let _ = writeln!(
            out,
            "{unknown} of its cards are in no set on this computer, so they count for a name alone, never a type."
        );
    }
    Ok(out)
}

pub(super) fn sample_hands(root: &Path, folder: Option<&str>, args: &Value) -> anyhow::Result<String> {
    let play = library(root, folder)?;
    let deck = deck_of(&play, args)?;
    let n = whole(args, "hands")?.unwrap_or(3).clamp(1, MOST_HANDS);
    let mut out = format!("{}: {n} opening hands drawn at random, as Draw Seven does\n", deck.title);
    for hand in 1..=n {
        let mut cards: Vec<(bool, String)> = draw(&deck.deck, HAND)
            .into_iter()
            .map(|slot| {
                let land = match &slot {
                    Slot::Card(key) => deck.pool.get(key).is_some_and(card::stats::is_land),
                    Slot::Basic(_) => true,
                };
                (land, deck.name(&slot))
            })
            .collect();
        cards.sort();
        let lands = cards.iter().filter(|(land, _)| *land).count();
        let names: Vec<String> = cards
            .chunk_by(|a, b| a == b)
            .map(|same| match same.len() {
                1 => same[0].1.clone(),
                n => format!("{n} {}", same[0].1),
            })
            .collect();
        let _ = writeln!(out, "{hand}. {} ({})", names.join(", "), crate::ui::count(lands, "land", "lands"));
    }
    Ok(out)
}

pub(super) fn suggest_swaps(root: &Path, folder: Option<&str>, args: &Value) -> anyhow::Result<String> {
    let play = library(root, folder)?;
    let deck = str_arg(args, "deck").context("Give a deck.")?;
    let card = str_arg(args, "card").context("Give the card to find a swap for.")?;
    let cheaper = args.get("cheaper").and_then(Value::as_bool).unwrap_or(false);
    let most = whole(args, "limit")?.unwrap_or(10).clamp(1, 30);
    crate::agent::play::desk::swap::suggestions(&play, deck, card, cheaper, most)
}

/// The tools' descriptions and input schemas.
pub(super) fn list(tool: &MakeTool) -> Vec<Value> {
    let text = |description: &str| json!({"type": "string", "description": description});
    let number = |description: &str| json!({"type": "integer", "minimum": 0, "description": description});
    let deck = text("The deck's name, as the library lists it (with its folder, or its key, when several have it).");
    vec![
        tool(
            "read_decks",
            "Read decks",
            "Any deck of the library, open or not: one deck whole (cards, facts, checks, notes, review comments), or several compared side by side, with the cards they share. Without decks: a line on every deck, with the app's checks (which need work).",
            json!({
                "decks": {"type": "array", "items": {"type": "string"}, "description": "The decks' names, at most 8."},
                "collection": text("Without decks: only this collection's."),
            }),
            &[],
        ),
        tool(
            "draw_odds",
            "Odds of a draw",
            "Exactly how likely a deck is to have drawn what is wanted, in its opening hand and by a turn, on the play and on the draw. Every want must be met at once: two lands and a two-drop by turn two is want [{\"type\": \"land\", \"at_least\": 2}, {\"mana_value\": 2, \"at_least\": 1}], by_turn 2.",
            json!({
                "deck": deck,
                "want": {"type": "array", "items": {"type": "object", "properties": {
                    "cards": {"type": "array", "items": {"type": "string"}, "description": "Any of these cards of the deck."},
                    "type": text("Words in the type line: land, creature."),
                    "color": text("WUBRG letters it has, colorless or multicolor."),
                    "mana_value": number("The mana value, exactly (never a land)."),
                    "text": text("Words in the name or rules text."),
                    "at_least": number("How many (1 when left out)."),
                    "at_most": number("No more than this many."),
                }, "additionalProperties": false}},
                "by_turn": number("The turn; left out, the opening hand."),
                "on_the_draw": {"type": "boolean", "description": "Only on the draw (true) or on the play (false); left out, both."},
            }),
            &["deck", "want"],
        ),
        tool(
            "sample_hands",
            "Draw sample hands",
            "Opening hands of seven drawn at random from a deck, as the app's Draw Seven does.",
            json!({"deck": deck.clone(), "hands": number("How many, at most 20 (3 when left out).")}),
            &["deck"],
        ),
        tool(
            "suggest_swaps",
            "Cards that could take a card's place",
            "Cards of the deck's format that could take a card's place, best first, by role (removal, card draw, mana ramp and so on), cost, colors and type; and which other decks have the card.",
            json!({
                "deck": deck,
                "card": text("The card of the deck to replace, by key or name."),
                "cheaper": {"type": "boolean", "description": "Only cards that cost less mana."},
                "limit": number("How many at most (10 when left out)."),
            }),
            &["deck", "card"],
        ),
    ]
}

#[cfg(test)]
#[path = "play_tests.rs"]
mod tests;
