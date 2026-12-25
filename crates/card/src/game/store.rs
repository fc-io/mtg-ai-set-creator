//! One versioned file per game, `games/<id>.json` in the set's work tree,
//! beside `drafts/`. The log holds both hands and library orders: anyone
//! who can read the set can read them. Fields a newer version added are
//! kept ([`super::Extra`]) and count as part of the game here: a save
//! that would drop or change them is refused like a rewritten entry.
use super::{Game, SYNTHETIC, validate as check};
use crate::Card;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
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
    let upper = id.to_ascii_uppercase();
    let device = matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (upper.len() == 4 && upper.as_bytes()[3].is_ascii_digit() && matches!(&upper[..3], "COM" | "LPT"));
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
    ensure!(!meta.is_symlink(), "Game history cannot use symbolic links");
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        ensure!(meta.file_attributes() & 0x400 == 0, "Game history cannot use reparse points");
    }
    Ok(Some(meta))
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

/// Newest first. A broken or newer-format log is an error, not a missing game.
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

/// The log on disk only ever grows: a save that would drop or rewrite an
/// entry another window recorded is refused. Closing or reopening the
/// game ([`Game::closed`]) is the one other change a save may make: it
/// flips either way, as the players choose.
pub fn save(root: &Path, g: &Game) -> Result<()> {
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
        fs::create_dir(&dir)?;
    }
    let path = dir.join(format!("{}.json", g.id));
    if let Some(old) = read_file(&path, &g.id).with_context(|| format!("Cannot replace {DIR}/{}.json", g.id))? {
        let same = g.seed == old.seed
            && g.first == old.first
            && g.players == old.players
            && g.cards == old.cards
            && g.keywords == old.keywords
            && g.origin == old.origin
            && g.commit == old.commit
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
    let result = (|| {
        file.write_all(&bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, &path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result.with_context(|| format!("Cannot save {DIR}/{}.json", g.id))
}
