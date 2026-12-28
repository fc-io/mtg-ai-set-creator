//! A flagged card's review thread: comments people (and the app, on
//! Resolve and Reopen) leave on a card, one file each, so two people
//! commenting at once never touch the same file and a sync merges them
//! without a conflict (`docs/card-format.md`, "Review threads").
//!
//! A comment is `reviews/<card id>/<UTC stamp>-<login>.md`
//! (`reviews/serra_angel/20261206-154300-fredrik.md`): a TOML front matter
//! between `+++` lines, then the text.
//!
//! ```text
//! +++
//! login = "fredrik"
//! name = "Fredrik"
//! time = "2026-12-06T15:43:00Z"
//! +++
//! Too strong at 3 mana?
//! ```
//!
//! `login` is the GitHub account's (absent when no account was signed in;
//! `name` is then git's user.name or "You"), and a Resolve or Reopen
//! comment says so with `resolves = true` or `reopens = true`.
//!
//! The thread is the card's by its id ([`crate::card_ids`]), so it is
//! found by `reviews/<id>`, else `reviews/<path in card/>`, else
//! `reviews/<file stem>` ([`index`]); renames and moves take it along
//! ([`follow_ids`]), archiving a card takes it with the card ([`files`]).
//!
//! A constructed deck has a thread too, beside its format's `decks/`:
//! `<format>/reviews/<deck file's name>/`, in the same files
//! ([`crate::play::thread_folder`]); `card::play` takes it along with the deck.
//!
//! Whether a card is open for review is its `flag` ([`crate::flags`]): a
//! card with a thread but no flag is resolved. Writing a comment on a card
//! that isn't flagged flags it (`flag = true`; the app does that).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::card_ids::{self, CardId};

/// The threads' folder in the set.
pub const DIR: &str = "reviews";

/// What the Issues tab and the card sidebar show of a thread: the last
/// [`PREVIEW_COMMENTS`] comments, [`PREVIEW_CHARS`] characters at most.
pub const PREVIEW_COMMENTS: usize = 2;
pub const PREVIEW_CHARS: usize = 140;

/// Who the agent's notes are by in a thread (no login).
pub const AGENT_AUTHOR: &str = "Agent";

/// One comment.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Comment {
    /// Its file, relative to the set with `/`.
    pub file: String,
    /// The GitHub login, if one wrote it.
    pub login: Option<String>,
    /// The display name (or git's user.name).
    pub name: Option<String>,
    /// Unix seconds.
    pub time: i64,
    pub text: String,
    pub resolves: bool,
    pub reopens: bool,
}

impl Comment {
    /// "@fredrik", else the name, else "You".
    pub fn author(&self) -> String {
        match (&self.login, &self.name) {
            (Some(login), _) => format!("@{login}"),
            (None, Some(name)) => name.clone(),
            (None, None) => "You".into(),
        }
    }

    /// A Resolve or Reopen comment.
    pub fn is_system(&self) -> bool {
        self.resolves || self.reopens
    }
}

/// Who writes a comment.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Author {
    pub login: Option<String>,
    pub name: Option<String>,
}

impl Author {
    /// "@fredrik", the name, or "You".
    pub fn label(&self) -> String {
        Comment { login: self.login.clone(), name: self.name.clone(), ..Default::default() }.author()
    }
}

#[derive(Deserialize, Serialize, Default)]
struct Front {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    login: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(default)]
    time: String,
    #[serde(default, skip_serializing_if = "is_false")]
    resolves: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    reopens: bool,
}

fn is_false(value: &bool) -> bool {
    !value
}

/// The comment file's text.
pub fn to_text(comment: &Comment) -> String {
    let front = Front {
        login: comment.login.clone(),
        name: comment.name.clone(),
        time: iso_time(comment.time),
        resolves: comment.resolves,
        reopens: comment.reopens,
    };
    let front = toml::to_string(&front).unwrap_or_default();
    format!("+++\n{front}+++\n{}\n", comment.text.trim_end())
}

/// A comment file's text read (its `file` left empty); one without front
/// matter is all text.
pub fn parse(text: &str) -> Comment {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text).replace("\r\n", "\n");
    let parsed = text.strip_prefix("+++\n").and_then(|rest| {
        let (front, body) = rest.split_once("\n+++").or_else(|| rest.strip_prefix("+++").map(|body| ("", body)))?;
        let front: Front = toml::from_str(front).ok()?;
        Some((front, body.strip_prefix('\n').unwrap_or(body).trim_end().to_string()))
    });
    let (front, body) = parsed.unwrap_or_else(|| (Front::default(), text.trim_end().to_string()));
    Comment {
        file: String::new(),
        login: front.login.filter(|login| !login.trim().is_empty()),
        name: front.name.filter(|name| !name.trim().is_empty()),
        time: parse_time(&front.time).unwrap_or_default(),
        text: body,
        resolves: front.resolves,
        reopens: front.reopens,
    }
}

/// `2026-12-06T15:43:00Z` for Unix seconds.
pub fn iso_time(secs: i64) -> String {
    let (y, mo, d, h, mi, s) = civil(secs);
    format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{s:02}Z")
}

/// `20261206-154300`: a comment file's stamp.
pub fn stamp(secs: i64) -> String {
    let (y, mo, d, h, mi, s) = civil(secs);
    format!("{y:04}{mo:02}{d:02}-{h:02}{mi:02}{s:02}")
}

fn civil(secs: i64) -> (i64, i64, i64, i64, i64, i64) {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day, rem / 3600, rem % 3600 / 60, rem % 60)
}

/// Unix seconds of `2026-12-06T15:43:00Z` (or `2026-12-06 15:43:00`).
pub fn parse_time(text: &str) -> Option<i64> {
    let text = text.trim().trim_end_matches('Z');
    let (date, time) = text.split_once(['T', ' ']).unwrap_or((text, "00:00:00"));
    let num = |part: Option<&str>| part?.parse::<i64>().ok();
    let mut date = date.split('-');
    let (y, m, d) = (num(date.next())?, num(date.next())?, num(date.next())?);
    let mut time = time.split(':');
    let (h, mi) = (num(time.next()).unwrap_or(0), num(time.next()).unwrap_or(0));
    let s = num(time.next().map(|s| s.split('.').next().unwrap_or(s))).unwrap_or(0);
    // Howard Hinnant's days_from_civil.
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some((era * 146_097 + doe - 719_468) * 86_400 + h * 3600 + mi * 60 + s)
}

/// The threads' folder: `<root>/reviews`.
pub fn dir(root: &Path) -> PathBuf {
    root.join(DIR)
}

/// The folder of the thread with id `id` (`red/bolt` is a subfolder).
pub fn thread_dir(root: &Path, id: &str) -> PathBuf {
    id.split('/').filter(|part| !part.is_empty()).fold(dir(root), |dir, part| dir.join(part))
}

/// Whether `rel` (relative to the set, or to the Play library for a
/// deck's, with `/`) is a comment file.
pub fn is_comment_file(rel: &str) -> bool {
    (rel.starts_with(&format!("{DIR}/")) && rel.ends_with(".md")) || crate::play::deck_of_comment(rel).is_some()
}

/// The comments in the folder `folder`, oldest first (by time, then file).
fn read_folder(root: &Path, folder: &Path) -> Vec<Comment> {
    let mut comments: Vec<Comment> = comment_files(folder)
        .into_iter()
        .filter_map(|path| {
            let mut comment = parse(&std::fs::read_to_string(&path).ok()?);
            comment.file = crate::paths::rel(root, &path);
            Some(comment)
        })
        .collect();
    // `x-2.md` after `x.md`.
    let stem = |c: &Comment| c.file.strip_suffix(".md").unwrap_or(&c.file).to_string();
    comments.sort_by(|a, b| a.time.cmp(&b.time).then_with(|| stem(a).cmp(&stem(b))));
    comments
}

/// Every thread in the set by its folder's id (`serra_angel`, `red/bolt`).
pub fn threads(root: &Path) -> HashMap<String, Vec<Comment>> {
    let base = dir(root);
    let mut folders: Vec<PathBuf> = crate::folders::files_under(&base)
        .into_iter()
        .filter(|path| path.extension().is_some_and(|ext| ext == "md"))
        .filter_map(|path| path.parent().map(Path::to_path_buf))
        .collect();
    folders.dedup();
    folders
        .into_iter()
        .filter_map(|folder| {
            let id = crate::paths::try_rel(&base, &folder)?;
            let comments = read_folder(root, &folder);
            (!comments.is_empty()).then_some((id, comments))
        })
        .collect()
}

/// The id of the thread of `card` among `ids` (the folder names): its id,
/// else its path in the card folder, else its file stem.
fn thread_id_in<'a>(ids: &'a HashMap<String, Vec<Comment>>, card: &CardId) -> Option<&'a str> {
    [card.id.as_str(), card.rel.as_str(), card.stem()]
        .into_iter()
        .find_map(|id| ids.get_key_value(id).map(|(id, _)| id.as_str()))
}

/// Every card's thread by its file ([`threads`] matched to the cards).
pub fn index(root: &Path) -> HashMap<PathBuf, Vec<Comment>> {
    let mut threads = threads(root);
    if threads.is_empty() {
        return HashMap::new();
    }
    let ids = card_ids::ids(root);
    let mut out = HashMap::new();
    for card in &ids {
        if let Some(id) = thread_id_in(&threads, card).map(str::to_string) {
            out.insert(card.path.clone(), threads.remove(&id).unwrap_or_default());
        }
    }
    out
}

/// The thread folder of the card file `path`: the one it has, else where
/// its first comment goes (`reviews/<id>`). A constructed deck's is
/// in its format ([`crate::play::thread_folder`]).
pub fn folder_of(root: &Path, path: &Path) -> Option<PathBuf> {
    let ids = card_ids::ids(root);
    let Some(card) = ids.iter().find(|card| card.path == path) else {
        return crate::play::thread_folder(root, path);
    };
    let existing = [card.id.as_str(), card.rel.as_str(), card.stem()]
        .into_iter()
        .map(|id| thread_dir(root, id))
        .find(|folder| !read_folder(root, folder).is_empty());
    Some(existing.unwrap_or_else(|| thread_dir(root, &card.id)))
}

/// The card file `path`'s comments, oldest first.
pub fn thread_of(root: &Path, path: &Path) -> Vec<Comment> {
    folder_of(root, path).map(|folder| read_folder(root, &folder)).unwrap_or_default()
}

/// `login` (or the name) as part of a file name: letters, digits and `-`.
fn file_author(author: &Author) -> String {
    let raw = author.login.clone().or_else(|| author.name.clone()).unwrap_or_else(|| "you".into());
    let slug: String = crate::project::slug(&raw).replace('_', "-");
    if slug.is_empty() { "you".into() } else { slug }
}

/// What kind of comment [`write`] writes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Comment,
    Resolves,
    Reopens,
}

/// Writes a comment by `author` at `time` on the card file `path`; its
/// file. A file name that is taken (the same second) gets `-2`, `-3`.
pub fn write(root: &Path, path: &Path, author: &Author, text: &str, time: i64, kind: Kind) -> anyhow::Result<PathBuf> {
    let folder = folder_of(root, path).ok_or_else(|| anyhow::anyhow!("not a card of the set"))?;
    write_in(root, &folder, author, text, time, kind)
}

/// [`write`] into the thread folder `folder`.
pub fn write_in(
    root: &Path,
    folder: &Path,
    author: &Author,
    text: &str,
    time: i64,
    kind: Kind,
) -> anyhow::Result<PathBuf> {
    crate::links::create_dir_all(folder)?;
    let base = format!("{}-{}", stamp(time), file_author(author));
    let mut file = folder.join(format!("{base}.md"));
    let mut n = 2;
    while file.exists() {
        file = folder.join(format!("{base}-{n}.md"));
        n += 1;
    }
    let comment = Comment {
        file: crate::paths::rel(root, &file),
        login: author.login.clone(),
        name: author.name.clone(),
        time,
        text: text.trim().to_string(),
        resolves: kind == Kind::Resolves,
        reopens: kind == Kind::Reopens,
    };
    crate::project::atomic_write(&file, &to_text(&comment))?;
    Ok(file)
}

/// The comment files of the card file `path` (relative to the set, with
/// `/`), to archive with it.
pub fn files(root: &Path, path: &Path) -> Vec<String> {
    thread_of(root, path).into_iter().map(|comment| comment.file).collect()
}

/// Moves the thread folders of the card ids that changed (`(old, new)`,
/// [`card_ids::changes`]); the moves made, `(from, to)`. A folder whose
/// new place has comments stays.
pub fn follow_ids(root: &Path, changes: &[(String, String)]) -> Vec<(PathBuf, PathBuf)> {
    let mut moved = Vec::new();
    for (old, new) in changes {
        let (from, to) = (thread_dir(root, old), thread_dir(root, new));
        if move_thread(&from, &to) {
            remove_empty_parents(&from, &dir(root));
            moved.push((from, to));
        }
    }
    moved
}

/// Moves the comments in the thread folder `from` to `to`; whether it
/// did. A thread whose new place has comments stays; a folder left empty
/// there (its comments went into the archive) is no thread. Only the
/// comments move: `red/bolt`'s thread is a folder in `red`'s. A name that
/// differs only in case is the same folder on some disks.
pub(crate) fn move_thread(from: &Path, to: &Path) -> bool {
    let files = comment_files(from);
    if from == to || files.is_empty() {
        return false;
    }
    if to.exists() && crate::platform::canonical(from).ok() == crate::platform::canonical(to).ok() {
        return crate::links::rename(from, to).is_ok();
    }
    if !comment_files(to).is_empty() || crate::links::create_dir_all(to).is_err() {
        return false;
    }
    for (ix, file) in files.iter().enumerate() {
        let place = |file: &Path| to.join(file.file_name().unwrap_or_default());
        if crate::links::rename(file, &place(file)).is_err() {
            // Back, so that the thread is whole in one place.
            for done in &files[..ix] {
                crate::links::rename(&place(done), done).ok();
            }
            return false;
        }
    }
    crate::links::remove_dir(from).ok();
    true
}

/// The comment files right in the thread folder `folder`.
pub(crate) fn comment_files(folder: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path());
    let mut files: Vec<PathBuf> =
        entries.filter(|path| path.is_file() && path.extension().is_some_and(|ext| ext == "md")).collect();
    files.sort();
    files
}

/// Removes `path`'s empty parent folders up to (not including) `stop`.
fn remove_empty_parents(path: &Path, stop: &Path) {
    let mut folder = path.parent();
    while let Some(dir) = folder.filter(|dir| dir.starts_with(stop) && *dir != stop) {
        if crate::links::remove_dir(dir).is_err() {
            break;
        }
        folder = dir.parent();
    }
}

/// One comment as a preview shows it: the author and the (maybe cut) text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub author: String,
    pub text: String,
    pub time: i64,
}

/// The last `n` comments, oldest first, their texts on one line and cut
/// with "…" to `max_chars` in all: the newest first given room, each
/// leaving the older ones up to [`ROOM_LEFT`] characters each.
pub fn latest(comments: &[Comment], n: usize, max_chars: usize) -> Vec<Line> {
    let flat: Vec<(&Comment, String)> = comments
        .iter()
        .rev()
        .take(n)
        .map(|comment| (comment, comment.text.split_whitespace().collect::<Vec<_>>().join(" ")))
        .collect();
    let mut left = max_chars;
    let mut lines: Vec<Line> = Vec::new();
    for (ix, (comment, text)) in flat.iter().enumerate() {
        if left == 0 {
            break;
        }
        let older: usize = flat[ix + 1..].iter().map(|(_, text)| text.chars().count().min(ROOM_LEFT)).sum();
        let room = left.saturating_sub(older).max(left.min(ROOM_LEFT));
        let text = cut(text, room);
        left = left.saturating_sub(text.chars().count());
        lines.push(Line { author: comment.author(), text, time: comment.time });
    }
    lines.reverse();
    lines
}

/// How much of an older comment [`latest`] keeps room for.
pub const ROOM_LEFT: usize = 40;

/// `text` cut to `max` characters, ending in "…" when cut.
pub fn cut(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let kept: String = text.chars().take(max.saturating_sub(1)).collect();
    format!("{}…", kept.trim_end())
}

/// "Comment on card/serra_angel.toml" for a change to comment files only
/// (several cards: "Comment on 3 cards"); `None` if other files changed.
pub fn describe_commit(root: &Path, files: &[String]) -> Option<String> {
    if files.is_empty() || !files.iter().all(|file| is_comment_file(file)) {
        return None;
    }
    let mut threads: Vec<&str> = files
        .iter()
        .filter_map(|file| file.strip_prefix(&format!("{DIR}/"))?.rsplit_once('/').map(|(id, _)| id))
        .collect();
    threads.sort();
    threads.dedup();
    match threads.as_slice() {
        [id] => {
            let card = card_ids::card_path(root, id)
                .map(|path| crate::paths::rel(root, &path))
                .unwrap_or_else(|| format!("{}/{id}.toml", crate::folders::cards_dir_name(root)));
            Some(format!("Comment on {card}"))
        }
        many => Some(format!("Comment on {} cards", many.len())),
    }
}

#[cfg(test)]
#[path = "reviews_tests.rs"]
mod tests;
