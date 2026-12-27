//! The AI Prompts page's entries for the agent's memory of a set
//! ([`crate::agent::memory`]): the recent changes, who wrote a card's
//! fields, the changes the user rejected, the Agent Instructions and the request
//! to save a chat's decisions to them.

use crate::agent::memory::{authorship, notes, recent, rejected};

use super::{PromptDoc, SAMPLE_MESSAGE, Sample};

/// The memory's [`PromptDoc`]s, for [`super::all`].
pub fn docs() -> Vec<PromptDoc> {
    vec![
        PromptDoc {
            id: "agent-recent-changes",
            title: "Recent changes",
            purpose: "The set's last changes from its history, so a follow-up (“do the same for blue”) needs no re-explaining: who made each, the request an agent change came from, and the fields it changed.",
            backend: "The agent backend, as part of the request context after the lore digest; read from the history (git) off the main thread as the message is sent. A resumed session gets it again only when a commit changed it.",
            fixed: || {
                recent::prompt_section(
                    &[recent::RecentCommit {
                        id: String::new(),
                        time: 0,
                        who: "the user".into(),
                        agent: true,
                        asked: Some("<the request>".into()),
                        undo: false,
                        redo: false,
                        message: String::new(),
                        files: vec![recent::RecentFile {
                            file: "card/<file>.toml".into(),
                            change: card::news::Change::Modified,
                            name: Some("<card name>".into()),
                            fields: vec![crate::agent::review::FieldChange {
                                field: "<field>".into(),
                                before: Some("<before>".into()),
                                after: Some("<after>".into()),
                            }],
                        }],
                        more: 0,
                    }],
                    0,
                )
            },
            dynamic: "The last 8 commits of the past 7 days that touched cards, lore pages, keywords, art styles or the Agent Instructions, newest first: when, who (the user, another person, or the agent with who asked and the request), and per file (4 at most) whether it was new, archived or renamed and the fields it changed, before → after (values cut at 120 characters); an Undo says so. 4,000 characters at most.",
            current: None,
            example: |sample| {
                let section = crate::agent::memory::history_of(&sample.context.root)
                    .map(|history| {
                        recent::prompt_section(&recent::collect(&history), crate::agent::threads::now() as i64)
                    })
                    .unwrap_or_default();
                match section.is_empty() {
                    true => "The set's history has no changes from the past 7 days.".into(),
                    false => section.trim_start().to_string(),
                }
            },
        },
        PromptDoc {
            id: "agent-authorship",
            title: "Who wrote a card's fields",
            purpose: "A line under the open card and each card sent in full whose fields the user and the agent both wrote, naming the user's, so the agent keeps the user's wording unless the request is about it. The repair round says the same per file.",
            backend: "The agent backend, as part of the request context; worked out from the card's versions in the history off the main thread, kept per card version.",
            fixed: || authorship::line(&["<field>".into(), "<field>".into()]),
            dynamic: "The card's name, cost, type line, rules, flavor text, art prompt, P/T, loyalty and translations whose current text the user wrote: the newest version that changed each is the user's (edits not yet committed and Undo are the user's).",
            current: None,
            example: |sample| {
                let memory = crate::agent::memory::collect(&sample.context, SAMPLE_MESSAGE);
                match memory.authors.first() {
                    Some((path, authorship)) => {
                        format!("{}:\n{}", crate::agent::prompt::file_name(path), authorship::line(&authorship.user))
                    }
                    None => "No card the request carries has fields written by both the user and the agent.".into(),
                }
            },
        },
        PromptDoc {
            id: "agent-rejected",
            title: "Rejected before",
            purpose: "The agent's changes the user undid, or rewrote within two hours, most relevant first, as negative examples: what the agent wrote, what the user kept and the request it came from.",
            backend: "The agent backend, as part of the request context, per message; recorded in .mtg/agent/memory.json from the history.",
            fixed: || {
                let example = rejected::Rejection {
                    id: String::new(),
                    time: 0,
                    file: "card/<file>.toml".into(),
                    name: Some("<card name>".into()),
                    field: "<field>".into(),
                    kind: rejected::Kind::Rewritten,
                    wrote: Some("<what the agent wrote>".into()),
                    kept: Some("<what the user kept>".into()),
                    asked: Some("<the request>".into()),
                };
                rejected::prompt_section(&[&example])
            },
            dynamic: "At most 3: those of the open card and the cards sent in full, then those of a field the message names (flavor, rules, art prompt, name), newest first; others only from the past day. Values cut at 200 characters.",
            current: None,
            example: |sample| {
                let record = rejected::load(&sample.context.root);
                let shown =
                    rejected::relevant(&record.rejected, &[], SAMPLE_MESSAGE, crate::agent::threads::now() as i64);
                match shown.is_empty() {
                    true => "None of the agent's changes in this set were undone or rewritten.".into(),
                    false => rejected::prompt_section(&shown).trim_start().to_string(),
                }
            },
        },
        PromptDoc {
            id: "agent-notes",
            title: "Agent Instructions",
            purpose: "The set's Agent Instructions (notes.md) in full: standing instructions sent with every AI request for this set, which the agent follows in every answer and proposes additions to with update_notes.",
            backend: "The agent backend, as part of the request context near the top, after the set's own rules (stable, for the prompt caches).",
            fixed: || notes::prompt_section_of("<the Agent Instructions, in full>"),
            dynamic: "The whole file, cut at 8,000 characters with a note.",
            current: None,
            example: |sample| match notes::prompt_section(&sample.context.root) {
                text if text.is_empty() => "The set has no notes.md.".into(),
                text => text,
            },
        },
        PromptDoc {
            id: "agent-save-decisions",
            title: "Save this chat's decisions as Agent Instructions",
            purpose: "The chat's “Save this chat's decisions as Agent Instructions” link: asks the agent to draft the chat's decisions and preferences as update_notes lines, which are written with Undo like any change.",
            backend: "The agent backend, as a message in the chat (shown as “Save this chat's decisions as Agent Instructions”), with the request context.",
            fixed: || notes::SAVE_DECISIONS.to_string(),
            dynamic: "Nothing: the chat so far and the Agent Instructions go with it as with any message.",
            current: None,
            example: |sample: &Sample| super::agent_prompt(sample, notes::SAVE_DECISIONS),
        },
    ]
}
