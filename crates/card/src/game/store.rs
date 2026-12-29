//! One versioned file per game, `games/<id>.json` in the set's work tree,
//! beside `drafts/`. The log holds both hands and library orders: anyone
//! who can read the set can read them. Fields a newer version added are
//! kept ([`super::Extra`]) and count as part of the game here: a save
//! that would drop or change them is refused like a rewritten entry.
use super::{Game, SYNTHETIC, validate as check};
use crate::Card;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{ErrorKind, Read, Write};
use std::path::Path;

pub use crate::draft::store::new_id;

pub const DIR: &str = "games";
const VERSION: u32 = 1;
// A shared set may contain arbitrary files. Bound reads, including files
// that grow after the metadata check, and never write one we can't read.
const MAX_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record<T> {
    version: u32,
    game: T,
}

fn check_id(id: &str) -> Result<()> {
    ensure!(
        (1..=96).contains(&id.len()) && id.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-')),
        "Invalid game ID"
    );
    // These are devices even with a .json extension on Windows.
    let device = crate::platform::is_device_name(id);
    ensure!(!device, "Reserved game ID: {id}");
    Ok(())
}

fn relative(s: &str) -> bool {
    !s.contains(['\\', ':', '\0']) && s.split('/').all(|part| !matches!(part, "" | "." | ".."))
}

/// Every image a card names is inside the set (or left blank).
pub(super) fn images_inside(card: &Card) -> bool {
    let art = card.art.iter().chain(&card.card_image).chain(card.faces.iter().filter_map(|f| f.art.as_ref()));
    art.into_iter().all(|path| path.is_empty() || relative(path))
}

fn validate(g: &Game) -> Result<()> {
    // Made-up tokens in the log are checked there too.
    check(g)?;
    // Frozen cards are rendered, and their stems can be opened in the
    // editor. Don't take paths outside the set from another clone.
    for (stem, card) in &g.cards {
        ensure!(relative(stem.strip_prefix(SYNTHETIC).unwrap_or(stem)), "Invalid card path in game");
        ensure!(images_inside(card), "Invalid image path for {stem} in game");
    }
    // Set versions are passed to git.
    g.commit.iter().chain(g.set_commits.values()).try_for_each(|commit| crate::frozen::validate(commit))?;
    ensure!(crate::frozen::valid_live(&g.live), "Invalid live files in game");
    let codes = g.set_commits.keys().all(|code| (1..=32).contains(&code.len()));
    ensure!(codes && g.set_commits.len() <= 64, "Invalid set versions in game");
    Ok(())
}

/// Don't follow links in a checked out set, even dangling ones.
fn metadata(path: &Path) -> Result<Option<fs::Metadata>> {
    let meta = match path.symlink_metadata() {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        result => result?,
    };
    // A symbolic link or a junction; a OneDrive file is fine.
    ensure!(!crate::platform::is_link(&meta), "Game history cannot use symbolic links");
    Ok(Some(meta))
}

/// Whether the game file at `path` is gone: not found, and only that. A
/// link there, or a failure to look (a `games` that is a file: "not a
/// directory"), is the error it is, a failed save, never a deleted game.
pub(crate) fn is_gone(path: &Path) -> Result<bool> {
    Ok(metadata(path)?.is_none())
}

fn directory_exists(dir: &Path) -> Result<bool> {
    let Some(meta) = metadata(dir)? else { return Ok(false) };
    ensure!(meta.is_dir(), "Expected a games directory");
    Ok(true)
}

fn read_file(path: &Path, id: &str) -> Result<Option<Game>> {
    let Some(meta) = metadata(path)? else { return Ok(None) };
    ensure!(meta.is_file(), "Expected a regular game file");
    ensure!(meta.len() <= MAX_BYTES, "Game exceeds the 16 MiB limit");
    let mut bytes = Vec::new();
    File::open(path)?.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= MAX_BYTES, "Game exceeds the 16 MiB limit");
    let Record { version, game }: Record<Game> = serde_json::from_slice(&bytes)?;
    ensure!(version == VERSION, "Unsupported game history version {version}");
    ensure!(game.id == id, "Game ID does not match the file name");
    validate(&game)?;
    Ok(Some(game))
}

pub fn read(root: &Path, id: &str) -> Result<Game> {
    check_id(id)?;
    let dir = root.join(DIR);
    ensure!(directory_exists(&dir)?, "No games directory");
    read_file(&dir.join(format!("{id}.json")), id)
        .with_context(|| format!("Cannot read {DIR}/{id}.json"))?
        .with_context(|| format!("Missing {DIR}/{id}.json"))
}

/// A file in a `games/` folder (a set's or the Play library's) that
/// doesn't read ([`report`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrokenFile {
    /// Relative to the folder `games/` is in: `games/x.json`.
    pub file: String,
    pub error: String,
}

/// A `games/` folder's games ([`report`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GamesReport {
    /// Newest first.
    pub games: Vec<Game>,
    /// The files that don't read, by name: shown, not fatal.
    pub broken: Vec<BrokenFile>,
}

/// Every game in `root`'s `games/` that reads ([`read`]), newest first,
/// and each file that doesn't with why: one broken file (a newer
/// version's, a hand edit, a half-synced copy) never hides the rest, as it
/// does for [`load`]. Hidden files (a save under way) and other files are
/// left out. For a list to show; never an error.
pub fn report(root: &Path) -> GamesReport {
    let mut report = GamesReport::default();
    let dir = root.join(DIR);
    let broken = |file: String, error: String| BrokenFile { file, error };
    let entries = match dir.symlink_metadata() {
        Err(err) if err.kind() == ErrorKind::NotFound => return report,
        Ok(meta) if meta.is_dir() => fs::read_dir(&dir),
        Ok(_) => Err(std::io::Error::other("it isn't a folder")),
        Err(err) => Err(err),
    };
    let entries = match entries {
        Ok(entries) => entries,
        Err(err) => {
            report.broken.push(broken(DIR.to_owned(), format!("Can't list {DIR}: {err}")));
            return report;
        }
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            let file = format!("{DIR}/{}", name.to_string_lossy());
            report.broken.push(broken(file, "Its file name isn't UTF-8.".into()));
            continue;
        };
        let Some(id) = name.strip_suffix(".json").filter(|_| !name.starts_with('.')) else { continue };
        match read(root, id) {
            Ok(game) => report.games.push(game),
            Err(err) => report.broken.push(broken(format!("{DIR}/{id}.json"), format!("{err:#}"))),
        }
    }
    report.games.sort_unstable_by(|a, b| b.id.cmp(&a.id));
    report.broken.sort_by(|a, b| a.file.cmp(&b.file));
    report
}

/// Newest first. A broken or newer-format log is an error, not a missing
/// game: for reading every game or none; [`report`] lists what reads.
pub fn load(root: &Path) -> Result<Vec<Game>> {
    let dir = root.join(DIR);
    if !directory_exists(&dir)? {
        return Ok(Vec::new());
    }
    let mut games = Vec::new();
    for entry in fs::read_dir(dir)? {
        let name = entry?.file_name();
        if !name.as_encoded_bytes().ends_with(b".json") {
            continue;
        }
        let id = name.to_str().and_then(|s| s.strip_suffix(".json")).context("Game file name is not UTF-8")?;
        games.push(read(root, id)?);
    }
    games.sort_unstable_by(|a, b| b.id.cmp(&a.id));
    Ok(games)
}

/// A game saved with [`save_existing`] whose file isn't there any more:
/// deleted (moved to an archive) in another window, or by a sync.
#[derive(Debug)]
pub struct Gone;

impl std::fmt::Display for Gone {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the game's file was deleted")
    }
}

impl std::error::Error for Gone {}

/// [`save`] of a game already saved before: refused with [`Gone`] when its
/// file isn't there any more, so a move or a flag saved after the game
/// was deleted never brings it back.
pub fn save_existing(root: &Path, g: &Game) -> Result<()> {
    save_with(root, g, true, None)
}

/// The log on disk only ever grows: a save that would drop or rewrite an
/// entry another window recorded is refused. A normal save may close or
/// reopen a game, but cannot undo a rename made in another window.
pub fn save(root: &Path, g: &Game) -> Result<()> {
    save_with(root, g, false, None)
}

/// A game still being played, as Active Games lists it; none for one closed
/// or decided.
fn active_label(game: &Game) -> Option<String> {
    if game.closed {
        return None;
    }
    let state = game.state().ok()?;
    if state.loser.is_some() {
        return None;
    }
    Some(format!("{} · Turn {}", game.display_name(), state.turn))
}

/// The unfinished games of `root` (a set or the Play library), by ID with
/// their name and turn. One that doesn't read is left out.
pub fn active(root: &Path) -> BTreeMap<String, String> {
    let games = report(root).games.into_iter();
    games.filter_map(|game| active_label(&game).map(|name| (game.id, name))).collect()
}

/// [`active`]'s entry for the game `id` alone: none when it isn't there,
/// doesn't read, or is over.
pub fn active_name(root: &Path, id: &str) -> Option<String> {
    read(root, id).ok().as_ref().and_then(active_label)
}

/// Sets the name a game is shown by, without moving its file or touching
/// its log. Blank restores the matchup. Whether the file changed.
pub fn set_name(root: &Path, id: &str, name: &str) -> Result<bool> {
    let name = name.trim();
    ensure!(!name.chars().any(char::is_control), "Use a single line for the game name.");
    ensure!(name.chars().count() <= 80, "Use at most 80 characters for the game name.");
    let name = (!name.is_empty()).then(|| name.to_owned());
    let game = read(root, id)?;
    if game.custom_name == name {
        return Ok(false);
    }
    rename(root, &game, name)?;
    Ok(true)
}

/// Rename just this version of a saved game, never an older snapshot of the table.
pub(crate) fn rename(root: &Path, before: &Game, name: Option<String>) -> Result<()> {
    let mut renamed = before.clone();
    renamed.custom_name = name;
    save_with(root, &renamed, true, Some(before))
}

fn save_with(root: &Path, g: &Game, existing: bool, rename_from: Option<&Game>) -> Result<()> {
    check_id(&g.id)?;
    let mut bytes = serde_json::to_vec_pretty(&Record { version: VERSION, game: g })?;
    bytes.push(b'\n');
    ensure!(bytes.len() as u64 <= MAX_BYTES, "Game exceeds the 16 MiB limit");
    // Check what a reader will get back, not what is in memory (serde
    // skips some fields, such as a card's type catalog): it must load,
    // and it is what the log on disk is compared with.
    let Record { game: written, .. }: Record<Game> = serde_json::from_slice(&bytes)?;
    validate(&written)?;
    let g = &written;
    let dir = root.join(DIR);
    if !directory_exists(&dir)? {
        // A game saved before whose whole folder is gone: refused, nothing made.
        if existing {
            return Err(Gone.into());
        }
        fs::create_dir(&dir)?;
    }
    let path = dir.join(format!("{}.json", g.id));
    let old = read_file(&path, &g.id).with_context(|| format!("Cannot replace {DIR}/{}.json", g.id))?;
    if existing && old.is_none() {
        return Err(Gone.into());
    }
    if let Some(old) = old {
        let same = rename_from.map_or_else(|| old.custom_name == g.custom_name, |before| *before == old)
            && g.seed == old.seed
            && g.first == old.first
            && g.players == old.players
            && g.cards == old.cards
            && g.keywords == old.keywords
            && g.origin == old.origin
            && g.commit == old.commit
            && g.live == old.live
            && g.set_commits == old.set_commits;
        ensure!(
            same && g.extra == old.extra && g.log.starts_with(&old.log) && g.reviews.starts_with(&old.reviews),
            "Game {} changed on disk; reopen it to avoid losing actions",
            g.id
        );
    }

    // create_new won't truncate a file through a planted temporary link.
    // *.partial is excluded from History even if the app stops mid-write.
    let tmp = dir.join(format!(".{}.partial", new_id()));
    let mut file = File::create_new(&tmp)?;
    let result = (|| -> Result<()> {
        file.write_all(&bytes)?;
        file.sync_all()?;
        drop(file);
        // Deleted in another window while this was written: dropped, not
        // brought back. Looked at again right before the rename.
        if existing && is_gone(&path)? {
            return Err(Gone.into());
        }
        Ok(fs::rename(&tmp, &path)?)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    match result {
        Err(err) if err.downcast_ref::<Gone>().is_some() => Err(err),
        result => result.with_context(|| format!("Cannot save {DIR}/{}.json", g.id)),
    }
}
