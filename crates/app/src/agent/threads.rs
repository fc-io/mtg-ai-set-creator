//! The agent's chats, kept on disk so they survive restarts: one JSON file
//! per chat in `<set>/.mtg/agent/chats/<id>.json` (`.mtg/` is neither in
//! the set's history nor synced to GitHub). A chat holds its messages
//! with their times, the backend that answered, the chips of what was
//! applied and the review list's decisions. Paths are stored relative to the set, so a moved set keeps
//! its chats. It also keeps the chat's CLI session and the summary of its
//! older messages ([`super::session`]), and stays the full record of the
//! chat whatever the session compacts.
//!
//! [`capped_history`] is what goes to the model: the newest messages whole
//! (the app's errors too), as many as fit [`HISTORY_CHARS`], and a short
//! summary of the ones before them, with what their answers changed; each
//! line labeled by [`speaker`].

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::Role;

/// How many characters of a chat's messages go to the model whole, newest
/// first; the ones before are summarized. The one place the thread is
/// capped: the prompt shows what [`capped_history`] keeps as it is.
pub const HISTORY_CHARS: usize = 120_000;
/// The most characters of one message of the user's. A longer one isn't
/// sent, queued or kept: the composer says so and keeps the text
/// ([`too_long`]). It is what a file referenced with `@` may be
/// (`refs::MAX_FILE_CHARS`), far inside any model's context.
pub const MESSAGE_CHARS: usize = 100_000;
// One message by itself is never over what a new session takes whole.
const _: () = assert!(MESSAGE_CHARS <= HISTORY_CHARS - super::session::compaction::SUMMARY_CHARS);
/// How many older user messages the summary names.
const SUMMARY_ITEMS: usize = 12;
/// A summarized message's length, in characters.
const SUMMARY_CHARS: usize = 90;
/// How many changed fields of older answers the summary keeps.
const SUMMARY_CHANGES: usize = 30;
/// A changed field's value in the thread, in characters.
const CHANGE_CHARS: usize = 300;
/// A chat's title, from its first message, in characters.
const TITLE_CHARS: usize = 48;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StoredChat {
    pub id: String,
    pub title: String,
    /// Seconds since 1970.
    pub created: u64,
    pub updated: u64,
    /// The backend and model the chat's header picked (`claude:opus`,
    /// [`super::models::Choice::key`]); none: the default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    #[serde(default)]
    pub messages: Vec<StoredMessage>,
    /// Its big job, running or stopped, so it can go on after a restart
    /// ([`super::job`]). A chat saved
    /// while a round ran (the app quit) has one not stopped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job: Option<super::job::Job>,
    /// Messages sent while it waited for an answer, to send in turn
    /// (`docs/agent.md`, "Queued prompts"); reopened, they wait for
    /// Resume queue.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub queue: Vec<QueuedPrompt>,
    /// The CLI session that goes on with it, and what that session has
    /// seen ([`super::session`]); none in chats from before sessions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<super::session::ChatSession>,
    /// The summary of its older messages, from when a new session was
    /// seeded from a chat too long for the budget ([`super::session::compaction`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compaction: Option<super::session::Compaction>,
}

/// A message queued while its chat waited for an answer.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct QueuedPrompt {
    pub text: String,
    /// The files it referenced with `@` when it was queued, relative to the set.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub references: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StoredMessage {
    /// "user", "agent" or "error".
    pub role: String,
    pub text: String,
    #[serde(default)]
    pub time: u64,
    /// The backend that answered (agent messages).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub backend: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub applied: Vec<StoredApplied>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub undone: bool,
    /// The review list's cards and what was decided ([`super::review`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub review: Vec<super::review::ReviewItem>,
    /// Real cards a balance check compared with ([`super::scryfall`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub similar: Vec<super::scryfall::RealCard>,
    /// The message as it was sent, when the chat shows a shorter one
    /// (Review Flagged Cards), so a follow-up round can send it again in
    /// full. (A chat saved before the rounds may hold the `rest` and
    /// `continuing` of the Continue they replaced; reading ignores them.)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sent: Option<String>,
    /// The files the user's message referenced with `@`, relative to the set.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub references: Vec<String>,
    /// A small note under the message (older chats: "Starts now; 3
    /// changes … waiting for review").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StoredApplied {
    pub verb: String,
    /// Relative to the set.
    pub path: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changes: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
    /// A rename's files, `(from, to)` relative to the set, the renamed
    /// file first (`Applied::moved`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub moved: Vec<(String, String)>,
    /// `Applied::after` and `Applied::back`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub back: Option<super::Back>,
    /// `Applied::play`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub play: Option<Box<card::play::Done>>,
}

/// A past chat in the list: newest first.
#[derive(Clone, Debug, PartialEq)]
pub struct ChatSummary {
    pub id: String,
    pub title: String,
    pub updated: u64,
    pub messages: usize,
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// A new chat's id: its creation time, with a counter on a clash.
pub fn new_id(root: &Path) -> String {
    let base = format!("{}", now());
    let mut id = base.clone();
    let mut n = 2;
    while path(root, &id).exists() {
        id = format!("{base}-{n}");
        n += 1;
    }
    id
}

pub fn dir(root: &Path) -> PathBuf {
    root.join(card::history::APP_DIR).join("agent").join("chats")
}

fn path(root: &Path, id: &str) -> PathBuf {
    dir(root).join(format!("{id}.json"))
}

/// The title of a chat whose first message is `text`: its first line, cut.
pub fn title_from(text: &str) -> String {
    let line = text.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or("New chat");
    cut(line, TITLE_CHARS)
}

pub fn save(root: &Path, chat: &StoredChat) -> anyhow::Result<()> {
    std::fs::create_dir_all(dir(root))?;
    let text = serde_json::to_string_pretty(chat)?;
    Ok(card::project::atomic_write(&path(root, &chat.id), &text)?)
}

pub fn load(root: &Path, id: &str) -> anyhow::Result<StoredChat> {
    let text = std::fs::read_to_string(path(root, id))?;
    Ok(serde_json::from_str(&text)?)
}

pub fn delete(root: &Path, id: &str) -> anyhow::Result<()> {
    let path = path(root, id);
    if path.exists() {
        std::fs::remove_file(path)?;
    }
    Ok(())
}

/// The set's chats, the most recently updated first; files that don't
/// read are skipped.
pub fn list(root: &Path) -> Vec<ChatSummary> {
    let Ok(entries) = std::fs::read_dir(dir(root)) else { return Vec::new() };
    let mut chats: Vec<ChatSummary> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "json"))
        .filter_map(|entry| {
            let id = entry.path().file_stem()?.to_string_lossy().into_owned();
            let chat = load(root, &id).ok()?;
            Some(ChatSummary { id, title: chat.title, updated: chat.updated, messages: chat.messages.len() })
        })
        .collect();
    chats.sort_by(|a, b| b.updated.cmp(&a.updated).then_with(|| b.id.cmp(&a.id)));
    chats
}

pub fn role_name(role: Role) -> &'static str {
    match role {
        Role::User => "user",
        Role::Agent => "agent",
        Role::Error => "error",
    }
}

pub fn role_from(name: &str) -> Role {
    match name {
        "user" => Role::User,
        "error" => Role::Error,
        _ => Role::Agent,
    }
}

/// An applied change's verb as the chips know it.
pub fn verb_from(name: &str) -> &'static str {
    match name {
        "Created" => "Created",
        "Copied" => "Copied",
        "Updated" => "Updated",
        "Generating art for" => "Generating art for",
        "Renamed" => "Renamed",
        "Archived" => "Archived",
        "Restored" => "Restored",
        "Moved" => "Moved",
        "Made" => "Made",
        "Removed" => "Removed",
        "Commented on" => "Commented on",
        "Changed" => "Changed",
        _ => "Opened",
    }
}

/// What goes to the model of `history` (oldest first): the newest messages
/// whole, as many as fit [`HISTORY_CHARS`] together (any number of them),
/// and before them, when there are more, one message summarizing the older
/// ones ([`summary`]). Only a newest message over the budget by itself is
/// cut, saying how much is missing ([`cut_message`]). The app's errors
/// stay in and count like any message, so the agent can put right what
/// didn't apply.
pub fn capped_history(history: &[(Role, String)]) -> Vec<(Role, String)> {
    capped_history_within(history, HISTORY_CHARS)
}

/// [`capped_history`] within `budget` characters instead of
/// [`HISTORY_CHARS`] (a seed beside a summary, a summary's input).
pub fn capped_history_within(history: &[(Role, String)], budget: usize) -> Vec<(Role, String)> {
    let mut whole = 0;
    let mut left = budget;
    for (_, text) in history.iter().rev() {
        let len = text.chars().count();
        if len > left {
            break;
        }
        left -= len;
        whole += 1;
    }
    // The newest alone over the budget goes cut.
    let kept = whole.max(usize::from(!history.is_empty()));
    let (older, recent) = history.split_at(history.len() - kept);
    let mut out = Vec::new();
    if !older.is_empty() {
        out.push((Role::Agent, summary(older)));
    }
    out.extend(recent.iter().map(|(role, text)| (*role, cut_message(text, budget))));
    out
}

/// Who said a message of the thread, as every prompt that shows the thread
/// labels it: "User", "App (error)" for the app's errors ("There is no card
/// file x.toml. Did you mean …?") and "You" for the agent.
pub fn speaker(role: Role) -> &'static str {
    match role {
        Role::User => "User",
        Role::Error => "App (error)",
        Role::Agent => "You",
    }
}

/// The message standing for `older` messages in the thread: what the user
/// asked, briefly (the last [`SUMMARY_ITEMS`]), and the changes the answers
/// made, with their values (the [`changes_note`] of each, the last
/// [`SUMMARY_CHANGES`] lines). Errors aren't summarized.
fn summary(older: &[(Role, String)]) -> String {
    let asked: Vec<_> = older.iter().filter(|(role, _)| *role == Role::User).map(|(_, text)| text).collect();
    let skipped = asked.len().saturating_sub(SUMMARY_ITEMS);
    let mut summary =
        format!("(Summary of the {} earlier messages of this chat. The user asked, in order:", older.len());
    if skipped > 0 {
        summary.push_str(&format!(" {skipped} requests, then"));
    }
    for text in &asked[skipped..] {
        summary.push_str(&format!("\n- {}", cut(&text.replace('\n', " "), SUMMARY_CHARS)));
    }
    let changes: Vec<&str> = older
        .iter()
        .filter(|(role, _)| *role == Role::Agent)
        .filter_map(|(_, text)| text.split_once(CHANGES_HEADING).map(|(_, lines)| lines))
        .flat_map(str::lines)
        .filter(|line| line.starts_with("- "))
        .collect();
    if !changes.is_empty() {
        let skipped = changes.len().saturating_sub(SUMMARY_CHANGES);
        summary.push_str("\nYour answers changed, in order:");
        if skipped > 0 {
            summary.push_str(&format!(" {skipped} fields, then"));
        }
        for line in &changes[skipped..] {
            summary.push_str(&format!("\n{line}"));
        }
    }
    summary.push(')');
    summary
}

/// What the composer says of `message` when it is over
/// [`MESSAGE_CHARS`], instead of sending it; `None` for one that can go.
pub fn too_long(message: &str) -> Option<String> {
    // Never fewer bytes than characters.
    if message.len() <= MESSAGE_CHARS {
        return None;
    }
    let len = message.chars().count();
    (len > MESSAGE_CHARS).then(|| {
        format!(
            "Too long to send: {} characters, and a message can be {} at most. Shorten it, or save the text as lore \
             pages and reference them with @.",
            grouped(len),
            grouped(MESSAGE_CHARS)
        )
    })
}

/// `n` with its thousands apart: 1,204,331.
fn grouped(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (ix, digit) in digits.chars().enumerate() {
        if ix > 0 && (digits.len() - ix).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// `text`, or when it is longer than `max` characters its start and how
/// much isn't shown, so the model knows it stops there and can say so
/// rather than guess the rest.
fn cut_message(text: &str, max: usize) -> String {
    let len = text.chars().count();
    if len <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max).collect();
    out.push_str(&format!("… [cut: {} more characters of this message not shown]", len - max));
    out
}

/// How an answer's [`changes_note`] starts.
const CHANGES_HEADING: &str = "\n(Changes in this answer:";

/// A message as the thread has it, split into its text and its
/// [`changes_note`] (empty when it has none).
pub fn split_changes(text: &str) -> (&str, &str) {
    match text.find(CHANGES_HEADING) {
        Some(at) => text.split_at(at),
        None => (text, ""),
    }
}

/// What an answer changed, for the thread: a line per field with its
/// value before and after, from the `review` list's items (with whether
/// each was written), else from the `applied` chips (each card file with its
/// changes, values shortened); empty when it changed nothing. An `undone`
/// answer says so.
pub fn changes_note(review: &[super::review::ReviewItem], applied: &[(String, &[String])], undone: bool) -> String {
    use super::review::{ReviewKind, ReviewStatus};
    let mut lines = Vec::new();
    for item in review.iter().filter(|item| {
        matches!(item.kind, ReviewKind::Create | ReviewKind::Update | ReviewKind::Rename | ReviewKind::Deck)
    }) {
        let status = match item.status {
            ReviewStatus::Pending => "not written",
            ReviewStatus::Accepted => "applied",
            ReviewStatus::Rejected => "rejected",
        };
        if let Some((from, to)) = item.rename() {
            lines.push(format!("- {from}: renamed to {to} ({status})"));
            continue;
        }
        if item.kind == ReviewKind::Deck {
            lines.push(format!("- {}: {} ({status})", item.title, item.what().to_lowercase()));
        }
        let file = item.file.rsplit('/').next().unwrap_or(&item.file);
        let card = if file.is_empty() { item.title.clone() } else { file.to_string() };
        if item.kind == ReviewKind::Create {
            lines.push(format!("- {card}: new card ({status})"));
            continue;
        }
        for change in &item.changes {
            let value = |value: &Option<String>| match value {
                Some(text) => serde_json::to_string(&cut(text, CHANGE_CHARS)).unwrap_or_default(),
                None => "(none)".into(),
            };
            lines.push(format!(
                "- {card} {}: {} → {} ({status})",
                change.field,
                value(&change.before),
                value(&change.after)
            ));
        }
    }
    if review.is_empty() {
        for (file, changes) in applied {
            match changes.is_empty() {
                true => lines.push(format!("- {file}: created")),
                false => lines.extend(changes.iter().map(|change| format!("- {file} {change}"))),
            }
        }
    }
    if lines.is_empty() {
        return String::new();
    }
    let undone = if undone { " The user undid them." } else { "" };
    format!("{CHANGES_HEADING}{undone}\n{})", lines.join("\n"))
}

/// "just now", "5 min ago", "3 h ago", "2 d ago".
pub fn ago(time: u64, now: u64) -> String {
    let secs = now.saturating_sub(time);
    match secs {
        0..60 => "just now".into(),
        60..3600 => format!("{} min ago", secs / 60),
        3600..86_400 => format!("{} h ago", secs / 3600),
        _ => format!("{} d ago", secs / 86_400),
    }
}

fn cut(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max - 1).collect();
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chat(id: &str, updated: u64, first: &str) -> StoredChat {
        StoredChat {
            id: id.into(),
            title: title_from(first),
            created: updated,
            updated,
            agent: None,
            job: None,
            queue: Vec::new(),
            session: None,
            compaction: None,
            messages: vec![
                StoredMessage { role: "user".into(), text: first.into(), time: updated, ..Default::default() },
                StoredMessage {
                    role: "agent".into(),
                    text: "Done.".into(),
                    time: updated + 1,
                    backend: "Codex CLI".into(),
                    applied: vec![StoredApplied {
                        verb: "Updated".into(),
                        path: "card/serra_angel.toml".into(),
                        changes: vec!["power: 4 → 5".into()],
                        before: Some("name = \"Serra Angel\"\n".into()),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            ],
        }
    }

    #[test]
    fn chats_round_trip_and_list_newest_first() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let old = chat("100", 100, "Make a red common\nwith haste");
        let new = chat("200", 200, "Write flavor text for every card");
        save(root, &old).unwrap();
        save(root, &new).unwrap();
        assert_eq!(load(root, "100").unwrap(), old);
        assert_eq!(old.title, "Make a red common");
        let listed = list(root);
        assert_eq!(listed.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["200", "100"]);
        assert_eq!(listed[0].messages, 2);
        delete(root, "200").unwrap();
        assert_eq!(list(root).len(), 1);
        assert!(dir.path().join(".mtg/agent/chats/100.json").is_file());
    }

    #[test]
    fn a_chat_saved_with_a_pending_continue_loads_without_it() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(super::dir(root)).unwrap();
        // As Continue saved it: what was left under the answer, a Continue
        // message and the request as sent.
        let old = r#"{"id": "1", "title": "t", "created": 1, "updated": 1, "messages": [
            {"role": "user", "text": "Add 21 cards", "time": 1, "sent": "Add these 21 cards: (the paste)"},
            {"role": "agent", "text": "Here are twelve.", "time": 2, "backend": "Codex CLI",
             "rest": {"more": "9 more cards", "queued": [{"create": {"toml": "name = \"Wick Moth\"\n"}}]}},
            {"role": "user", "text": "Continue", "time": 3, "continuing": true}]}"#;
        std::fs::write(super::dir(root).join("1.json"), old).unwrap();
        let loaded = load(root, "1").unwrap();
        assert_eq!(loaded.messages.len(), 3);
        assert_eq!(loaded.messages[0].sent.as_deref(), Some("Add these 21 cards: (the paste)"));
        // Saved again, the Continue's state is gone.
        save(root, &loaded).unwrap();
        let text = std::fs::read_to_string(super::dir(root).join("1.json")).unwrap();
        assert!(!text.contains("\"rest\"") && !text.contains("continuing") && !text.contains("queued"), "{text}");
        assert_eq!(load(root, "1").unwrap(), loaded);
        assert_eq!(loaded.job, None, "no job");
    }

    #[test]
    fn a_chat_keeps_its_big_job() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut stored = chat("5", 5, "Translate every card to Swedish");
        let mut job = super::super::job::Job::new("Translate every card to Swedish".into(), Vec::new(), String::new());
        job.round = 7;
        job.remaining = Some(312);
        stored.job = Some(job);
        save(root, &stored).unwrap();
        let loaded = load(root, "5").unwrap();
        let job = loaded.job.expect("the job");
        assert_eq!((job.round, job.remaining, job.stopped), (7, Some(312), None));
        assert_eq!(job.started, None, "its clock starts again");
    }

    #[test]
    fn ids_dont_clash_and_titles_are_cut() {
        let dir = tempfile::tempdir().unwrap();
        let id = new_id(dir.path());
        save(dir.path(), &chat(&id, 1, "hi")).unwrap();
        assert_ne!(new_id(dir.path()), id);
        assert_eq!(title_from("\n  \n"), "New chat");
        assert_eq!(title_from(&"x".repeat(100)).chars().count(), TITLE_CHARS);
    }

    #[test]
    fn short_history_goes_as_it_is_errors_too() {
        let history =
            vec![(Role::User, "a".to_string()), (Role::Error, "boom".to_string()), (Role::Agent, "b".to_string())];
        assert_eq!(capped_history(&history), history);
        let labels: Vec<_> = history.iter().map(|(role, _)| speaker(*role)).collect();
        assert_eq!(labels, ["User", "App (error)", "You"]);
    }

    #[test]
    fn errors_count_toward_the_budget_and_arent_summarised() {
        let big = |i: usize| format!("ask {i:02} {}", "x".repeat(HISTORY_CHARS / 4 - 7));
        let mut history: Vec<_> = (0..4).map(|i| (Role::User, big(i))).collect();
        history.insert(1, (Role::Error, "There is no card file x.toml.".into()));
        // The error takes room: the oldest request no longer fits.
        let capped = capped_history(&history);
        assert_eq!(capped[1..], history[1..]);
        let summary = &capped[0].1;
        assert!(summary.starts_with("(Summary of the 1 earlier messages"), "{summary}");
        // An error before the newest goes into the summary's count only.
        history.insert(0, (Role::Error, "Stopped.".into()));
        let summary = &capped_history(&history)[0].1;
        assert!(summary.starts_with("(Summary of the 2 earlier messages"), "{summary}");
        assert!(!summary.contains("Stopped."), "{summary}");
    }

    #[test]
    fn many_messages_go_whole_while_they_fit_the_budget() {
        let history: Vec<_> = (0..30)
            .map(|i| if i % 2 == 0 { (Role::User, format!("ask {i}")) } else { (Role::Agent, format!("answer {i}")) })
            .collect();
        assert_eq!(capped_history(&history), history, "no count cap");
        let long = vec![(Role::User, "p".repeat(4000)), (Role::Agent, "a".repeat(4000))];
        assert_eq!(capped_history(&long), long);
    }

    #[test]
    fn over_the_budget_the_oldest_are_summarised_and_the_newest_go_whole() {
        // Four of these fill the budget exactly.
        let big = |i: usize| format!("ask {i:02} {}", "x".repeat(HISTORY_CHARS / 4 - 7));
        let mut history: Vec<_> = (0..6).map(|i| (Role::User, big(i))).collect();
        history.insert(1, (Role::Agent, "answer 1".into()));
        let capped = capped_history(&history);
        assert_eq!(capped.len(), 5);
        assert_eq!(capped[1..], history[3..], "the newest whole");
        let summary = &capped[0].1;
        assert!(summary.starts_with("(Summary of the 3 earlier messages"), "{summary}");
        assert!(summary.contains("\n- ask 00 xxx") && summary.contains("\n- ask 01 xxx"), "{summary}");
        assert!(!summary.contains("answer") && !summary.contains("ask 02"), "{summary}");
        // One more character and the oldest of them goes to the summary too.
        history.last_mut().unwrap().1.push('!');
        assert_eq!(capped_history(&history)[1..], history[4..]);
    }

    #[test]
    fn a_message_over_the_limit_is_too_long_to_send() {
        assert_eq!(too_long(&"x".repeat(MESSAGE_CHARS)), None);
        assert_eq!(too_long(&"å".repeat(MESSAGE_CHARS)), None, "characters, not bytes");
        let note = too_long(&"å".repeat(MESSAGE_CHARS + 1)).unwrap();
        assert_eq!(
            note,
            "Too long to send: 100,001 characters, and a message can be 100,000 at most. Shorten it, or save the text \
             as lore pages and reference them with @."
        );
        assert_eq!([grouped(0), grouped(999), grouped(1_000), grouped(1_204_331)], ["0", "999", "1,000", "1,204,331"]);
    }

    #[test]
    fn a_message_over_the_budget_by_itself_is_cut_saying_how_much() {
        let history = vec![(Role::User, "hi".to_string()), (Role::User, "y".repeat(HISTORY_CHARS + 1784))];
        let capped = capped_history(&history);
        assert_eq!(capped.len(), 2);
        assert!(capped[0].1.starts_with("(Summary of the 1 earlier messages"), "{}", capped[0].1);
        let cut = format!("{}… [cut: 1784 more characters of this message not shown]", "y".repeat(HISTORY_CHARS));
        assert_eq!(capped[1], (Role::User, cut));
        assert_eq!(cut_message("åäö", 3), "åäö");
        assert_eq!(cut_message("åäö", 1), "å… [cut: 2 more characters of this message not shown]");
    }

    #[test]
    fn the_summary_keeps_what_older_answers_changed() {
        use crate::agent::review::{FieldChange, ReviewItem, ReviewKind, ReviewStatus};
        let item = ReviewItem {
            kind: ReviewKind::Update,
            title: "Kilnwick Fanatic".into(),
            file: "card/kilnwick_fanatic.toml".into(),
            changes: vec![FieldChange {
                field: "flavor_text".into(),
                before: Some("The kiln remembers every name.".into()),
                after: Some("Burn bright,\nburn brief.".into()),
            }],
            art: 0,
            actions: Vec::new(),
            status: ReviewStatus::Accepted,
        };
        let note = changes_note(&[item], &[], false);
        assert_eq!(
            note,
            "\n(Changes in this answer:\n- kilnwick_fanatic.toml flavor_text: \"The kiln remembers every name.\" → \
             \"Burn bright,\\nburn brief.\" (applied))"
        );
        let chips = ["power: 2 → 3".to_string()];
        assert_eq!(
            changes_note(&[], &[("bolt.toml".into(), &chips[..])], true),
            "\n(Changes in this answer: The user undid them.\n- bolt.toml power: 2 → 3)"
        );
        assert_eq!(changes_note(&[], &[], false), "");

        let mut history = vec![
            (Role::User, "Write new flavor for Kilnwick Fanatic".to_string()),
            (Role::Agent, format!("Here is a punchier line.{note}")),
        ];
        history.push((Role::User, "x".repeat(HISTORY_CHARS)));
        let summary = &capped_history(&history)[0].1;
        assert!(summary.contains("- Write new flavor for Kilnwick Fanatic"), "{summary}");
        assert!(
            summary.contains(
                "Your answers changed, in order:\n- kilnwick_fanatic.toml flavor_text: \"The kiln remembers every \
                 name.\""
            ),
            "{summary}"
        );
    }

    #[test]
    fn ago_reads_well() {
        assert_eq!(ago(100, 110), "just now");
        assert_eq!(ago(0, 600), "10 min ago");
        assert_eq!(ago(0, 7200), "2 h ago");
        assert_eq!(ago(0, 200_000), "2 d ago");
    }
}
