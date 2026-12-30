//! The agent: a chat in the right dock ([`panel`]) about the open set,
//! answered by an [`AgentBackend`]: the locally installed OpenAI Codex CLI
//! ([`codex_cli`]) or Claude Code CLI ([`claude_cli`]) when there is one,
//! otherwise a stub that understands a few phrasings ([`stub`]). [`choose_backend`] picks one; `docs/agent.md`
//! says how to add another.
//!
//! A backend never touches the window: it answers with text and a list of
//! [`AgentAction`]s, which the workspace carries out (writing card files,
//! opening tabs), so every backend edits the project the same way.

pub mod actions;
pub mod answer_json;
pub mod apply_files;
pub mod archived;
pub mod archiving;
pub mod art_style;
pub mod batches;
pub mod card_filter;
pub mod card_history;
pub mod card_links;
pub mod card_map;
pub mod card_type;
pub mod check;
pub mod claude_cli;
pub mod codex_cli;
#[cfg(test)]
mod context_parts_tests;
pub mod custom_checks;
pub mod dictionary;
pub mod examples;
pub mod failed;
pub mod fresh;
pub mod guide;
#[cfg(test)]
mod history_reads_tests;
pub mod job;
pub mod keyword;
pub mod limited;
pub mod linked;
pub mod lint_texts;
pub mod lore;
pub mod mana_text;
pub mod memory;
pub mod model_options;
pub mod models;
pub(crate) mod navigation;
pub mod new_cards;
pub mod numbers;
pub mod other_sets;
pub mod panel;
#[cfg(test)]
mod perf_tests;
pub mod placement;
pub mod plain_words;
pub mod play;
pub mod print;
pub mod prompt;
pub mod prompt_parts;
pub mod ran;
pub mod refs;
pub mod relevance;
pub mod rename;
pub mod request_kind;
pub mod review;
pub mod round_scope;
pub mod scryfall;
pub mod self_review;
pub mod session;
pub mod set_lints;
pub mod set_map;
pub mod set_settings;
pub mod set_step;
pub mod stub;
pub mod stub_repair;
#[cfg(test)]
pub mod stub_script;
mod stub_set;
pub mod threads;
pub mod tools;
pub mod translation_review;
pub mod versions;
pub mod voice;
pub mod wording;
pub mod working_on;

use std::path::PathBuf;
use std::sync::Arc;

use card::{Card, SetMeta};
use futures::channel::mpsc::UnboundedSender;
use futures::future::BoxFuture;

/// A change the workspace made for the agent, shown as a chip in the chat.
#[derive(Clone, Debug, PartialEq)]
pub struct Applied {
    /// "Created", "Updated", "Renamed", "Archived", "Restored",
    /// "Copied" (another card's image copied to a card's own art, or a
    /// deck), "Moved" (a deck or folder of them), "Made" or "Removed" (a
    /// folder of decks),
    /// "Changed" (your deck in an event), "Opened" or "Generating art for".
    pub verb: &'static str,
    /// The file (for a rename, its new path).
    pub path: PathBuf,
    /// For updates, the fields that changed ("power: 2 → 3").
    pub changes: Vec<String>,
    /// For updates, the file's text before, so the reply can be undone.
    pub before: Option<String>,
    /// For a rename, every file it moved, `(from, to)`, the renamed file
    /// first, then its art versions and part overrides: Undo moves them
    /// back ([`rename`]). For a restore, each file restored, `(its path in
    /// the archive, where it went)`, and `before` the entry's
    /// `entry.toml`: Undo puts the entry back ([`archived`]). For a deck
    /// archived, `(its entry's folder, where it was)` ([`play::written`]).
    pub moved: Vec<(PathBuf, PathBuf)>,
    /// For updates, the file's text as the answer left it.
    pub after: Option<String>,
    /// Set while the change is undone: how to make it again (Redo). A
    /// change with it is never undone a second time.
    pub back: Option<Back>,
    /// For a step of the Play library's own (a deck or folder moved, a
    /// folder made), what it did, which its Undo takes back.
    pub play: Option<Box<card::play::Done>>,
}

/// What an Undo did of one change of an answer, for its Redo
/// (`Workspace::redo_agent_reply`). Kept with the chat, as the chips are.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Back {
    /// The file has its text from before the answer again; this one goes
    /// back into it.
    Text(String),
    /// The file is in the archive, as this entry.
    Entry(String),
    /// A file the answer took away is there again, with this text.
    File(String),
    /// The renamed files have their old names again.
    Moved,
    /// A step of the Play library's own ([`Applied::play`]) taken back by
    /// this one, which taken back makes it again.
    Play(Box<card::play::Done>),
}

/// What a Redo did ([`Back`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Redone {
    /// How many changes it made again.
    pub done: usize,
    /// Those it couldn't, a line each with why.
    pub left: Vec<String>,
}

/// An agent batch a failing write stopped partway
/// (`Workspace::apply_agent_batch`): what it changed before (its chips, in
/// the history, for Undo) and why it stopped.
#[derive(Debug)]
pub struct Stopped {
    pub applied: Vec<Applied>,
    pub error: anyhow::Error,
}

impl std::fmt::Display for Stopped {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:#}", self.error)
    }
}

impl std::error::Error for Stopped {}

impl Applied {
    pub fn new(verb: &'static str, path: PathBuf) -> Self {
        Self { verb, path, changes: Vec::new(), before: None, moved: Vec::new(), after: None, back: None, play: None }
    }

    /// Where a renamed file was.
    pub fn renamed_from(&self) -> Option<&std::path::Path> {
        self.moved.first().filter(|_| self.verb == "Renamed").map(|(from, _)| from.as_path())
    }
}

/// What a backend knows when it answers: the set, its cards as they are
/// on disk, and the card in the active tab.
#[derive(Clone, Debug, Default)]
pub struct AgentContext {
    pub(crate) navigation: Option<navigation::Review>,
    pub root: PathBuf,
    pub set: SetMeta,
    /// Every card that parses, with its file.
    pub cards: Vec<(PathBuf, Card)>,
    /// The active tab's card file and its text as the editor has it.
    pub active: Option<(PathBuf, String)>,
    /// The other card files open in tabs ("the cards I'm working on"),
    /// in the tabs' order, without the active one.
    pub open_tabs: Vec<PathBuf>,
    /// The message asks for a fresh value of one field of the active card
    /// (the sidebar's "Suggest name", …): the prompt leaves the field's
    /// value out, and the answer may only set it ([`fresh`]).
    pub fresh: Option<card::fresh::FreshRequest>,
    /// The active tab's lore page and its text as the editor has it
    /// ([`lore`]).
    pub open_lore: Option<(PathBuf, String)>,
    /// The active tab's art style file and its text as the editor has it
    /// ([`art_style`]).
    pub open_style: Option<(PathBuf, String)>,
    /// The files the message referenced with `@`, as the request carries
    /// them ([`refs`]).
    pub references: Vec<refs::Attachment>,
    /// The set's links out of its folder that aren't allowed on this
    /// computer: nothing behind them is in the request ([`linked`]).
    pub not_sent: Vec<String>,
    /// The earlier versions of the cards the message is about, from the
    /// set's history ([`card_history`]); the chat fills them in off the
    /// main thread.
    pub versions: Vec<card_history::CardVersions>,
    /// The set's recent changes, who wrote the cards' fields and the
    /// changes the user rejected, from its history ([`memory`]); the chat
    /// fills them in off the main thread with the earlier versions.
    pub memory: memory::Memory,
    /// The other sets on disk the agent may read and copy cards from
    /// ([`other_sets`]).
    pub other_sets: Vec<other_sets::OtherSet>,
    /// The card files opened lately, newest first, without the active
    /// one ([`working_on`]).
    pub recent: Vec<PathBuf>,
    /// The card files edited lately, from the set's history, newest
    /// first; the chat fills them in off the main thread ([`working_on`]).
    pub edited: Vec<PathBuf>,
    /// The text selected in the open card's editor, when any.
    pub selection: Option<String>,
    /// Real Magic cards like the one a design request asks for, from
    /// Scryfall; the chat looks them up off the main thread ([`examples`]).
    pub examples: Vec<scryfall::RealCard>,
    /// The request is a round of a big job: only its own items go in
    /// ([`round_scope`]).
    pub round: Option<round_scope::Round>,
    /// Parts to leave out by key, whatever the request (the evals'
    /// `--without`, to measure what a part brings).
    pub without: Vec<String>,
    /// The app's question the person may be answering: whether to archive
    /// many files ([`archiving`]).
    pub question: Option<archiving::Question>,
    /// Play Mode's Constructed: the Play library's collections and decks, in
    /// place of everything of a set ([`play`]).
    pub play: Option<Box<play::PlayContext>>,
    /// Play Mode's Limited: the open event as you may know it, and its set's
    /// drafts, in place of everything of a set ([`limited`]).
    pub limited: Option<Box<limited::LimitedContext>>,
}

impl AgentContext {
    /// Whether it is Play Mode's, with nothing of a set's editor.
    pub fn in_play_mode(&self) -> bool {
        self.play.is_some() || self.limited.is_some()
    }

    /// The active card, parsed, if the active tab is a card that parses.
    pub fn active_card(&self) -> Option<(PathBuf, Card)> {
        let (path, text) = self.active.as_ref()?;
        Some((path.clone(), self.set.parse_card(text).ok()?))
    }
}

/// A change to the project an answer asks for.
#[derive(Clone, Debug, PartialEq)]
pub enum AgentAction {
    /// Write `card` to a new file in `card/` (in its subfolder `folder`,
    /// `red` for `card/red/`, when not empty: [`placement`]) and open it,
    /// then generate its art: a job of `n` versions per `n` in `art` (the
    /// answer's `generate_art`s for the card it creates). `from`: the card
    /// is another set's, copied ([`other_sets::copy`]), with its art.
    CreateCard { card: Box<Card>, art: Vec<u32>, folder: String, from: Option<Box<other_sets::copy::CopiedFrom>> },
    /// Replace the card file at `path` with `text` (the tab follows).
    UpdateCard { path: PathBuf, text: String },
    /// Open `path` in a tab, or show its tab.
    Open(PathBuf),
    /// Generate `n` new versions of the art of the card at `path`.
    GenerateArt { path: PathBuf, n: u32 },
    /// Write `text` to the lore page at `path`, made or replaced; the
    /// path is inside `lore/` ([`lore::parse_action`]).
    WriteLore { path: PathBuf, text: String },
    /// A set-owned definition. Keep the original for stale review checks.
    UpdateCardType { path: PathBuf, before: String, text: String },
    /// Write (or archive) print runs and booster files, as one print
    /// action worked them out ([`print`]).
    PrintFiles(print::PrintChange),
    /// Rename the card file (or lore page) `from` to `to`, its art and
    /// the references to it following ([`rename`], `card::rename`). An
    /// answer's other actions name the card by `to`; the workspace
    /// carries out a batch's renames before the rest of it.
    Rename { from: PathBuf, to: PathBuf },
    /// Restore the archived (deleted) file of archive entry `id`, which
    /// was at `original` (relative to the set), as File ▸ Archive… does
    /// ([`archived`]).
    RestoreArchived { id: String, original: String },
    /// A step on the set that isn't a file written ([`set_step`]).
    Step(Box<set_step::SetEdit>),
    /// A deck or collection of the Play library made, changed or archived, in
    /// Constructed only ([`play`]).
    Play(Box<play::PlayEdit>),
    /// Your deck in an event changed, in Limited only ([`limited`]).
    Limited(Box<limited::steps::DeckEdit>),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AgentReply {
    pub(crate) navigation: Option<navigation::Navigation>,
    pub text: String,
    pub actions: Vec<AgentAction>,
    /// Problems with what the backend asked for (an action whose TOML
    /// doesn't parse), shown in the chat as errors.
    pub errors: Vec<String>,
    /// What the answer says is left of the request (its `"more"`): the
    /// panel asks the model for it in another round ([`panel`]).
    pub more: Option<String>,
    /// How many items the answer says are left (its `"remaining"`).
    pub remaining: Option<u32>,
    /// The answer was cut off: its actions block breaks off (none were
    /// made), or it asked for more than [`actions::MAX_ACTIONS`] changes
    /// (the first were made). How many actions it tried, as far as can
    /// be told; a big job's round goes on with a smaller batch ([`job`]).
    pub cut_off: Option<usize>,
    /// The answer's actions block broke partway as JSON (not cut off):
    /// where, and how many actions before the break were read; the next
    /// round says so and asks for the rest ([`job`]).
    pub bad_json: Option<answer_json::BadJson>,
    /// The whole answer, when its actions block didn't parse (cut off or
    /// broken), for the chat to keep for a look ([`failed`]).
    pub raw: Option<String>,
    /// The chat's CLI session after this answer, for the chat to keep
    /// ([`session`]); none for a one-shot answer.
    pub session: Option<session::SessionOutcome>,
    /// The model, effort and CLI version the run reported ([`ran`]), for
    /// the answer's history commit; none from a backend that doesn't say.
    pub ran: Option<ran::RanWith>,
    /// The tokens the run used, when the backend says ([`ran::Usage`]).
    pub usage: Option<ran::Usage>,
    /// The whole answer as the model wrote it, its actions block
    /// included, when it had one ([`actions::parse_reply`]): what the
    /// self-review shows the model ([`self_review`]).
    pub answer: Option<String>,
    /// What reviewing it before writing it did ([`self_review`]).
    pub review: Option<self_review::Review>,
    /// What the request carried, part by part, as the budget and the
    /// session left it: what the chat's context inspector shows
    /// ([`prompt::plan`]); none from a backend that doesn't say.
    pub plan: Option<std::sync::Arc<prompt::Plan>>,
}

impl AgentReply {
    pub fn text(text: impl Into<String>) -> Self {
        Self { text: text.into(), ..Self::default() }
    }
}

/// Who said a message in the thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    User,
    Agent,
    Error,
}

/// One message to a backend: the project as it is now, the thread so far
/// (oldest first, without `message`, whole: the prompt keeps what fits its
/// budget, [`threads::capped_history`]) and somewhere to stream the answer.
pub struct AgentRequest {
    pub context: AgentContext,
    pub message: String,
    /// Every message of the chat before `message`, errors too, in the
    /// order of the chat's file (a session counts them by index).
    pub history: Vec<(Role, String)>,
    /// The answer's text as it arrives, in pieces. Backends that can't
    /// stream ignore it; the panel shows the final [`AgentReply`] either way.
    pub stream: Option<UnboundedSender<String>>,
    /// The chat it is in, for a CLI that keeps a session per chat
    /// ([`session`]); none: one-shot (a merge).
    pub chat: Option<session::ChatState>,
}

/// Answers the user's messages. `reply` runs off the main thread; it may
/// take as long as it needs (a network call), and may write files of its
/// own, such as generated art, under `context.root`. Dropping the future
/// cancels the answer (the panel's Stop button), so a backend must clean
/// up on drop (kill its child process, abort its request).
pub trait AgentBackend: Send + Sync + 'static {
    /// Shown in the panel's header.
    fn name(&self) -> &str;

    /// The panel's first message.
    fn greeting(&self) -> &str {
        "Hi! Ask me to design new cards, rework the open card, write flavor text or fill in art prompts."
    }

    fn reply(&self, request: AgentRequest) -> BoxFuture<'static, anyhow::Result<AgentReply>>;

    /// Whether its requests get real cards as examples ([`examples`]):
    /// a model's do; the stub's, which reads none, don't.
    fn wants_examples(&self) -> bool {
        false
    }
}

/// The agent backend's name, for the Settings tab.
pub struct AgentBackendName(pub gpui_kit::SharedString);

impl gpui_kit::Global for AgentBackendName {}

/// The backend to use by default (a chat may pick another in the panel's
/// header, [`models`]): the agent backend setting (`codex`, `claude` or
/// `stub`; `MTG_AGENT` overrides it, [`crate::settings`]) forces one;
/// otherwise (`auto`) the Codex CLI when `codex` is installed, else the
/// Claude CLI when `claude` is, else the stub. A forced CLI that isn't
/// installed falls back to the stub.
pub fn choose_backend() -> Arc<dyn AgentBackend> {
    let wanted = crate::settings::get(crate::settings::Key::AgentBackend).trim().to_lowercase();
    let codex = || codex_cli::CodexCliBackend::detect().map(|b| Arc::new(b) as Arc<dyn AgentBackend>);
    let claude = || claude_cli::ClaudeCliBackend::detect().map(|b| Arc::new(b) as Arc<dyn AgentBackend>);
    let found = match wanted.as_str() {
        "stub" => None,
        "codex" => codex(),
        "claude" => claude(),
        other => {
            if !other.is_empty() && other != "auto" {
                eprintln!("agent backend {other} isn't codex, claude or stub; picking one");
            }
            codex().or_else(claude)
        }
    };
    if found.is_none() && (wanted == "codex" || wanted == "claude") {
        eprintln!("agent backend {wanted}, but no `{wanted}` executable was found; using the stub");
    }
    found.unwrap_or_else(|| Arc::new(stub::StubBackend))
}
