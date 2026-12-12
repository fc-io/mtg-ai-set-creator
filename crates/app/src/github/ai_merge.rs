//! "Let AI merge" on the Resolve page (offered only with an AI connected,
//! `ResolveView::ai_on`): one request to the agent backend in
//! use (Codex, Claude or the stub, `crate::agent::choose_backend`) with the
//! file's three versions (`sync::ai::request`), answered with the merged
//! file, which must parse (as a card, for a card file) before the page
//! shows it to accept, edit or reject.

use std::path::PathBuf;

use crate::agent::{AgentContext, AgentRequest};

/// The three versions of one file, and who made theirs.
pub struct MergeInput {
    pub root: PathBuf,
    pub path: String,
    pub base: Option<String>,
    pub mine: String,
    pub theirs: String,
    pub them: String,
}

/// Asks the agent to merge; the merged text, checked. Runs off the main
/// thread (the backends may take a minute).
pub async fn merge(input: MergeInput) -> anyhow::Result<String> {
    let backend = crate::agent::choose_backend();
    let context = AgentContext {
        set: card::project::load_set(&input.root).unwrap_or_default(),
        root: input.root.clone(),
        ..Default::default()
    };
    // AI prompt: github-merge
    let message = sync::ai::request(&input.path, input.base.as_deref(), &input.mine, &input.theirs, &input.them);
    let request = AgentRequest { context, message, history: Vec::new(), stream: None, chat: None };
    let reply = backend.reply(request).await?;
    sync::ai::merged_from_answer(&input.path, &reply.text)
}

#[cfg(test)]
mod tests {
    use crate::agent::{AgentContext, stub};

    #[test]
    fn the_stub_answers_a_merge_with_a_valid_card() {
        let base = "name = \"Serra Angel\"\nrules_text = \"Flying\"\nflavor_text = \"Wings.\"\npower = \"4\"\n";
        let mine = base.replace("Flying", "Flying, vigilance");
        let theirs = base.replace("Flying", "Reach").replace("Wings.", "Light.").replace("\"4\"", "\"5\"");
        let request = sync::ai::request("card/serra_angel.toml", Some(base), &mine, &theirs, "Anna");
        let reply = stub::answer(&AgentContext::default(), &request);
        assert!(reply.actions.is_empty());
        let merged = sync::ai::merged_from_answer("card/serra_angel.toml", &reply.text).unwrap();
        let card = card::Card::from_toml(&merged).unwrap();
        assert_eq!(card.rules_text.as_deref(), Some("Flying, vigilance"));
        assert_eq!(card.flavor_text.as_deref(), Some("Light."));
        assert_eq!(card.power.as_deref(), Some("5"));
    }
}
