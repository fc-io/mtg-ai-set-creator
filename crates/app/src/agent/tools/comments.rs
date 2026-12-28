//! `read_comments`: the whole review thread of a card or a deck
//! (`card::reviews`), where a request carries only the last comments of
//! those flagged; or which have one.

use std::fmt::Write as _;
use std::path::Path;

use card::play::Library;
use card::reviews::Comment;
use serde_json::{Value, json};

use super::For;
use super::calls::str_arg;
use super::server::MakeTool;
use crate::agent::play::PlayContext;

/// The most threads a list has.
const LISTED: usize = 60;

/// `comment` on a line of its own: who, when and what, and whether it
/// resolved or reopened the review.
fn line(comment: &Comment, reader: For) -> String {
    let what = match (comment.resolves, comment.reopens) {
        (true, _) => " (resolved the review)",
        (_, true) => " (reopened the review)",
        _ => "",
    };
    if reader == For::Person {
        let author = comment.author();
        let text = comment.text.trim();
        let said = if text.is_empty() { String::new() } else { format!(": {text}") };
        return format!("- **{author}**, {}{what}{said}", super::history::day(comment.time));
    }
    let time = card::reviews::iso_time(comment.time);
    format!("- {} at {time}{what}: {}", comment.author(), comment.text.trim())
}

/// The thread of `title`, whole.
pub(super) fn thread(title: &str, flagged: bool, comments: &[Comment], reader: For) -> String {
    let state = if flagged { "flagged for review" } else { "not flagged" };
    if comments.is_empty() {
        return format!("{title} ({state}) has no comments.");
    }
    let mut out = match reader {
        For::Model => format!("# The review of {title} ({state}), oldest first\n"),
        For::Person => format!("**The review of {title}** ({state})\n\n"),
    };
    for comment in comments {
        let _ = writeln!(out, "{}", line(comment, reader));
    }
    out
}

/// A line on each thread of `all` (title, flagged, comments), flagged ones first.
pub(super) fn list(mut all: Vec<(String, bool, Vec<Comment>)>, reader: For) -> String {
    all.retain(|(_, flagged, comments)| *flagged || !comments.is_empty());
    if all.is_empty() {
        return "Nothing is flagged for review or has comments.".into();
    }
    all.sort_by_key(|(_, flagged, comments)| {
        (!flagged, std::cmp::Reverse(comments.last().map_or(0, |last| last.time)))
    });
    let mut out = String::new();
    for (title, flagged, comments) in all.iter().take(LISTED) {
        let state = match (*flagged, reader) {
            (true, For::Model) => "FLAGGED",
            (true, For::Person) => "flagged for review",
            _ => "not flagged",
        };
        let last = comments.last().map(|last| format!(". Last: {}", line(last, reader).trim_start_matches("- ")));
        let count = crate::ui::count(comments.len(), "comment", "comments");
        let _ = writeln!(out, "- {title}: {state}, {count}{}", last.unwrap_or_default());
    }
    if all.len() > LISTED {
        let _ = writeln!(out, "- … and {} more", all.len() - LISTED);
    }
    out
}

/// Of the Play library's decks.
pub(super) fn decks(root: &Path, folder: Option<&str>, args: &Value, reader: For) -> anyhow::Result<String> {
    let library = Library::at(root);
    let play = PlayContext::of_library(&library, folder)?;
    let Some(name) = str_arg(args, "of").or_else(|| str_arg(args, "deck")) else {
        let all =
            play.decks.iter().map(|deck| (play.key_name(&deck.key), deck.flagged, library.deck_thread(&deck.key)));
        return Ok(list(all.collect(), reader));
    };
    let key = crate::agent::play::reading::key_of(&play, name)?;
    let flagged = library.deck(&key)?.is_flagged();
    Ok(thread(&play.key_name(&key), flagged, &library.deck_thread(&key), reader))
}

pub(super) fn tool(tool: &MakeTool) -> Value {
    tool(
        "read_comments",
        "Read review comments",
        "A card's or deck's whole review thread. Without a name: which are flagged or have comments.",
        json!({"of": {"type": "string", "description": "The card's file or name, or the deck."}}),
        &[],
    )
}
