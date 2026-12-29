//! A deal and a game are drawn as of the set's version they were dealt
//! from, so editing the set never changes a draft or game in progress.
//!
//! The cards' own data is frozen in the draft or game file
//! ([`crate::draft::supply`], [`crate::game::setup`]); everything else a
//! card is drawn from stays in the set: its art (by its own `art` or
//! matched by name, `crate::art_versions`), its finished image, the card
//! template (`template/` over the built-in one), `set.toml` (set symbol,
//! code, language, card types) and the keywords' reminder text. So a deal
//! records the history commit it was dealt from ([`crate::draft::Deal::commit`],
//! [`crate::game::Game::commit`] and [`crate::game::Game::set_commits`]),
//! and [`Frozen`] draws from that commit:
//!
//! - **Pinning** ([`pin`]): when a draft is dealt or a game starts, the
//!   files its cards depend on that the history hasn't recorded yet are
//!   committed first, alone, as the editor would commit them anyway, and
//!   the newest commit is kept. A shared set's files held back by a sync
//!   conflict are never committed: the cards follow those live. Pinning
//!   never fails the deal; an older or unpinned deal is drawn live, as
//!   before ([`Frozen::unpinned_reason`]).
//! - **Live while nothing changed**: drawing the cards reads the live
//!   folder as long as none of their files differ from the commit (`git
//!   diff` and the untracked files, plus where each face's art resolves
//!   by name). That is the usual case, a draft being played: nothing is
//!   written.
//! - **Snapshots**: once one of those files differs (the art file is
//!   painted over, the template or `set.toml` or a keyword is edited), the
//!   files the cards need are written as they were at the commit to
//!   `<set>/.mtg/snapshots/<commit>/` ([`snapshot::DIR`]: `.mtg/` is never
//!   recorded or synced), and the cards are drawn from there with the set
//!   settings read there. Rendering takes one folder, so a snapshot is a
//!   complete one for its cards: the changed files from the history, the
//!   unchanged ones copied from the live folder (a clone on APFS; a copy
//!   elsewhere, never a link, so editing a live file can't reach into it)
//!   and kept only when they hash to the commit's version. Only what the
//!   cards use is there: each face's art as drawn (not its other
//!   versions), finished images, symbols, and the set's settings and
//!   template folders. Snapshots of one commit are shared. Nothing
//!   planted in the set is followed or trusted (a set from GitHub may
//!   carry files under `.mtg/`): `.mtg` must be a folder of its own, a
//!   snapshot's folders are made one level at a time ([`dirs`]), a set
//!   whose repository records files under `.mtg/` gets no snapshots, and
//!   a process keeps only the files in a snapshot it can check
//!   ([`snapshot`]).
//! - **Pruning** ([`snapshot::prune`]), whenever a snapshot is written: a
//!   snapshot no draft or game of the set names goes, and so does one
//!   unused for 30 days; past 1 GiB in all, the least recently used go
//!   first. A snapshot is only a copy of the history, written again when
//!   needed (a constructed game's, which the set's files don't name).
//! - **Partial clones** (a set opened from GitHub): old versions are
//!   downloaded in one fetch; offline, the live file stands in, the note
//!   says so, and it is tried again the next time the draft opens.

mod dirs;
mod needs;
mod pin;
pub mod snapshot;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Result, ensure};

use crate::history::{self, History};
use crate::{Card, SetMeta};
use needs::{Needs, Resolved};
use snapshot::Entry;

pub use pin::{PIN_WAIT, Pin, pin, pin_constructed, pin_within};

/// Checks a commit id read from a draft or game file, which may come from
/// another clone and is passed to git: a full hexadecimal object id
/// (SHA-1 or SHA-256), lowercase as git writes it.
pub fn validate(commit: &str) -> Result<()> {
    let hex = commit.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    ensure!(matches!(commit.len(), 40 | 64) && hex, "Invalid set version: not a commit id");
    Ok(())
}

/// Checks the files a deal or game follows live, from a file another
/// clone may have written: few, and each a path inside the set.
pub fn valid_live(live: &[String]) -> bool {
    let inside =
        |path: &str| !path.contains(['\\', ':', '\0']) && path.split('/').all(|p| !matches!(p, "" | "." | ".."));
    live.len() <= 1000 && live.iter().all(|path| path.len() <= 400 && inside(path))
}

/// How every note of a deal or game that isn't pinned starts
/// ([`Frozen::unpinned_reason`]).
pub const NOT_PINNED: &str = "Not pinned to a set version";

/// `NOT_PINNED: why`.
fn unpinned(why: impl std::fmt::Display) -> String {
    format!("{NOT_PINNED}: {why}")
}

/// The history of the set at `root` to read a version from, never made
/// by reading, nor needing to write ([`History::open_existing`]); why not
/// when there is none.
fn history_of(root: &Path) -> Result<History, String> {
    let app_history = root.join(history::APP_DIR).join("history.git").join("HEAD");
    if !history::is_shared(root) && !app_history.is_file() {
        return Err(unpinned("this set has no history."));
    }
    History::open_existing(root).map_err(|err| unpinned(format!("this set's history can't be read ({err:#}).")))
}

/// The largest card file read from an old version: anything larger
/// isn't a card.
const MAX_CARD_BYTES: u64 = 1 << 20;

/// The card files at a commit whose files are `tree`, each with its
/// path, as the card folder held them (hidden files left out); an error
/// when one couldn't be read (a partial clone offline).
fn card_files_at(history: &History, tree: &[Entry]) -> Result<Vec<(String, Card)>> {
    let dir = needs::folder_at(
        tree.iter().map(|entry| entry.path.as_str()),
        crate::folders::CARDS_DIR,
        crate::folders::LEGACY_CARDS_DIR,
    );
    let files: Vec<&Entry> = tree
        .iter()
        .filter(|entry| needs::under(&entry.path, &dir) && entry.path.ends_with(".toml"))
        .filter(|entry| !entry.path[dir.len() + 1..].split('/').any(|part| part.starts_with('.')))
        .collect();
    let texts = snapshot::read_files(history, &files, MAX_CARD_BYTES)?;
    let unread = texts.iter().filter(|got| matches!(got, snapshot::Got::Missing)).count();
    ensure!(unread == 0, "{unread} card files of that version aren't downloaded yet");
    Ok(files
        .into_iter()
        .zip(texts)
        .filter_map(|(entry, got)| match got {
            snapshot::Got::Bytes(text) => {
                Some((entry.path.clone(), Card::from_toml(&String::from_utf8_lossy(&text)).ok()?))
            }
            // Larger than any card: not one.
            _ => None,
        })
        .collect())
}

/// The set's own cards at `root` as commit `commit` had them, by id
/// ([`crate::card_ids`]), frozen as a game keeps them
/// ([`crate::game::setup::set`] of that version): read through the
/// history in one go, without writing anything.
pub fn set_cards_at(root: &Path, commit: &str) -> Result<std::collections::BTreeMap<String, Card>> {
    validate(commit)?;
    let history = history_of(root).map_err(anyhow::Error::msg)?;
    ensure!(snapshot::has_commit(&history, commit), "Version {} isn't in this set's history", &commit[..8]);
    let tree = snapshot::tree(&history, commit)?;
    let files = card_files_at(&history, &tree)?;
    let Some((first, _)) = files.first() else { return Ok(Default::default()) };
    let dir = first.split('/').next().unwrap_or_default();
    let paths: Vec<PathBuf> = files.iter().map(|(path, _)| root.join(path)).collect();
    let ids = crate::card_ids::ids_of(&root.join(dir), &paths);
    let mut by_path: std::collections::HashMap<PathBuf, Card> =
        files.into_iter().map(|(path, card)| (root.join(path), card)).collect();
    Ok(ids.into_iter().filter_map(|id| Some((id.id, crate::game::setup::freeze(by_path.remove(&id.path)?)))).collect())
}

/// The cards' commit and what they need from it.
struct Pinned {
    commit: String,
    /// Files followed live though pinned ([`Pin::live`]).
    live: Vec<String>,
    history: History,
    needs: Needs,
    at_commit: Resolved,
    /// The files a snapshot holds.
    entries: Vec<Entry>,
    /// Every file of the version, by path, with its object id: what
    /// other apps' drafts and games may have in the same snapshot.
    all: std::collections::HashMap<String, String>,
}

/// Where a pinned draft's or game's cards are drawn from: the live set, or
/// its snapshot when the set changed since ([`self`]). Cheap to clone.
#[derive(Clone, Debug)]
pub struct Frozen {
    live: PathBuf,
    pin: Option<Arc<Pinned>>,
    snapshot: Option<PathBuf>,
    /// Keeps the snapshot from being pruned while this is drawn from.
    in_use: Option<Arc<snapshot::InUse>>,
    set: SetMeta,
    note: Option<String>,
}

impl Frozen {
    /// The live set at `root`, for cards that aren't pinned.
    pub fn live(root: &Path) -> Frozen {
        Frozen {
            live: root.to_path_buf(),
            pin: None,
            snapshot: None,
            in_use: None,
            set: crate::project::load_set(root).unwrap_or_default(),
            note: None,
        }
    }

    /// The cards of `draft` in the set at `root`.
    pub fn for_draft(root: &Path, draft: &crate::draft::Draft) -> Frozen {
        let deal = &draft.deal;
        let cards = deal.cards.values().chain(deal.basics.values());
        Self::for_cards_live(root, deal.commit.as_deref(), &deal.live, cards)
    }

    /// The cards of a limited game, kept in the set at `root`.
    pub fn for_game(root: &Path, game: &crate::game::Game) -> Frozen {
        Self::for_cards_live(root, game.commit.as_deref(), &game.live, game.cards.values())
    }

    /// The cards of a constructed game from the set `code` (stemmed
    /// `~set/<code>/…`), whose folder is `root`.
    pub fn for_constructed(root: &Path, code: &str, game: &crate::game::Game) -> Frozen {
        let prefix = format!("{}set/{code}/", crate::game::SYNTHETIC);
        let cards = game.cards.iter().filter(|(stem, _)| stem.starts_with(&prefix)).map(|(_, card)| card);
        Self::for_cards(root, game.set_commits.get(code).map(String::as_str), cards)
    }

    /// `cards` of the set at `root` as of `commit`; live without one.
    pub fn for_cards<'a>(root: &Path, commit: Option<&str>, cards: impl IntoIterator<Item = &'a Card>) -> Frozen {
        Self::for_cards_live(root, commit, &[], cards)
    }

    /// [`Self::for_cards`], with the files in `live` followed live
    /// ([`Pin::live`]).
    pub fn for_cards_live<'a>(
        root: &Path,
        commit: Option<&str>,
        live: &[String],
        cards: impl IntoIterator<Item = &'a Card>,
    ) -> Frozen {
        let pin = match commit.map(|commit| Pinned::open(root, commit, live, cards)) {
            Some(Ok(pin)) => pin,
            Some(Err(reason)) => return Frozen { note: Some(reason), ..Frozen::live(root) },
            None => {
                return Frozen { note: Some(unpinned("its cards show the set as it is now.")), ..Frozen::live(root) };
            }
        };
        let mut frozen = Frozen {
            live: root.to_path_buf(),
            pin: Some(Arc::new(pin)),
            snapshot: None,
            in_use: None,
            set: SetMeta::default(),
            note: None,
        };
        frozen.check(true);
        frozen
    }

    /// The folder to draw the cards from: the live set, or the snapshot.
    pub fn root(&self) -> &Path {
        self.snapshot.as_deref().unwrap_or(&self.live)
    }

    /// The set settings to draw and describe the cards with: `set.toml`
    /// and the keywords as of the commit.
    pub fn set(&self) -> &SetMeta {
        &self.set
    }

    /// The commit the cards are pinned to.
    pub fn commit(&self) -> Option<&str> {
        self.pin.as_ref().map(|pin| pin.commit.as_str())
    }

    /// The snapshot drawn from, when the set changed since the commit.
    pub fn snapshot(&self) -> Option<&Path> {
        self.snapshot.as_deref()
    }

    /// Why the cards follow the live set, in whole or in part, as one
    /// line for the UI; `None` when they are drawn as dealt.
    pub fn unpinned_reason(&self) -> Option<&str> {
        self.note.as_deref()
    }

    /// Whether any of `changed` (paths the watcher reports, absolute) may
    /// change what the cards are drawn from.
    pub fn affected_by<'a>(&self, changed: impl IntoIterator<Item = &'a Path>) -> bool {
        let mut rel = changed.into_iter().filter_map(|path| crate::paths::try_rel(&self.live, path));
        match &self.pin {
            Some(pin) => rel.any(|path| {
                pin.at_commit.touches(&pin.needs, &path)
                    || pin.needs.art_version(&pin.at_commit.art_dir, &path)
                    || history::HELD == path
            }),
            // Unpinned, only the set settings are kept here.
            None => rel.any(|path| Resolved::default().touches(&Needs::default(), &path)),
        }
    }

    /// Looks again after the watcher saw `changed`, when that may matter
    /// ([`Self::affected_by`]); whether the folder or the settings to draw
    /// with may have changed.
    pub fn refresh<'a>(&mut self, changed: impl IntoIterator<Item = &'a Path>) -> bool {
        if !self.affected_by(changed) {
            return false;
        }
        self.check(false);
        true
    }

    /// Live or snapshot, as the set's files now compare with the commit.
    fn check(&mut self, retry: bool) {
        let Some(pin) = self.pin.clone() else {
            self.set = crate::project::load_set(&self.live).unwrap_or_default();
            return;
        };
        let short = &pin.commit[..8];
        self.note = None;
        self.snapshot = None;
        match pin.differs(&self.live) {
            Ok(false) => {}
            Ok(true) => match pin.materialize(&self.live, retry) {
                Ok((dir, written, in_use)) => {
                    let files = |n: usize| if n == 1 { "1 file".to_string() } else { format!("{n} files") };
                    let is = |n: usize| if n == 1 { "isn't" } else { "aren't" };
                    let mut notes = Vec::new();
                    let (fallbacks, unstorable) = (written.fallbacks.len(), written.unstorable.len());
                    if fallbacks > 0 && written.stalled {
                        notes.push(format!(
                            "{} of set version {short} stopped downloading from GitHub partway: shown as they \
                             are now, and downloaded again the next time this opens.",
                            files(fallbacks),
                        ));
                    } else if fallbacks > 0 {
                        notes.push(format!(
                            "{} of set version {short} {} downloaded yet and GitHub can't be reached: \
                             shown as they are now.",
                            files(fallbacks),
                            is(fallbacks),
                        ));
                    }
                    if unstorable > 0 {
                        let are = if unstorable == 1 { "is" } else { "are" };
                        notes.push(format!(
                            "{} of set version {short} can't be stored on this disk and {are} left out.",
                            files(unstorable)
                        ));
                    }
                    self.note = (!notes.is_empty()).then(|| notes.join(" "));
                    self.in_use = Some(Arc::new(in_use));
                    self.snapshot = Some(dir);
                }
                Err(err) => {
                    self.note = Some(unpinned(format!("version {short} couldn't be written ({err:#}).")));
                }
            },
            Err(err) => self.note = Some(unpinned(format!("couldn't compare the set with version {short} ({err:#})."))),
        }
        if self.snapshot.is_none() {
            self.in_use = None;
        }
        self.set = crate::project::load_set(self.root()).unwrap_or_default();
    }
}

impl std::fmt::Debug for Pinned {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pinned").field("commit", &self.commit).field("files", &self.entries.len()).finish()
    }
}

impl Pinned {
    /// `cards` pinned to `commit` in the set at `root`, or why not.
    fn open<'a>(
        root: &Path,
        commit: &str,
        live: &[String],
        cards: impl IntoIterator<Item = &'a Card>,
    ) -> Result<Pinned, String> {
        if validate(commit).is_err() {
            return Err(unpinned("the version it names isn't a valid commit id."));
        }
        let history = history_of(root)?;
        let short = &commit[..8];
        if !snapshot::has_commit(&history, commit) {
            return Err(unpinned(format!("version {short} isn't in this set's history.")));
        }
        let tree = snapshot::tree(&history, commit)
            .map_err(|err| unpinned(format!("version {short} can't be read ({err:#}).")))?;
        // Never downloaded here (this runs whenever a draft opens): in a
        // partial clone without it, the live `set.toml` says where the
        // symbol is, and the snapshot downloads the old one, if it can.
        let in_commit = tree.iter().any(|entry| entry.path == crate::project::SET_FILE);
        let set_toml = match snapshot::file_here(&history, commit, crate::project::SET_FILE) {
            Some(bytes) => Some(String::from_utf8_lossy(&bytes).into_owned()),
            None if in_commit => std::fs::read_to_string(root.join(crate::project::SET_FILE)).ok(),
            None => None,
        };
        let mut needs = Needs::new(cards);
        // A meld card's back held by another card: that card's file, and
        // its art for it, as the commit has them.
        let mut partners = Vec::new();
        if !needs.melds().is_empty()
            && let Ok(files) = card_files_at(&history, &tree)
        {
            partners = needs.partners(files.iter().map(|(path, card)| (path.as_str(), card)));
            let others: Vec<Card> = files.into_iter().map(|(_, card)| card).collect();
            let melded: Vec<Card> = needs
                .melds()
                .iter()
                .filter_map(|card| crate::faces::meld_result_among(card, others.iter().cloned()))
                .map(|(face, _)| face)
                .collect();
            for face in melded {
                needs.add_face(&face.name, face.art.as_deref());
            }
        }
        let mut at_commit = needs.at_commit(tree.iter().map(|entry| entry.path.as_str()), set_toml.as_deref());
        at_commit.partners = partners;
        let all = tree.iter().map(|entry| (entry.path.clone(), entry.oid.clone())).collect();
        let entries = tree.into_iter().filter(|entry| at_commit.reads(&needs, &entry.path)).collect();
        let live = live.iter().filter(|path| valid_live(std::slice::from_ref(path))).cloned().collect();
        Ok(Pinned { commit: commit.to_string(), live, history, needs, at_commit, entries, all })
    }

    /// Whether drawing the cards from the live folder at `root` would
    /// differ from the commit: a face's art resolves to another file, or
    /// a file they read changed. Held files don't count, nor those
    /// followed live: they're drawn as they are.
    fn differs(&self, root: &Path) -> Result<bool> {
        if self.needs.live(root).art != self.at_commit.art {
            return Ok(true);
        }
        let held = self.held(root);
        let changed = snapshot::changed_since(&self.history, &self.commit)?;
        Ok(changed.iter().any(|path| !held.contains(path) && self.at_commit.reads(&self.needs, path)))
    }

    /// The files drawn as they are: held back by a sync conflict, or
    /// followed live ([`Pin::live`]).
    fn held(&self, root: &Path) -> Vec<String> {
        history::held(root).into_iter().chain(self.live.iter().cloned()).collect()
    }

    /// Writes what the snapshot lacks; its folder and the files that
    /// stand in for old versions. Prunes the set's snapshots when it
    /// wrote any.
    fn materialize(&self, root: &Path, retry: bool) -> Result<(PathBuf, snapshot::Written, snapshot::InUse)> {
        ensure!(
            !snapshot::tracks_app_dir(&self.history)?,
            "this set's repository records files under .mtg/, where versions are kept"
        );
        dirs::snapshot_dir(root, &self.commit)?;
        // In use from now, in every app, so no one prunes it while it is
        // written or drawn from; made again if a prune just removed it.
        let in_use = snapshot::hold(root, &self.commit)?;
        let dir = dirs::snapshot_dir(root, &self.commit)?;
        // Another app writing there finishes first.
        let _writing = snapshot::writing(root, &self.commit)?;
        snapshot::touch(root, &self.commit);
        let entries: Vec<&Entry> = self.entries.iter().collect();
        let folders = [self.at_commit.art_dir.as_str(), self.at_commit.cards_dir.as_str()];
        let held = self.held(root);
        let written = snapshot::materialize(&self.history, root, &dir, &entries, &self.all, &held, &folders, retry)?;
        if written.files > 0 {
            snapshot::prune(root, &[&self.commit]);
        }
        Ok((dir, written, in_use))
    }
}

#[cfg(test)]
mod tests;
#[cfg(all(test, unix))]
mod tests_download;
#[cfg(test)]
mod tests_entries;
#[cfg(all(test, unix))]
mod tests_links;
#[cfg(test)]
mod tests_partial;
#[cfg(test)]
mod tests_pin;
#[cfg(test)]
mod tests_prune;
#[cfg(test)]
mod tests_small;
#[cfg(test)]
mod tests_snapshot;
