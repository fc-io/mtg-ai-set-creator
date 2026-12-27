//! Constructed's flagged decks for the agent, as a set's flagged cards
//! ([`crate::agent::prompt::review_flagged_request`]): the open deck's flag
//! and comments in every request ([`open_text`]), and Review Flagged Decks.

use std::fmt::Write as _;
use std::path::Path;

use card::decks::DeckFile;
use card::play::Library;

use crate::agent::lint_texts::texts_block;
use crate::agent::prompt::comments_text;

/// Review Flagged Decks: what it asks of the agent, before the list.
pub const REVIEW_FLAGGED_DECKS: &str = "These decks are flagged for review, each with the last comments of its review thread (what to look at). For each \
     deck, check the comments against the deck and make a fix with your actions, keeping what the deck is trying to do \
     unless the comments ask otherwise, and clear its flag (set_deck_flag with \"flag\": \"\") in the same answer \
     when the fix settles them. When they need a person's decision, say what the options are and leave its flag. A \
     deck without comments means: look the deck over.";

/// The library's flagged decks, by key.
pub fn decks(library: &Library) -> Vec<(String, DeckFile)> {
    let keys = library.all_deck_keys().into_iter().map(|(_, key)| key);
    let named = |(key, mut deck): (String, DeckFile)| {
        if deck.name.trim().is_empty() {
            deck.name = card::decks::base_of(&key).to_owned();
        }
        (key, deck)
    };
    keys.filter_map(|key| Some((library.deck(&key).ok()?, key)))
        .filter(|(deck, _)| deck.is_flagged())
        .map(|(deck, key)| named((key, deck)))
        .collect()
}

/// The message Review Flagged Decks sends: [`REVIEW_FLAGGED_DECKS`], then
/// each flagged deck's file and name with its last comments, then the
/// decks' files without their layout.
/// AI prompt: review-flagged-decks
pub fn request(library: &Library, decks: &[(String, DeckFile)]) -> String {
    let mut out = format!("{REVIEW_FLAGGED_DECKS}\n\nFlagged decks ({}):\n", decks.len());
    for (key, deck) in decks {
        let comments = comments_text(&library.deck_thread(key)).unwrap_or_else(|| "(no comments)".into());
        let _ = writeln!(out, "- {} ({}): {comments}", card::play::deck_rel(key), deck.name);
    }
    if !decks.is_empty() {
        let texts: Vec<(String, String, String)> = decks
            .iter()
            .map(|(key, deck)| {
                let deck = DeckFile { layout: Default::default(), ..deck.clone() };
                (card::play::deck_rel(key), deck.name.clone(), deck.to_toml())
            })
            .collect();
        let _ = write!(out, "\n{}", texts_block("whole list", &texts));
    }
    out
}

/// A Review Flagged Decks job's request for its next round: the decks it
/// listed that are still flagged, as they are now. `None` for other requests.
pub fn follow_up(request: &str, root: &Path) -> Option<String> {
    let list = request.strip_prefix(REVIEW_FLAGGED_DECKS)?.trim_start();
    let library = Library::at(root);
    let mut left = decks(&library);
    let listed: Vec<&str> = list.lines().skip(1).take_while(|line| line.starts_with("- ")).collect();
    left.retain(|(key, _)| {
        listed.iter().any(|line| line[2..].starts_with(&format!("{} (", card::play::deck_rel(key))))
    });
    if left.is_empty() {
        return Some(format!("{REVIEW_FLAGGED_DECKS}\n\nNo listed deck is flagged any more; nothing is left.\n"));
    }
    Some(self::request(&library, &left))
}

/// The open deck's flag and its last comments, while it is flagged: a
/// resolved thread isn't told, as a card's isn't.
pub fn open_text(root: &Path, key: &str, deck: &DeckFile) -> Option<String> {
    deck.is_flagged().then(|| {
        let comments = comments_text(&Library::at(root).deck_thread(key)).unwrap_or_else(|| "(no comments)".into());
        format!("## FLAGGED for review; the last comments of its review thread\n{comments}\n")
    })
}
