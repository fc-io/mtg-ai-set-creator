//! A big job: a request too big for one answer ("translate all 380
//! cards"), run in follow-up rounds until nothing is left (the panel's
//! `rounds.rs` drives it). This is its model, without GPUI: what the run
//! has done so far, kept compact ([`Done`]: one entry per file changed,
//! not the answers), the safeguards that stop it ([`Job::answered`],
//! [`Job::cut_off`]), and what its status and notes say. A job is saved
//! with its chat ([`super::threads::StoredChat::job`]), so a run the app
//! quit during can go on with Continue.
//!
//! The safeguards, each stopping the run with a note and Continue:
//! - [`STALL_ROUNDS`] rounds in a row with no new change (no actions, or
//!   only changes this run already made, with the same result);
//! - [`FLAT_ROUNDS`] rounds in a row whose "remaining" count doesn't go
//!   below the lowest so far;
//! - the round limit, `agent.max_rounds` (default [`DEFAULT_MAX_ROUNDS`])
//!   rounds since the run (or its last Continue) started;
//! - [`CUT_OFFS`] answers in a row cut off (the JSON breaks off, or over
//!   the 200-change cap), each retried with half the batch first;
//! - [`BAD_ANSWERS`] answers in a row whose actions weren't valid JSON
//!   and made nothing new ([`Job::bad_json`]), each retried first with
//!   where its JSON broke ([`Job::bad_answer`]);
//! - a round failing twice (one retry after [`RETRY_WAIT`]).

use std::path::Path;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::answer_json::BadJson;
use super::{AgentAction, AgentReply};

/// The rounds a run makes by itself before it stops to ask: the default
/// of `agent.max_rounds`.
pub const DEFAULT_MAX_ROUNDS: &str = "40";
/// Rounds in a row with no new change that stop a run.
pub const STALL_ROUNDS: u32 = 2;
/// Rounds in a row whose remaining count doesn't go down that stop it.
pub const FLAT_ROUNDS: u32 = 3;
/// Answers in a row cut off that stop it.
pub const CUT_OFFS: u32 = 3;
/// Answers in a row whose actions weren't valid JSON, and made nothing
/// new, that stop it.
pub const BAD_ANSWERS: u32 = 3;
/// The batch asked for after an answer cut off before its first action.
pub const CUT_OFF_BATCH: u32 = 10;
/// How long a failed round waits before it is tried again (once).
pub const RETRY_WAIT: Duration = Duration::from_secs(5);
/// The status's note for a round after an answer whose JSON broke.
const BAD_NOTE: &str = "after an answer that wasn't valid JSON";
/// How many of the files done a round's message names (the last ones).
pub const DONE_LISTED: usize = 50;
/// The most files done a job keeps; older ones are counted, not named.
pub const DONE_KEPT: usize = 2_000;

/// What a change of the run was.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum What {
    NewCard,
    Card,
    Art,
    Lore,
    Print,
    Rename,
}

impl What {
    fn label(self) -> &'static str {
        match self {
            What::NewCard => "new card",
            What::Card => "card changed",
            What::Art => "art asked for",
            What::Lore => "lore page",
            What::Print => "print files",
            What::Rename => "renamed",
        }
    }

    fn count(self, n: usize) -> String {
        let (one, many) = match self {
            What::NewCard => ("new card", "new cards"),
            What::Card => ("card changed", "cards changed"),
            What::Art => ("card's art asked for", "cards' art asked for"),
            What::Lore => ("lore page", "lore pages"),
            What::Print => ("print change", "print changes"),
            What::Rename => ("file renamed", "files renamed"),
        };
        format!("{n} {}", if n == 1 { one } else { many })
    }
}

/// One file the run changed, as its last change left it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Done {
    /// Relative to the set ("card/ember_hound.toml"); a new card's, the
    /// file it gets after its name.
    pub file: String,
    pub what: What,
    /// The card's name, or a print change's title.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// A hash of the change's result, to tell a change made again alike.
    pub hash: u64,
}

/// Why a run stopped, waiting for Continue.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stop {
    /// Stop was pressed.
    Stopped,
    /// The app quit (or the set was switched) during a round.
    Interrupted,
    /// [`STALL_ROUNDS`] rounds made no progress.
    Stalled,
    /// The remaining count didn't go down for [`FLAT_ROUNDS`] rounds.
    Flat,
    /// The round limit.
    Limit,
    /// A round failed twice.
    Failed,
    /// [`CUT_OFFS`] answers in a row were cut off.
    CutOff,
    /// [`BAD_ANSWERS`] answers in a row weren't valid JSON.
    BadJson,
}

/// What comes after an answer.
#[derive(Clone, Debug, PartialEq)]
pub enum Next {
    /// Nothing is left.
    Done,
    /// Another round, at once.
    Round,
    /// The run stops, with this note (Continue goes on).
    Stop(String),
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Job {
    /// The user's message that started it, as sent, in full.
    pub request: String,
    /// The files it referenced with `@`, sent again with every round.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub references: Vec<String>,
    /// The subfolder of `card/` its new cards go in.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub folder: String,
    /// The chat's message whose review list the rounds' changes join
    /// (while they wait for review); none: the next answer's becomes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<usize>,
    /// The answers so far (the first is round 1).
    #[serde(default)]
    pub round: u32,
    /// The round the last Continue went on from: the limit counts after it.
    #[serde(default)]
    pub stint: u32,
    /// What the last answer said is left: how many, and what.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remaining: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub more: Option<String>,
    /// The files changed so far, oldest first, each once.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub done: Vec<Done>,
    /// Files done but no longer in `done` (over [`DONE_KEPT`]).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub forgotten: usize,
    /// Rounds in a row with no new change.
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub stalled: u32,
    /// Rounds in a row the remaining count didn't go below `lowest`.
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub flat: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lowest: Option<u32>,
    /// The most items a round may do, after an answer was cut off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub batch: Option<u32>,
    /// Answers in a row cut off.
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub cut_offs: u32,
    /// The last answer was cut off: the next round says so.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub was_cut: bool,
    /// Answers in a row whose actions weren't valid JSON and made nothing
    /// new.
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub bad_answers: u32,
    /// The last answer's actions weren't valid JSON: where they broke and
    /// how many before it were read; the next round says so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bad_json: Option<BadJson>,
    /// Each round's changes are accepted (or written) as they come.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub apply: bool,
    /// Its changes always wait for review (Review Flagged Cards).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub force_review: bool,
    /// Why it stopped; none while it runs (or when the app quit without
    /// saying: read as interrupted).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stopped: Option<Stop>,
    /// The round on its way was already tried again after an error.
    #[serde(skip)]
    pub retried: bool,
    /// What the round on its way does differently, for its status
    /// ("trying again after an error").
    #[serde(skip)]
    pub note: Option<String>,
    /// When the run (or its last Continue) started: the status's clock.
    #[serde(skip)]
    pub started: Option<Instant>,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

fn is_zero_u32(n: &u32) -> bool {
    *n == 0
}

/// Whether `reply` says something of its request is left.
pub fn has_more(reply: &AgentReply) -> bool {
    match reply.remaining {
        Some(n) => n > 0,
        None => reply.more.is_some(),
    }
}

/// The batch to ask for after an answer that was cut off having tried
/// `tried` actions, when the last batch asked for was `batch`: half.
pub fn smaller_batch(batch: Option<u32>, tried: usize) -> u32 {
    match batch {
        Some(batch) => (batch / 2).max(1),
        None if tried == 0 => CUT_OFF_BATCH,
        None => (tried as u32 / 2).max(1),
    }
}

/// The changes in `actions` as the run records them; new cards go in
/// `folder` of `card/` unless they say otherwise.
pub fn done_items(actions: &[AgentAction], root: &Path, folder: &str) -> Vec<Done> {
    let rel = |path: &Path| card::paths::rel(root, path);
    let name_of = |text: &str| card::Card::from_toml(text).map(|card| card.full_name()).unwrap_or_default();
    actions
        .iter()
        .filter_map(|action| {
            Some(match action {
                AgentAction::CreateCard { card, art, folder: own } => {
                    let folder = if own.is_empty() { folder } else { own };
                    let dir = card::folders::cards_dir_name(root);
                    let slug = card::project::slug(&card.name);
                    let file = match folder.is_empty() {
                        true => format!("{dir}/{slug}.toml"),
                        false => format!("{dir}/{folder}/{slug}.toml"),
                    };
                    let mut text = card.to_toml();
                    text.push_str(&format!("{art:?}"));
                    Done { file, what: What::NewCard, name: card.full_name(), hash: hash(&text) }
                }
                AgentAction::UpdateCard { path, text } => {
                    Done { file: rel(path), what: What::Card, name: name_of(text), hash: hash(text) }
                }
                AgentAction::GenerateArt { path, n } => {
                    Done { file: rel(path), what: What::Art, name: String::new(), hash: u64::from(*n) }
                }
                AgentAction::WriteLore { path, text } => {
                    Done { file: rel(path), what: What::Lore, name: String::new(), hash: hash(text) }
                }
                AgentAction::PrintFiles(change) => {
                    let file = change.writes.first().map(|(path, _)| rel(path)).unwrap_or_else(|| change.title.clone());
                    let text: String =
                        change.writes.iter().map(|(path, text)| format!("{}{text:?}", rel(path))).collect();
                    Done { file, what: What::Print, name: change.title.clone(), hash: hash(&text) }
                }
                // A rename counts once, by the file it renamed, done when the
                // same rename is asked again.
                AgentAction::Rename { from, to } => {
                    Done { file: rel(from), what: What::Rename, name: rel(to), hash: hash(&rel(to)) }
                }
                AgentAction::Open(_) => return None,
            })
        })
        .collect()
}

/// FNV-1a: the same on every build, so a saved job compares alike.
fn hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3))
}

impl Job {
    /// A job for the user's `request`, starting now.
    pub fn new(request: String, references: Vec<String>, folder: String) -> Self {
        Self { request, references, folder, started: Some(Instant::now()), ..Self::default() }
    }

    /// How many files the run changed.
    pub fn count(&self) -> usize {
        self.done.len() + self.forgotten
    }

    /// Records `items`; how many of them are new to the run, or change a
    /// file it changed with another result.
    pub fn record(&mut self, items: Vec<Done>) -> usize {
        let mut new = 0;
        for item in items {
            match self.done.iter().position(|done| done.file == item.file && done.what == item.what) {
                Some(ix) if self.done[ix].hash == item.hash => {}
                Some(ix) => {
                    self.done.remove(ix);
                    self.done.push(item);
                    new += 1;
                }
                None => {
                    self.done.push(item);
                    new += 1;
                }
            }
        }
        if self.done.len() > DONE_KEPT {
            let over = self.done.len() - DONE_KEPT;
            self.done.drain(..over);
            self.forgotten += over;
        }
        new
    }

    /// After an answer that made `new` new changes and said what is left
    /// (`reply`): the next round, the end, or a stop with its note, after
    /// at most `max_rounds` rounds since the run (or its Continue) began.
    /// `cut` is how many actions it tried when it was over the cap (its
    /// first 200 were made): the next round goes on, asking for fewer.
    /// An answer whose JSON broke after some actions (`reply.bad_json`)
    /// goes on too, for the rest; what is left stays as the answer before
    /// said, since its own count was lost or counts what broke as made.
    pub fn answered(&mut self, new: usize, reply: &AgentReply, cut: Option<usize>, max_rounds: u32) -> Next {
        self.round += 1;
        self.retried = false;
        self.note = None;
        let bad = reply.bad_json.is_some();
        if !bad {
            self.remaining = reply.remaining;
            self.more = reply.more.clone();
        }
        self.bad_json = reply.bad_json.clone();
        self.bad_answers = match bad && new == 0 {
            true => self.bad_answers + 1,
            false => 0,
        };
        if bad {
            self.note = Some(BAD_NOTE.into());
        }
        match cut {
            Some(tried) => {
                self.batch = Some(smaller_batch(self.batch, tried));
                self.cut_offs += 1;
                self.was_cut = true;
            }
            None => {
                self.cut_offs = 0;
                self.was_cut = false;
            }
        }
        self.stalled = if new > 0 { 0 } else { self.stalled + 1 };
        if let Some(left) = reply.remaining.filter(|_| !bad) {
            match self.lowest {
                Some(lowest) if left >= lowest => self.flat += 1,
                _ => {
                    self.flat = 0;
                    self.lowest = Some(left);
                }
            }
        }
        if !has_more(reply) && cut.is_none() && !bad {
            return Next::Done;
        }
        if self.cut_offs >= CUT_OFFS {
            return self.stop(Stop::CutOff);
        }
        if self.bad_answers >= BAD_ANSWERS {
            return self.stop(Stop::BadJson);
        }
        if self.stalled >= STALL_ROUNDS {
            return self.stop(Stop::Stalled);
        }
        if self.flat >= FLAT_ROUNDS {
            return self.stop(Stop::Flat);
        }
        if self.round.saturating_sub(self.stint) >= max_rounds.max(1) {
            return self.stop(Stop::Limit);
        }
        Next::Round
    }

    /// After an answer cut off before any change was made, having tried
    /// `tried` actions: the same round again with half the batch, or a
    /// stop after [`CUT_OFFS`] in a row. It isn't counted as a round.
    pub fn cut_off(&mut self, tried: usize) -> Next {
        self.cut_offs += 1;
        self.was_cut = true;
        self.retried = false;
        if self.cut_offs >= CUT_OFFS {
            return self.stop(Stop::CutOff);
        }
        let batch = smaller_batch(self.batch, tried);
        self.batch = Some(batch);
        self.note = Some(format!("again, at most {batch} items"));
        Next::Round
    }

    /// After an answer whose actions weren't valid JSON (`bad`) and made
    /// nothing: the same round again, saying where its JSON broke, or a
    /// stop after [`BAD_ANSWERS`] in a row. It isn't counted as a round.
    pub fn bad_answer(&mut self, bad: &BadJson) -> Next {
        self.bad_answers += 1;
        self.bad_json = Some(bad.clone());
        self.retried = false;
        self.note = None;
        if self.bad_answers >= BAD_ANSWERS {
            return self.stop(Stop::BadJson);
        }
        self.note = Some(BAD_NOTE.into());
        Next::Round
    }

    /// A round failed: whether to try it again (once, after
    /// [`RETRY_WAIT`]); else it stops.
    pub fn failed(&mut self) -> Next {
        if self.retried {
            self.note = None;
            return self.stop(Stop::Failed);
        }
        self.retried = true;
        self.note = Some("trying again after an error".into());
        Next::Round
    }

    /// Stops the run for `why`, with the note to show.
    pub fn stop(&mut self, why: Stop) -> Next {
        self.stopped = Some(why);
        Next::Stop(self.stop_note(why))
    }

    /// What the chat says when the run stops for `why`.
    pub fn stop_note(&self, why: Stop) -> String {
        let left = match self.left() {
            Some(left) => format!(" Still left: {left}."),
            None => String::new(),
        };
        match why {
            Stop::Stalled => {
                format!("Stopped: the last {STALL_ROUNDS} rounds made no progress.{left} Continue ▸ to try again.")
            }
            Stop::Flat => format!(
                "Stopped: what is left hasn't gone down in {FLAT_ROUNDS} rounds.{left} Continue ▸ to try again."
            ),
            Stop::Limit => format!(
                "Stopped after {} rounds, the limit (Settings ▸ Agent ▸ Rounds per run).{left} Continue ▸ to go on.",
                self.round.saturating_sub(self.stint)
            ),
            Stop::Failed => format!("Stopped: the round failed twice.{left} Continue ▸ to try again."),
            Stop::CutOff => format!(
                "Stopped: the last {CUT_OFFS} answers were cut off, even with smaller batches.{left} Continue ▸ to \
                 try again."
            ),
            Stop::BadJson => format!(
                "Stopped: the last {BAD_ANSWERS} answers' actions weren't valid JSON, so nothing came of them.{left} \
                 Continue ▸ to try again."
            ),
            Stop::Stopped | Stop::Interrupted => "Stopped.".into(),
        }
    }

    /// Goes on after a stop (Continue): a new stint, its guards cleared
    /// and its clock started.
    pub fn resume(&mut self) {
        self.stopped = None;
        self.stint = self.round;
        self.stalled = 0;
        self.flat = 0;
        self.lowest = None;
        self.cut_offs = 0;
        self.bad_answers = 0;
        self.retried = false;
        self.note = None;
        self.started = Some(Instant::now());
    }

    /// What is left, as the last answer said: "about 312: the rest of
    /// card/", or `None` when it didn't say.
    pub fn left(&self) -> Option<String> {
        match (self.remaining, self.more.as_deref()) {
            (Some(n), Some(more)) if !more.contains(&n.to_string()) => Some(format!("about {n}: {more}")),
            (_, Some(more)) => Some(more.to_string()),
            (Some(n), None) => Some(format!("about {n}")),
            (None, None) => None,
        }
    }

    /// "Round 7 · 68 done · about 312 left", for the round about to run
    /// (or, `stopped`, the last one run); with its note ("again, at most
    /// 6 items").
    pub fn status(&self, stopped: bool) -> String {
        let n = if stopped { self.round } else { self.round + 1 };
        let mut out = format!("Round {n}");
        if let Some(note) = self.note.as_deref().filter(|_| !stopped) {
            out.push_str(&format!(" ({note})"));
        }
        let done = self.count();
        if done > 0 {
            out.push_str(&format!(" · {done} done"));
        }
        match self.remaining {
            Some(left) => out.push_str(&format!(" · about {left} left")),
            None if self.more.is_some() => out.push_str(" · more left"),
            None => {}
        }
        out
    }

    /// What the run has done, for the next round's message: counts per
    /// kind, then the last [`DONE_LISTED`] files with what each is and,
    /// from `status`, whether it waits for review, was accepted or
    /// rejected. However big the run, this stays short.
    pub fn done_note(&self, status: impl Fn(&Done) -> Option<&'static str>) -> String {
        if self.count() == 0 {
            return "Nothing was made for it yet.".into();
        }
        let mut kinds: Vec<(What, usize)> = Vec::new();
        for done in &self.done {
            match kinds.iter_mut().find(|(what, _)| *what == done.what) {
                Some((_, n)) => *n += 1,
                None => kinds.push((done.what, 1)),
            }
        }
        kinds.sort();
        let mut counts: Vec<String> = kinds.iter().map(|(what, n)| what.count(*n)).collect();
        if self.forgotten > 0 {
            counts.push(format!("{} earlier", self.forgotten));
        }
        let mut out = format!("Done for it so far ({}: {}", self.count(), counts.join(", "));
        let listed = self.done.len().min(DONE_LISTED);
        let skipped = self.count() - listed;
        match skipped {
            0 => out.push_str("):\n"),
            n => out.push_str(&format!("); the last {listed}, after {n} more:\n")),
        }
        for done in &self.done[self.done.len() - listed..] {
            let file = match done.name.is_empty() {
                true => done.file.clone(),
                false => format!("{} ({})", done.name, done.file),
            };
            let status = status(done).map(|status| format!(", {status}")).unwrap_or_default();
            out.push_str(&format!("- {file}: {}{status}\n", done.what.label()));
        }
        out.trim_end().to_string()
    }
}

#[cfg(test)]
#[path = "job_tests.rs"]
mod tests;
