//! Sessions with a scripted CLI: what each turn runs and sends, seeding,
//! compaction and its fallbacks, and the chat file with them.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use card::Card;
use futures::FutureExt as _;
use futures::channel::mpsc::UnboundedSender;
use futures::future::BoxFuture;

use super::compaction::{self, Compaction, SUMMARY_END, SUMMARY_REQUEST, Seed, Shortened};
use super::diff::{OUTCOMES, SINCE, UNCHANGED};
use super::*;
use crate::agent::threads::{self, HISTORY_CHARS};
use crate::agent::{AgentContext, AgentRequest, Role, prompt};

/// A CLI that answers from a script and keeps what it was asked.
struct Fake {
    kind: &'static str,
    /// Each run's answer, or its error.
    script: Mutex<VecDeque<Result<Turn, String>>>,
    /// Each run's mode and input.
    runs: Mutex<Vec<(Mode, String)>>,
}

impl Fake {
    fn new(kind: &'static str, script: impl IntoIterator<Item = Result<Turn, String>>) -> Self {
        Self { kind, script: Mutex::new(script.into_iter().collect()), runs: Mutex::default() }
    }

    fn runs(&self) -> Vec<(Mode, String)> {
        self.runs.lock().unwrap().clone()
    }
}

fn answer(text: &str, session: Option<&str>) -> Result<Turn, String> {
    Ok(Turn { answer: text.into(), session: session.map(String::from), ran: None, usage: None })
}

impl SessionCli for Fake {
    fn kind(&self) -> &'static str {
        self.kind
    }

    fn label(&self) -> &'static str {
        if self.kind == "codex" { "Codex" } else { "Claude" }
    }

    fn instructions(&self) -> String {
        prompt::SYSTEM_PROMPT.into()
    }

    fn reads_files(&self) -> bool {
        self.kind == "codex"
    }

    fn run(
        &self,
        _cwd: &Path,
        mode: Mode,
        input: String,
        _stream: Option<UnboundedSender<String>>,
    ) -> BoxFuture<'static, anyhow::Result<Turn>> {
        self.runs.lock().unwrap().push((mode, input));
        let next = self.script.lock().unwrap().pop_front().expect("a scripted answer");
        async move { next.map_err(|err| anyhow::anyhow!(err)) }.boxed()
    }
}

fn context(power: &str) -> AgentContext {
    let mut hound = Card::named("Ember Hound");
    hound.power = Some(power.into());
    hound.toughness = Some("1".into());
    let bolt = Card::named("Bolt");
    let path = PathBuf::from("/set/card/ember_hound.toml");
    AgentContext {
        root: PathBuf::from("/set"),
        cards: vec![(path.clone(), hound.clone()), (PathBuf::from("/set/card/bolt.toml"), bolt)],
        active: Some((path, hound.to_toml())),
        ..Default::default()
    }
}

fn request(context: AgentContext, history: &[(Role, String)], message: &str, chat: ChatState) -> AgentRequest {
    AgentRequest { context, message: message.into(), history: history.to_vec(), stream: None, chat: Some(chat) }
}

fn chat(session: Option<ChatSession>, compaction: Option<Compaction>) -> ChatState {
    ChatState { id: "1765500000".into(), session, compaction }
}

fn ask(cli: &Fake, request: AgentRequest) -> anyhow::Result<crate::agent::AgentReply> {
    futures::executor::block_on(reply(cli, request))
}

/// The session a first turn of `cli` started, as the panel keeps it once
/// the answer landed after `history` and the message.
fn started(cli: &Fake, history: &[(Role, String)], message: &str) -> ChatSession {
    let reply = ask(cli, request(context("2"), history, message, chat(None, None))).unwrap();
    let outcome = reply.session.expect("a session");
    ChatSession { seen: history.len() + 2, ..outcome.session }
}

#[test]
fn a_new_chat_starts_a_session_with_the_full_prompt() {
    let cli = Fake::new("claude", [answer("Hi!", Some("5b0c1f43-27a3-4c8e-9d41-0e6f3a2b7c55"))]);
    let reply = ask(&cli, request(context("2"), &[], "hello", chat(None, None))).unwrap();
    let runs = cli.runs();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].0, Mode::New);
    assert_eq!(runs[0].1, prompt::user_prompt(&context("2"), &[], "hello"), "as one-shot requests are");
    assert_eq!(reply.text, "Hi!");
    let outcome = reply.session.unwrap();
    assert_eq!(outcome.notice, None, "nothing to continue from");
    assert_eq!(outcome.compaction, None);
    let session = outcome.session;
    assert_eq!((session.backend.as_str(), session.id.as_str()), ("claude", "5b0c1f43-27a3-4c8e-9d41-0e6f3a2b7c55"));
    assert_eq!(session.folder, folder_key(Path::new("/set")));
    assert_eq!(session.instructions, hash(prompt::SYSTEM_PROMPT));
    assert!(session.sections.contains_key("cards") && session.sections.contains_key("open card"));
}

#[test]
fn a_fresh_value_or_a_request_without_a_chat_is_one_shot() {
    let cli = Fake::new("codex", [answer("a", Some("ignored")), answer("b", None)]);
    let mut fresh = context("2");
    fresh.fresh = Some(card::fresh::FreshRequest { field: card::fresh::FreshField::Name, face: 0 });
    let reply = ask(&cli, request(fresh, &[], "Suggest a new name", chat(None, None))).unwrap();
    assert_eq!(reply.session, None);
    let merge =
        AgentRequest { context: context("2"), message: "merge".into(), history: Vec::new(), stream: None, chat: None };
    assert_eq!(ask(&cli, merge).unwrap().session, None);
    assert!(cli.runs().iter().all(|(mode, _)| *mode == Mode::OneShot));
}

#[test]
fn a_later_message_resumes_the_session_and_sends_only_what_changed() {
    let id = "019b2c4e-8f1a-7d23-b6c4-2e9f0a1d3c57";
    let cli = Fake::new("codex", [answer("Made it.", Some(id)), answer("Done.", None)]);
    let session = started(&cli, &[], "make a hound");
    let history = vec![(Role::User, "make a hound".to_string()), (Role::Agent, "Made it.".to_string())];
    // The hound's power changed since: the card list and the open card.
    let reply = ask(&cli, request(context("3"), &history, "now a flavor text", chat(Some(session), None))).unwrap();
    let (mode, input) = cli.runs().pop().unwrap();
    assert_eq!(mode, Mode::Resume(id.into()));
    assert!(input.starts_with(super::diff::RESUMED), "{input}");
    assert!(input.contains(&format!("# set.toml and goals.toml: {UNCHANGED}")), "{input}");
    assert!(input.contains("ember_hound.toml | Ember Hound |  |  |  | # | 3/1"), "the card list, in full: {input}");
    assert!(!input.contains(&format!("# The card list: {UNCHANGED}")));
    assert!(input.contains("# The open card: ember_hound.toml"), "always");
    assert!(input.contains("# Lints for the open card"), "always");
    assert!(!input.contains("# The conversation so far") && !input.contains("Made it."), "the session has it: {input}");
    assert!(!input.contains(SINCE), "nothing it hasn't seen");
    assert!(input.ends_with("\n# The user's message\nnow a flavor text\n"));
    let outcome = reply.session.unwrap();
    assert_eq!((outcome.session.id.as_str(), outcome.notice), (id, None));
    assert_eq!(outcome.session.seen, 2);
    // The same set again: every section but the always-sent is one line.
    let again = ChatSession { seen: 4, ..outcome.session };
    let history = [history, vec![(Role::User, "now a flavor text".into()), (Role::Agent, "Done.".into())]].concat();
    let resumed = super::diff::resumed(&context("3"), &history, "and art", &again);
    assert!(resumed.input.contains(&format!("# The card list: {UNCHANGED}")), "{}", resumed.input);
    assert!(resumed.input.contains("# The open card: ember_hound.toml"));
    assert_eq!(resumed.sections, again.sections);
}

#[test]
fn the_section_diff_says_what_changed_and_what_is_gone() {
    let targets = Some(card::targets::Targets { size: Some(20), ..Default::default() });
    let mut before = context("2");
    before.set = card::SetMeta { targets, ..Default::default() };
    let (sections, notes) = super::diff::record(&before, &[], "hi");
    assert!(sections.contains_key("goals"));
    assert!(!sections.contains_key("references"), "empty sections aren't kept");
    let session = ChatSession { sections, notes, ..ChatSession::default() };
    // The goals are gone, a file is referenced.
    let mut now = context("2");
    now.references = vec![crate::agent::refs::Attachment {
        rel: "card/bolt.toml".into(),
        body: crate::agent::refs::Body::Text { text: "name = \"Bolt\"\n".into(), cut_from: None },
    }];
    let resumed = super::diff::resumed(&now, &[], "hi", &session);
    assert!(resumed.input.contains("\n# The set's goals and biggest gaps: none now\n"), "{}", resumed.input);
    assert!(!resumed.sections.contains_key("goals"));
    assert!(resumed.input.contains("# Files the user referenced with @"), "{}", resumed.input);
    assert!(resumed.input.contains("# The card list: unchanged since your last message"));
    // Said once: the next message says nothing of the goals.
    let next = ChatSession { sections: resumed.sections, ..session };
    let input = super::diff::resumed(&context("2"), &[], "hi", &next).input;
    assert!(!input.contains("goals and biggest gaps"), "{input}");
    assert!(!input.contains("# Files the user referenced with @"), "none this time, nothing said: {input}");
    // The earlier versions are compared without their times.
    let versions = crate::agent::card_history::CardVersions {
        file: "ember_hound.toml".into(),
        changes: vec![crate::agent::card_history::Change {
            time: Some(1_000),
            author: card::history::Author::You,
            first: false,
            fields: vec![crate::agent::review::FieldChange {
                field: "power".into(),
                before: Some("1".into()),
                after: Some("2".into()),
            }],
        }],
    };
    let mut with = context("2");
    with.versions = vec![versions];
    let sections = prompt::sections(&with, "hi", true);
    let history = sections.iter().find(|section| section.key == "versions").unwrap();
    assert!(history.text.contains("ago, by the user"), "{}", history.text);
    assert!(history.stable.as_deref().unwrap().contains("just now, by the user"));
}

#[test]
fn a_resumed_turn_gets_the_messages_it_missed_and_what_became_of_its_changes() {
    let note = threads::changes_note(&[], &[("ember_hound.toml".into(), &["power: 2 → 3".to_string()][..])], false);
    let history = vec![
        (Role::User, "Make it a 3/1".to_string()),
        (Role::Agent, format!("Done.{note}")),
        // The user undid it, and the app said so in the chat.
        (Role::Agent, "Undid that reply (1 file).".to_string()),
        (Role::Error, "Stopped.".to_string()),
    ];
    // The session saw the request and its answer, before its changes note.
    let session = ChatSession { seen: 2, ..ChatSession::default() };
    let resumed = super::diff::resumed(&context("2"), &history, "why 2?", &session);
    let input = &resumed.input;
    assert!(input.contains(&format!("\n{SINCE}\nYou: Undid that reply (1 file).\nApp (error): Stopped.\n")), "{input}");
    assert!(
        input.contains(&format!("\n{OUTCOMES}\nYour answer to “Make it a 3/1”: (Changes in this answer:")),
        "{input}"
    );
    assert!(input.contains("- ember_hound.toml power: 2 → 3)"), "{input}");
    // Seen once, the note isn't sent again; undone since, it is.
    let next = ChatSession { seen: 4, notes: resumed.notes.clone(), ..session };
    assert!(!super::diff::resumed(&context("2"), &history, "ok", &next).input.contains(OUTCOMES));
    let undone = threads::changes_note(&[], &[("ember_hound.toml".into(), &["power: 2 → 3".to_string()][..])], true);
    let mut history = history;
    history[1].1 = format!("Done.{undone}");
    let input = super::diff::resumed(&context("2"), &history, "ok", &next).input;
    assert!(input.contains("The user undid them."), "{input}");
}

#[test]
fn an_old_chat_seeds_its_first_session_from_its_messages() {
    let history = vec![(Role::User, "make a hound".to_string()), (Role::Agent, "Made Ember Hound.".to_string())];
    let cli = Fake::new("claude", [answer("Sure.", Some("a-uuid"))]);
    let reply = ask(&cli, request(context("2"), &history, "again", chat(None, None))).unwrap();
    let runs = cli.runs();
    assert_eq!(runs.len(), 1, "it fits: no summary");
    assert_eq!(runs[0].0, Mode::New);
    assert_eq!(runs[0].1, prompt::user_prompt(&context("2"), &history, "again"), "the chat in the prompt");
    let outcome = reply.session.unwrap();
    assert_eq!(outcome.notice.as_deref(), Some("New Claude session, continued from this chat"));
    assert_eq!(outcome.session.seen, 2);
}

#[test]
fn another_backend_a_moved_folder_or_new_instructions_start_a_new_session() {
    let history = vec![(Role::User, "hi".to_string()), (Role::Agent, "hello".to_string())];
    let cli = Fake::new("codex", (0..3).map(|_| answer("ok", Some("new-id"))));
    let base = ChatSession {
        backend: "codex".into(),
        id: "old-id".into(),
        folder: folder_key(Path::new("/set")),
        instructions: hash(prompt::SYSTEM_PROMPT),
        seen: 2,
        ..ChatSession::default()
    };
    let other = [
        ChatSession { backend: "claude".into(), ..base.clone() },
        ChatSession { folder: "/old/place/set".into(), ..base.clone() },
        ChatSession { instructions: hash("older instructions"), ..base.clone() },
    ];
    for session in other {
        let reply = ask(&cli, request(context("2"), &history, "go on", chat(Some(session), None))).unwrap();
        let outcome = reply.session.unwrap();
        assert_eq!(outcome.session.id, "new-id");
        assert_eq!(outcome.notice.as_deref(), Some("New Codex session, continued from this chat"));
    }
    assert!(cli.runs().iter().all(|(mode, _)| *mode == Mode::New));
}

#[test]
fn a_resume_that_fails_because_the_session_is_gone_or_full_is_seeded_and_tried_again() {
    let history = vec![(Role::User, "hi".to_string()), (Role::Agent, "hello".to_string())];
    let session = ChatSession {
        backend: "claude".into(),
        id: "old-id".into(),
        folder: folder_key(Path::new("/set")),
        instructions: hash(prompt::SYSTEM_PROMPT),
        seen: 2,
        ..ChatSession::default()
    };
    for (error, why) in [
        ("Claude: No conversation found with session ID: old-id", "(the last one was gone)"),
        ("Claude: Prompt is too long", "(the last one was full)"),
    ] {
        let cli = Fake::new("claude", [Err(error.to_string()), answer("Hello again.", Some("new-id"))]);
        let reply = ask(&cli, request(context("2"), &history, "go on", chat(Some(session.clone()), None))).unwrap();
        let runs = cli.runs();
        assert_eq!(
            runs.iter().map(|(mode, _)| mode.clone()).collect::<Vec<_>>(),
            [Mode::Resume("old-id".into()), Mode::New]
        );
        assert!(runs[1].1.contains("# The conversation so far\nUser: hi\nYou: hello\n"), "seeded: {}", runs[1].1);
        assert_eq!(reply.text, "Hello again.");
        let outcome = reply.session.unwrap();
        assert_eq!(outcome.session.id, "new-id");
        assert_eq!(outcome.notice, Some(format!("New Claude session, continued from this chat {why}")));
    }
    // Any other failure is the answer's: no new session.
    let cli = Fake::new("claude", [Err("Claude: Not logged in".to_string())]);
    let err = ask(&cli, request(context("2"), &history, "go on", chat(Some(session), None))).unwrap_err();
    assert!(err.to_string().contains("Not logged in"));
    assert_eq!(cli.runs().len(), 1);
}

#[test]
fn errors_say_when_a_session_is_lost() {
    let lost = |text: &str| lost(&anyhow::anyhow!("{text}"));
    assert_eq!(lost("Claude: No conversation found with session ID: 5b0c"), Some(Lost::Gone));
    assert_eq!(lost("Codex: No saved session found with ID 019b"), Some(Lost::Gone));
    assert_eq!(lost("Codex: no rollout found for thread id 019b"), Some(Lost::Gone));
    assert_eq!(lost("Claude: Prompt is too long"), Some(Lost::Full));
    assert_eq!(lost("Claude: Prompt is too long · automatic compaction failed: x"), Some(Lost::Full));
    let codex = "Codex: Codex ran out of room in the model's context window. Start a new thread or clear earlier \
                 history before retrying.";
    assert_eq!(lost(codex), Some(Lost::Full));
    assert_eq!(lost("Codex: stream disconnected before completion"), None);
    assert_eq!(lost("the Claude CLI failed: Not logged in"), None);
}

/// A chat of `pairs` requests and answers of about `size` characters each.
fn long_chat(pairs: usize, size: usize) -> Vec<(Role, String)> {
    (0..pairs)
        .flat_map(|i| {
            [
                (Role::User, format!("request {i:02} {}", "u".repeat(size))),
                (Role::Agent, format!("answer {i:02} {}", "a".repeat(size))),
            ]
        })
        .collect()
}

#[test]
fn a_chat_over_the_budget_is_summarised_first_and_the_summary_kept() {
    // 20 pairs of 2 × 6,000: 240,000 characters.
    let history = long_chat(20, 6_000);
    let summary = "Requests and outcomes:\n- ember_hound.toml power 2 → 3, applied\nStill open: art for Bolt";
    let cli = Fake::new("codex", [answer(&format!("{summary}\n\n{SUMMARY_END}"), None), answer("OK", Some("t-1"))]);
    let reply = ask(&cli, request(context("2"), &history, "go on", chat(None, None))).unwrap();
    let runs = cli.runs();
    assert_eq!(runs.iter().map(|(mode, _)| mode.clone()).collect::<Vec<_>>(), [Mode::OneShot, Mode::New]);
    let (asked, seed) = (&runs[0].1, &runs[1].1);
    assert!(asked.starts_with(SUMMARY_REQUEST), "{asked}");
    let outcome = reply.session.unwrap();
    let kept = outcome.compaction.expect("the summary kept");
    assert_eq!((kept.summary.as_str(), kept.backend.as_str()), (summary, "codex"));
    // A request and its answer stay together: the summary ends after an answer.
    assert_eq!(history[kept.upto - 1].0, Role::Agent, "{}", kept.upto);
    assert!(asked.contains(&format!("You: {}", history[kept.upto - 1].1)));
    assert!(!asked.contains(&history[kept.upto].1), "kept whole, not summarized");
    // The seed: the summary, then the newest whole, within the budget.
    let heading = format!("# Summary of this chat's first {} messages", kept.upto);
    assert!(
        seed.contains(&format!("{heading} (your summary, written when the chat moved to a new session)\n{summary}\n")),
        "{seed}"
    );
    assert!(seed.contains(&format!("User: {}\n", history[kept.upto].1)));
    assert!(seed.contains(&format!("You: {}\n", history.last().unwrap().1)));
    assert!(!seed.contains("(Summary of the"), "no mechanical summary");
    let thread: usize = history[kept.upto..].iter().map(|(_, text)| text.chars().count()).sum();
    assert!(thread + summary.len() <= HISTORY_CHARS, "{thread}");
    // Codex may read the chat for exact earlier words.
    assert!(seed.contains("The whole chat, word for word, is in .mtg/agent/chats/1765500000.json"), "{seed}");
    assert_eq!(
        outcome.notice.as_deref(),
        Some("New Codex session, continued from this chat · earlier messages summarized")
    );
}

#[test]
fn a_kept_summary_seeds_without_a_new_one_while_the_rest_fits() {
    let history = long_chat(20, 6_000);
    let kept = Compaction { upto: 30, summary: "The first 15 requests: …".into(), time: 1, backend: "claude".into() };
    let cli = Fake::new("claude", [answer("OK", Some("s-2"))]);
    let reply = ask(&cli, request(context("2"), &history, "go on", chat(None, Some(kept.clone())))).unwrap();
    let runs = cli.runs();
    assert_eq!(runs.len(), 1, "no summary call");
    let seed = &runs[0].1;
    assert!(seed.contains("# Summary of this chat's first 30 messages"), "{seed}");
    assert!(seed.contains("The first 15 requests: …"));
    assert!(!seed.contains(&history[29].1) && seed.contains(&history[30].1));
    assert!(!seed.contains("word for word"), "Claude can't read files");
    let outcome = reply.session.unwrap();
    assert_eq!(outcome.compaction, None, "the kept one stands");
    assert_eq!(outcome.notice.as_deref(), Some("New Claude session, continued from this chat"));
    // Without its summary the chat is over the budget.
    let seed = futures::executor::block_on(compaction::seed(
        &Fake::new("claude", [Err("offline".to_string())]),
        Path::new("/set"),
        &history,
        None,
    ));
    assert_eq!(seed.shortened, Some(Shortened::SummaryFailed));
}

#[test]
fn a_failed_empty_or_cut_off_summary_falls_back_to_the_mechanical_one() {
    let history = long_chat(20, 6_000);
    let failures = [
        Err("Codex: stream disconnected".to_string()),
        answer("", None),
        answer("Requests and outcomes:\n- ember_hound.toml power 2 → 3, then the answer stopped mid", None),
    ];
    for failure in failures {
        let cli = Fake::new("codex", [failure, answer("OK", Some("t-2"))]);
        let reply = ask(&cli, request(context("2"), &history, "go on", chat(None, None))).unwrap();
        let seed = &cli.runs()[1].1;
        assert!(seed.contains("# The conversation so far\nYou: (Summary of the"), "mechanical: {seed}");
        assert!(seed.contains(&format!("You: {}\n", history.last().unwrap().1)));
        let outcome = reply.session.unwrap();
        assert_eq!(outcome.compaction, None, "nothing kept");
        assert_eq!(
            outcome.notice.as_deref(),
            Some("New Codex session, continued from this chat · earlier messages shortened (summarizing them failed)")
        );
    }
}

#[test]
fn a_newest_request_over_the_budget_by_itself_is_cut_without_a_summary_call() {
    let cut = "… [cut: 500 more characters of this message not shown]";
    let history = vec![(Role::User, "list every card".to_string()), (Role::Agent, "a".repeat(HISTORY_CHARS + 500))];
    // Only the new session's run is scripted: a summary call would take its answer.
    let cli = Fake::new("codex", [answer("OK", Some("t-3"))]);
    let reply = ask(&cli, request(context("2"), &history, "go on", chat(None, None))).unwrap();
    let runs = cli.runs();
    assert_eq!(runs.iter().map(|(mode, _)| mode.clone()).collect::<Vec<_>>(), [Mode::New], "no summary call");
    assert!(runs[0].1.contains(&format!("You: {}{cut}\n", "a".repeat(HISTORY_CHARS))), "cut in the seed");
    assert!(runs[0].1.contains("word for word, is in .mtg/agent/chats/1765500000.json"), "the rest is there");
    let outcome = reply.session.unwrap();
    assert_eq!(outcome.compaction, None, "nothing summarized, nothing kept");
    assert_eq!(
        outcome.notice.as_deref(),
        Some("New Codex session, continued from this chat · a long message cut to fit")
    );
    // Seeded directly: no run at all, and the seed ends with the cut message.
    let none = Fake::new("codex", []);
    let seed = futures::executor::block_on(compaction::seed(&none, Path::new("/set"), &history, None));
    assert!(none.runs().is_empty());
    assert_eq!((seed.summary.as_ref(), seed.compaction.as_ref()), (None, None));
    assert_eq!(seed.shortened, Some(Shortened::Cut));
    assert!(seed.recent.last().unwrap().1.ends_with(cut));
    // After a kept summary: it stays as it is, and nothing new is kept.
    let mut history = [long_chat(1, 100), history].concat();
    history[3].1 = "a".repeat(HISTORY_CHARS);
    let kept = Compaction { upto: 2, summary: "Made a.".into(), time: 1, backend: "codex".into() };
    let none = Fake::new("codex", []);
    let seed = futures::executor::block_on(compaction::seed(&none, Path::new("/set"), &history, Some(&kept)));
    assert!(none.runs().is_empty());
    assert_eq!(
        (seed.summary, seed.compaction, seed.shortened),
        (Some(("Made a.".into(), 2)), None, Some(Shortened::Cut))
    );
    assert!(seed.recent.last().unwrap().1.ends_with("… [cut: 7 more characters of this message not shown]"));
}

#[test]
fn a_whole_summary_ends_with_its_line() {
    assert_eq!(compaction::whole_summary("Facts.\nEND OF SUMMARY\n").as_deref(), Some("Facts."));
    assert_eq!(compaction::whole_summary("Facts.\n\n**END OF SUMMARY.**").as_deref(), Some("Facts."));
    assert_eq!(compaction::whole_summary("Facts, then cut"), None);
    assert_eq!(compaction::whole_summary("END OF SUMMARY"), None, "empty");
    assert_eq!(compaction::whole_summary("```actions\n{}\n```\nEND OF SUMMARY"), None);
}

#[test]
fn the_split_keeps_a_request_with_its_answer() {
    let history = vec![
        (Role::User, "a".repeat(50)),
        (Role::Agent, "b".repeat(50)),
        (Role::User, "c".repeat(50)),
        (Role::Agent, "d".repeat(50)),
    ];
    // 120 fits the newest two: the split is between the pairs.
    assert_eq!(compaction::split_at(&history, 0, 120), 2);
    // 60 fits only the newest answer: its request stays with it.
    assert_eq!(compaction::split_at(&history, 0, 60), 2);
    // 160 fits three: the first answer would be split from its request, so it is summarized too.
    assert_eq!(compaction::split_at(&history, 0, 160), 2);
    // Over the budget by itself, the newest stays (cut when it is sent).
    assert_eq!(compaction::split_at(&[(Role::User, "x".repeat(500))], 0, 100), 0);
    // From a kept summary on.
    assert_eq!(compaction::split_at(&history, 2, 10), 2);
}

#[test]
fn the_split_keeps_the_apps_errors_with_their_request() {
    let history = vec![
        (Role::User, "a".repeat(50)),
        (Role::Agent, "b".repeat(50)),
        (Role::Error, "e".repeat(10)),
        (Role::User, "c".repeat(50)),
        (Role::Agent, "d".repeat(50)),
        (Role::Error, "f".repeat(10)),
    ];
    // 125 fits back to the first answer's error: summarized with its request and answer.
    assert_eq!(compaction::split_at(&history, 0, 125), 3);
    // 70 fits the newest answer and its error: their request stays with them.
    assert_eq!(compaction::split_at(&history, 0, 70), 3);
    // 15 fits only the newest error: still with its request and answer.
    assert_eq!(compaction::split_at(&history, 0, 15), 3);
    // An error between a request and its answer (a failed try) goes with them.
    let history = vec![
        (Role::User, "a".repeat(50)),
        (Role::Error, "e".repeat(10)),
        (Role::Agent, "b".repeat(50)),
        (Role::User, "c".repeat(50)),
        (Role::Agent, "d".repeat(50)),
    ];
    assert_eq!(compaction::split_at(&history, 0, 160), 3);
    // A request whose answer failed is the newest: kept whole with its error.
    let history = vec![
        (Role::User, "a".repeat(50)),
        (Role::Agent, "b".repeat(50)),
        (Role::User, "c".repeat(50)),
        (Role::Error, "Stopped.".to_string()),
    ];
    assert_eq!(compaction::split_at(&history, 0, 10), 2);
}

#[test]
fn errors_count_toward_a_seeds_budget_and_go_in_it() {
    let history = vec![
        (Role::User, "first".to_string()),
        (Role::Agent, "a".repeat(40_000)),
        (Role::User, "second".to_string()),
        (Role::Agent, "b".repeat(40_000)),
        (Role::Error, format!("There is no card file x.toml. {}", "e".repeat(45_000))),
    ];
    let cli = Fake::new("claude", [answer(&format!("Made things.\n{SUMMARY_END}"), None)]);
    let seed = futures::executor::block_on(compaction::seed(&cli, Path::new("/set"), &history, None));
    // Over the budget only with the error: the first request and its answer summarized.
    let runs = cli.runs();
    assert_eq!(runs.len(), 1, "a summary call");
    assert!(runs[0].1.contains(&format!("User: first\nYou: {}\n", history[1].1)));
    assert_eq!(seed.summary, Some(("Made things.".to_string(), 2)));
    assert_eq!(seed.recent, history[2..], "the newest whole, the error too");
    let prompt = compaction::seed_prompt(&context("2"), &seed, "fix it", None);
    assert!(prompt.contains(&format!("You: {}\nApp (error): {}\n", history[3].1, history[4].1)), "in the seed");
}

#[test]
fn the_summary_call_reads_errors_labelled_as_the_prompt_has_them() {
    let older = vec![
        (Role::User, "Give the tower Bolt's art".to_string()),
        (Role::Agent, "Done.".to_string()),
        (Role::Error, "There is no card file the_tower.toml.".to_string()),
    ];
    let input = compaction::summary_request(None, &older);
    let lines = "User: Give the tower Bolt's art\nYou: Done.\nApp (error): There is no card file the_tower.toml.\n";
    assert!(input.ends_with(&format!("# The messages to summarize (3, oldest first)\n{lines}")), "{input}");
}

#[test]
fn a_seed_within_the_budget_is_the_chat_itself() {
    let history = vec![(Role::User, "hi".to_string()), (Role::Error, "boom".to_string())];
    let cli = Fake::new("claude", []);
    let seed = futures::executor::block_on(compaction::seed(&cli, Path::new("/set"), &history, None));
    assert_eq!(seed, Seed { recent: history.clone(), ..Seed::default() }, "its errors too");
    assert!(cli.runs().is_empty());
}

#[test]
fn a_chat_file_keeps_its_session_and_older_files_load_without() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(threads::dir(root)).unwrap();
    let old = r#"{"id": "7", "title": "t", "created": 1, "updated": 2, "messages": [
        {"role": "user", "text": "hi", "time": 1}, {"role": "agent", "text": "hello", "time": 2}]}"#;
    std::fs::write(threads::dir(root).join("7.json"), old).unwrap();
    let mut chat = threads::load(root, "7").unwrap();
    assert_eq!((chat.session.as_ref(), chat.compaction.as_ref()), (None, None));
    threads::save(root, &chat).unwrap();
    let text = std::fs::read_to_string(threads::dir(root).join("7.json")).unwrap();
    assert!(!text.contains("session") && !text.contains("compaction"), "{text}");
    chat.session = Some(ChatSession {
        backend: "codex".into(),
        id: "019b2c4e-8f1a-7d23-b6c4-2e9f0a1d3c57".into(),
        folder: "/set".into(),
        instructions: hash("x"),
        seen: 2,
        sections: [("cards".to_string(), hash("list"))].into(),
        notes: [(1, hash("note"))].into(),
        started: 3,
    });
    chat.compaction = Some(Compaction { upto: 1, summary: "Said hi.".into(), time: 4, backend: "codex".into() });
    threads::save(root, &chat).unwrap();
    assert_eq!(threads::load(root, "7").unwrap(), chat);
    // A session from before its sections and notes were kept.
    let bare = r#"{"id": "8", "title": "t", "created": 1, "updated": 2, "messages": [],
        "session": {"backend": "claude", "id": "x", "folder": "/set", "instructions": "h", "seen": 0}}"#;
    std::fs::write(threads::dir(root).join("8.json"), bare).unwrap();
    let session = threads::load(root, "8").unwrap().session.unwrap();
    assert!(session.sections.is_empty() && session.notes.is_empty());
}

/// A big set (with the sample set's print runs and boosters) and a long
/// chat: what each kind of turn sends, the plan the context inspector
/// shows and the hashes the session keeps are what building each on its
/// own gives (`prompt::user_prompt`, `plan_of`, `compaction::seed_prompt`,
/// `diff::record`, `diff::resumed`), with the chat over the part of the
/// budget the set leaves, so the plan's fit differs from the sections'.
#[test]
fn a_turn_sends_plans_and_keeps_what_each_part_gives_alone() {
    let set = crate::agent::perf_tests::set_of(168);
    let root = card::platform::canonical_or_same(set.path());
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sample-set");
    for folder in ["print runs", "boosters"] {
        let to = root.join(folder);
        std::fs::create_dir_all(&to).unwrap();
        for entry in std::fs::read_dir(sample.join(folder)).unwrap().flatten() {
            std::fs::copy(entry.path(), to.join(entry.file_name())).unwrap();
        }
    }
    let context = crate::agent_eval::context(&root, Some("card/ashen_leech.toml"), &[]).unwrap();
    let history = long_chat(20, 2400);
    let message = "Make three more red common creatures for the aggro deck";
    let plan = plan_of(&context, &history, message, None).unwrap();
    let alone = prompt::sections(&context, message, true);
    assert_ne!(plan.sections, alone, "the chat changes what fits");
    let print = alone.iter().find(|section| section.key == "print").unwrap();
    assert!(print.text.contains("draft-night"), "{}", plan.summary());
    assert!(plan.sections.iter().any(|section| section.trimmed.is_some()), "{}", plan.summary());

    // One-shot (no chat).
    let cli = Fake::new("claude", [answer("Done.", None)]);
    let request = AgentRequest {
        context: context.clone(),
        message: message.into(),
        history: history.clone(),
        stream: None,
        chat: None,
    };
    let builds = || prompt::BUILDS.with(std::cell::Cell::get);
    let before = builds();
    let one_shot = futures::executor::block_on(reply(&cli, request)).unwrap();
    assert_eq!(builds() - before, 1, "the request context built once");
    assert_eq!(cli.runs()[0].1, prompt::user_prompt(&context, &history, message));
    assert_eq!(one_shot.plan.as_deref(), Some(&*plan));

    // A new session, seeded from the chat.
    let cli = Fake::new("claude", [answer("Hi!", Some("s-1"))]);
    let before = builds();
    let started = ask(&cli, request_for(&context, &history, message, chat(None, None))).unwrap();
    assert_eq!(builds() - before, 1, "the request context built once");
    let none = Fake::new("claude", []);
    let seed = futures::executor::block_on(compaction::seed(&none, &root, &history, None));
    assert_eq!(cli.runs()[0].1, compaction::seed_prompt(&context, &seed, message, None));
    assert_eq!(started.plan.as_deref(), Some(&*plan));
    let session = started.session.unwrap().session;
    assert_eq!((session.sections.clone(), session.notes.clone()), diff::record(&context, &history, message));

    // That session resumed with the next message.
    let mut later = history.clone();
    later.push((Role::User, message.into()));
    later.push((Role::Agent, "Hi!".into()));
    let session = ChatSession { seen: later.len(), ..session };
    let next = "Now give the blue fliers a better curve";
    let cli = Fake::new("claude", [answer("Better.", Some("s-1"))]);
    let before = builds();
    let resumed = ask(&cli, request_for(&context, &later, next, chat(Some(session.clone()), None))).unwrap();
    assert_eq!(builds() - before, 1, "the request context built once");
    let expected = diff::resumed(&context, &later, next, &session);
    assert_eq!(cli.runs()[0], (Mode::Resume("s-1".into()), expected.input.clone()));
    assert_eq!(resumed.plan.as_deref(), plan_of(&context, &later, next, Some(&expected.unchanged)).as_deref());
    let kept = resumed.session.unwrap().session;
    assert_eq!((kept.sections, kept.notes), (expected.sections, expected.notes));
}

fn request_for(context: &AgentContext, history: &[(Role, String)], message: &str, chat: ChatState) -> AgentRequest {
    request(context.clone(), history, message, chat)
}

#[test]
fn navigation_review_and_correction_are_in_the_normal_turn_even_on_resume() {
    use crate::agent::{card_filter::shortcut::View, navigation::Review};
    let accept = "```actions\n{\"actions\":[{\"type\":\"use_shortcut\"}]}\n```";
    let switch = "```actions\n{\"actions\":[{\"type\":\"show_view\",\"view\":\"creatures\"}]}\n```";
    for kind in ["codex", "claude"] {
        let cli = Fake::new(kind, [answer(accept, Some("views")), answer(switch, Some("views"))]);
        let mut ctx = context("2");
        let first = "show green hexproof";
        ctx.navigation = Some(Review::new(first, None, View::Cards));
        let initial = ask(&cli, request(ctx.clone(), &[], first, chat(None, None))).unwrap();
        let nav = initial.navigation.unwrap();
        assert_eq!(nav.view, View::Cards);
        let query = nav.search.unwrap().query;
        let second = "Ahora muéstralas en el resumen de criaturas";
        ctx.navigation = Some(Review::new(second, Some(query.clone()), View::Cards));
        let history = [(Role::User, first.to_owned()), (Role::Agent, "2 matches".to_owned())];
        let session = ChatSession { seen: 2, ..initial.session.unwrap().session };
        let next = ask(&cli, request(ctx, &history, second, chat(Some(session), None))).unwrap();
        let nav = next.navigation.unwrap();
        assert_eq!(nav.view, View::Creatures);
        assert!(nav.search.is_none());
        let runs = cli.runs();
        assert_eq!(runs.len(), 2, "one conversation turn per message");
        assert_eq!(runs[0].0, Mode::New);
        assert!(matches!(runs[1].0, Mode::Resume(_)));
        for (i, text) in [first, second].iter().enumerate() {
            assert!(runs[i].1.contains(text) && runs[i].1.contains("use_shortcut") && runs[i].1.contains("show_view"));
        }
        assert!(runs[1].1.contains(&query));
    }
}
