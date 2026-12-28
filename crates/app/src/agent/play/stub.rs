//! The stub agent in Constructed: a few phrasings answered with the actions
//! a model would give, read as a model's are, so the list, Undo and the
//! repair round can be tried (and tested) without an AI.

use serde_json::{Value, json};

use super::PlayContext;
use crate::agent::{AgentAction, AgentContext, AgentReply, actions, check};

const HELP: &str = "I'm a stub agent (no LLM yet). In Constructed, try:\n\
• create a deck named Burn with 4 Shock, 20 Mountain\n\
• add 2 Shock to the sideboard / remove 1 Shock / set Shock to 3\n\
• move 2 Shock to the sideboard / move all Shock to interest\n\
• set mountain to 12 (basic lands)\n\
• rename it to Fire / duplicate it as Fire copy / archive it / notes: Curve out.\n\
• sort by mana value / sort the sideboard by color / sortera efter mana\n\
• put Shock in column 3 / lands on the second row / creatures left, spells right / lägg Shock i kolumn 3\n\
• move it to Modern / copy it to the folder Aggro / flytta mappen Aggro till Modern\n\
• make a folder Aggro / rename the folder Aggro to Fast / ta bort mappen Fast / rename the collection to Mine\n\
• suggest lands / suggest lands to 40 cards / föreslå länder\n\
• restore Burn / restore Burn from Modern / återställ Burn\n\
• flag it: Too slow? / clear the flag\n\
• show Burn / compare Burn with Elves / which decks need work? / jämför Burn med Elves\n\
• odds of two lands by turn two on the play / draw 3 hands / chansen för två länder på tur två\n\
• make a deck named Burn of this list: (and the list, a line a card) / gör en lek av den här listan:\n\
• what could replace Shock / swap Shock for Bolt / … in all my decks (then yes or no) / byt Shock mot Bolt\n\
• what changed here / what changed in the collection / restore the previous version\n\
• show the comments / which decks have comments / reply: Two more lands then (in the open deck's review)\n\
• several at once, separated by ;";

/// The answer to a yes or a no when the app has asked nothing.
pub const NOTHING_ASKED: &str = "Nothing is waiting for an answer.";

/// The stub's answer to `message`.
pub fn reply(context: &AgentContext, play: &PlayContext, message: &str) -> AgentReply {
    let message = message.trim();
    if message.eq_ignore_ascii_case("help") {
        return AgentReply::text(HELP);
    }
    let asked = play.swap.is_some() || play.question.is_some();
    if !asked && crate::agent::archiving::yes_or_no(message).is_some() {
        return AgentReply::text(NOTHING_ASKED);
    }
    // A question the lookup tools answer.
    if play.swap.is_some() && crate::agent::archiving::yes_or_no(message) == Some(false) {
        return AgentReply::text("Nothing is changed.");
    }
    if let Some(answer) = super::asking::answer(play, message) {
        return AgentReply::text(answer.unwrap_or_else(|err| format!("{err:#}")));
    }
    let listed = super::desk::pasted::request(message);
    let actions: Vec<Value> = match message.starts_with(check::REPAIR_REQUEST) {
        true => repair(play, message),
        false if listed.is_some() => listed.into_iter().collect(),
        false => message
            .split(';')
            .map(str::trim)
            .filter_map(|part| {
                super::deleted::answered(play, part)
                    .or_else(|| super::desk::swap::request(play, part))
                    .or_else(|| super::placing::request(play, part))
                    .or_else(|| super::moving::request(play, part))
                    .or_else(|| super::moving::folders(play, part))
                    .or_else(|| lands(play, part))
                    .or_else(|| history(part))
                    .or_else(|| super::deleted::request(part))
                    .or_else(|| action(part))
            })
            .collect(),
    };
    if actions.is_empty() {
        // What it was told of, so that can be tried too.
        let open = play.open.as_ref().map(|open| play.key_name(&open.key));
        let collection = play.open_collection().map(|collection| collection.name.clone());
        return AgentReply::text(format!(
            "I can see: collection {}; deck {}; {} cards",
            collection.unwrap_or_else(|| "none".into()),
            open.unwrap_or_else(|| "none".into()),
            play.card_count()
        ));
    }
    let block = json!({ "actions": actions });
    let mut reply = actions::parse_reply(context, &format!("Done.\n```actions\n{block}\n```"));
    // Nothing was: the deck is as asked already, which it says.
    if reply.actions.is_empty()
        && reply.errors.is_empty()
        && let Some(said) = reply.text.strip_prefix("Done.\n\n")
    {
        reply.text = said.to_owned();
    }
    // Nothing is done that the player is still to be asked about.
    let asks =
        |action: &AgentAction| matches!(action, AgentAction::Play(edit) if super::moving::asks(play, &edit.change));
    if reply.actions.iter().any(asks)
        && let Some(rest) = reply.text.strip_prefix("Done.")
    {
        reply.text = format!("The move waits for your answer to the app's question.{rest}");
    }
    reply
}

/// What comes after `start` in `text`, any case.
fn after<'t>(text: &'t str, start: &str) -> Option<&'t str> {
    let head = text.get(..start.len())?;
    head.eq_ignore_ascii_case(start).then(|| text[start.len()..].trim())
}

/// `text` split at the last " to " (and "the"): what, and the section.
fn to_section(text: &str) -> (&str, Option<&str>) {
    let Some((what, section)) = text.rsplit_once(" to ") else { return (text, None) };
    let section = section.trim().trim_start_matches("the ").trim();
    match section.to_lowercase().as_str() {
        "sideboard" | "main" | "main deck" | "interest" | "cards of interest" => (what.trim(), Some(section)),
        _ => (text, None),
    }
}

fn cards(text: &str) -> Vec<&str> {
    text.split(',').map(str::trim).filter(|card| !card.is_empty()).collect()
}

/// "Suggest lands", "suggest lands for Burn to 40 cards", "föreslå länder".
fn lands(play: &PlayContext, text: &str) -> Option<Value> {
    let text = text.trim_end_matches(['.', '?', '!', ' ']);
    let rest = ["suggest lands", "suggest basic lands", "suggest land", "föreslå länder", "föreslå basländer"]
        .iter()
        .find_map(|start| after(text, start))?;
    let small =
        ["for", "to", "in", "up", "the", "deck", "it", "cards", "till", "upp", "i", "leken", "kort", "den", "a"];
    let words = rest.split_whitespace().filter(|word| !small.contains(&word.to_lowercase().as_str()));
    let (numbers, names): (Vec<&str>, Vec<&str>) = words.partition(|word| word.parse::<usize>().is_ok());
    let deck = Some(names.join(" ")).filter(|name| !name.is_empty());
    if deck.as_ref().is_some_and(|name| !play.has_deck(name)) || numbers.len() > 1 {
        return None;
    }
    let total = numbers.first().and_then(|n| n.parse::<usize>().ok());
    Some(json!({"type": "suggest_lands", "deck": deck, "total": total}))
}

/// "Restore the previous version", which isn't a deleted deck.
fn history(text: &str) -> Option<Value> {
    let version = crate::agent::stub_set::version(&text.trim_end_matches(['.', '!', ' ']).to_lowercase())?;
    Some(json!({"type": "restore_version", "version": version}))
}

fn action(text: &str) -> Option<Value> {
    if let Some(rest) = after(text, "create a deck named ") {
        let (name, main) = rest.split_once(" with ").unwrap_or((rest, ""));
        return Some(json!({"type": "create_deck", "name": name.trim(), "main": cards(main)}));
    }
    if let Some(rest) = after(text, "add ") {
        let (what, section) = to_section(rest);
        return Some(json!({"type": "add_cards", "section": section, "cards": cards(what)}));
    }
    if let Some(rest) = after(text, "remove ") {
        return Some(json!({"type": "remove_cards", "cards": cards(rest)}));
    }
    if let Some(rest) = after(text, "move ") {
        let (what, section) = to_section(rest);
        return Some(json!({"type": "move_cards", "from": "main", "to": section?, "cards": cards(what)}));
    }
    if let Some(rest) = after(text, "set ") {
        let (card, count) = rest.rsplit_once(" to ")?;
        let count: u32 = count.trim().parse().ok()?;
        return Some(json!({"type": "set_cards", "cards": [format!("{count} {}", card.trim())]}));
    }
    if let Some(name) = after(text, "rename it to ") {
        return Some(json!({"type": "rename_deck", "name": name}));
    }
    if let Some(name) = after(text, "duplicate it as ") {
        return Some(json!({"type": "duplicate_deck", "name": name}));
    }
    if let Some(note) = after(text, "flag it") {
        let note = note.trim_start_matches(':').trim();
        return Some(json!({"type": "set_deck_flag", "flag": if note.is_empty() { json!(true) } else { json!(note) }}));
    }
    if after(text, "clear the flag").is_some() {
        return Some(json!({"type": "set_deck_flag", "flag": ""}));
    }
    if after(text, "archive it").is_some() {
        return Some(json!({"type": "archive_deck"}));
    }
    if let Some(reply) = crate::agent::stub_set::REPLY.iter().find_map(|start| after(text, start)) {
        return Some(json!({"type": "reply_to_review", "text": reply}));
    }
    if let Some(notes) = after(text, "notes:") {
        return Some(json!({"type": "set_deck_notes", "notes": notes}));
    }
    super::sorting::request(text)
}

/// Basic lands for each deck the repair round says is too small.
fn repair(play: &PlayContext, message: &str) -> Vec<Value> {
    let mut deck = None;
    let mut out = Vec::new();
    for line in message.lines() {
        if let Some(key) = line.strip_suffix(':').and_then(card::play::key_of_rel) {
            deck = Some(key);
        }
        let short =
            line.contains("(deck-size)").then(|| line.split_whitespace().find_map(|word| word.parse::<u32>().ok()));
        if let (Some(have), Some(key)) = (short.flatten(), &deck) {
            let library = card::play::Library::at(&play.root);
            let basics = library.deck(key).map(|deck| deck.basics.counts()).unwrap_or_default();
            let land = (0..5).max_by_key(|&ix| (basics[ix], std::cmp::Reverse(ix))).unwrap_or(0);
            let line = format!("{} {}", 60u32.saturating_sub(have), card::decks::basic_name(land));
            out.push(json!({"type": "add_cards", "deck": key, "section": "main", "cards": [line]}));
        }
    }
    out
}
