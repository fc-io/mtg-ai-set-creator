//! The check of a deck or collection an answer wrote ([`crate::agent::check`]'s
//! for a card): what the deck's own preview says of it, the legality in its
//! collection and the usual limits (`card::decks::check_kinds`), and what the
//! answer asked for that wasn't there to write ([`refused`]). No rule of
//! its own: a deck of any size saves and plays, so a limit counts only when
//! the answer brought the deck over it.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::Arc;

use card::Card;
use card::decks::{DeckFile, HintKind, MAX_SIDEBOARD, MIN_MAIN, Part};
use card::play::{
    Collection, Format, Library, Pool, collection_of_rel, format_of_rel, key_of_rel, legality, split_key,
};

use super::{LANDS, pools};
use crate::agent::check::{FileProblems, Problem};
use crate::agent::review::{ReviewAction, ReviewItem};

/// The id of a problem of what an answer asked for and didn't get.
pub const REFUSED: &str = "not-made";
/// The id of a main deck under the usual size.
const DECK_SIZE: &str = "deck-size";

/// Whether `file` (relative) is one a set never has: a deck of a collection, or
/// a `format.toml`.
pub fn is_play_file(file: &str) -> bool {
    collection_of_rel(file).is_some() || key_of_rel(file).is_some_and(|key| split_key(&key).is_some())
}

/// The format's cards of the decks one check looks at, by their sets' codes
/// (as [`pools::current`] gives them): read, or found kept, once.
#[derive(Default)]
pub struct Pools(HashMap<Vec<String>, Arc<Pool>>);

/// The problems of the library's deck or collection `file`, whose text is
/// `text` now and was `before` the answer (`None`: made by it).
#[cfg(test)]
pub fn problems(root: &Path, file: &str, text: &str, before: Option<&str>) -> Vec<Problem> {
    problems_with(root, file, text, before, &mut Pools::default())
}

/// The problems of the library's deck or collection `file`, whose text is
/// `text` now and was `before` the answer (`None`: made by it), the
/// format's cards taken from `pools` when it has them.
pub fn problems_with(root: &Path, file: &str, text: &str, before: Option<&str>, pools: &mut Pools) -> Vec<Problem> {
    let parse = |what: &str, err: String| Problem {
        id: "parse".into(),
        error: true,
        message: format!("The file doesn't read as {what}: {err}"),
        fix: None,
    };
    if format_of_rel(file).is_some() {
        return Format::parse(text).error.map(|err| parse("a format", err)).into_iter().collect();
    }
    if let Some(folder) = collection_of_rel(file) {
        return Collection::parse(text, folder).error.map(|err| parse("a collection", err)).into_iter().collect();
    }
    let deck = match DeckFile::parse(text) {
        Ok(deck) => deck,
        Err(err) => return vec![parse("a deck", format!("{err:#}"))],
    };
    let old = before.and_then(|text| DeckFile::parse(text).ok());
    let library = Library::at(root);
    let (sets, _) = library.sets();
    let key = key_of_rel(file).unwrap_or_default();
    let collection = split_key(&key).and_then(|(folder, _)| library.collection(folder).ok()).unwrap_or_default();
    let sets = sets.for_format(Some(&collection.format));
    // The format's cards as the request had them, kept; a set outside it a
    // deck names read for it alone.
    let mut codes = collection.format.sets.clone();
    codes.sort();
    codes.dedup();
    let pool = pools.0.entry(codes).or_insert_with_key(|codes| pools::current(&sets, codes, None)).clone();
    let mut more: Vec<String> = crate::deck_view::deck_codes(&deck);
    more.extend(old.iter().flat_map(crate::deck_view::deck_codes));
    more.retain(|code| !pool.codes().contains(code));
    more.sort();
    more.dedup();
    let others = (!more.is_empty()).then(|| Pool::load_unstamped(&sets, &more));
    // Only the cards the decks name are looked at.
    let cards: BTreeMap<String, Card> = (Part::ALL.iter())
        .flat_map(|&part| deck.lines(part).0.into_iter().chain(old.iter().flat_map(move |old| old.lines(part).0)))
        .map(|line| line.key())
        .filter_map(|key| {
            let card = pool.get(&key).or_else(|| others.as_ref()?.get(&key))?;
            Some((key, card.clone()))
        })
        .collect();
    let found = |deck: &DeckFile| {
        let names = |key: &str| cards.get(key).map(|card| card.full_name());
        let illegal = legality(deck, &collection, names).into_iter().map(|illegal| (None, illegal.message));
        let hints = card::decks::check_kinds(deck, &cards).into_iter().map(|hint| (Some(hint.kind), hint.message));
        illegal.chain(hints).collect::<Vec<_>>()
    };
    let known: Vec<String> = old.as_ref().map(found).unwrap_or_default().into_iter().map(|(_, text)| text).collect();
    // A size it already broke (a deck half built, a big sideboard) isn't the
    // answer's; an empty deck is one it filled.
    let was_main = old.as_ref().map_or(0, DeckFile::main_count);
    let was_side = old.as_ref().map_or(0, DeckFile::sideboard_count);
    found(&deck)
        .into_iter()
        .filter(|(kind, message)| match kind {
            Some(HintKind::MainSize) => deck.main_count() > 0 && (was_main == 0 || was_main >= MIN_MAIN),
            Some(HintKind::SideboardSize) => was_side <= MAX_SIDEBOARD,
            _ => !known.contains(message),
        })
        .map(|(kind, message)| {
            let (id, error, fix) = match kind {
                None => ("not-legal", true, "Take it out, or use a card of the format's sets."),
                Some(HintKind::Line) => ("deck-line", true, "Set the card's count with set_cards."),
                Some(HintKind::Unknown) => ("no-such-card", true, "Take it out, or use a card the collection has."),
                Some(HintKind::NameOnly) => {
                    ("only-a-name", false, "Leave it, or put a card the collection has in its place.")
                }
                Some(HintKind::Token) => ("token", true, "Take it out: tokens aren't played in decks."),
                Some(HintKind::Copies) => {
                    ("copies", false, "Take copies out, and put other cards in if it needs them.")
                }
                Some(HintKind::MainSize) => (DECK_SIZE, false, "Add cards or basic lands until it has 60."),
                Some(HintKind::SideboardSize) => ("sideboard-size", false, "Take cards out until it has 15."),
            };
            Problem { id: id.into(), error, message, fix: Some(fix.into()) }
        })
        .collect()
}

/// What the answer whose list is `review` asked of decks and wasn't made: a
/// card the collection doesn't have, more copies than there were to take.
pub fn refused(review: &[ReviewItem]) -> Vec<FileProblems> {
    review
        .iter()
        .filter_map(|item| {
            let refused = item.actions.iter().find_map(|action| match action {
                ReviewAction::Play { refused, .. } => Some(refused),
                _ => None,
            })?;
            not_made(&item.file, refused)
        })
        .collect()
}

/// `found` without the size of a deck the answer whose list is `review`
/// filled to the size asked for: 40 cards aren't too few when the player
/// wanted 40. Nor what a deck of a pasted list is by that list: its size, its
/// copies and the cards kept by name; and of an earlier version alike.
pub fn sized(mut found: Vec<FileProblems>, review: &[ReviewItem]) -> Vec<FileProblems> {
    let has = |file: &str, field: &str| {
        let own = review.iter().filter(|item| item.file == file);
        own.flat_map(|item| &item.changes).any(|change| change.field == field)
    };
    for file in &mut found {
        if has(&file.file, LANDS) {
            file.problems.retain(|problem| problem.id != DECK_SIZE);
        }
        if [super::desk::pasted::LISTED, super::desk::pasted::EARLIER].iter().any(|field| has(&file.file, field)) {
            file.problems.retain(|problem| problem.id == REFUSED);
        }
    }
    found.retain(|file| !file.problems.is_empty());
    found
}

/// [`refused`] of one deck.
pub fn not_made(file: &str, refused: &[String]) -> Option<FileProblems> {
    let problem = |why: &String| Problem {
        id: REFUSED.into(),
        error: true,
        message: format!("Not made: {why}."),
        fix: Some("Do it with a card and a count the deck and its collection have, or leave it and say why.".into()),
    };
    let problems: Vec<Problem> = refused.iter().map(problem).collect();
    (!problems.is_empty()).then(|| FileProblems {
        file: file.to_owned(),
        name: None,
        problems,
        user_written: Vec::new(),
    })
}

/// `found` with `more`, a file's problems together.
pub fn merged(mut found: Vec<FileProblems>, more: Vec<FileProblems>) -> Vec<FileProblems> {
    for more in more {
        match found.iter_mut().find(|file| file.file == more.file) {
            Some(file) => file.problems.extend(more.problems),
            None => found.push(more),
        }
    }
    found
}

/// How a repair round's message goes on after
/// [`crate::agent::check::REPAIR_REQUEST`] for decks.
/// AI prompt: constructed-repair
pub const REPAIR: &str = "Fix only these problems, in these decks, with the deck actions; change nothing else. What was \
                          written is in the decks as the request shows them now: give only the actions that put it \
                          right, not the whole answer again. Don't give \"remaining\" or \"more\": this only fixes \
                          your last answer. A problem you can't fix without changing what the player asked for: \
                          leave it and say why.";
