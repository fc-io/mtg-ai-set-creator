//! The open game's cards drawn as of the set versions it was pinned to
//! (`card::frozen`), as the draft view's are (`draft_view/frozen.rs`):
//! from the live set while nothing they are drawn from changed, else from
//! the snapshot of that commit. A limited game has its set's; a
//! constructed game one per set its cards come from (`~set/<CODE>/…`),
//! each card drawn from its own set's ([`GameView::card_root_of`]); added
//! basics and made-up tokens are drawn from the game's folder. Nothing
//! here runs git on the UI thread:
//!
//! - a new game is made, pinned and saved in the background
//!   ([`GameView::deal`]), "Dealing…" meanwhile, and opened then; past
//!   [`card::frozen::PIN_WAIT`] it is dealt unpinned;
//! - a game opened is drawn from the live sets until its [`Frozen`]s are
//!   read in the background, then from wherever they say;
//! - the watcher's changes are looked at again in the background.
//!
//! A game played with one draft's decks is pinned to the draft's commit,
//! with the set's tokens as of that commit and the draft's keywords
//! ([`NewGame`]), so its cards' text, art and template are one version.
use super::{GameView, Page};
use anyhow::Result;
use card::frozen::Frozen;
use card::game::{Game, Origin, SEATS, SYNTHETIC, setup, store};
use gpui_kit::*;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// The key of a limited game's own set among [`Pinned`]'s.
const OWN: &str = "";

/// Where the open game's cards are drawn from.
pub(super) struct Pinned {
    /// The open game's id, and its sets' [`Frozen`] once read: [`OWN`]
    /// for a limited game, each set code for a constructed one.
    of: Option<(String, Option<BTreeMap<String, Frozen>>)>,
    /// A constructed game's sets' folders by code, drawn from until read.
    folders: BTreeMap<String, PathBuf>,
    /// Bumped by each read, so one finishing late is dropped.
    generation: u64,
    /// A new game is being made ([`GameView::deal`]).
    dealing: bool,
    /// What the watcher saw change while the open game's versions were
    /// being read: looked at once they are read, rather than read again.
    pending: HashSet<PathBuf>,
    /// Asks the open game's reads to stop downloading old versions
    /// (`card::history::cancellable`): set when another game opens, or
    /// the view closes.
    stop: Arc<AtomicBool>,
    /// Tests only: deal in the background, as the app always does;
    /// otherwise a test deals at once and reads the table right after.
    #[cfg(test)]
    background: bool,
}

impl Default for Pinned {
    fn default() -> Self {
        Self {
            of: None,
            folders: BTreeMap::new(),
            generation: 0,
            dealing: false,
            pending: HashSet::new(),
            stop: Arc::new(AtomicBool::new(false)),
            #[cfg(test)]
            background: false,
        }
    }
}

impl Drop for Pinned {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// The set code of a constructed game's card stem: `SWE` of
/// `~set/SWE/bolt` ([`card::decks::stem_for`]).
fn code_of(stem: &str) -> Option<&str> {
    stem.strip_prefix(SYNTHETIC)?.strip_prefix("set/")?.split_once('/').map(|(code, _)| code)
}

/// A limited game to make off the UI thread: its decks are dealt; the
/// set's tokens and keywords, the pin and the save are [`Self::make`]'s.
pub(super) struct NewGame {
    pub root: PathBuf,
    pub seed: u64,
    pub first: usize,
    pub seats: [setup::Seat; SEATS],
    /// The set's tokens now.
    pub tokens: BTreeMap<String, card::Card>,
    pub origin: Option<Origin>,
    pub at: i64,
    /// When both decks come from one pinned draft: its commit, the files
    /// it follows live, and its keywords as dealt.
    pub draft: Option<(String, Vec<String>, BTreeMap<String, String>)>,
}

impl NewGame {
    /// The game, pinned and saved: to the draft's commit, with the
    /// tokens as of it (as of now if that version can't be read), when
    /// its decks are one pinned draft's; else to the set as it is now.
    /// Within [`card::frozen::PIN_WAIT`] in all, what dealing may wait:
    /// past it the tokens are the set's as it is now (a set from GitHub
    /// may have to download the version's), and a new pin gives up.
    pub(super) fn make(self) -> Result<Game> {
        let deadline = std::time::Instant::now() + card::frozen::PIN_WAIT;
        card::history::until(deadline, || self.make_by())
    }

    fn make_by(self) -> Result<Game> {
        let (tokens, keywords, pinned) = match self.draft {
            Some((commit, live, keywords)) => {
                let tokens = card::frozen::set_cards_at(&self.root, &commit)
                    .map(|cards| cards.into_iter().filter(|(_, c)| setup::is_token(c)).collect())
                    .unwrap_or(self.tokens);
                (tokens, keywords, Some((commit, live)))
            }
            None => (self.tokens, setup::keywords(&self.root), None),
        };
        let mut game = setup::new_game(self.seed, self.first, self.seats, tokens, keywords, self.origin, self.at)?;
        (game.commit, game.live) = match pinned {
            Some((commit, live)) => (Some(commit), live),
            None => {
                let pin = card::frozen::pin_within(&self.root, &game.cards, card::frozen::PIN_WAIT);
                (pin.commit(), pin.live())
            }
        };
        store::save(&self.root, &game)?;
        Ok(game)
    }
}

impl GameView {
    /// Makes a new game with `job` (pinned and saved), then opens it
    /// ([`Self::started`]). In the background with "Dealing…" meanwhile;
    /// if another game was opened before it finished, it is only listed.
    pub(super) fn deal(
        &mut self,
        job: impl FnOnce() -> Result<Game> + Send + 'static,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        if self.frozen.dealing {
            return Ok(());
        }
        #[cfg(test)]
        if !self.frozen.background {
            let game = job()?;
            return self.started(game, cx);
        }
        self.frozen.dealing = true;
        self.notice = "Dealing…".into();
        let task = cx.background_spawn(async move { job() });
        // `stop` (leaving the page, another game) bumps it: then the game
        // is only listed, and no bot of it moves unseen.
        let epoch = self.epoch;
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |v, cx| {
                v.frozen.dealing = false;
                v.notice.clear();
                match result {
                    Ok(game) if v.epoch == epoch && v.game.is_none() && v.page == Page::Home => {
                        if let Err(e) = v.started(game, cx) {
                            v.error = Some(format!("{e:#}"));
                        }
                    }
                    Ok(_) => v.refresh(),
                    Err(e) => v.error = Some(v.start_problem(&e)),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        Ok(())
    }

    /// Tests only: deal in the background from now on, as the app does.
    #[cfg(test)]
    pub(super) fn deal_in_background(&mut self) {
        self.frozen.background = true;
    }

    /// Whether a new game is being made: Start waits.
    pub(super) fn dealing(&self) -> bool {
        self.frozen.dealing
    }

    /// Reads where `game`'s cards are drawn from, in the background:
    /// they are drawn from the live sets until then.
    pub(super) fn load_frozen(&mut self, game: &Game, cx: &mut Context<Self>) {
        // The last game's reads stop downloading.
        self.frozen.stop.store(true, Ordering::Relaxed);
        self.frozen.stop = Arc::new(AtomicBool::new(false));
        self.frozen.pending.clear();
        self.frozen.generation += 1;
        self.frozen.of = Some((game.id.clone(), None));
        self.frozen.folders = match &self.library {
            Some(library) => {
                let (sets, _) = library.sets();
                game.cards
                    .keys()
                    .filter_map(|stem| Some((code_of(stem)?.to_owned(), sets.root_of_stem(stem)?.to_path_buf())))
                    .collect()
            }
            None => BTreeMap::new(),
        };
        let cards = Game {
            cards: game.cards.clone(),
            commit: game.commit.clone(),
            live: game.live.clone(),
            set_commits: game.set_commits.clone(),
            ..Game::default()
        };
        let (root, folders, limited) = (self.root.clone(), self.frozen.folders.clone(), self.library.is_none());
        let stop = self.frozen.stop.clone();
        let task = cx.background_spawn(async move {
            card::history::cancellable(stop, || {
                if limited {
                    return BTreeMap::from([(OWN.to_owned(), Frozen::for_game(&root, &cards))]);
                }
                folders.iter().map(|(code, path)| (code.clone(), Frozen::for_constructed(path, code, &cards))).collect()
            })
        });
        self.put_frozen(game.id.clone(), task, cx);
    }

    /// Takes `task`'s [`Frozen`]s for game `id` when it finishes, unless
    /// another game opened or another read started meanwhile.
    fn put_frozen(&mut self, id: String, task: Task<BTreeMap<String, Frozen>>, cx: &mut Context<Self>) {
        let generation = self.frozen.generation;
        cx.spawn(async move |this, cx| {
            let sets = task.await;
            this.update(cx, |v, cx| {
                if v.frozen.generation == generation && v.frozen.of.as_ref().is_some_and(|(of, _)| *of == id) {
                    v.frozen.of = Some((id, Some(sets)));
                    // What changed while they were read.
                    let pending = std::mem::take(&mut v.frozen.pending);
                    if !pending.is_empty() {
                        v.refresh_frozen(&pending, cx);
                    }
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// The [`Frozen`] the card `stem` is drawn with, once read: its set's
    /// in a constructed game; the game's own set's, if it is pinned, in a
    /// limited one.
    fn frozen_of(&self, stem: &str) -> Option<&Frozen> {
        let Some((_, Some(sets))) = &self.frozen.of else { return None };
        match code_of(stem) {
            Some(code) if self.library.is_some() => sets.get(code),
            _ => sets.get(OWN).filter(|frozen| frozen.commit().is_some()),
        }
    }

    /// The folder the card `stem` of the open game is drawn from: its
    /// set's snapshot or folder, else the game's folder.
    pub(super) fn card_root_of(&self, stem: &str) -> &Path {
        if let Some(frozen) = self.frozen_of(stem) {
            return frozen.root();
        }
        code_of(stem).and_then(|code| self.frozen.folders.get(code)).map_or(&self.root, PathBuf::as_path)
    }

    /// The set settings the card `stem` of the open game is drawn and
    /// described with.
    pub(super) fn card_set_of(&self, stem: &str) -> &card::SetMeta {
        self.frozen_of(stem).map_or(&self.set, Frozen::set)
    }

    /// The set settings the open game names its cards with: a limited
    /// game's set as pinned, else the game's folder's.
    pub(super) fn table_set(&self) -> &card::SetMeta {
        self.card_set_of(OWN)
    }

    /// Why the open game's cards, or some of them, follow their set as it
    /// is now, as one line: not pinned, or old files couldn't be read.
    /// Nothing until known.
    pub(super) fn frozen_note(&self) -> Option<String> {
        let Some((_, Some(sets))) = &self.frozen.of else { return None };
        sets.iter().find_map(|(code, frozen)| {
            let why = frozen.unpinned_reason()?;
            Some(if code == OWN { why.to_owned() } else { format!("{code}: {why}") })
        })
    }

    /// The watcher saw `paths` change: look again, in the background, if
    /// that may change what the open game's cards are drawn from.
    pub(super) fn refresh_frozen(&mut self, paths: &HashSet<PathBuf>, cx: &mut Context<Self>) {
        let Some((id, read)) = &self.frozen.of else { return };
        let Some(sets) = read else {
            // Still being read: looked at once read, never read twice at
            // once (each read may download the same old versions).
            self.frozen.pending.extend(paths.iter().cloned());
            return;
        };
        let changed =
            |frozen: &Frozen| frozen.commit().is_some() && frozen.affected_by(paths.iter().map(PathBuf::as_path));
        if !sets.values().any(changed) {
            return;
        }
        let (id, mut sets) = (id.clone(), sets.clone());
        let paths: Vec<PathBuf> = paths.iter().cloned().collect();
        self.frozen.generation += 1;
        let stop = self.frozen.stop.clone();
        let task = cx.background_spawn(async move {
            card::history::cancellable(stop, || {
                for frozen in sets.values_mut() {
                    frozen.refresh(paths.iter().map(PathBuf::as_path));
                }
            });
            sets
        });
        self.put_frozen(id, task, cx);
    }
}

#[cfg(test)]
mod tests;
