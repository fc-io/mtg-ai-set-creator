//! Who asked for an agent change and which AI made it, for its history
//! commit's trailers (`card::attribution`, `docs/agent.md`, "Applied
//! changes"): every commit the agent or an image backend makes goes
//! through [`agent_mark`] or [`art_mark`].
//!
//! Who asked is the person whose own edits the set's history records:
//! the GitHub account when signed in ("Name <id+login@users.noreply…>"),
//! else the git user name in the set's folder, else the computer's user.

use std::path::Path;

use card::attribution::AgentMark;
use gpui_kit::App;

use crate::agent::models::{Choice, Engine};
use crate::art::ArtBackend;
use crate::art::model_line::Kind;
use crate::settings::{self, Key};

/// Who asks, in the app: the GitHub account, else [`cli_requester`].
pub fn requester(root: &Path, cx: &App) -> String {
    match crate::github::account::get(cx).user {
        Some(user) => github(&user.login, user.id, user.name.as_deref()),
        None => cli_requester(root),
    }
}

/// "Name <id+login@users.noreply.github.com>", as the account's commits
/// in a shared set are signed (`sync::setup::Identity::github`).
fn github(login: &str, id: u64, name: Option<&str>) -> String {
    let identity = sync::setup::Identity::github(login, id, name);
    format!("{} <{}>", identity.name, identity.email)
}

/// Who asks without the app's account (`generate-art`): the git user name
/// in the set's folder, else the computer's user name.
pub fn cli_requester(root: &Path) -> String {
    crate::workspace::reviews::git_user_name(root)
        .or_else(|| ["USER", "USERNAME"].iter().find_map(|var| std::env::var(var).ok()))
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "unknown".into())
}

/// An agent answer's mark as asked for, before the run says what it
/// really ran with ([`ran`]): the chat's `choice` (`None`: a backend
/// that isn't one of the CLIs, named `backend`), its model when the CLI's
/// default (`default_model`), its reasoning effort (Codex's from its
/// config, `codex_effort`, when none was picked; "default" for a CLI
/// given none), `requester` and what they asked.
pub fn agent_mark(
    choice: Option<&Choice>,
    backend: &str,
    default_model: Option<&str>,
    codex_effort: Option<&str>,
    requester: &str,
    asked: &str,
) -> AgentMark {
    let mark = match choice {
        Some(choice) => {
            let model = match (choice.engine, choice.model.as_str()) {
                (Engine::Stub, _) => "",
                (_, "") => default_model.unwrap_or_default(),
                (_, model) => model,
            };
            let effort = match (choice.engine, choice.effort.as_str()) {
                (Engine::Stub, _) => "",
                (Engine::Codex, "") => codex_effort.unwrap_or("default"),
                (_, "") => "default",
                (_, effort) => effort,
            };
            AgentMark::new(choice.engine.id(), model, requester).with_reasoning(effort)
        }
        None => AgentMark::new(backend, "", requester),
    };
    mark.with_prompt(asked)
}

/// `mark` with what the run reported it ran with: the model's real id,
/// the effort and the CLI's version.
pub fn ran(mut mark: AgentMark, ran: &crate::agent::ran::RanWith) -> AgentMark {
    let take = |value: &str, old: &mut String| {
        if !value.is_empty() {
            *old = value.to_string();
        }
    };
    take(&ran.model, &mut mark.model);
    take(&ran.effort, &mut mark.reasoning);
    take(&ran.tool, &mut mark.tool);
    mark
}

/// An image backend's mark: "Codex image" with the Codex art model (the
/// setting, else Codex's config's), "OpenAI image" with its model, fal.ai
/// and mflux with theirs, else the backend's name.
pub fn art_mark(backend: &dyn ArtBackend, requester: &str) -> AgentMark {
    let name = backend.name();
    let (agent, model) = match Kind::of(name) {
        Kind::Codex => (
            "Codex image".to_string(),
            settings::get_opt(Key::CodexArtModel)
                .or_else(|| {
                    crate::agent::models::codex_config().as_deref().and_then(crate::agent::models::config_model)
                })
                .unwrap_or_default(),
        ),
        Kind::OpenAi => ("OpenAI image".into(), settings::get(Key::OpenAiImageModel)),
        Kind::Fal => ("fal.ai".into(), settings::get(Key::FalModel).trim_matches('/').to_string()),
        Kind::Mflux => ("mflux".into(), name.trim_start_matches("mflux").trim().to_string()),
        Kind::Other => (name.to_string(), String::new()),
    };
    // The CLI's version, for Codex: what drew it.
    let tool = match Kind::of(name) {
        Kind::Codex => crate::agent::codex_cli::find_codex().and_then(|bin| crate::agent::ran::version(&bin)),
        _ => None,
    };
    AgentMark::new(&agent, &model, requester).with_tool(tool.as_deref().unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_records_the_backend_model_effort_and_request() {
        let me = "Fredrik Carlsson <1+fc@users.noreply.github.com>";
        let codex = Choice::new(Engine::Codex, "gpt-5.2-codex").with_effort("high");
        let mark = agent_mark(Some(&codex), "Codex", None, None, me, "A white flyer");
        assert_eq!(
            mark.trailers(),
            "Agent: codex\nModel: gpt-5.2-codex\nReasoning: high\nRequested-by: Fredrik Carlsson \
             <1+fc@users.noreply.github.com>\nPrompt: A white flyer"
        );
        // The CLI's defaults, as they are.
        let default = Choice::new(Engine::Codex, "");
        let mark = agent_mark(Some(&default), "Codex", Some("gpt-5.3"), Some("medium"), me, "x");
        assert_eq!(mark.ai(), "Codex gpt-5.3 · medium");
        // Claude given no effort: "default", said.
        let claude = Choice::new(Engine::Claude, "opus");
        let mark = agent_mark(Some(&claude), "Claude", None, Some("high"), me, "x");
        assert_eq!(mark.reasoning, "default");
        // Then what the run reported: the real model and the CLI's version.
        let reported = crate::agent::ran::RanWith {
            model: "claude-opus-4-5-20251101".into(),
            effort: "default".into(),
            tool: "Claude Code 2.1.311".into(),
        };
        let mark = ran(mark, &reported);
        assert_eq!(mark.ai(), "Claude Opus 4.5 · thinking default");
        assert!(
            mark.trailers()
                .contains("Model: claude-opus-4-5-20251101\nReasoning: default\nTool: Claude Code 2.1.311\n")
        );
        let stub = Choice::new(Engine::Stub, "");
        assert_eq!(agent_mark(Some(&stub), "Helper", None, None, me, "x").ai(), "Built-in helper");
        assert_eq!(github("fc", 1, Some("Fredrik Carlsson")), me);
        assert_eq!(github("fc", 1, None), "fc <1+fc@users.noreply.github.com>");
    }
}
