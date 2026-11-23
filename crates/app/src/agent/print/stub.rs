//! The stub agent's print phrasings, to try the print actions offline:
//! "create print runs for 24 draft boosters", "make a sealed event for 8
//! players", "add a 4x proxies run", "regenerate draft-night", "check
//! draft-night". The answer is an actions block read by
//! [`crate::agent::actions::parse_reply`], as an LLM's is.

use card::print_run::Folder;
use serde_json::{Value, json};

use super::Desk;
use crate::agent::{AgentContext, AgentReply};

/// The stub's answer to a print request, if `message` is one.
pub fn answer(context: &AgentContext, message: &str) -> Option<AgentReply> {
    let lower = message.trim().to_lowercase();
    let has = |word: &str| lower.contains(word);
    let (text, actions) =
        if let Some(rest) = ["regenerate ", "generate ", "collate "].iter().find_map(|v| lower.strip_prefix(v)) {
            let file = find_file(context, rest)?;
            (
                format!("Generating {file}."),
                vec![json!({"type": "generate", "file": file}), json!({"type": "check", "file": file})],
            )
        } else if let Some(rest) = lower.strip_prefix("check ") {
            let file = find_file(context, rest)?;
            (format!("Checking {file}."), vec![json!({"type": "check", "file": file})])
        } else if has("prox") && (has("run") || has("print")) {
            let n = first_number(&lower).unwrap_or(4).clamp(1, 20);
            let name = format!("Proxies {n}x");
            let action = json!({"type": "create_print_run", "name": name, "template": "all-cards-nx", "copies": n});
            (format!("A print run of {n} of every card: {name}."), vec![action])
        } else if has("booster") || has("sealed") || has("draft") && (has("print run") || has("event")) {
            boosters(context, &lower)
        } else {
            return None;
        };
    let block = serde_json::to_string_pretty(&json!({ "actions": actions })).unwrap_or_default();
    Some(crate::agent::actions::parse_reply(context, &format!("{text}\n\n```actions\n{block}\n```")))
}

/// Boosters with their runs sized and collated: a booster file of the
/// type asked for, Size runs for its count, Generate, Check.
fn boosters(context: &AgentContext, lower: &str) -> (String, Vec<Value>) {
    let has = |word: &str| lower.contains(word);
    let kind = if has("play") {
        "play"
    } else if has("classic") {
        "classic"
    } else {
        "draft"
    };
    let n = first_number(lower);
    let players = has("player").then(|| n.unwrap_or(8)).map(|p| p.clamp(1, 32));
    let (name, mut create, count) = if has("sealed") {
        let players = players.unwrap_or(8);
        let name = format!("Sealed for {players}");
        let create = json!({"type": "create_boosters", "name": name, "booster_type": kind, "sealed": {"players": players, "boosters": 6}});
        (name, create, players * 6)
    } else {
        let count = match players {
            Some(players) => players * 3,
            None => n.unwrap_or(24).clamp(1, 999),
        };
        let name = match players {
            Some(players) => format!("Draft for {players}"),
            None => format!("{count} {} boosters", capitalised(kind)),
        };
        (name.clone(), json!({"type": "create_boosters", "name": name, "booster_type": kind, "count": count}), count)
    };
    let file = Desk::new(&context.root).free_stem(Folder::Boosters, &name);
    create["file"] = json!(file);
    let actions = vec![
        create,
        json!({"type": "size_runs", "file": file, "n": count}),
        json!({"type": "generate", "file": file}),
        json!({"type": "check", "file": file}),
    ];
    (format!("{count} {} boosters ({name}), with print runs sized to fill them exactly.", capitalised(kind)), actions)
}

fn capitalised(word: &str) -> String {
    let mut chars = word.chars();
    chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

fn first_number(text: &str) -> Option<u32> {
    text.split(|c: char| !c.is_ascii_digit()).find(|part| !part.is_empty())?.parse().ok()
}

/// The print file `text` names: a stem or a name, booster files first.
fn find_file(context: &AgentContext, text: &str) -> Option<String> {
    let wanted = card::print_run::slug(text.trim().trim_end_matches(".toml").rsplit('/').next().unwrap_or(text));
    let desk = Desk::new(&context.root);
    [Folder::Boosters, Folder::Runs].into_iter().find_map(|folder| {
        let stems = desk.stems(folder);
        let stem =
            stems.iter().find(|stem| **stem == wanted).or_else(|| stems.iter().find(|stem| stem.contains(&wanted)))?;
        Some(format!("{}/{stem}", folder.name()))
    })
}
