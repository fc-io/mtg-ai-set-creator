//! For the stub, in a set: plain phrasings for what a model does with the
//! lookup tools and the actions of the [`super::guide`]'s topics, in English
//! and Swedish. A question is answered with what the tool gives, a change
//! with the action a model would give, read as a model's are.

use serde_json::{Value, json};

use super::tools::calls::{Scope, call_in};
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
    let answer = call_in(&Scope::Set(context.root.clone()), tool, &args);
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
