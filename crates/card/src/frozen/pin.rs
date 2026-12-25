//! Pinning a deal or a game to the set's history: what was dealt is
//! committed (if the history hasn't recorded it yet) and the commit's id
//! kept in the draft or game file ([`super`]).

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::Card;
use crate::game::{Game, SYNTHETIC};
use crate::history::{self, History};

use super::needs::Needs;

/// What [`pin`] did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pin {
    /// Pinned to `commit`, which holds every file the cards are drawn
    /// from as they were dealt, except the `held` ones (a shared set's
    /// files a sync conflict holds back, [`history::HELD`], are never
    /// committed) and the `live` ones (changes another app that has the
    /// set open hasn't recorded yet): the cards follow those files live.
    Pinned { commit: String, held: Vec<String>, live: Vec<String> },
    /// Not pinned, and why: the deal goes on as before pinning, its cards
    /// drawn from the live folder.
    Unpinned(String),
}

impl Pin {
    /// The commit pinned to.
    pub fn commit(&self) -> Option<String> {
        match self {
            Pin::Pinned { commit, .. } => Some(commit.clone()),
            Pin::Unpinned(_) => None,
        }
    }

    /// The files the cards follow live: changed in a set another app had
    /// open, not recorded ([`Pin::Pinned`]).
    pub fn live(&self) -> Vec<String> {
        match self {
            Pin::Pinned { live, .. } => live.clone(),
            Pin::Unpinned(_) => Vec::new(),
        }
    }
}

/// How long a new deal or game waits for [`pin_within`]: past it, it is
/// dealt unpinned. Five seconds in the app; in tests (this crate's, and
/// those of crates that turn on its `test-waits` feature for theirs, as
/// the app does) two minutes, so a test that means a pin to succeed never
/// fails because the machine is slow or loaded. A test that means a pin to
/// give up passes a short wait of its own.
pub const PIN_WAIT: Duration =
    if cfg!(any(test, feature = "test-waits")) { Duration::from_secs(120) } else { Duration::from_secs(5) };

/// How many times a pin records what changed, at most: while files keep
/// changing (art being painted), what the newest commit then lacks is
/// followed live ([`Pin::live`]).
pub(super) const TRIES: usize = 4;
const RETRY_AFTER: Duration = Duration::from_millis(150);

#[cfg(test)]
thread_local! {
    /// A test's pause between tries in place of [`RETRY_AFTER`], long
    /// enough that holding the editor's history across tries would show.
    pub(super) static RETRY_PAUSE: std::cell::Cell<Duration> = const { std::cell::Cell::new(RETRY_AFTER) };
}

fn retry_after() -> Duration {
    #[cfg(test)]
    return RETRY_PAUSE.with(std::cell::Cell::get);
    #[cfg(not(test))]
    RETRY_AFTER
}

/// Pins `cards` (stem to frozen card, as a deal or a game keeps them) to
/// the history of the set at `root`, never failing: the files their
/// drawing depends on (the cards' own files, their art as drawn and every
/// version of it, their finished images and symbols, `template/`,
/// `set.toml` and the files beside it, `keywords/`, `locales/`, `card
/// types/`) that changed since the last commit are committed first, alone
/// and described as the editor describes its commits ("Edit card/x.toml,
/// card art/X.png"), other changes left for the editor's next commit;
/// then the history's newest commit is the pin. A set an editor of this
/// app has open is committed through that editor's history, one commit
/// at a time with its own ([`history::shared`]); a set another app has
/// open ([`crate::set_lock::holder`]) isn't committed to at all: its
/// newest commit is the pin, and the changed files are followed live
/// ([`Pin::live`]). A set whose history can't be opened (no git, a
/// read-only folder) or written stays unpinned.
pub fn pin(root: &Path, cards: &BTreeMap<String, Card>) -> Pin {
    match try_pin(root, cards) {
        Ok(pin) => pin,
        Err(err) if format!("{err:#}").contains(history::TOO_LONG) => {
            Pin::Unpinned(super::unpinned("recording this version of the set took too long."))
        }
        Err(err) => {
            Pin::Unpinned(super::unpinned(format!("the set's history couldn't record this version ({err:#}).")))
        }
    }
}

/// [`pin`], giving up after `wait`: [`Pin::Unpinned`], with the git
/// command then running ended, along with what it started
/// ([`history::until`]), so nothing is left that could still record the
/// set. A commit it ends records nothing; what it would have recorded the
/// editor records anyway.
pub fn pin_within(root: &Path, cards: &BTreeMap<String, Card>, wait: Duration) -> Pin {
    if wait.is_zero() {
        return Pin::Unpinned(super::unpinned("recording this version of the set took too long."));
    }
    history::until(Instant::now() + wait, || pin(root, cards))
}

/// Takes `lock`, waiting for it no longer than the work's deadline
/// ([`history::deadline`]): past it, [`history::TOO_LONG`].
fn lock_until<T>(lock: &Mutex<T>) -> anyhow::Result<std::sync::MutexGuard<'_, T>> {
    loop {
        match lock.try_lock() {
            Ok(guard) => return Ok(guard),
            Err(std::sync::TryLockError::Poisoned(poisoned)) => return Ok(poisoned.into_inner()),
            Err(std::sync::TryLockError::WouldBlock) => {
                if history::deadline().is_some_and(|deadline| Instant::now() >= deadline) {
                    anyhow::bail!(history::TOO_LONG);
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }
}

/// The set's history as a pin uses it: the editor's, when an editor of
/// this app has the set open, locked only for each step, so the editor's
/// own uses of it (some on the UI thread) never wait long behind a pin,
/// and never taken but locked: it keeps this app's writers of the set's
/// repository one at a time, and a sync's merge (`sync::engine::integrate`)
/// reads `HEAD` and moves the branch while it holds it, so a commit in
/// between would be dropped; else one of its own, whose commits wait a
/// while for another writer's `index.lock`, one at a time with Play Mode's
/// other commits in this app (`play::COMMITS`).
enum Set {
    Editor(Arc<Mutex<History>>),
    Own(History),
}

impl Set {
    /// Runs `step` on the history, letting go of the editor's after it.
    fn with<T>(&self, step: impl FnOnce(&History) -> anyhow::Result<T>) -> anyhow::Result<T> {
        match self {
            Set::Editor(editor) => step(&*lock_until(editor)?),
            Set::Own(history) => {
                let _one = lock_until(&crate::play::COMMITS)?;
                history::wait_for_lock(|| step(history))
            }
        }
    }
}

fn try_pin(root: &Path, cards: &BTreeMap<String, Card>) -> anyhow::Result<Pin> {
    let set = match history::shared(root) {
        Some(editor) => Set::Editor(editor),
        None => Set::Own(History::open(root)?),
    };
    let foreign = matches!(set, Set::Own(_)) && crate::set_lock::holder(root).is_some();
    let needs = Needs::new(cards.values());
    let live = needs.live(root);
    // A changed file is a dealt card's when its path in the card folder,
    // or its name, is a dealt card's id (`card_ids`): no listing of every
    // card under the pin's deadline. Another card of the same name in
    // another folder may be recorded too, as the editor would anyway.
    let cards_dir = crate::folders::cards_dir_name(root);
    let dealt = |path: &str| {
        let Some(rel) = path.strip_prefix(cards_dir).and_then(|rest| rest.strip_prefix('/')) else { return false };
        let Some(id) = rel.strip_suffix(".toml") else { return false };
        let name = id.rsplit('/').next().unwrap_or(id);
        cards.keys().filter(|stem| !stem.starts_with(SYNTHETIC)).any(|stem| stem == id || stem == name)
    };
    let relevant = |path: &str| dealt(path) || live.reads(&needs, path) || needs.art_version(&live.art_dir, path);
    let changed = |history: &History| -> anyhow::Result<Vec<String>> {
        Ok(history.changed_files()?.into_iter().filter(|path| relevant(path)).collect())
    };
    let held = history::held(root);
    let mut followed = if foreign { set.with(changed)? } else { Vec::new() };
    // In a set another app has open, nothing is recorded.
    let (mut recorded, mut failed) = (0, 0);
    if !foreign {
        loop {
            // One step on the history at a time, so the editor's is let go
            // of between them, and while waiting for another writer.
            let (files, result) = set.with(|history| {
                let files = changed(history)?;
                if files.is_empty() || recorded == TRIES {
                    return Ok((files, None));
                }
                let message = history::describe_changes(root, "Edit", &files);
                let result = history.commit_files(&message, &files);
                Ok((files, Some(result)))
            })?;
            match result {
                None if files.is_empty() => break,
                None => {
                    // Still changing: followed live from the newest commit.
                    followed = files;
                    break;
                }
                // Recorded: the loop looks at what changed since.
                Some(Ok(Some(_))) => recorded += 1,
                // A merge in progress left them, or another writer had the
                // index.
                Some(result) => {
                    failed += 1;
                    if failed < TRIES {
                        if history::deadline().is_some_and(|deadline| Instant::now() + retry_after() >= deadline) {
                            anyhow::bail!(history::TOO_LONG);
                        }
                        std::thread::sleep(retry_after());
                        continue;
                    }
                    result?;
                    return Ok(Pin::Unpinned(super::unpinned(format!(
                        "{} of the files its cards are drawn from couldn't be recorded (is a merge in progress?)",
                        files.len()
                    ))));
                }
            }
        }
    }
    let Ok(head) = set.with(|history| history.git(&["rev-parse", "-q", "--verify", "HEAD^{commit}"])) else {
        return Ok(Pin::Unpinned(super::unpinned("the set's history has no versions yet.")));
    };
    let commit = head.trim().to_string();
    super::validate(&commit)?;
    let held = held.into_iter().filter(|path| relevant(path)).collect();
    Ok(Pin::Pinned { commit, held, live: followed })
}

/// Pins a constructed game to each set its cards come from: the cards
/// stemmed `~set/<CODE>/<id>` are `<id>` of the set `CODE` names in
/// `sets` ([`crate::decks::stem_for`]), and that set's commit goes in
/// [`Game::set_commits`] under `CODE`. A set that can't be pinned is left
/// out, its cards drawn live; so is one with files followed live
/// ([`Pin::live`]: a game keeps those for its own set only), and every
/// set once [`PIN_WAIT`] has passed for all of them together
/// ([`pin_within`]): none is started after that.
pub fn pin_constructed(game: &mut Game, sets: &crate::play::Sets) {
    let deadline = Instant::now() + PIN_WAIT;
    for set in sets.list() {
        let prefix = format!("{SYNTHETIC}set/{}/", set.code);
        let cards: BTreeMap<String, Card> = game
            .cards
            .iter()
            .filter_map(|(stem, card)| Some((stem.strip_prefix(&prefix)?.to_string(), card.clone())))
            .collect();
        if cards.is_empty() || set.is_missing() {
            continue;
        }
        let wait = deadline.saturating_duration_since(Instant::now());
        if wait.is_zero() {
            break;
        }
        let pin = pin_within(&set.path, &cards, wait);
        if let Some(commit) = pin.commit().filter(|_| pin.live().is_empty()) {
            game.set_commits.insert(set.code.clone(), commit);
        }
    }
}
