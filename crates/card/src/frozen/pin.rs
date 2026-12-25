//! Pinning a deal or a game to the set's history: what was dealt is
//! committed (if the history hasn't recorded it yet) and the commit's id
//! kept in the draft or game file ([`super`]).

use std::collections::BTreeMap;
use std::path::Path;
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
/// dealt unpinned.
pub const PIN_WAIT: Duration = Duration::from_secs(5);

/// How many times a pin records what changed, at most: while files keep
/// changing (art being painted), what the newest commit then lacks is
/// followed live ([`Pin::live`]).
const TRIES: usize = 4;
const RETRY_AFTER: Duration = Duration::from_millis(150);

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
        Err(err) => {
            Pin::Unpinned(super::unpinned(format!("the set's history couldn't record this version ({err:#}).")))
        }
    }
}

/// [`pin`], waiting at most `wait` for it (on a thread of its own): past
/// that, [`Pin::Unpinned`], while the commit, if one was under way,
/// finishes by itself. It records only what the editor would record
/// anyway, so nothing is lost either way.
pub fn pin_within(root: &Path, cards: &BTreeMap<String, Card>, wait: Duration) -> Pin {
    let (send, receive) = std::sync::mpsc::channel();
    let (root, cards) = (root.to_path_buf(), cards.clone());
    let spawned = std::thread::Builder::new().name("pin".into()).spawn(move || {
        let _ = send.send(pin(&root, &cards));
    });
    if let Err(err) = spawned {
        return Pin::Unpinned(super::unpinned(format!("couldn't record this version ({err}).")));
    }
    receive
        .recv_timeout(wait)
        .unwrap_or_else(|_| Pin::Unpinned(super::unpinned("recording this version of the set took too long.")))
}

fn try_pin(root: &Path, cards: &BTreeMap<String, Card>) -> anyhow::Result<Pin> {
    let editor = history::shared(root);
    let foreign = editor.is_none() && crate::set_lock::holder(root).is_some();
    let guard;
    let own;
    let history: &History = match &editor {
        Some(editor) => {
            guard = editor.lock().unwrap_or_else(|e| e.into_inner());
            &guard
        }
        None => {
            own = History::open(root)?;
            &own
        }
    };
    let needs = Needs::new(cards.values());
    let live = needs.live(root);
    let ids = crate::card_ids::ids(root);
    let card_files: Vec<String> = cards
        .keys()
        .filter(|stem| !stem.starts_with(SYNTHETIC))
        .filter_map(|stem| match crate::card_ids::lookup(&ids, stem) {
            crate::card_ids::Lookup::Found(id) => Some(crate::paths::rel(root, &id.path)),
            _ => None,
        })
        .collect();
    let relevant = |path: &str| {
        card_files.iter().any(|file| file == path) || live.reads(&needs, path) || needs.art_version(&live.art_dir, path)
    };
    let held = history::held(root);
    let mut followed: Vec<String> =
        if foreign { history.changed_files()?.into_iter().filter(|path| relevant(path)).collect() } else { Vec::new() };
    let mut tries = 0;
    while !foreign {
        let changed: Vec<String> = history.changed_files()?.into_iter().filter(|path| relevant(path)).collect();
        if changed.is_empty() {
            break;
        }
        tries += 1;
        if tries > TRIES {
            // Still changing: followed live from the newest commit.
            followed = changed;
            break;
        }
        let message = history::describe_changes(root, "Edit", &changed);
        match history.commit_files(&message, &changed) {
            // Recorded: the loop looks at what changed since.
            Ok(Some(_)) => {}
            // A merge in progress left them.
            Ok(None) if tries < TRIES => std::thread::sleep(RETRY_AFTER),
            Ok(None) => {
                return Ok(Pin::Unpinned(super::unpinned(format!(
                    "{} of the files its cards are drawn from couldn't be recorded (is a merge in progress?)",
                    changed.len()
                ))));
            }
            // Another writer (the editor's commit) had the index.
            Err(_) if tries < TRIES => std::thread::sleep(RETRY_AFTER),
            Err(err) => return Err(err),
        }
    }
    let Ok(head) = history.git(&["rev-parse", "-q", "--verify", "HEAD^{commit}"]) else {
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
/// ([`pin_within`]).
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
        let pin = pin_within(&set.path, &cards, wait);
        if let Some(commit) = pin.commit().filter(|_| pin.live().is_empty()) {
            game.set_commits.insert(set.code.clone(), commit);
        }
    }
}
