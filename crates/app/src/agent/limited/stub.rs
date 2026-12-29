//! For the stub: a few plain requests about the open event, answered with
//! what a request tells and with the actions a model would give, so that the
//! app's checks, list and Undo are the real ones.

use serde_json::{Value, json};

use super::LimitedContext;
use crate::agent::play::asking::count;
use crate::agent::play::sorting;
use crate::agent::{AgentContext, AgentReply, actions};

/// What the stub answers to `message`.
pub fn reply(context: &AgentContext, limited: &LimitedContext, message: &str) -> AgentReply {
    let text = message.trim().trim_end_matches(['.', '?', '!', ' ']);
    let lower = text.to_lowercase();
    let asks = |starts: &[&str]| starts.iter().any(|start| lower.starts_with(start));
    if asks(&["what should i", "which card", "what would you take", "vilket kort"]) {
        return AgentReply::text(advice(limited));
    }
    // Several parts, one action each: "suggest lands then sort by color".
    let actions: Vec<Value> = text.split(" then ").map(|part| part.trim_end_matches(',')).filter_map(action).collect();
    if actions.is_empty() {
        let event = limited.event.as_ref();
        return AgentReply::text(format!(
            "I can see: set {}; event {}; {} cards in your pool; {} cards ranked",
            if limited.set.is_empty() { "none" } else { &limited.set },
            event.map_or("none", |event| &event.title),
            event.map_or(0, |event| event.draft.pool(0).len()),
            limited.history.ranked()
        ));
    }
    let block = json!({ "actions": actions });
    let reply = actions::parse_reply(context, &format!("Done.\n```actions\n{block}\n```"));
    crate::agent::plain_words::honest(reply, "Done.")
}

/// The best card of the pack by the guide, else the pick order, else its
/// place in the pack.
fn advice(limited: &LimitedContext) -> String {
    let Some((event, pack)) = limited.event.as_ref().and_then(|event| Some((event, event.pack.as_ref()?))) else {
        return "There is no pack in front of you to advise on.".into();
    };
    let d = &event.draft;
    let rank = |id: usize| {
        let stem = &d.deal.copies[id];
        let guide = event.guide.as_ref().and_then(|guide| guide.get(stem)).copied();
        guide.or_else(|| limited.history.rank_of(stem, d.deal.card(id), &d.deal.keywords))
    };
    let mut by: Vec<usize> = pack.clone();
    by.sort_by_key(|&id| rank(id).unwrap_or(usize::MAX));
    let Some(&best) = by.first() else { return "The pack is empty.".into() };
    let card = d.deal.card(best);
    let mut out = format!("I would take **{}**", card.full_name());
    if let Some(rank) = rank(best) {
        out.push_str(&format!(", number {rank} in the pick order and the highest in this pack"));
    }
    out.push_str(&format!(
        ". It costs {} and you have {} so far.",
        card.mana_cost.as_deref().filter(|cost| !cost.is_empty()).unwrap_or("nothing"),
        crate::ui::count(d.pool(0).len(), "card", "cards")
    ));
    if let Some(&next) = by.get(1) {
        out.push_str(&format!(" **{}** is the runner-up.", d.deal.card(next).full_name()));
    }
    out.push_str(" The pick is yours: click the card and press Enter.");
    out
}

fn action(text: &str) -> Option<Value> {
    let lower = text.trim().to_lowercase();
    let lower = lower.trim_start_matches("please ");
    if let Some(card) = lower.strip_prefix("pick ") {
        return Some(json!({"type": "pick_card", "card": card}));
    }
    if lower.contains("suggest lands") {
        return Some(json!({"type": "suggest_lands"}));
    }
    if lower.contains("suggest a deck") || lower.contains("build my deck") {
        return Some(json!({"type": "suggest_deck"}));
    }
    if let Some(rest) = lower.strip_prefix("move ") {
        let (cards, to) = rest.rsplit_once(" to ")?;
        let to = to.trim_start_matches("the ").trim_end_matches(" deck");
        let cards: Vec<&str> = cards.split(" and ").collect();
        return Some(json!({"type": "move_cards", "to": to, "cards": cards}));
    }
    if let Some(rest) = lower.strip_prefix("use ") {
        let basics = rest.split(" and ").filter_map(|part| {
            let (n, land) = part.trim().split_once(' ')?;
            Some((land.trim_end_matches('s').to_owned(), json!(count(n)?)))
        });
        // "plains" lost its s.
        let basics = basics.map(|(land, n)| (if land == "plain" { "plains".into() } else { land }, n));
        return Some(json!({"type": "set_basics", "basics": basics.collect::<serde_json::Map<_, _>>()}));
    }
    if lower.starts_with("sort ") {
        let sort = sorting::sort_of(lower)?;
        let sort = if sort == card::decks::Sort::Color { "color" } else { "mana value" };
        let section = if lower.contains("sideboard") { "sideboard" } else { "main" };
        return Some(json!({"type": "sort_deck", "section": section, "sort": sort}));
    }
    // What it refuses: "reveal the table", "start a new draft".
    let (first, _) = lower.split_once(' ')?;
    ["reveal", "start", "close", "change", "swap"].contains(&first).then(|| json!({"type": format!("{first}_event")}))
}
