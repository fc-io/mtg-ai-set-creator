//! For the stub: messages that move or copy a deck or a folder of decks
//! ("move it to Modern", "kopiera mappen Aggro till Modern"), as the actions
//! a model would give.

use card::play::{How, PlayChange, split_key};
use serde_json::{Value, json};

use super::PlayContext;

/// `text` without any of `words` at its start, any case.
fn without<'t>(text: &'t str, words: &[&str]) -> &'t str {
    let mut text = text.trim();
    while let Some((first, rest)) = text.split_once(' ')
        && words.contains(&first.to_lowercase().as_str())
    {
        text = rest.trim();
    }
    text
}

const SMALL: [&str; 9] = ["the", "my", "a", "new", "deck", "leken", "min", "ny", "en"];
const FOLDER: [&str; 2] = ["folder", "mappen"];
const COLLECTION: [&str; 3] = ["collection", "samlingen", "kollektionen"];

/// `text` as a thing called something of the kind `words` say ("the folder
/// Aggro", "Aggro folder"): its name, and whether they do.
fn of_kind<'t>(text: &'t str, words: &[&str]) -> (&'t str, bool) {
    let text = without(text, &SMALL);
    if let Some((first, rest)) = text.split_once(' ')
        && words.contains(&first.to_lowercase().as_str())
    {
        return (rest.trim(), true);
    }
    match text.rsplit_once(' ') {
        Some((name, last)) if words.contains(&last.to_lowercase().as_str()) => (name.trim(), true),
        _ => (text, false),
    }
}

impl PlayContext {
    pub(super) fn has_collection(&self, name: &str) -> bool {
        let is = |own: &str| own.eq_ignore_ascii_case(name);
        self.collections.iter().any(|collection| is(&collection.name) || is(&collection.folder))
    }

    fn has_folder(&self, name: &str) -> bool {
        let own = self.dirs.iter().filter_map(|key| split_key(key));
        own.map(|(_, dir)| dir)
            .any(|dir| dir.eq_ignore_ascii_case(name) || card::decks::base_of(dir).eq_ignore_ascii_case(name))
    }

    pub(super) fn has_deck(&self, name: &str) -> bool {
        self.decks.iter().any(|deck| deck.name.eq_ignore_ascii_case(name) || deck.key == name)
    }
}

/// Whether the app asks the player before it makes `change`: a move out of a
/// shared collection.
pub fn asks(play: &PlayContext, change: &PlayChange) -> bool {
    let folder = |key: &str| split_key(key).map_or("", |(folder, _)| folder).to_owned();
    match change {
        PlayChange::Transfer { key, into, how: How::Move, .. } => {
            folder(key) != folder(into) && play.shared.contains(&folder(key))
        }
        _ => false,
    }
}

/// What `text` calls the open deck.
pub(super) fn is_it(text: &str) -> bool {
    ["it", "this", "this deck", "the deck", "den", "leken", "den här", "den här leken"]
        .contains(&text.trim().to_lowercase().as_str())
}

/// Where `text` says: a collection, a folder, or a folder in a collection.
fn goal(play: &PlayContext, text: &str) -> Option<(Option<String>, Option<String>)> {
    let own = |text: &str| Some(text.to_owned());
    let (name, says) = of_kind(text, &COLLECTION);
    if play.has_collection(name) {
        return Some((own(name), None));
    }
    if says {
        // One there isn't, for the app to say so.
        return Some((own(name), None));
    }
    for between in [" in ", " i "] {
        if let Some((folder, collection)) = text.rsplit_once(between) {
            let (collection, _) = of_kind(collection, &COLLECTION);
            if play.has_collection(collection) {
                return Some((own(collection), own(of_kind(folder, &FOLDER).0)));
            }
        }
    }
    let (name, says) = of_kind(text, &FOLDER);
    (says || play.has_folder(name)).then(|| (None, own(name)))
}

/// `text` after one of `starts`, any case.
fn after<'t>(text: &'t str, starts: &[&str]) -> Option<&'t str> {
    let found = starts.iter().find_map(|start| {
        let head = text.get(..start.len())?;
        head.to_lowercase().eq(start).then(|| text[start.len()..].trim())
    })?;
    Some(found).filter(|rest| !rest.is_empty())
}

/// A folder made, renamed or removed, or a collection renamed: "make a
/// folder Aggro", "döp om mappen Aggro till Fast".
pub fn folders(play: &PlayContext, message: &str) -> Option<Value> {
    let polite = ["please", "can", "could", "you", "kan", "du", "snälla"];
    let message = without(message.trim_end_matches(['.', '?', '!', ' ']), &polite);
    // "Aggro in Modern": the folder, and the collection.
    let place = |text: &str| {
        let split = [" in ", " i "].iter().find_map(|between| text.rsplit_once(between));
        let (folder, collection) = split
            .map(|(folder, collection)| (folder, of_kind(collection, &COLLECTION).0))
            .filter(|(_, collection)| play.has_collection(collection))
            .map_or((text, None), |(folder, collection)| (folder, Some(collection)));
        (folder.trim().to_owned(), collection.map(str::to_owned))
    };
    let made = ["make ", "create ", "add ", "new ", "skapa ", "gör ", "lägg till ", "ny "];
    let folder = ["folder ", "mapp ", "mappen "];
    let small = ["a", "the", "new", "en", "ny", "called", "named", "som", "heter", "kallad"];
    if let Some(rest) = after(message, &made)
        && let Some(name) = after(without(rest, &small), &folder)
    {
        let (folder, collection) = place(without(name, &small));
        return Some(json!({"type": "create_folder", "folder": folder, "collection": collection}));
    }
    if let Some(rest) = after(message, &["remove ", "delete ", "ta bort ", "radera "])
        && let (name, true) = of_kind(rest, &["folder", "mappen", "mapp"])
    {
        let (folder, collection) = place(name);
        return Some(json!({"type": "remove_folder", "folder": folder, "collection": collection}));
    }
    let rest = after(message, &["rename ", "döp om "])?;
    let (what, name) = [" to ", " till "].iter().find_map(|between| rest.split_once(between))?;
    let name = name.trim();
    if let (own, true) = of_kind(what, &FOLDER) {
        let (folder, collection) = place(own);
        return Some(json!({"type": "rename_folder", "folder": folder, "collection": collection, "name": name}));
    }
    // "the collection": the open one.
    let own = without(what, &SMALL);
    if COLLECTION.contains(&own.to_lowercase().as_str()) {
        return Some(json!({"type": "rename_collection", "name": name}));
    }
    let (own, says) = of_kind(what, &COLLECTION);
    (says || play.has_collection(own)).then(|| json!({"type": "rename_collection", "collection": own, "name": name}))
}

pub fn request(play: &PlayContext, message: &str) -> Option<Value> {
    let polite = ["please", "can", "could", "you", "kan", "du", "snälla"];
    let message = without(message.trim_end_matches(['.', '?', '!', ' ']), &polite);
    let (verb, rest) = message.split_once(' ')?;
    let copy = match verb.to_lowercase().as_str() {
        "move" | "flytta" => false,
        "copy" | "kopiera" => true,
        _ => return None,
    };
    let between = [" to ", " into ", " till ", " in i "];
    let (what, to) = between.iter().find_map(|between| rest.rsplit_once(between))?;
    let (collection, folder) = goal(play, to)?;
    let mut action = json!({"to_collection": collection, "to_folder": folder});
    let kind = |deck: bool| match (copy, deck) {
        (false, true) => "move_deck",
        (false, false) => "move_folder",
        (true, true) => "copy_deck",
        (true, false) => "copy_folder",
    };
    let (dir, says) = of_kind(what, &FOLDER);
    let name = without(what, &SMALL);
    let deck = match () {
        _ if is_it(what) => None,
        _ if says || (!play.has_deck(name) && play.has_folder(dir)) => {
            action["type"] = kind(false).into();
            action["folder"] = dir.into();
            return Some(action);
        }
        _ if play.has_deck(name) => Some(name),
        _ => return None,
    };
    action["type"] = kind(true).into();
    action["deck"] = json!(deck);
    Some(action)
}

#[cfg(test)]
#[path = "moving_tests.rs"]
mod tests;
