//! The Agent Instructions (`docs/set-format.md`, "Agent Instructions"):
//! `notes.md` in the set's folder (the name it had as the set's notes,
//! kept so older sets read the same), the decisions that hold for the
//! whole set ("flavor text stays under 15 words", "no new keywords at
//! common"). The user only ever sees them called Agent Instructions,
//! with what they are ([`INTRO`]). Every request
//! carries it in full near the top, before the cards ([`prompt_section`]),
//! where it changes least, for the prompt caches. It is the user's file:
//! the agent proposes additions with `update_notes` ([`add`]), written as
//! other files are, with a review item and Undo; a rule a repeated edit
//! suggests goes in with one click ([`super::rejected::Suggestion`]).
//! Unlike the chats, it is in the set's history and shared on GitHub.

use std::path::Path;

use anyhow::bail;
use serde_json::Value;

use super::super::print::PrintChange;
use super::super::{AgentAction, AgentContext};

/// The file, in the set's folder.
pub const NOTES_FILE: &str = "notes.md";
/// The most of it a request carries.
pub const MAX_CHARS: usize = 8_000;
/// A new file's first line.
pub const HEADING: &str = "# Agent Instructions";
/// A new file's line under it: what the file is, for whoever opens it.
pub const INTRO: &str =
    "Standing instructions for the AI agent, sent with every AI request for this set. Edit them freely.";
/// The start of the action's title, `Update notes.md`.
pub const TITLE: &str = "Update ";

/// The chat's "Save this chat's decisions as Agent Instructions" request.
/// AI prompt: agent-save-decisions
pub const SAVE_DECISIONS: &str = "Save this chat's decisions as Agent Instructions: go through our conversation \
     above and propose, with one update_notes action, a short instruction for each decision or preference I stated \
     or agreed to that should hold for the whole set (style, wording, mechanics, what to avoid). Leave out one-off \
     requests, anything the Agent Instructions already say, and anything I didn't decide. If there is nothing to \
     save, say so and change nothing.";
/// How the chat shows that request.
pub const SAVE_DECISIONS_SHOWN: &str = "Save this chat's decisions as Agent Instructions";

pub fn path(root: &Path) -> std::path::PathBuf {
    root.join(NOTES_FILE)
}

/// Whether `path` is the Agent Instructions file of the set at `root`.
pub fn is_notes(root: &Path, path: &Path) -> bool {
    path == self::path(root)
}

/// The set's Agent Instructions, empty when it has none.
/// None behind a link out of the set nobody allowed on this computer: they
/// go with every request ([`super::super::linked`]).
pub fn read(root: &Path) -> String {
    if root.as_os_str().is_empty() {
        return String::new();
    }
    super::super::linked::read(&path(root)).unwrap_or_default()
}

/// The notes of the set at `root` in full for the request (the AI Prompts
/// page's example).
pub fn prompt_section(root: &Path) -> String {
    prompt_section_of(&read(root))
}

/// The notes `text` in full for the request, under their heading; empty
/// for none. AI prompt: agent-notes
pub fn prompt_section_of(text: &str) -> String {
    let text = text.trim();
    if text.is_empty() {
        return String::new();
    }
    let len = text.chars().count();
    let shown: String = text.chars().take(MAX_CHARS).collect();
    let mut out = format!(
        "# Agent Instructions ({NOTES_FILE}: the user's standing decisions for this set; follow them in every \
         answer, over your own taste and the design guidelines)\n{shown}\n"
    );
    if len > MAX_CHARS {
        out.push_str(&format!("(Cut: only the first {MAX_CHARS} of its {len} characters are here.)\n"));
    }
    out.push('\n');
    out
}

/// `text` with `add` appended as list items (a line already there, any
/// case, isn't added again) and the lines of `remove` taken out; a new
/// file starts with [`HEADING`] and [`INTRO`]. A list after a heading or
/// a paragraph starts after a blank line.
pub fn edited(text: &str, add: &[String], remove: &[String]) -> String {
    let norm = |line: &str| line.trim().trim_start_matches(['-', '*']).trim().to_lowercase();
    let removed: Vec<String> = remove.iter().map(|line| norm(line)).filter(|line| !line.is_empty()).collect();
    let mut lines: Vec<String> = text
        .lines()
        .filter(|line| norm(line).is_empty() || !removed.contains(&norm(line)))
        .map(str::to_string)
        .collect();
    if lines.iter().all(|line| line.trim().is_empty()) {
        lines = vec![HEADING.to_string(), String::new(), INTRO.to_string()];
    }
    while lines.last().is_some_and(|line| line.trim().is_empty()) {
        lines.pop();
    }
    let had: Vec<String> = lines.iter().map(|line| norm(line)).collect();
    let mut added = false;
    for line in add {
        let line = line.trim().trim_start_matches(['-', '*']).trim();
        if line.is_empty() || had.contains(&norm(line)) {
            continue;
        }
        let item = |line: &str| ["- ", "* "].iter().any(|start| line.trim_start().starts_with(start));
        if !added && lines.last().is_some_and(|last| !last.trim().is_empty() && !item(last)) {
            lines.push(String::new());
        }
        added = true;
        lines.push(format!("- {line}"));
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

/// Reads an `update_notes` action (`"add"`: lines to add, `"remove"`:
/// lines to take out, each a string or a list) and adds it to `actions`
/// as the file's new text; a later one builds on an earlier. Nothing is
/// added when it changes nothing.
pub fn add(context: &AgentContext, action: &Value, actions: &mut Vec<AgentAction>) -> anyhow::Result<()> {
    let lines = |key: &str| -> Vec<String> {
        match action.get(key) {
            Some(Value::String(text)) => text.lines().map(str::to_string).collect(),
            Some(Value::Array(items)) => items.iter().filter_map(Value::as_str).map(str::to_string).collect(),
            _ => Vec::new(),
        }
    };
    let (add, remove) = (lines("add"), lines("remove"));
    if add.is_empty() && remove.is_empty() {
        bail!("update_notes needs \"add\" (lines for the Agent Instructions) or \"remove\" (lines to take out)");
    }
    if context.root.as_os_str().is_empty() {
        bail!("update_notes needs a set folder");
    }
    let path = path(&context.root);
    let disk = super::super::linked::read_to_change(&path)?;
    let earlier = actions.iter().position(
        |action| matches!(action, AgentAction::PrintFiles(change) if change.writes.len() == 1 && change.writes[0].0 == path),
    );
    let old = match earlier.map(|ix| &actions[ix]) {
        Some(AgentAction::PrintFiles(change)) => change.writes[0].1.clone().unwrap_or_default(),
        _ => disk.clone(),
    };
    let text = edited(&old, &add, &remove);
    let summary = summary(&disk, &text);
    let action = (text != disk).then(|| {
        AgentAction::PrintFiles(PrintChange {
            title: format!("{TITLE}{NOTES_FILE}"),
            summary,
            writes: vec![(path, Some(text))],
        })
    });
    match (earlier, action) {
        (Some(ix), Some(action)) => actions[ix] = action,
        (Some(ix), None) => drop(actions.remove(ix)),
        (None, Some(action)) => actions.push(action),
        (None, None) => {}
    }
    Ok(())
}

/// The review list's lines: "2 instructions added, 1 removed", then each line.
fn summary(before: &str, after: &str) -> Vec<String> {
    let old: Vec<&str> = before.lines().collect();
    let new: Vec<&str> = after.lines().collect();
    let added: Vec<&str> = new.iter().filter(|line| !line.trim().is_empty() && !old.contains(line)).copied().collect();
    let removed: Vec<&str> =
        old.iter().filter(|line| !line.trim().is_empty() && !new.contains(line)).copied().collect();
    let count = |n: usize, what: &str| format!("{n} instruction{} {what}", if n == 1 { "" } else { "s" });
    let head = match (added.len(), removed.len()) {
        (a, 0) => count(a, "added"),
        (0, r) => count(r, "removed"),
        (a, r) => format!("{}, {r} removed", count(a, "added")),
    };
    let mut out = vec![head];
    out.extend(added.iter().map(|line| format!("+ {}", line.trim())));
    out.extend(removed.iter().map(|line| format!("− {}", line.trim())));
    out
}

/// The stub's answer to [`SAVE_DECISIONS`]: each message of the user's in
/// `history` that states a decision ("always", "never", "from now on",
/// "don't") as an instruction; nothing when there are none.
pub fn stub_answer(context: &AgentContext, history: &[(super::super::Role, String)]) -> super::super::AgentReply {
    use super::super::{AgentReply, Role};
    let decisions: Vec<String> = history
        .iter()
        .filter(|(role, _)| *role == Role::User)
        .map(|(_, text)| text.trim())
        .filter(|text| {
            let lower = text.to_lowercase();
            ["always", "never", "from now on", "don't", "no more"].iter().any(|word| lower.contains(word))
                && !text.starts_with(SAVE_DECISIONS_SHOWN)
        })
        .map(|text| text.strip_prefix("From now on, ").map(capitalized).unwrap_or_else(|| text.to_string()))
        .collect();
    if decisions.is_empty() {
        return AgentReply::text(
            "I found no decisions for the whole set in this chat, so the Agent Instructions stay as they are.",
        );
    }
    let saved = match decisions.len() {
        1 => "a decision".to_string(),
        n => format!("{n} decisions"),
    };
    let mut reply = AgentReply::text(format!("I saved {saved} to the Agent Instructions."));
    let action = serde_json::json!({"type": "update_notes", "add": decisions});
    if let Err(err) = add(context, &action, &mut reply.actions) {
        reply.errors.push(format!("{err:#}"));
    }
    reply
}

fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default()
}
