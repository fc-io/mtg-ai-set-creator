//! Every prompt the app sends to an AI, for the read-only AI Prompts page
//! (Help ▸ AI Prompts, [`view`]): what each is for, which backend gets it,
//! its fixed text and what is added at request time, and an example
//! assembled for the open set and card without sending anything.
//!
//! The texts come from the constants and builders the app sends, never
//! copies. A new prompt is a [`PromptDoc`] in [`all`], and its builder or
//! call site carries an `AI prompt: <id>` comment; a test checks that each
//! marker is registered and that every place that sends to an AI has one.

mod game;
mod memory;
pub mod view;

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use card::fresh::{FreshField, FreshRequest};
use card::{Card, SetMeta};

use crate::agent::session::{compaction, diff};
use crate::agent::{AgentContext, Role, card_history, codex_cli, fresh, lore, prompt, refs, scryfall};
use crate::art;

/// The open set and card, as the examples use them.
#[derive(Clone, Debug, Default)]
pub struct Sample {
    pub context: AgentContext,
    /// Whether the card in `context.active` is open, rather than picked
    /// because no card was open.
    pub card_open: bool,
}

impl Sample {
    /// `root`'s set and cards, with `card` (a card file) as the open card,
    /// else the first card in collector-number order.
    pub fn load(root: &Path, card: Option<&Path>) -> Self {
        let set = card::project::load_set(root).unwrap_or_default();
        let cards = crate::set_cards::SetCards::read_cards(root);
        Self::of(root, set, cards, card)
    }

    pub fn of(root: &Path, set: SetMeta, cards: Vec<(PathBuf, Card)>, card: Option<&Path>) -> Self {
        let open = card.and_then(|path| Some((path.to_path_buf(), std::fs::read_to_string(path).ok()?)));
        let card_open = open.is_some();
        let active = open.or_else(|| cards.first().map(|(path, card)| (path.clone(), card.to_toml())));
        let context = AgentContext { root: root.to_path_buf(), set, cards, active, ..Default::default() };
        Self { context, card_open }
    }

    fn card(&self) -> Option<(PathBuf, Card)> {
        self.context.active_card()
    }

    fn filename(&self) -> String {
        self.card().map(|(path, _)| prompt::file_name(&path)).unwrap_or_default()
    }
}

/// One prompt on the page.
pub struct PromptDoc {
    /// The id its `AI prompt: <id>` markers use.
    pub id: &'static str,
    pub title: &'static str,
    /// What it's for.
    pub purpose: &'static str,
    /// Which backend gets it, and how.
    pub backend: &'static str,
    /// The exact fixed text, built from what the app sends.
    pub fixed: fn() -> String,
    /// What is added at request time.
    pub dynamic: &'static str,
    /// About the open set, shown beside the fixed text (the set's
    /// art_style).
    pub current: Option<fn(&Sample) -> String>,
    /// The whole prompt for the open set and card, assembled offline.
    pub example: fn(&Sample) -> String,
}

/// The message the agent request example answers.
pub const SAMPLE_MESSAGE: &str = "Make a red common removal spell for the set.";

/// How an example that couldn't be built starts, before why: said as
/// that on the page, never shown as if it were the prompt.
const EXAMPLE_FAILED: &str = "This example couldn’t be built: ";

/// The page's text for an example that failed with `error`.
fn failed(error: impl std::fmt::Display) -> String {
    format!("{EXAMPLE_FAILED}{error}")
}

/// Constructed with a collection of the sample's set and a deck of its first
/// cards, for the examples.
fn play_sample(sample: &Sample) -> AgentContext {
    use crate::agent::play::{Listed, OpenDeck, PlayContext};
    let set = &sample.context.set;
    let code = if set.code.trim().is_empty() { "SET" } else { set.code.trim() };
    let cards = sample.context.cards.iter().filter_map(|(path, card)| {
        let id = card::card_ids::id_of(&sample.context.root, path)?;
        Some((format!("{code}:{id}"), card.clone()))
    });
    let pool = card::play::Pool::of(cards.collect());
    let mut deck = card::decks::DeckFile::named("Sample Deck");
    for card in pool.iter().filter(|card| !card.is_token()).take(12) {
        deck.set_count(card::decks::Part::Main, card.key, 4);
    }
    let collection = card::play::Collection {
        name: code.into(),
        format: card::play::Format::of(&[code.into()]),
        folder: code.into(),
        ..Default::default()
    };
    let key = card::play::deck_key(code, "Sample Deck");
    let listed = Listed { key: key.clone(), name: deck.name.clone(), main: deck.main_count(), flagged: false };
    let play = PlayContext {
        collections: vec![collection],
        collection: Some(code.into()),
        decks: vec![listed],
        open: Some(OpenDeck::of(key, deck)),
        pool: pool.into(),
        ..Default::default()
    };
    AgentContext { root: sample.context.root.clone(), play: Some(Box::new(play)), ..Default::default() }
}

/// A repair round for one deck's problem.
fn deck_repair(message: &str, fix: &str) -> String {
    crate::agent::check::repair_request(&[crate::agent::check::FileProblems {
        file: "collections/SWE + NOR/decks/Burn.toml".into(),
        name: None,
        problems: vec![crate::agent::check::Problem {
            id: "deck-size".into(),
            error: false,
            message: message.into(),
            fix: Some(fix.into()),
        }],
        user_written: Vec::new(),
    }])
}

/// A stand-in card for the fixed text of builders that take one.
fn stand_in() -> Card {
    Card::from_toml("name = \"<card name>\"\nmana_cost = \"{1}{R}\"\ntype_line = \"Creature — Elemental\"\n")
        .unwrap_or_else(|_| Card::named("<card name>"))
}

/// The agent's whole prompt for `message` about the sample, as the panel
/// sends it.
fn agent_prompt(sample: &Sample, message: &str) -> String {
    prompt::user_prompt(&sample.context, &[], message)
}

/// "The open card" or "The first card (no card was open)": which card an
/// example uses.
fn which_card(sample: &Sample) -> String {
    match (sample.card(), sample.card_open) {
        (Some((path, card)), true) => {
            format!("For the open card, {} ({}).\n\n", card.full_name(), prompt::file_name(&path))
        }
        (Some((path, card)), false) => {
            format!(
                "No card was open: for {} ({}), the set's first card.\n\n",
                card.full_name(),
                prompt::file_name(&path)
            )
        }
        (None, _) => "The set has no cards.\n\n".into(),
    }
}

/// The set's lore pages marked `Agent: always`, for the request
/// context's entry: every request has them in full.
fn current_always(sample: &Sample) -> String {
    let mut marked: Vec<String> = card::lore::pages(&sample.context.root)
        .into_iter()
        .filter(|page| page.always_for_agent)
        .map(|page| format!("lore/{}.md", page.id))
        .collect();
    marked.sort();
    match marked.is_empty() {
        true => "No lore page of this set is marked “Agent: always”.".into(),
        false => format!("Every request has these lore pages in full, as “The set's own rules”: {}", marked.join(", ")),
    }
}

/// The set's style for the art prompt's entry: which one, and its parts.
fn current_style(sample: &Sample) -> String {
    use card::art_styles::{Origin, Resolved};
    let set_style = sample.context.set.art_style.trim();
    let resolved = card::art_styles::resolve(&sample.context.root, set_style, &[]);
    let parts = art::prompt::style_parts(&resolved);
    let which = match &resolved {
        Resolved::Inline(_) => "This set's art_style is text, not a style id: it is the style as it is.".to_string(),
        Resolved::Style(entry) => {
            let origin = match entry.origin {
                Origin::BuiltIn => "built in",
                Origin::Edited => "the set's edited copy",
                Origin::Own => "the set's own",
            };
            let set = if set_style.is_empty() { "no art_style, so the default" } else { "art_style" };
            let refs = entry.style.references.len();
            let refs = if refs == 0 { String::new() } else { format!(", {refs} reference image(s)") };
            format!("This set's {set}: {} ({}, {origin}{refs})", entry.id, entry.label())
        }
    };
    let avoid = if parts.avoid.is_empty() { "—".to_string() } else { parts.avoid };
    format!("{which}\nStyle: {}\nAvoid: {avoid}", parts.style)
}

/// `heading` then `text`, as the examples join their parts.
fn part(out: &mut String, heading: &str, text: &str) {
    let _ = write!(out, "──── {heading} ────\n{}\n\n", text.trim_end());
}

/// Every prompt the app sends to an AI, in the page's order.
pub fn all() -> Vec<PromptDoc> {
    vec![
        PromptDoc {
            id: "agent-system",
            title: "Agent system prompt",
            purpose: "Explains the card format, design guidelines and the actions block the app carries out. Sent with every agent request, from the chat, the card sidebar, lore and merges. With the lookup tools on, the less common actions (print runs, reviews and so on) are only named, by topic, and the how_to tool gives a topic whole (Agent lookup tools). Its print runs and boosters part explains the model (runs as finite sheets, boosters collated without replacement, the booster types, sizing) and the print actions.",
            backend: "The agent backend: the Codex CLI gets it as developer_instructions with a line telling it not to use tools (the example shows that); the Claude CLI as --system-prompt. The stub uses no prompt.",
            fixed: crate::agent::guide::whole,
            dynamic: "Nothing: it is the same for every request and every set.",
            current: None,
            example: |_| codex_cli::developer_instructions(false),
        },
        PromptDoc {
            id: "agent-tools",
            title: "Agent lookup tools",
            purpose: "With Settings ▸ Agent ▸ Let the agent look things up on, added to the agent system prompt: the read-only tools the app's own MCP server gives the agent (read and search cards and lore, lint and fit checks of a draft, set facts, Scryfall, whole review threads, how the actions of a topic work) and that changes still go only through the actions block. The system prompt's “You have no tools” sentence then says it can't touch files except through its actions.",
            backend: "The agent backend: both CLIs, with the app's MCP server (mtg_set) as their only one; Codex also gets a line to use those tools and not the shell.",
            fixed: || crate::agent::tools::TOOLS_PROMPT.trim().to_string(),
            dynamic: "Nothing: the tools read the set when called.",
            current: None,
            example: |_| crate::agent::tools::TOOLS_PROMPT.trim().to_string(),
        },
        PromptDoc {
            id: "card-filter",
            title: "AI card filter",
            purpose: "Find cards that match a custom filter in the set or collection.",
            backend: "The chat model, in an isolated folder without tools. The built-in helper runs locally.",
            fixed: || crate::agent::card_filter::INSTRUCTIONS.to_owned(),
            dynamic: "Filter text and batches of up to 32 cards, including their faces and reminders. Only uncached sets are sent.",
            current: None,
            example: |sample| crate::agent::card_filter::input("burn spells", &sample.context.cards.iter().take(3).map(|(_,card)|card.clone()).collect::<Vec<_>>()),
        },
        PromptDoc {
            id: "agent-request",
            title: "Agent request context",
            purpose: "The user message of an agent request that starts a CLI session (a chat's first message, or the first in a new session), and of every request without one (the stub, a fresh value, a merge): the set as it is now and the message typed in the chat (or a button's request). Later messages of the chat send only what changed (Resumed session message).",
            backend: "The agent backend (Codex CLI on stdin, Claude CLI as its prompt).",
            fixed: || prompt::user_prompt(&AgentContext::default(), &[], "<the message>"),
            dynamic: "set.toml (and goals.toml); the lore pages marked “Agent: always” in full (the set's own rules, up to 8,000 characters); one line per card (file, name, cost, type, rarity, number, P/T, rules, whether it has flavor text and an art prompt); in a set not in English, its dictionary's words and how its translated cards are worded (English → translation pairs for the cards most like the open card or the message, then the most recently changed, up to 5,000 characters); the set's goals and the 8 biggest gaps (when the set has goals or archetypes); a digest of the lore with the pages linked to the open card in full; the print runs and booster files with their status (see Print runs and boosters); the set's own checks (checks.toml: how to write one with set_check, and the set's, a line each); the open card's TOML and its lints; the earlier versions of the open card and of cards referenced with @ or named in the message (see Earlier versions of cards); the thread: the newest messages whole, the app's errors among them (“App (error): …”, so the agent can put right what didn't apply), as many as fit 120,000 characters (only one over that by itself is cut, saying how many characters are missing), older ones as one summary of what the user asked and what the answers changed, with values; in a new session seeded from a chat that was summarized (Chat summary), that summary before the newest messages instead, and for Codex where the whole chat is (.mtg/agent/chats/<id>.json, the one file it may read); the message.",
            current: Some(current_always),
            example: |sample| {
                format!(
                    "{}With the message “{SAMPLE_MESSAGE}” and no thread:\n\n{}",
                    which_card(sample),
                    agent_prompt(sample, SAMPLE_MESSAGE)
                )
            },
        },
        PromptDoc {
            id: "draft-bots",
            title: "Draft opponents",
            purpose: "Choose a card, explain the choice and update the seat’s strategy. At the end build a deck and assess how that strategy worked.",
            backend: "A separate, tool-free Codex or Claude CLI request per seat and decision. Invalid picks get up to three retries. Forced picks (the last card of a pack) and Non-LLM bots send nothing.",
            fixed: || crate::draft_view::bots::INSTRUCTIONS.into(),
            dynamic: "The seat’s own pool, visible rules and keywords, draft style, strategy, pack and any guide ranks for this pack. The response schema lists the offered IDs. Retries include the validation problem and allowed IDs. Builds include that seat’s pick history.",
            current: None,
            example: |sample| crate::draft_view::bots::example(&sample.card().map(|(_, c)| c).unwrap_or_else(stand_in)),
        },
        PromptDoc {
            id: "agent-references",
            title: "Files referenced with @",
            purpose: "The files a chat message references with @ (cards, lore pages, art styles, print runs, boosters, set.toml, art images), sent with the request ahead of the open card, so “@card/serra_angel.toml make a variant” needn't open the card first.",
            backend: "The agent backend, as part of the request context; follow-up rounds send them again.",
            fixed: || {
                refs::prompt_section(&[
                    refs::Attachment {
                        rel: "card/<file>.toml".into(),
                        body: refs::Body::Text { text: "<the file's TOML, as it is now>".into(), cut_from: None },
                    },
                    refs::Attachment {
                        rel: "card art/<file>.png".into(),
                        body: refs::Body::Image("An image (<format>, <size>, <w>×<h> px): art version <n> of <versions> of <card> (<card file>). You can't see the picture itself.".into()),
                    },
                ])
            },
            dynamic: "Per file its path and, for a text file, its whole contents (cut with a note past 100,000 characters, and 150,000 for all of them; at most 20 files), for an image its format, size, pixels and which card's art version it is; a file that is gone says so.",
            current: None,
            example: |sample| {
                let Some((path, _)) = sample.card() else { return "No card in the open set to reference.".into() };
                let rel = card::paths::rel(&sample.context.root, &path);
                let mut context = sample.context.clone();
                context.references = refs::attach(&context.root, std::slice::from_ref(&rel));
                let message = format!("@{rel} make a variant");
                prompt::user_prompt(&context, &[], &message)
            },
        },
        PromptDoc {
            id: "agent-card-history",
            title: "Earlier versions of cards",
            purpose: "The recent versions of the cards a chat message is about, from the set's history (the versions the card tab's History lists), so “bring back the previous flavor” can restore an old value without the user pasting it.",
            backend: "The agent backend, as part of the request context after the open card; read from the history (git) off the main thread as the message is sent. Not sent with a request for a fresh value of one field.",
            fixed: || {
                card_history::prompt_section(
                    &[card_history::CardVersions {
                        file: "<file>.toml".into(),
                        changes: vec![card_history::Change {
                            time: None,
                            author: card::history::Author::You,
                            first: false,
                            fields: vec![crate::agent::review::FieldChange {
                                field: "<field>".into(),
                                before: Some("<its value before>".into()),
                                after: Some("<after>".into()),
                            }],
                        }],
                    }],
                    0,
                )
            },
            dynamic: "For the open card, then cards referenced with @, then cards whose names the message mentions (3 cards at most): its last 12 versions, newest first, each with when, whether the agent or the user made it and the fields it changed, before → after (values cut at 400 characters, 5,000 characters per card); edits not yet committed to the history (it commits a burst of edits after 5 s) come first. Versions that change no field are left out.",
            current: None,
            example: |sample| {
                let section = card_history::section_for(&sample.context, SAMPLE_MESSAGE);
                match section.is_empty() {
                    true => format!("{}The card has no earlier versions in the set's history yet.", which_card(sample)),
                    false => format!("{}{}", which_card(sample), section.trim_start()),
                }
            },
        },
        PromptDoc {
            id: "agent-follow-up",
            title: "Follow-up round",
            purpose: "Sent by itself after an answer that said part of a request is left (its “remaining” count and what): asks for the next batch, round after round until nothing is left, up to Settings ▸ Agent ▸ Rounds per run (40), stopping early when rounds make no progress. After an answer that was cut off it asks for a smaller batch (“Do at most 6 items this round”); after one whose actions weren't valid JSON it says where the JSON broke and how many of its actions were read, and asks for the rest, written as strict JSON.",
            backend: "The agent backend, as a message with the request context; the chat shows no message for it, only “Round 7 · 68 done · about 312 left · 14:32” while it runs.",
            fixed: || {
                prompt::follow_up_request(
                    "<the request that started it, in full>",
                    &prompt::FollowUp {
                        remaining: Some(9),
                        more: "<the answer's “more”>",
                        done: "Done for it so far (<count>: <counts per kind>; the last 50, after <n> more):\n- <card \
                               name> (<card file>): new card, applied",
                        ..Default::default()
                    },
                )
            },
            dynamic: "What the last answer said is left (its “remaining” count and what); what the run did so far: counts per kind (new cards, cards changed, art, lore pages, print changes) and the last 50 files with what each is and whether it was applied or undone; after a cut-off answer, the most items to do; after an answer whose actions weren't valid JSON, the parser's error, the text around the break and how many actions before it were read; the user's message that started the request, in full (the thread cuts long messages); then the request context, with the files the request referenced with @.",
            current: None,
            example: |sample| {
                let mut job = crate::agent::job::Job::default();
                let made: Vec<crate::agent::AgentAction> = sample
                    .context
                    .cards
                    .iter()
                    .take(2)
                    .map(|(_, card)| crate::agent::AgentAction::CreateCard {
                        card: Box::new(card.clone()),
                        art: Vec::new(),
                        folder: String::new(),
                        from: None,
                    })
                    .collect();
                job.record(crate::agent::job::done_items(&made, &sample.context.root, ""));
                let done = job.done_note(|_| Some("applied"));
                let follow = prompt::FollowUp {
                    remaining: Some(9),
                    more: "9 more cards from the notes: …",
                    done: &done,
                    ..Default::default()
                };
                let message = prompt::follow_up_request("Add these 21 cards from my notes: …", &follow);
                let mut out = String::new();
                part(&mut out, "The message (the set's first cards stand in for what was made)", &message);
                part(&mut out, "The whole request", &agent_prompt(sample, &message));
                out
            },
        },
        PromptDoc {
            id: "agent-repair",
            title: "Repair round",
            purpose: "Sent by itself after an answer's changes are written (each round of a big job too) when checking them found problems the answer brought: a card file that doesn't parse, new lint errors and warnings (art prompts not in English or with style words among them), text that doesn't fit the card at a readable size, another TOML file that doesn't parse. Asks the model to fix only those. At most one repair round per answer; Settings ▸ Agent ▸ Check and fix the agent's changes turns it off.",
            backend: "The agent backend, in the same chat and session, as a message with the request context; the chat shows no message for it, only “Fixing 2 problems…” while it runs and a note under the answers.",
            fixed: || {
                let problem = |id: &str, message: &str, fix: &str| crate::agent::check::Problem {
                    id: id.into(),
                    error: false,
                    message: message.into(),
                    fix: Some(fix.into()),
                };
                crate::agent::check::repair_request(&[crate::agent::check::FileProblems {
                    file: "<card file>".into(),
                    name: Some("<card name>".into()),
                    problems: vec![problem("<lint id>", "<the lint's message>", "<the lint's fix>")],
                    user_written: vec!["<a field the user wrote>".into()],
                }])
            },
            dynamic: "Per file the answer created or updated that has problems: its path and card name, then each problem: error or warning, the lint's id (parse, text-fit or a lint's), its message and its fix; at most 40 problems. Then, once per kind of lint whose fix the agent writes (art prompts), how to fix it. Then the request context.",
            current: None,
            example: |sample| {
                let found = sample
                    .context
                    .cards
                    .iter()
                    .take(1)
                    .map(|(path, card)| crate::agent::check::FileProblems {
                        file: card::paths::rel(&sample.context.root, path),
                        name: Some(card.name.clone()),
                        problems: vec![crate::agent::check::Problem {
                            id: "etb-wording".into(),
                            error: false,
                            message: "Modern templating says \"enters\", not \"enters the battlefield\".".into(),
                            fix: Some("Use \"enters\"".into()),
                        }],
                        user_written: Vec::new(),
                    })
                    .collect::<Vec<_>>();
                let message = crate::agent::check::repair_request(&found);
                let mut out = String::new();
                part(&mut out, "The message (a made-up problem on the set's first card)", &message);
                part(&mut out, "The whole request", &agent_prompt(sample, &message));
                out
            },
        },
        PromptDoc {
            id: "agent-self-review",
            title: "Self-review",
            purpose: "Sent by itself, with Settings ▸ Agent ▸ Review answers before writing them on (off by default), when an answer to a message arrives that changes something and parsed whole: before anything is written, the model checks its draft against the request, Oracle templating, the set's facts, the lore and the set's own checks, and answers NO CHANGES or the whole corrected actions block, which is written instead. Not for a big job's rounds (nor an answer that leaves items for them), repair rounds or fresh values.",
            backend: "The agent backend, in the same chat and session, as a message with the request context; the chat shows no message for it, only “Reviewing the answer…” while it runs and a note under the answer.",
            fixed: || {
                let draft = crate::agent::AgentReply {
                    answer: Some("<your answer, with its actions block>".into()),
                    ..Default::default()
                };
                crate::agent::self_review::request("<the request>", &draft)
            },
            dynamic: "The user's message, and the whole answer as the model wrote it (its actions block included, up to 30,000 characters). Then the request context (in a resumed session, only what changed).",
            current: None,
            example: |sample| {
                let draft = crate::agent::AgentReply {
                    answer: Some("Here is a removal spell.\n```actions\n{\"actions\": [{\"type\": \"create_card\", \"filename\": \"cinder_snap.toml\", \"toml\": \"name = \\\"Cinder Snap\\\"\\n…\"}]}\n```".into()),
                    ..Default::default()
                };
                let message = crate::agent::self_review::request(SAMPLE_MESSAGE, &draft);
                let mut out = String::new();
                part(&mut out, "The message (a made-up answer to the sample message)", &message);
                part(&mut out, "The whole request", &agent_prompt(sample, &message));
                out
            },
        },
        PromptDoc {
            id: "agent-resumed",
            title: "Resumed session message",
            purpose: "Every message of a chat after the one that started its CLI session goes on in that session, which already has the conversation and compacts it itself: instead of the whole request context it says what changed since the session's last message.",
            backend: "The Claude CLI (--resume <id>) and the Codex CLI (codex exec resume <id>), on stdin, with the system prompt and every isolating flag as on any call. Requests for a fresh value, merges and the stub never resume.",
            fixed: || {
                format!(
                    "{}\n# <a section that didn't change>: {}\n\n<a section that changed, in full>\n\n# <a section gone since>: none now\n\n{}\nUser: <a message the session hasn't seen>\nApp (error): <an error of the app's it hasn't seen>\n\n{}\nYour answer to “<the request>”: <its changes, applied or undone>\n{}",
                    diff::RESUMED,
                    diff::UNCHANGED,
                    diff::SINCE,
                    diff::OUTCOMES,
                    prompt::message_section("<the message>")
                )
            },
            dynamic: "Each section of the request context (set.toml and the goals, the set's own rules, the card list, the gaps, the language, the dictionary, the wording, the lore, the art styles, the keywords, the print files, the earlier versions) in full when it changed since the session last saw it (compared by hash; the earlier versions without their times), else one line; a section gone since says “none now”, once. Always in full: the files referenced with @, the open card and its lints. Then the chat's messages the session hasn't seen (notes the app added, a balance check's cards, a message whose answer failed, the app's errors as “App (error): …”, such as an action of the last answer that didn't apply), within the thread's budget; the changes of earlier answers it hasn't seen as they are now (the last answer's, or one undone or rejected since); the message. Never the conversation so far.",
            current: None,
            example: |sample| {
                let (sections, notes) = diff::record(&sample.context, &[], SAMPLE_MESSAGE);
                let session = crate::agent::session::ChatSession { sections, notes, seen: 2, ..Default::default() };
                let history = [(Role::User, SAMPLE_MESSAGE.to_string()), (Role::Agent, "<the answer>".to_string())];
                let message = "Now give it flavor text.";
                let resumed = diff::resumed(&sample.context, &history, message, &session);
                format!(
                    "{}After “{SAMPLE_MESSAGE}” and its answer, with the set unchanged:\n\n{}",
                    which_card(sample),
                    resumed.input
                )
            },
        },
        PromptDoc {
            id: "agent-compaction",
            title: "Chat summary (compaction)",
            purpose: "When a chat goes on in a new CLI session (another backend, the set folder moved, a newer app, its session gone or full) and its messages don't fit the thread's 120,000 characters, the older ones are summarized first, a request with its answer, keeping file names, exact values, decisions and open requests. The summary is kept in the chat's file and goes to the new session in their place, with the newest messages whole; the next new session reuses it while the rest fits.",
            backend: "The chat's CLI (Claude or Codex), one call without a session, with the agent system prompt; the answer is kept, not shown (the answer under it says “earlier messages summarized”). When it fails, or comes back empty, without its last line or with actions, the older messages go as the thread's mechanical summary instead.",
            fixed: || compaction::SUMMARY_REQUEST.to_string(),
            dynamic: "The chat's summary so far, when it has one; the messages to summarize, oldest first, labeled User, App (error) and You as in the request: all but the newest that fit 104,000 characters (the rest of the budget is the summary's), whole up to 300,000 characters, older ones as the mechanical summary.",
            current: None,
            example: |sample| {
                let older = [
                    (Role::User, SAMPLE_MESSAGE.to_string()),
                    (Role::Agent, "Here is Cinder Snap: {R}, instant, 2 damage.\n(Changes in this answer:\n- cinder_snap.toml: new card (applied))".to_string()),
                ];
                let seed = compaction::Seed {
                    summary: Some(("<the summary>".into(), 2)),
                    recent: vec![(Role::User, "<the newest messages, whole>".into())],
                    ..Default::default()
                };
                let chat_file = compaction::chat_file("<id>");
                let mut out = String::new();
                part(&mut out, "The summary call", &compaction::summary_request(None, &older));
                let seeded = compaction::seed_prompt(&sample.context, &seed, "<the message>", Some(&chat_file));
                part(&mut out, "The new session's first message, for Codex", &seeded);
                out
            },
        },
        PromptDoc {
            id: "agent-print",
            title: "Print runs and boosters",
            purpose: "The part of every agent request about the set's print runs and booster files, so “create print runs for 24 draft boosters” or “regenerate draft night” can be answered with the print actions (create_boosters, size_runs, generate, check, …) the system prompt describes.",
            backend: "The agent backend, inside the request context.",
            fixed: crate::agent::print::prompt::fixed_text,
            dynamic: "The cards that print by rarity; each print run (template, sheet × sheets, copies printed, the booster files using it) and booster file (type and count, sources per slot, extras) with its status from the warnings: ✓ ready, not generated, out of date, a run changed, shortfall, short boosters, leftovers.",
            current: None,
            example: |sample| crate::agent::print::prompt::prompt_section(&sample.context.root),
        },
        PromptDoc {
            id: "suggest-field",
            title: "Suggest a field",
            purpose: "The card sidebar's Suggest ▸ Name, Mana Cost, … : a fresh value for one field. The field's current value is left out of the whole prompt, the thread and lints too, and the answer may set only that field.",
            backend: "The agent backend, as a message with the request context (without the field's value).",
            fixed: || {
                let card = stand_in();
                let mut out = String::new();
                for field in FreshField::ALL {
                    part(&mut out, field.label(), &fresh::request(&card, FreshRequest::new(field, 0)));
                }
                out
            },
            dynamic: "The card's colors (mana cost), which face (on a card with two), and the request context with the open card named open_card.toml, without the field's value; for a name, the old name replaced by CARDNAME everywhere.",
            current: None,
            example: |sample| {
                let Some((_, card)) = sample.card() else { return which_card(sample) };
                let request = FreshRequest::new(FreshField::RulesText, 0);
                let message = fresh::request(&card, request);
                let mut context = sample.context.clone();
                context.fresh = Some(request);
                let mut out = which_card(sample);
                part(&mut out, "Suggest ▸ Rules Text: the message", &message);
                part(&mut out, "The whole request", &prompt::user_prompt(&context, &[], &message));
                out
            },
        },
        PromptDoc {
            id: "suggest-missing",
            title: "Suggest missing fields",
            purpose: "The card sidebar's Suggest ▸ Text for Missing Fields: values for exactly the fields the card lacks, per face.",
            backend: "The agent backend, as a message with the request context.",
            fixed: || {
                let card = stand_in();
                prompt::missing_fields_request("<card>.toml", &card, &card::missing::missing_fields(&card))
            },
            dynamic: "The card's file and name, a line per face listing its missing fields (with hints), its colors and rarity; then the request context.",
            current: None,
            example: |sample| {
                let Some((_, card)) = sample.card() else { return which_card(sample) };
                let missing = card::missing::missing_fields(&card);
                let mut out = which_card(sample);
                if missing.is_empty() {
                    out.push_str(
                        "It has no missing fields, so the menu item is grayed out. With the stand-in card:\n\n",
                    );
                    let card = stand_in();
                    out.push_str(&prompt::missing_fields_request(
                        "<card>.toml",
                        &card,
                        &card::missing::missing_fields(&card),
                    ));
                    return out;
                }
                let message = prompt::missing_fields_request(&sample.filename(), &card, &missing);
                part(&mut out, "The message", &message);
                part(&mut out, "The whole request", &agent_prompt(sample, &message));
                out
            },
        },
        PromptDoc {
            id: "constructed-system",
            title: "Agent in Constructed",
            purpose: "Play Mode's Constructed has the agent panel too: these are its instructions there, in place of the set agent's. It answers questions about decks and changes the Play library's decks and collections through actions of its own; it can't change cards, sets or any other file.",
            backend: "The agent backend, as the agent system prompt (with the lookup tools' paragraph when they are on). The stub uses no prompt.",
            fixed: || crate::agent::play::system_prompt(false),
            dynamic: "Nothing: it is the same for every deck and collection.",
            current: None,
            example: |_| crate::agent::play::system_prompt(true),
        },
        PromptDoc {
            id: "constructed-tools",
            title: "Lookup tools in Constructed",
            purpose: "Added to those instructions when Settings ▸ Agent ▸ Let the agent look things up is on: the tools it has there, which look in the open format's cards and read the library's decks. The instructions then only name the less common actions, by topic; the how_to tool gives a topic whole.",
            backend: "The Codex and Claude CLIs, at the end of the instructions; the tools are the app's own read-only MCP server.",
            fixed: || crate::agent::play::TOOLS_PROMPT.trim().to_string(),
            dynamic: "Nothing.",
            current: None,
            example: |_| crate::agent::play::TOOLS_PROMPT.trim().to_string(),
        },
        PromptDoc {
            id: "constructed-request",
            title: "Agent request in Constructed",
            purpose: "What every message in Constructed's agent panel is sent with, within the same size budget as a set's request: a big collection's card list is shortened first.",
            backend: "The agent backend.",
            fixed: || {
                let context = crate::agent::AgentContext { play: Some(Default::default()), ..Default::default() };
                prompt::user_prompt(&context, &[], "<the message>")
            },
            dynamic: "The library's collections with their sets and decks, the other decks open in tabs, the open format's cards (a line each, those most like the request whole), the open deck with its cards' text, notes, facts and checks, the conversation and the message.",
            current: None,
            example: |sample| prompt::user_prompt(&play_sample(sample), &[], "Trim this deck to 60 cards."),
        },
        PromptDoc {
            id: "limited-system",
            title: "Agent in Limited",
            purpose: "Play Mode's Limited has the agent panel too: these are its instructions there. It advises on the pack in front of you, your deck and the set's figures, and changes only your own deck in the open event. It never picks a card, and it isn't told what the table hides.",
            backend: "The agent backend, as the agent system prompt, always without lookup tools or a shell: they could read the set's drafts, which hold the hidden packs. The stub uses no prompt.",
            fixed: crate::agent::limited::system_prompt,
            dynamic: "Nothing: it is the same for every event.",
            current: None,
            example: |_| crate::agent::limited::system_prompt(),
        },
        PromptDoc {
            id: "limited-request",
            title: "Agent request in Limited",
            purpose: "What every message in Limited's agent panel is sent with. The other seats' picks, packs and decks, and the packs not opened yet, are left out until the table is revealed.",
            backend: "The agent backend.",
            fixed: || {
                let context = crate::agent::AgentContext { limited: Some(Default::default()), ..Default::default() };
                prompt::user_prompt(&context, &[], "<the message>")
            },
            dynamic: "The set of the open tab, its pick order and analytics, your other events with the decks of the newest, what can't be started and why, the open event (where you are in it, your main deck and sideboard with each card's text, the app's facts of the deck, your builds), the pack in front of you, the conversation and the message.",
            current: None,
            example: |_| {
                let context = crate::agent::AgentContext { limited: Some(Default::default()), ..Default::default() };
                prompt::user_prompt(&context, &[], "Which card should I take?")
            },
        },
        PromptDoc {
            id: "constructed-repair",
            title: "Repair round in Constructed",
            purpose: "Sent by itself after an answer's changes to decks are written, when checking them found problems the answer brought: a card its format doesn't have (left out), more than four copies, a main deck under 60 cards or a sideboard over 15 that wasn't before. At most one per answer; Settings ▸ Agent ▸ Check and fix the agent's changes turns it off.",
            backend: "The agent backend, in the same chat and session, as a set's repair round.",
            fixed: || deck_repair("<the check's message>", "<how to fix it>"),
            dynamic: "The decks with problems, each with its problems and their fixes.",
            current: None,
            example: |_| {
                deck_repair(
                    "The main deck has 58 cards: a constructed deck usually has at least 60.",
                    "Add cards or basic lands until it has 60.",
                )
            },
        },
        PromptDoc {
            id: "review-flagged-decks",
            title: "Review flagged decks",
            purpose: "Agent ▸ Review Flagged Decks in Constructed: look at every deck flagged for review and make fixes, applied at once (Undo in the chat).",
            backend: "The agent backend, as a message with Constructed's request context; its changes are applied as any answer's are.",
            fixed: || crate::agent::play::flagged::REVIEW_FLAGGED_DECKS.to_string(),
            dynamic: "Each flagged deck's file and name with the last comments of its review thread, then each deck's list within 40,000 characters; the request context (the library's list marks them FLAGGED).",
            current: None,
            example: |sample| {
                let context = play_sample(sample);
                let Some(play) = context.play.as_deref() else { return String::new() };
                let decks: Vec<_> = play.open.iter().map(|open| (open.key.clone(), open.deck.clone())).collect();
                let message = crate::agent::play::flagged::request(&card::play::Library::at(&play.root), &decks);
                let mut out = String::new();
                part(&mut out, "The message", &message);
                part(&mut out, "The whole request", &prompt::user_prompt(&context, &[], &message));
                out
            },
        },
        PromptDoc {
            id: "card-quick-actions",
            title: "Card quick actions",
            purpose: "The card sidebar's agent buttons (also in the palette). On a back face each adds “Work on face N of the card, <name>.”",
            backend: "The agent backend, as a message with the request context.",
            fixed: || {
                let mut out = String::new();
                for (label, text) in crate::card_tab::sidebar::AGENT_PROMPTS {
                    part(&mut out, label, text);
                }
                out
            },
            dynamic: "The request context (with the open card's TOML and lints).",
            current: None,
            example: |sample| {
                let (label, text) = crate::card_tab::sidebar::AGENT_PROMPTS[1];
                let mut out = which_card(sample);
                part(&mut out, &format!("“{label}”: the whole request"), &agent_prompt(sample, text));
                out
            },
        },
        PromptDoc {
            id: "review-translations",
            title: "Review translations",
            purpose: "Issues’ “✦ Review translations”: check wording against the originals, dictionary and language guidance.",
            backend: "The agent backend, read-only. Actions and follow-up requests are discarded.",
            fixed: || crate::agent::translation_review::INSTRUCTIONS.to_string(),
            dynamic: "Translated keyword names, patterns and reminders, then original and translated card faces within 40 KB. The normal language and lore context accompanies the request.",
            current: None,
            example: |sample| agent_prompt(sample, &crate::agent::translation_review::request(&sample.context)),
        },
        PromptDoc {
            id: "review-flagged",
            title: "Review flagged cards",
            purpose: "Agent ▸ Review Flagged Cards, and the overview's “Review flagged”: look at every card flagged for review and make fixes, applied at once (Undo in the chat).",
            backend: "The agent backend, as a message with the request context; its changes are applied as any answer's are.",
            fixed: || prompt::REVIEW_FLAGGED.to_string(),
            dynamic: "Each flagged card's file and name with the last comments of its review thread, then each card's file within 40,000 characters; the request context (the card list marks them FLAGGED).",
            current: None,
            example: |sample| {
                let mut flagged: Vec<(PathBuf, Card)> =
                    sample.context.cards.iter().filter(|(_, card)| card.is_flagged()).cloned().collect();
                if flagged.is_empty() {
                    // None flagged in the open set: its first card, as if flagged.
                    flagged = sample.context.cards.iter().take(1).cloned().collect();
                    for (_, card) in &mut flagged {
                        card.flag = Some("Too strong for its cost?".into());
                    }
                }
                let message = prompt::review_flagged_request(&sample.context.root, &flagged);
                let mut out = String::new();
                part(&mut out, "The message", &message);
                part(&mut out, "The whole request", &agent_prompt(sample, &message));
                out
            },
        },
        PromptDoc {
            id: "fix-lints",
            title: "Fix all lints of a kind",
            purpose: "Issues' “✦ Fix all of this kind”: asks the agent to fix one lint on every card that has it; its changes are applied at once.",
            backend: "The agent backend, as a message with the request context; its changes are applied as any answer's are.",
            fixed: || prompt::FIX_LINTS.to_string(),
            dynamic: "The lint's id, and each card with it: its file, name and the lint's message; then each card's current text for the lint (its fields per face, or the whole file for a lint with no field) within 40,000 characters, the rest in the next round; the request context.",
            current: None,
            example: |sample| {
                let cards: Vec<(PathBuf, String, String)> = sample
                    .context
                    .cards
                    .iter()
                    .take(2)
                    .map(|(path, card)| {
                        (
                            path.clone(),
                            card.name.clone(),
                            "Uses \"enters the battlefield\"; modern text says \"enters\"".to_string(),
                        )
                    })
                    .collect();
                let toml = |path: &std::path::Path| {
                    sample.context.cards.iter().find(|(p, _)| p == path).map(|(_, card)| card.to_toml())
                };
                let message = crate::agent::lint_texts::fix_lints_request_with("etb-wording", &cards, toml);
                let mut out = String::new();
                part(&mut out, "The message", &message);
                part(&mut out, "The whole request", &agent_prompt(sample, &message));
                out
            },
        },
        PromptDoc {
            id: "balance-verdict",
            title: "Balance check verdict",
            purpose: "Card ▸ Balance Check: after finding similar real cards on Scryfall, asks for a short verdict on the card's power level and changes as one set_fields action.",
            backend: "The agent backend, as a message with the request context.",
            fixed: || {
                let found = scryfall::Found {
                    cards: Vec::new(),
                    looked_for: "<what was searched for>".into(),
                    cached: false,
                    stale: false,
                };
                scryfall::verdict_request("<card>.toml", &stand_in(), &found)
            },
            dynamic: "The card's file and name, what was searched for, and one line per similar real card (name, cost, type, stats, rarity, set, Oracle text) after the first line; then the request context.",
            current: None,
            example: |sample| {
                let Some((_, card)) = sample.card() else { return which_card(sample) };
                let looked_for = scryfall::Wanted::of(&card).describe();
                let found = scryfall::Found { cards: Vec::new(), looked_for, cached: false, stale: false };
                let message = scryfall::verdict_request(&sample.filename(), &card, &found);
                let mut out = which_card(sample);
                out.push_str("Scryfall isn't searched for the example: the similar real cards would be listed after the first line.\n\n");
                part(&mut out, "The message", &message);
                part(&mut out, "The whole request", &agent_prompt(sample, &message));
                out
            },
        },
        PromptDoc {
            id: "fill-gaps",
            title: "Fill skeleton gaps",
            purpose: "The set overview's “✦ Fill skeleton gaps”: up to five new cards for the biggest gaps against the goals.",
            backend: "The agent backend, as a message with the request context.",
            fixed: || prompt::fill_gaps_request(5, None, "<the goals>", "<the 8 biggest gaps>"),
            dynamic: "How many cards (the cards missing, 1 to 5), the card type when the skeleton shows one (its gaps are then that type's per color × rarity), the goals as counts and the 8 biggest gaps; then the request context.",
            current: None,
            example: |sample| {
                let report =
                    card::design::Report::of(&sample.context.set, sample.context.cards.iter().map(|(_, card)| card));
                let gaps = report.gaps();
                let count = gaps.iter().map(|gap| gap.missing().max(0)).sum::<i64>().clamp(1, 5);
                let message = prompt::fill_gaps_request(
                    count,
                    None,
                    &card::design::goals_summary(&report.targets),
                    &card::design::gap_summary(&gaps, 8),
                );
                agent_prompt(sample, &message)
            },
        },
        PromptDoc {
            id: "lore-actions",
            title: "Lore actions",
            purpose: "Set ▸ Draft Lore from the Cards, the lore page's quick actions, the card sidebar's lore actions and Set ▸ Art ▸ Write an Art Style from the Lore.",
            backend: "The agent backend, as a message with the request context (which has the lore digest).",
            fixed: || {
                let mut out = String::new();
                part(&mut out, "Draft Lore from the Cards", lore::DRAFT_PROMPT);
                for (label, text) in lore::PAGE_PROMPTS.iter().chain(lore::CARD_PROMPTS.iter()) {
                    part(&mut out, label, text);
                }
                part(&mut out, "Write an Art Style from the Lore", crate::agent::art_style::FROM_LORE_PROMPT);
                out
            },
            dynamic: "The request context: the lore digest, and the open lore page (or the pages linked to the open card) in full.",
            current: None,
            example: |sample| {
                let mut out = String::new();
                part(
                    &mut out,
                    "“Draft Lore from the Cards”: the whole request",
                    &agent_prompt(sample, lore::DRAFT_PROMPT),
                );
                out
            },
        },
        PromptDoc {
            id: "art-prompt",
            title: "Art prompt",
            purpose: "What an art backend is asked to draw for a card: the scene (its art_prompt, in English and about the content only, which the agent always writes and the art-prompt-language and art-prompt-style lints check), a framing picked at random for each image when the app built the scene (no art_prompt) and the style has no composition notes (so that art isn't always a side-profile medium shot, and several images of one card differ), the art style after it as the look that overrides any style words in the scene (its prompt, palette, mood and composition notes), the art window's shape, never any text or frame, and the style's avoid line. The style's reference images go with it to backends that take images (Codex, OpenAI).",
            backend: "The art backend: Codex (with the shape first, see below), OpenAI images, fal or mflux, as the image prompt; each image with its own (Codex and mflux run once per image, OpenAI and fal send a request per different prompt).",
            fixed: || {
                let mut out = String::new();
                part(&mut out, "The prompt", &art::prompt::template());
                part(&mut out, "The framing's choices, by the card's type line", &art::framing::describe());
                part(&mut out, "With reference images, before the prompt", art::prompt::REFERENCES_NOTE);
                for role in art::role::Role::ALL {
                    let what = format!("Generate with Reference Image, {}: before the prompt", role.label());
                    part(&mut out, &what, &role.note(1));
                }
                part(
                    &mut out,
                    "Generate with Reference Image, what to take from the image: after that",
                    "About image 1, the user says: \"<what they wrote>\".",
                );
                part(
                    &mut out,
                    "Generate with Reference Image, the style's reference images too: after that",
                    art::prompt::REFERENCES_AFTER_IMAGES_NOTE,
                );
                part(&mut out, "The default style (classic-painterly)", &art::prompt::default_style());
                out
            },
            dynamic: "The card's art_prompt (of several, the one picked in the sidebar, else the first; without one, its name, type line and flavor text); the framing: none for a written art_prompt or a style with composition notes; otherwise for each image a distance, angle, gaze (creatures only) and placement at random from the lists for the card's type line, each image a different one, leaving out what the style already says (close-up, looking…, centered) and clashing pairs (the example below shows the one the card's name picks); the style: a one-off “Generate in style” choice, else the face's or card's art_style, else the set's, else classic-painterly, read from art styles/<id>.toml (else the built-in), or used as it is when it isn't a style id; whether its art window is wide or tall.",
            current: Some(current_style),
            example: |sample| {
                let Some((_, card)) = sample.card() else { return which_card(sample) };
                let root = &sample.context.root;
                format!("{}{}", which_card(sample), art::prompt::art_prompt(&card, &sample.context.set, root))
            },
        },
        PromptDoc {
            id: "codex-art",
            title: "Codex art instructions",
            purpose: "Tells Codex to call its image tool once with the message as the prompt, and nothing else.",
            backend: "The Codex art backend, as developer_instructions; the message is the shape (“Landscape 3:2 image.”, “Portrait 2:3 image.” or “Square image.”) and the art prompt.",
            fixed: || {
                let mut out = String::new();
                part(&mut out, "The instructions", art::codex::INSTRUCTIONS);
                part(&mut out, "Added for Generate with Reference Image", art::codex::IMAGE_INSTRUCTIONS.trim());
                out
            },
            dynamic: "Nothing in the instructions but the line for Generate with Reference Image; the message is the shape and the card's art prompt.",
            current: None,
            example: |sample| {
                let Some((_, card)) = sample.card() else { return which_card(sample) };
                let request = art::prompt::request(&card, &sample.context.set, &sample.context.root, 1);
                let mut out = which_card(sample);
                part(&mut out, "developer_instructions", art::codex::INSTRUCTIONS);
                part(&mut out, "The message", &art::codex::message(&request));
                out
            },
        },
        PromptDoc {
            id: "art-batch",
            title: "Art batch: writing missing art prompts",
            purpose: "Set ▸ Art ▸ Generate Art for Cards Without Art…, with “Write missing art prompts first”: asks the agent for art prompts before the batch draws.",
            backend: "The agent backend, as a message with the request context.",
            fixed: || {
                art::batch::prompts_request(
                    &["<card file> (<card name>) in <style id>".into(), "…".into()],
                    &["<style name> (<id>) — <its description>".into()],
                )
            },
            dynamic: "Each card without art and without an art_prompt (its file, name and the style it is drawn in), and a line per style they are drawn in; then the request context.",
            current: None,
            example: |sample| {
                let root = &sample.context.root;
                let items: Vec<card::art_missing::MissingArt> = sample
                    .context
                    .cards
                    .iter()
                    .filter(|(_, card)| card.default_art_prompt().is_none())
                    .map(|(path, card)| card::art_missing::MissingArt {
                        path: path.clone(),
                        name: card.name.clone(),
                        face: 0,
                        has_prompt: false,
                    })
                    .collect();
                if items.is_empty() {
                    return "Every card in the set has an art_prompt, so this request isn't sent.".into();
                }
                let (cards, styles) = art::batch::prompt_cards(root, &sample.context.set, &items, None);
                agent_prompt(sample, &art::batch::prompts_request(&cards, &styles))
            },
        },
        PromptDoc {
            id: "github-merge",
            title: "GitHub AI merge",
            purpose: "“Let AI merge” on the Resolve changes page: merges two people's versions of a file, answered with the whole file in a ```toml block.",
            backend: "The agent backend, as a message with a request context that has set.toml only (no cards, no open card).",
            fixed: || {
                sync::ai::request(
                    "<file>",
                    Some("<the base version>"),
                    "<my version>",
                    "<their version>",
                    "<their name>",
                )
            },
            dynamic: "The file's path, the three versions (base, mine, theirs) and who made theirs; then set.toml.",
            current: None,
            example: |sample| {
                let Some((path, card)) = sample.card() else { return which_card(sample) };
                let text = card.to_toml();
                let file = card::paths::rel(&sample.context.root, &path);
                let message = sync::ai::request(&file, Some(&text), &text, &text, "Anna");
                let context = AgentContext {
                    root: sample.context.root.clone(),
                    set: sample.context.set.clone(),
                    ..Default::default()
                };
                format!(
                    "{}All three versions are the card as it is, and “Anna” stands in for the other person.\n\n{}",
                    which_card(sample),
                    prompt::user_prompt(&context, &[], &message)
                )
            },
        },
    ]
    .into_iter()
    .chain(game::docs())
    .chain(memory::docs())
    .collect()
}

/// A section's text as Copy copies it.
pub fn copy_text(doc: &PromptDoc, example: Option<&str>) -> String {
    match example {
        Some(example) => example.to_string(),
        None => (doc.fixed)(),
    }
}

#[cfg(test)]
mod tests;
