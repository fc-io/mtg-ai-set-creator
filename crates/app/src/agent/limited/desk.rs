//! Reads an answer's actions in Limited ([`super::system_prompt`]) into one
//! [`DeckEdit`] of the open event's deck, made on your side of it to see
//! what they come to. A line that can't be made is an error of the answer
//! and the rest go on. Anything but a change to your own deck is refused
//! here, whatever the model was talked into: there is no such step.

use anyhow::{Context as _, Result, anyhow, bail, ensure};
use card::decks::Part;
use card::draft::deck::BASICS;
use card::draft::{Draft, Id};
use serde_json::Value;

use super::steps::{DeckEdit, DeckStep, changes};
use super::{LimitedContext, OpenEvent};
use crate::agent::play::desk::{Copies, basics_of, line_of, lines_of, part_named, text_of};
use crate::agent::play::sorting;
use crate::agent::{AgentAction, AgentReply};

/// Refusing to pick.
pub const NO_PICK: &str = "I never pick a card for you. Select it in the pack and press Enter, or Shift+Enter for the \
                           sideboard; I can say which I would take.";
/// Refusing the rest.
pub const ONLY_YOUR_DECK: &str = "I can't do that here. In Limited I change only your own deck in the open event: \
                                  what is in the main deck and the sideboard, how they are sorted, and the basic \
                                  lands.";
const NO_EVENT: &str = "Open an event first: I change the deck of the one in the active tab.";
/// The kinds of cards' places read as a deck's in Constructed.
const KINDS: [&str; 5] = ["move_cards", "sort_deck", "set_basics", "suggest_lands", "suggest_deck"];

/// Reads `actions` into `reply`: at most one [`AgentAction::Limited`],
/// errors, and what is refused or so already in its text.
pub fn read(limited: &LimitedContext, actions: &[Value], reply: &mut AgentReply) {
    let Some(event) = &limited.event else {
        let kinds = actions.iter().map(kind_of);
        return say(reply, kinds.map(|kind| refusal(kind).unwrap_or(NO_EVENT).to_owned()));
    };
    let mut d = event.draft.clone();
    let (mut steps, mut said) = (Vec::new(), Vec::new());
    for action in actions {
        let kind = kind_of(action);
        if let Some(why) = refusal(kind) {
            said.push(why.to_owned());
            continue;
        }
        let read = steps_of(event, &d, kind, action, &mut reply.errors);
        let made = read.and_then(|read| {
            for step in read {
                let before = d.arranged();
                step.make(&mut d, None)?;
                d.repair_layout();
                match d.arranged() == before {
                    true => said.push(already(&step)),
                    false => steps.push(step),
                }
            }
            Ok(())
        });
        if let Err(err) = made {
            reply.errors.push(format!("{err:#}"));
        }
    }
    say(reply, said);
    let changes = changes(&event.draft, &d);
    if !steps.is_empty() && event.draft.arranged() != d.arranged() {
        let file = limited.root.join("drafts").join(format!("{}.json", d.id));
        let edit = DeckEdit { file, title: event.title.clone(), steps, changes };
        reply.actions.push(AgentAction::Limited(Box::new(edit)));
    }
}

/// Has the answer say each of `said`, once: a refusal is an answer, not an
/// error.
fn say(reply: &mut AgentReply, said: impl IntoIterator<Item = String>) {
    for said in said {
        if !reply.text.contains(&said) {
            reply.text = format!("{}\n\n{said}", reply.text).trim().to_owned();
        }
    }
}

fn kind_of(action: &Value) -> &str {
    action.get("type").and_then(Value::as_str).unwrap_or_default()
}

/// Why an action isn't made whatever it says; none for one on your deck.
fn refusal(kind: &str) -> Option<&'static str> {
    let words = || kind.split('_');
    match kind {
        _ if KINDS.contains(&kind) => None,
        _ if words().any(|word| ["pick", "draft", "take", "choose"].contains(&word)) => Some(NO_PICK),
        _ => Some(ONLY_YOUR_DECK),
    }
}

/// What is said of a step that changes nothing.
fn already(step: &DeckStep) -> String {
    match step {
        DeckStep::Sort { main, color } => format!(
            "The {} is already sorted by {}.",
            if *main { "main deck" } else { "sideboard" },
            if *color { "color" } else { "mana value" }
        ),
        DeckStep::Lands => "The deck already has the lands Suggest Lands gives it.".into(),
        DeckStep::Deck { .. } => "The deck is already the one Suggest Deck gives.".into(),
        DeckStep::Basics { .. } => "It already has those basic lands.".into(),
        DeckStep::Move { .. } => "Those cards are there already.".into(),
    }
}

/// Whether a section is the main deck.
fn is_main(part: Part) -> Result<bool> {
    ensure!(part != Part::Interest, "An event's deck has a main deck and a sideboard, no cards of interest.");
    Ok(part == Part::Main)
}

fn section(action: &Value, key: &str) -> Result<Option<bool>> {
    text_of(action, key).map(|name| part_named(name).and_then(is_main)).transpose()
}

/// The steps `action` asks for, on the deck as `d` has it by now.
fn steps_of(
    event: &OpenEvent,
    d: &Draft,
    kind: &str,
    action: &Value,
    errors: &mut Vec<String>,
) -> Result<Vec<DeckStep>> {
    Ok(match kind {
        "move_cards" => {
            let (from, to) = (section(action, "from")?, section(action, "to")?);
            let to = to.or(from.map(|from| !from)).context("Say where the cards go: main or sideboard.")?;
            ensure!(from != Some(to), "Those cards are there already.");
            let lines = lines_of(action.get("cards").or_else(|| action.get("card")))?;
            ensure!(!lines.is_empty(), "No cards were named to move.");
            let (mut cards, mut basics) = (Vec::new(), [0; 5]);
            for line in &lines {
                if let Err(err) = take(d, !to, line, &mut cards, &mut basics) {
                    errors.push(format!("{err:#}"));
                }
            }
            match cards.is_empty() && basics == [0; 5] {
                true => Vec::new(),
                false => vec![DeckStep::Move { cards, basics, main: to }],
            }
        }
        "sort_deck" => {
            let sort = sorting::asked(action)?;
            let color = match sort.sort {
                Some(card::decks::Sort::Color) => true,
                Some(card::decks::Sort::Cost) => false,
                _ => {
                    bail!("In Limited a deck is sorted by mana value or color; drag the cards to arrange them by hand.")
                }
            };
            let named = text_of(action, "section").is_none_or(|name| !name.eq_ignore_ascii_case("all"));
            let parts = sorting::parts_of(action)?.into_iter().filter(|part| named || *part != Part::Interest);
            parts.map(|part| Ok(DeckStep::Sort { main: is_main(part)?, color })).collect::<Result<_>>()?
        }
        "set_basics" => {
            let main = section(action, "section")?.unwrap_or(true);
            let mut counts = d.working.basics_in(main);
            for (ix, count) in basics_of(action.get("basics").context("No basic lands were named.")?)? {
                counts[ix] = count as usize;
            }
            vec![DeckStep::Basics { main, counts }]
        }
        "suggest_lands" => {
            ensure!(!d.working.main.is_empty(), "The main deck is empty: there is nothing to suggest lands for.");
            vec![DeckStep::Lands]
        }
        "suggest_deck" => {
            let build = event.suggested.as_ref().context("Make every pick first: then a deck can be suggested.")?;
            vec![DeckStep::Deck { main: build.main.clone(), basics: build.basics }]
        }
        _ => bail!(ONLY_YOUR_DECK),
    })
}

/// Takes the cards `line` names ("2 shock", "all Owl", "1 Island") from the
/// main deck (`from`) or the sideboard, beside those taken already.
fn take(d: &Draft, from: bool, line: &str, cards: &mut Vec<Id>, basics: &mut [usize; 5]) -> Result<()> {
    let (copies, asked) = line_of(line)?;
    let place = if from { "main deck" } else { "sideboard" };
    let name = asked.rsplit_once(':').map_or(asked.as_str(), |(_, name)| name.trim());
    let there = if from { d.working.main.clone() } else { super::sideboard(d) };
    let called = |id: &Id, by_name: bool| match by_name {
        true => {
            let card = d.deal.card(*id);
            card.name.eq_ignore_ascii_case(name) || card.full_name().eq_ignore_ascii_case(name)
        }
        false => d.deal.copies[*id].eq_ignore_ascii_case(name),
    };
    let find = |by_name| there.iter().copied().filter(|id| called(id, by_name)).collect::<Vec<Id>>();
    let mut found = find(false);
    if found.is_empty() {
        found = find(true);
        let mut stems: Vec<&str> = found.iter().map(|&id| d.deal.copies[id].as_str()).collect();
        stems.sort_unstable();
        stems.dedup();
        ensure!(stems.len() < 2, "Several cards are called {name}: say which ({}).", stems.join(", "));
    }
    found.retain(|id| !cards.contains(id));
    let basic = BASICS.iter().position(|own| own.eq_ignore_ascii_case(name));
    let lands = basic.map_or(0, |ix| d.working.basics_in(from)[ix] - basics[ix]);
    let held = found.len() + lands;
    ensure!(held > 0, "Your {place} has no {name}.");
    let count = match copies {
        Copies::All => held,
        Copies::Some(count) => usize::try_from(count).map_err(|_| anyhow!("{line}: that isn't a count"))?,
    };
    ensure!(count > 0, "Say how many {name} to move.");
    ensure!(count <= held, "Your {place} has {held} {name}, not {count}.");
    let drafted = count.min(found.len());
    cards.extend(&found[..drafted]);
    if let Some(ix) = basic {
        basics[ix] += count - drafted;
    }
    Ok(())
}
