//! The agent: a chat in the right dock ([`panel`]) about the open set,
//! answered by an [`AgentBackend`]. The only backend so far is a stub that
//! understands a few phrasings ([`stub`]); a real LLM backend implements
//! the same trait and is passed to [`panel::AgentPanel::new`].
//!
//! A backend never touches the window: it answers with text and a list of
//! [`AgentAction`]s, which the workspace carries out (writing card files,
//! opening tabs), so every backend edits the project the same way.

pub mod panel;
pub mod stub;

use std::path::PathBuf;

use card::{Card, SetMeta};
use futures::future::BoxFuture;

/// What a backend knows when it answers: the set, its cards as they are
/// on disk, and the card in the active tab.
#[derive(Clone, Debug, Default)]
pub struct AgentContext {
    pub root: PathBuf,
    pub set: SetMeta,
    /// Every card that parses, with its file.
    pub cards: Vec<(PathBuf, Card)>,
    /// The active tab's card file and its text as the editor has it.
    pub active: Option<(PathBuf, String)>,
}

impl AgentContext {
    /// The active card, parsed, if the active tab is a card that parses.
    pub fn active_card(&self) -> Option<(PathBuf, Card)> {
        let (path, text) = self.active.as_ref()?;
        Some((path.clone(), Card::from_toml(text).ok()?))
    }
}

/// A change to the project an answer asks for.
#[derive(Clone, Debug, PartialEq)]
pub enum AgentAction {
    /// Write `card` to a new file in `cards/` and open it.
    CreateCard(Card),
    /// Replace the card file at `path` with `text` (the tab follows).
    UpdateCard { path: PathBuf, text: String },
    /// Open `path` in a tab, or show its tab.
    Open(PathBuf),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AgentReply {
    pub text: String,
    pub actions: Vec<AgentAction>,
}

impl AgentReply {
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            actions: Vec::new(),
        }
    }
}

/// Answers the user's messages. `reply` runs off the main thread; it may
/// take as long as it needs (a network call), and may write files of its
/// own, such as generated art, under `context.root`.
pub trait AgentBackend: Send + Sync + 'static {
    /// Shown in the panel's header.
    fn name(&self) -> &str;

    fn reply(
        &self,
        context: AgentContext,
        message: String,
    ) -> BoxFuture<'static, anyhow::Result<AgentReply>>;
}
