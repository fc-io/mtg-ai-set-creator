//! Pinning a deal or a game to the set's history: what was dealt is
//! committed (if the history hasn't recorded it yet) and the commit's id
//! kept in the draft or game file ([`super`]).

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use crate::Card;
use crate::game::{Game, SYNTHETIC};
use crate::history::{self, History};

use super::needs::Needs;

/// What [`pin`] did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pin {
    /// Pinned to `commit`, which holds every file the cards are drawn
    /// from as they were dealt, except the `held` ones: a shared set's
    /// files a sync conflict holds back ([`history::HELD`]) are never
    /// committed, so the cards follow those files live.
    Pinned { commit: String, held: Vec<String> },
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
}

/// How often a commit is tried while another writer has the index.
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
/// then the history's newest commit is the pin. A set whose history
/// can't be opened (no git, a read-only folder) or written stays unpinned.
pub fn pin(root: &Path, cards: &BTreeMap<String, Card>) -> Pin {
    match try_pin(root, cards) {
        Ok(pin) => pin,
        Err(err) => Pin::Unpinned(format!("The set's history couldn't record this version: {err:#}")),
    }
}

fn try_pin(root: &Path, cards: &BTreeMap<String, Card>) -> anyhow::Result<Pin> {
    let history = History::open(root)?;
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
    let mut tries = 0;
    loop {
        let changed: Vec<String> = history.changed_files()?.into_iter().filter(|path| relevant(path)).collect();
        if changed.is_empty() {
            break;
        }
        tries += 1;
        let message = history::describe_changes(root, "Edit", &changed);
        match history.commit_files(&message, &changed) {
            // Recorded, or a merge in progress left them: either way the
            // loop sees what is still waiting.
            Ok(Some(_)) => continue,
            Ok(None) if tries < TRIES => std::thread::sleep(RETRY_AFTER),
            Ok(None) => {
                return Ok(Pin::Unpinned(format!(
                    "{} of the files its cards are drawn from couldn't be recorded (is a merge in progress?)",
                    changed.len()
                )));
            }
            // Another writer (the editor's commit) had the index.
            Err(_) if tries < TRIES => std::thread::sleep(RETRY_AFTER),
            Err(err) => return Err(err),
        }
    }
    let Ok(head) = history.git(&["rev-parse", "-q", "--verify", "HEAD^{commit}"]) else {
        return Ok(Pin::Unpinned("The set's history has no versions yet.".into()));
    };
    let commit = head.trim().to_string();
    super::validate(&commit)?;
    let held = held.into_iter().filter(|path| relevant(path)).collect();
    Ok(Pin::Pinned { commit, held })
}

/// Pins a constructed game to each set its cards come from: the cards
/// stemmed `~set/<CODE>/<id>` are `<id>` of the set `CODE` names in
/// `sets` ([`crate::decks::stem_for`]), and that set's commit goes in
/// [`Game::set_commits`] under `CODE`. A set that can't be pinned is left
/// out, its cards drawn live.
pub fn pin_constructed(game: &mut Game, sets: &crate::play::Sets) {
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
        if let Some(commit) = pin(&set.path, &cards).commit() {
            game.set_commits.insert(set.code.clone(), commit);
        }
    }
}
