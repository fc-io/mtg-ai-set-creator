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
//!   template folders. Snapshots of one commit are shared.
//! - **Pruning** ([`snapshot::prune`]), whenever a snapshot is written: a
//!   snapshot no draft or game of the set names goes, and so does one
//!   unused for 30 days; past 1 GiB in all, the least recently used go
//!   first. A snapshot is only a copy of the history, written again when
//!   needed (a constructed game's, which the set's files don't name).
//! - **Partial clones** (a set opened from GitHub): old versions are
//!   downloaded in one fetch; offline, the live file stands in, the note
//!   says so, and it is tried again the next time the draft opens.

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

pub use pin::{Pin, pin, pin_constructed};

/// Checks a commit id read from a draft or game file, which may come from
/// another clone and is passed to git: a full hexadecimal object id
/// (SHA-1 or SHA-256), lowercase as git writes it.
pub fn validate(commit: &str) -> Result<()> {
    let hex = commit.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    ensure!(matches!(commit.len(), 40 | 64) && hex, "Invalid set version: not a commit id");
    Ok(())
}

/// What a deal or game says when it isn't pinned.
const UNPINNED: &str =
    "Not pinned to a version of the set: its cards show the set's art, template and settings as they are now.";

/// The cards' commit and what they need from it.
struct Pinned {
    commit: String,
    history: History,
    needs: Needs,
    at_commit: Resolved,
    /// The files a snapshot holds.
    entries: Vec<Entry>,
}

/// Where a pinned draft's or game's cards are drawn from: the live set, or
/// its snapshot when the set changed since ([`self`]). Cheap to clone.
#[derive(Clone, Debug)]
pub struct Frozen {
    live: PathBuf,
    pin: Option<Arc<Pinned>>,
    snapshot: Option<PathBuf>,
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
            set: crate::project::load_set(root).unwrap_or_default(),
            note: None,
        }
    }

    /// The cards of `draft` in the set at `root`.
    pub fn for_draft(root: &Path, draft: &crate::draft::Draft) -> Frozen {
        Self::for_cards(root, draft.deal.commit.as_deref(), draft.deal.cards.values())
    }

    /// The cards of a limited game, kept in the set at `root`.
    pub fn for_game(root: &Path, game: &crate::game::Game) -> Frozen {
        Self::for_cards(root, game.commit.as_deref(), game.cards.values())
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
        let pin = match commit.map(|commit| Pinned::open(root, commit, cards)) {
            Some(Ok(pin)) => pin,
            Some(Err(reason)) => return Frozen { note: Some(reason), ..Frozen::live(root) },
            None => return Frozen { note: Some(UNPINNED.into()), ..Frozen::live(root) },
        };
        let mut frozen = Frozen {
            live: root.to_path_buf(),
            pin: Some(Arc::new(pin)),
            snapshot: None,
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
                Ok((dir, fallbacks)) => {
                    if !fallbacks.is_empty() {
                        self.note = Some(format!(
                            "{} {} of the set's version {short} {} downloaded yet and GitHub can't be reached: \
                             shown as they are now.",
                            fallbacks.len(),
                            if fallbacks.len() == 1 { "file" } else { "files" },
                            if fallbacks.len() == 1 { "isn't" } else { "aren't" },
                        ));
                    }
                    self.snapshot = Some(dir);
                }
                Err(err) => {
                    self.note = Some(format!("Couldn't write the set's version {short}: {err:#}. {UNPINNED}"));
                }
            },
            Err(err) => self.note = Some(format!("Couldn't compare the set with its version {short}: {err:#}")),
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
    fn open<'a>(root: &Path, commit: &str, cards: impl IntoIterator<Item = &'a Card>) -> Result<Pinned, String> {
        let unreadable = |what: String| format!("{what} {UNPINNED}");
        if validate(commit).is_err() {
            return Err(unreadable("Its version of the set isn't a valid commit id.".into()));
        }
        // Reading never makes a history.
        let app_history = root.join(history::APP_DIR).join("history.git").join("HEAD");
        if !history::is_shared(root) && !app_history.is_file() {
            return Err(unreadable("The set has no history to read its version from.".into()));
        }
        let history =
            History::open(root).map_err(|err| unreadable(format!("The set's history can't be read: {err:#}.")))?;
        let short = &commit[..8];
        if !snapshot::has_commit(&history, commit) {
            return Err(unreadable(format!("Its version of the set ({short}) isn't in this set's history.")));
        }
        let tree = snapshot::tree(&history, commit)
            .map_err(|err| unreadable(format!("The set's version {short} can't be read: {err:#}.")))?;
        let set_toml = history.file_at(commit, crate::project::SET_FILE).ok().flatten();
        let set_toml = set_toml.map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
        let needs = Needs::new(cards);
        let at_commit = needs.at_commit(tree.iter().map(|entry| entry.path.as_str()), set_toml.as_deref());
        let entries = tree.into_iter().filter(|entry| at_commit.reads(&needs, &entry.path)).collect();
        Ok(Pinned { commit: commit.to_string(), history, needs, at_commit, entries })
    }

    /// Whether drawing the cards from the live folder at `root` would
    /// differ from the commit: a face's art resolves to another file, or
    /// a file they read changed. Held files don't count: they're live.
    fn differs(&self, root: &Path) -> Result<bool> {
        if self.needs.live(root).art != self.at_commit.art {
            return Ok(true);
        }
        let held = history::held(root);
        let changed = snapshot::changed_since(&self.history, &self.commit)?;
        Ok(changed.iter().any(|path| !held.contains(path) && self.at_commit.reads(&self.needs, path)))
    }

    /// Writes what the snapshot lacks; its folder and the files that
    /// stand in for old versions. Prunes the set's snapshots when it
    /// wrote any.
    fn materialize(&self, root: &Path, retry: bool) -> Result<(PathBuf, Vec<String>)> {
        let dir = root.join(snapshot::DIR).join(&self.commit);
        let entries: Vec<&Entry> = self.entries.iter().collect();
        let dirs = [self.at_commit.art_dir.as_str(), self.at_commit.cards_dir.as_str()];
        let held = history::held(root);
        let written = snapshot::materialize(&self.history, root, &dir, &entries, &held, &dirs, retry)?;
        snapshot::touch(&dir);
        if written.files > 0 {
            snapshot::prune(root, &[&self.commit]);
        }
        Ok((dir, written.fallbacks))
    }
}

#[cfg(test)]
mod tests;
