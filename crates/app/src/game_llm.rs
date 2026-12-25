//! The game's AI requests ([`card::game::bot`]) through the CLI the user
//! configured: one private, stateless call per request, with no agent
//! context, editing actions, chat history or set directory, isolated
//! exactly as the draft bots' calls (`draft_view/bots.rs`, whose plumbing
//! this reuses). The roles, their inputs and the order of the requests
//! live in `card::game::bot`; this file only carries them.
//!
//! AI prompt: game-strategist
//! AI prompt: game-tactician
//! AI prompt: game-judge
//! AI prompt: game-coach
//! AI prompt: game-review
//!
//! The game table holds a [`Transport`], not this file: the real one is
//! [`Cli`]; tests and screenshot runs give it a script instead, so no
//! provider is ever called from them.

use anyhow::{Context as _, Result, anyhow};
use card::game::bot::Request;
use futures::future::BoxFuture;

use crate::draft_view::bots;

/// Where the game's AI requests go.
pub trait Transport {
    /// The model label requests would go to now; `None` without a
    /// connected AI.
    fn model(&self) -> Option<String>;
    /// One request. The future runs off the main thread.
    fn ask(&self, model: &str, request: Request) -> BoxFuture<'static, Result<String>>;
}

/// The CLI the user configured.
pub struct Cli;

impl Transport for Cli {
    fn model(&self) -> Option<String> {
        model()
    }

    fn ask(&self, model: &str, request: Request) -> BoxFuture<'static, Result<String>> {
        let model = model.to_owned();
        Box::pin(async move { ask(&model, request).await })
    }
}

/// The label of the model the game's AI roles use now, as a game keeps
/// it in [`card::game::Control::Llm`]; `None` without a connected CLI.
pub fn model() -> Option<String> {
    bots::model()
}

/// Send one request to the CLI of `model` (the label the game started
/// with, [`bots::choice_for_label`]) and return its final answer.
pub async fn ask(model: &str, request: Request) -> Result<String> {
    // The model picked for the game's LLM bot, while its CLI is there.
    let choice = bots::choice_for_label(model).context(
        "The game's AI model isn't connected. Restore it in Settings, or let the scripted opponent take over.",
    )?;
    bots::run_as(&choice, request.instructions, request.input, request.timeout).await.map_err(reword)
}

/// The shared plumbing words its errors for drafts.
fn reword(e: anyhow::Error) -> anyhow::Error {
    let text = format!("{e:#}");
    anyhow!("{}", text.replace("draft CLI", "AI CLI").replace("draft model", "AI model").replace("a draft", "a game"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_from_the_shared_plumbing_speak_of_the_game() {
        let e = reword(anyhow!("The draft model did not finish its answer."));
        assert_eq!(e.to_string(), "The AI model did not finish its answer.");
        assert_eq!(
            reword(anyhow!("Unexpected tool use during a draft.")).to_string(),
            "Unexpected tool use during a game."
        );
    }
}
