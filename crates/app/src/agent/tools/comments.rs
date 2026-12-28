//! `read_comments`: the whole review thread of a card or a deck
//! (`card::reviews`), where a request carries only the last comments of
//! those flagged; or which have one.

use std::fmt::Write as _;
use std::path::Path;

use card::play::Library;
use card::reviews::Comment;
use serde_json::{Value, json};

use super::calls::str_arg;
use super::server::MakeTool;
use crate::agent::play::PlayContext;

/// The most threads a list has.
const LISTED: usize = 60;

/// `comment` on a line of its own: who, when and what, and whether it
/// resolved or reopened the review.
fn line(comment: &Comment) -> String {
    let what = match (comment.resolves, comment.reopens) {
        (true, _) => " (resolved the review)",
        (_, true) => " (reopened the review)",
        _ => "",
    };
    let time = card::reviews::iso_time(comment.time);
    format!("- {} at {time}{what}: {}", comment.author(), comment.text.trim())
}

/// The thread of `title`, whole.
pub(super) fn thread(title: &str, flagged: bool, comments: &[Comment]) -> String {
    let state = if flagged { "flagged for review" } else { "not flagged" };
    if comments.is_empty() {
        return format!("{title} ({state}) has no comments.");
    }
    let mut out = format!("# The review of {title} ({state}), oldest first\n");
    for comment in comments {
        let _ = writeln!(out, "{}", line(comment));
    }
    out
}

/// A line on each thread of `all` (title, flagged, comments), flagged ones first.
pub(super) fn list(mut all: Vec<(String, bool, Vec<Comment>)>) -> String {
    all.retain(|(_, flagged, comments)| *flagged || !comments.is_empty());
    if all.is_empty() {
        return "Nothing is flagged for review or has comments.".into();
    }
    all.sort_by_key(|(_, flagged, comments)| {
        (!flagged, std::cmp::Reverse(comments.last().map_or(0, |last| last.time)))
    });
    let mut out = String::new();
    for (title, flagged, comments) in all.iter().take(LISTED) {
        let state = if *flagged { "FLAGGED" } else { "not flagged" };
        let last = comments.last().map(|last| format!(". Last: {}", line(last).trim_start_matches("- ")));
        let count = crate::ui::count(comments.len(), "comment", "comments");
        let _ = writeln!(out, "- {title}: {state}, {count}{}", last.unwrap_or_default());
    }
    if all.len() > LISTED {
        let _ = writeln!(out, "- … and {} more", all.len() - LISTED);
    }
    out
}

/// Of the Play library's decks.
pub(super) fn decks(root: &Path, folder: Option<&str>, args: &Value) -> anyhow::Result<String> {
    let library = Library::at(root);
    let play = PlayContext::of_library(&library, folder)?;
    let Some(name) = str_arg(args, "of").or_else(|| str_arg(args, "deck")) else {
        let all =
            play.decks.iter().map(|deck| (play.key_name(&deck.key), deck.flagged, library.deck_thread(&deck.key)));
        return Ok(list(all.collect()));
    };
    let key = crate::agent::play::reading::key_of(&play, name)?;
    let flagged = library.deck(&key)?.is_flagged();
    Ok(thread(&play.key_name(&key), flagged, &library.deck_thread(&key)))
}

pub(super) fn tool(tool: &MakeTool) -> Value {
    tool(
        "read_comments",
        "Read review comments",
        "The whole review thread of a card or deck: who wrote what and when. Without a name: which are flagged or have comments, with the last one of each.",
        json!({"of": {"type": "string", "description": "The card's file or name, or the deck's name."}}),
        &[],
    )
}
