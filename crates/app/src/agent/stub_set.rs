//! For the stub, in a set: plain phrasings for what a model does with the
//! lookup tools and the actions of the [`super::guide`]'s topics, in English
//! and Swedish. A question is answered with what the tool gives, a change
//! with the action a model would give, read as a model's are.

use serde_json::{Value, json};

use super::tools::For;
use super::tools::calls::{Scope, told};
use super::{AgentContext, AgentReply, actions};

/// What comes after one of `starts` in `text`, any case.
fn after<'t>(text: &'t str, starts: &[&str]) -> Option<&'t str> {
    starts.iter().find_map(|start| {
        let head = text.get(..start.len())?;
        (head.to_lowercase() == **start).then(|| text[start.len()..].trim())
    })
}

/// The file of the open card, as actions name it.
fn open_card(context: &AgentContext) -> Option<String> {
    let (path, _) = context.active.as_ref()?;
    Some(super::prompt::file_name(path))
}

/// The answer a tool gives.
fn look_up(context: &AgentContext, tool: &str, args: Value) -> AgentReply {
    let answer = told(&Scope::Set(context.root.clone()), tool, &args, For::Person);
    AgentReply::text(answer.unwrap_or_else(|err| format!("{err:#}")))
}

/// `list` as a model's actions, after `said`.
fn act(context: &AgentContext, said: &str, list: Vec<Value>) -> AgentReply {
    actions::parse_reply(context, &format!("{said}\n```actions\n{}\n```", json!({ "actions": list })))
}

/// The answer to `message`, when it is one of these.
pub fn answer(context: &AgentContext, message: &str) -> Option<AgentReply> {
    let text = message.trim();
    comments(context, text)
        .or_else(|| lints(context, text))
        .or_else(|| compare(context, text))
        .or_else(|| settings(context, text))
        .or_else(|| archive(context, text))
        .or_else(|| history(context, text))
}

/// "What changed here", "what changed in the set", "restore the previous
/// version", "restore version 3f2a1b9c0d", "ta tillbaka förra versionen".
fn history(context: &AgentContext, text: &str) -> Option<AgentReply> {
    let bare = text.trim_end_matches(['.', '?', '!', ' ']).to_lowercase();
    if HERE.contains(&bare.as_str()) {
        return Some(look_up(context, "read_history", json!({"of": open_card(context)?})));
    }
    if ["what changed in the set", "vad har ändrats i setet"].contains(&bare.as_str()) {
        return Some(look_up(context, "read_history", json!({})));
    }
    let action = json!({"type": "restore_version", "filename": open_card(context)?, "version": version(&bare)?});
    let mut reply = act(context, "Done.", vec![action]);
    if reply.actions.is_empty()
        && let Some(said) = reply.text.strip_prefix("Done.\n\n")
    {
        reply.text = said.to_owned();
    }
    Some(reply)
}

/// What the open card's or deck's history is asked for by.
pub(super) const HERE: &[&str] = &["what changed here", "who changed this", "show the history", "vad har ändrats här"];

/// The version `text` (lower case) asks to be restored.
pub(super) fn version(text: &str) -> Option<String> {
    if ["restore the previous version", "take back the last change", "ta tillbaka förra versionen"].contains(&text) {
        return Some("previous".into());
    }
    after(text, &["restore version ", "återställ version "]).map(str::to_owned)
}

/// "Archive Shock and Bear", "delete the open card", "arkivera Shock", and yes
/// or no to the app's question.
fn archive(context: &AgentContext, text: &str) -> Option<AgentReply> {
    if context.question.is_some()
        && let Some(yes) = super::archiving::yes_or_no(text)
    {
        return Some(match yes {
            true => act(context, "Archived.", vec![json!({"type": "archive_files", "confirmed": true})]),
            false => AgentReply::text("Nothing is archived."),
        });
    }
    if context.question.is_none() && super::archiving::yes_or_no(text).is_some() {
        return Some(AgentReply::text(super::play::stub::NOTHING_ASKED));
    }
    let bare = text.trim_end_matches(['.', '?', '!', ' ']);
    let names = after(bare, &["archive ", "delete ", "arkivera ", "ta bort "])?;
    let open = ["it", "this card", "the open card", "det", "kortet"].contains(&names.to_lowercase().as_str());
    let files: Vec<String> = match open {
        true => vec![open_card(context)?],
        false => names
            .split(',')
            .flat_map(|name| name.split(" and "))
            .flat_map(|name| name.split(" och "))
            .map(|name| name.trim().to_owned())
            .collect(),
    };
    let mut reply = act(context, "Archived.", vec![json!({"type": "archive_files", "files": files})]);
    if reply.actions.is_empty()
        && let Some(rest) = reply.text.strip_prefix("Archived.")
    {
        reply.text = rest.trim().to_owned();
    }
    Some(reply)
}

/// "Aim for 101 commons", "base the goals on Bloomburrow", "set the
/// description to …", "add the archetype UR Spells", "sikta på 101 commons".
fn settings(context: &AgentContext, text: &str) -> Option<AgentReply> {
    let bare = text.trim_end_matches(['.', '?', '!', ' ']);
    let action = if let Some(rest) = after(bare, &["aim for ", "sikta på "]) {
        let (n, what) = rest.split_once(' ')?;
        let n: u32 = n.parse().ok()?;
        let one = what.to_lowercase();
        let one = one.trim_end_matches('s');
        let goal = match one {
            "card" | "kort" => json!({"size": n}),
            one if card::targets::RARITY_KEYS.contains(&one) => json!({"rarities": {one: n}}),
            one if card::stats::CardType::from_key(one).is_some() => json!({"types": {one: n}}),
            _ => return None,
        };
        with_type(goal, "set_goals")
    } else if let Some(name) = after(bare, &["base the goals on ", "basera målen på "]) {
        json!({"type": "set_goals", "preset": name})
    } else if let Some(text) = after(bare, &["set the description to ", "sätt beskrivningen till "]) {
        json!({"type": "update_set", "description": text})
    } else if let Some(name) = after(bare, &["name the set ", "rename the set to ", "döp setet till "]) {
        json!({"type": "update_set", "name": name})
    } else {
        let rest = after(bare, &["add the archetype ", "lägg till arketypen "])?;
        let (pair, name) = rest.split_once(' ').unwrap_or((rest, ""));
        json!({"type": "update_set", "archetypes": [{"pair": pair, "name": name}]})
    };
    Some(act(context, "Done.", vec![action]))
}

fn with_type(mut action: Value, kind: &str) -> Value {
    action["type"] = kind.into();
    action
}

/// "Compare the set with Zendikar and Bloomburrow", "jämför med Zendikar".
fn compare(context: &AgentContext, text: &str) -> Option<AgentReply> {
    let bare = text.trim_end_matches(['.', '?', '!', ' ']);
    let starts =
        ["compare the set with ", "compare our set with ", "compare with ", "jämför setet med ", "jämför med "];
    let names = after(bare, &starts)?;
    let names: Vec<&str> = names
        .split(',')
        .flat_map(|name| name.split(" and "))
        .flat_map(|name| name.split(" och "))
        .map(str::trim)
        .collect();
    Some(look_up(context, "compare_sets", json!({"with": names})))
}

/// "List the lints", "list etb-wording", "fix the lints", "fix etb-wording",
/// "fix the lints on this card", "rätta alla lintfel".
fn lints(context: &AgentContext, text: &str) -> Option<AgentReply> {
    let bare = text.trim_end_matches(['.', '?', '!', ' ']).to_lowercase();
    if ["list the lints", "list all lints", "what are the lint errors", "visa alla lintfel"].contains(&bare.as_str()) {
        return Some(look_up(context, "list_lints", json!({})));
    }
    let is_kind = |word: &str| word.contains('-') && word.chars().all(|c| c.is_ascii_lowercase() || c == '-');
    if let Some(kind) = after(&bare, &["list "]).filter(|kind| is_kind(kind)) {
        return Some(look_up(context, "list_lints", json!({"kinds": [kind]})));
    }
    let rest = after(&bare, &["fix ", "rätta "])?;
    let (what, cards) = match [" on this card", " on it", " på kortet"].iter().find_map(|end| rest.strip_suffix(end)) {
        Some(what) => (what, vec![open_card(context)?]),
        None => (rest, Vec::new()),
    };
    let every = ["the lints", "all lints", "every lint", "alla lintfel", "lintfelen"].contains(&what);
    let kinds = if every { Vec::new() } else { vec![Some(what).filter(|what| is_kind(what))?] };
    let mut reply = act(context, "Done.", vec![json!({"type": "fix_lints", "lints": kinds, "cards": cards})]);
    // Nothing was: the app says why.
    if reply.actions.is_empty()
        && let Some(said) = reply.text.strip_prefix("Done.\n\n")
    {
        reply.text = said.to_owned();
    }
    Some(reply)
}

/// "Show the comments", "which cards have comments", "reply: Agreed", "svara
/// i granskningen: Bra".
fn comments(context: &AgentContext, text: &str) -> Option<AgentReply> {
    let bare = text.trim_end_matches(['.', '?', '!', ' ']).to_lowercase();
    if ["show the comments", "read the comments", "visa kommentarerna"].contains(&bare.as_str()) {
        return Some(look_up(context, "read_comments", json!({"of": open_card(context)?})));
    }
    if ["which cards have comments", "vilka kort har kommentarer"].contains(&bare.as_str()) {
        return Some(look_up(context, "read_comments", json!({})));
    }
    let reply = after(text, REPLY)?;
    let action = json!({"type": "reply_to_review", "filename": open_card(context)?, "text": reply});
    Some(act(context, "Posted your reply in the card's review.", vec![action]))
}

/// How a reply to a review starts, in a set and in Constructed.
pub(super) const REPLY: &[&str] =
    &["reply to the review:", "reply to the comments:", "reply:", "svara i granskningen:", "svara på kommentarerna:"];

#[cfg(test)]
#[path = "stub_set_tests.rs"]
mod tests;
