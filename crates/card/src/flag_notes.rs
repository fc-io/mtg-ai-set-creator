//! Moving the notes older versions wrote in a card's flag
//! (`flag = "Too strong?"`) into its review thread ([`crate::reviews`]):
//! the note becomes the thread's first comment and the flag `true`
//! (`docs/card-format.md`, "Flag notes from older versions").
//!
//! The comment's author and time are the commit's that put the note in
//! the card file ([`History::introduced`], among its last 50 versions): a
//! GitHub no-reply email gives the login, else the commit's name; without one (or when the
//! commit carries the app's own name) it is [`UNKNOWN_AUTHOR`], at the
//! file's modification time when no commit has the note.
//!
//! Two people may move the same note at once (each app does it when it
//! opens or syncs the set). The comment's file name comes from the card
//! id and the note ([`file_name`], `<stamp>-flag-<hash8>.md`), and its
//! text from the shared history, so both write the same file and git
//! merges the two additions as one; a thread that already has the note's
//! file (with any stamp) doesn't get another.

use std::path::{Path, PathBuf};

use toml_edit::DocumentMut;

use crate::card_ids::{self, CardId};
use crate::history::{self, History, Origin};
use crate::reviews::{self, Author, Comment};

/// The history commit of a migration.
pub const MESSAGE: &str = "Move flag notes into review threads";

/// The author of a moved note whose writer isn't known.
pub const UNKNOWN_AUTHOR: &str = "flag note";

/// The note of the card file `text`'s `flag = "<note>"` (trimmed, maybe
/// empty) and its value as written (`"Too strong?"`, what the history is
/// searched for); `None` for `flag = true` or no flag.
pub fn legacy_note(text: &str) -> Option<(String, String)> {
    if !text.contains(crate::flags::FIELD) {
        return None;
    }
    let doc: DocumentMut = text.parse().ok()?;
    let value = doc.get(crate::flags::FIELD)?.as_value()?;
    Some((value.as_str()?.trim().to_string(), value.to_string().trim().to_string()))
}

/// Eight hex digits of the card id and the note (64-bit FNV-1a), the same
/// on every machine.
pub fn note_hash(id: &str, note: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in id.bytes().chain(*b"\n").chain(note.trim().bytes()) {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")[..8].to_string()
}

/// The moved note's comment file: `20261206-154300-flag-1a2b3c4d.md`.
pub fn file_name(time: i64, id: &str, note: &str) -> String {
    format!("{}-flag-{}.md", reviews::stamp(time), note_hash(id, note))
}

/// The comment's author from a commit's name and email: the login of a
/// GitHub no-reply email (`42+anna@users.noreply.github.com`), the name
/// unless it is the login or the app's own; `None` when neither is left.
pub fn author_of(name: &str, email: &str) -> Option<Author> {
    let login = email
        .trim()
        .strip_suffix("@users.noreply.github.com")
        .map(|local| local.rsplit('+').next().unwrap_or(local).to_string())
        .filter(|login| !login.is_empty());
    let name = Some(name.trim().to_string())
        .filter(|name| !name.is_empty() && name != history::DEFAULT_NAME && login.as_ref() != Some(name));
    (login.is_some() || name.is_some()).then_some(Author { login, name })
}

/// The card files in the set at `root` with a note in their flag, held
/// files (a sync's conflict waiting) left out.
pub fn pending(root: &Path) -> Vec<CardId> {
    let held = history::held(root);
    card_ids::ids(root)
        .into_iter()
        .filter(|card| !held.contains(&crate::paths::rel(root, &card.path)))
        .filter(|card| crate::platform::read_text(&card.path).is_ok_and(|text| legacy_note(&text).is_some()))
        .collect()
}

/// Moves every flag note in the set at `root` into its thread and commits
/// it to the set's history as one commit ([`MESSAGE`]); the files changed,
/// relative to the set. Nothing to move: nothing changes.
pub fn migrate(root: &Path) -> anyhow::Result<Vec<String>> {
    let cards = pending(root);
    if cards.is_empty() {
        return Ok(Vec::new());
    }
    let history = History::open(root).ok();
    let mut changed = Vec::new();
    for card in &cards {
        changed.extend(migrate_card(root, history.as_ref(), card)?);
    }
    if let Some(history) = &history {
        history.commit_files(MESSAGE, &changed)?;
    }
    Ok(changed)
}

/// Moves the note of `card`'s flag into its thread, its author found in
/// `history`; the files changed.
fn migrate_card(root: &Path, history: Option<&History>, card: &CardId) -> anyhow::Result<Vec<String>> {
    let text = crate::platform::read_text(&card.path)?;
    let Some((note, needle)) = legacy_note(&text) else { return Ok(Vec::new()) };
    let rel = crate::paths::rel(root, &card.path);
    let mut changed = Vec::new();
    if !note.is_empty() {
        let origin = history.and_then(|history| history.introduced(&rel, &needle).ok().flatten());
        let (author, time) = match origin {
            Some(Origin { time, name, email }) => (author_of(&name, &email).unwrap_or_else(unknown), time),
            None => (unknown(), modified(&card.path)),
        };
        if let Some(file) = into_thread(root, card, &note, &author, time)? {
            changed.push(crate::paths::rel(root, &file));
        }
    }
    crate::project::atomic_write(&card.path, &crate::flags::set_text(&text)?)?;
    changed.push(rel);
    Ok(changed)
}

/// The card file `text` (of the card at `path`) with a note in its flag
/// moved into the thread as `author`'s comment at `time` (the agent's
/// `"flag": "note"`): the text flagged `true`. Text without a note comes
/// back as it is.
pub fn move_note(root: &Path, path: &Path, text: &str, author: &Author, time: i64) -> anyhow::Result<String> {
    let Some((note, _)) = legacy_note(text) else { return Ok(text.to_string()) };
    if !note.is_empty() {
        let card = card_ids::ids(root)
            .into_iter()
            .find(|card| card.path == path)
            .ok_or_else(|| anyhow::anyhow!("not a card of the set"))?;
        into_thread(root, &card, &note, author, time)?;
    }
    crate::flags::set_text(text)
}

/// Writes `note` as `author`'s comment at `time` in `card`'s thread
/// ([`file_name`]); its file, `None` when the thread has the note's file.
fn into_thread(root: &Path, card: &CardId, note: &str, author: &Author, time: i64) -> anyhow::Result<Option<PathBuf>> {
    let folder = reviews::folder_of(root, &card.path).ok_or_else(|| anyhow::anyhow!("not a card of the set"))?;
    let suffix = format!("-flag-{}.md", note_hash(&card.id, note));
    let has = std::fs::read_dir(&folder)
        .map(|entries| entries.flatten().any(|entry| entry.file_name().to_string_lossy().ends_with(&suffix)))
        .unwrap_or(false);
    if has {
        return Ok(None);
    }
    crate::links::create_dir_all(&folder)?;
    let file = folder.join(file_name(time, &card.id, note));
    let comment = Comment {
        login: author.login.clone(),
        name: author.name.clone(),
        time,
        text: note.to_string(),
        ..Default::default()
    };
    crate::project::atomic_write(&file, &reviews::to_text(&comment))?;
    Ok(Some(file))
}

fn unknown() -> Author {
    Author { login: None, name: Some(UNKNOWN_AUTHOR.into()) }
}

/// `path`'s modification time, Unix seconds (now if unknown).
fn modified(path: &Path) -> i64 {
    std::fs::metadata(path)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|age| age.as_secs() as i64)
        .unwrap_or_else(crate::archive::now)
}

#[cfg(test)]
#[path = "flag_notes_tests.rs"]
mod tests;
