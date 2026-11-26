//! The agent's chats, kept on disk so they survive restarts: one JSON file
//! per chat in `<set>/.mtg/agent/chats/<id>.json` (`.mtg/` is neither in
//! the set's history nor synced to GitHub). A chat holds its messages
//! with their times, the backend that answered, the chips of what was
//! applied, the review list's decisions and what Continue has left
//! ([`Rest`]). Paths are stored relative to the set, so a moved set keeps
//! its chats.
//!
//! [`capped_history`] is what goes to the model: the last messages, and a
//! short summary of the ones before them.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::Role;

/// The messages sent to the model as they are; older ones are summarised.
pub const RECENT_MESSAGES: usize = 10;
/// How many older user messages the summary names.
const SUMMARY_ITEMS: usize = 12;
/// A summarised message's length, in characters.
const SUMMARY_CHARS: usize = 90;
/// A chat's title, from its first message, in characters.
const TITLE_CHARS: usize = 48;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StoredChat {
    pub id: String,
    pub title: String,
    /// Seconds since 1970.
    pub created: u64,
    pub updated: u64,
    #[serde(default)]
    pub messages: Vec<StoredMessage>,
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
    /// What is left of the request after this answer, for Continue.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rest: Option<Rest>,
    /// This user message is a Continue: it carries on the request before it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub continuing: bool,
    /// The message as it was sent, when the chat shows a shorter one
    /// (Review Flagged Cards), so Continue can send it again in full.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sent: Option<String>,
}

/// What is left of a request after an answer: what the answer said is
/// left (its `"more"`, for which Continue asks the model) and the
/// actions it made beyond a reply's caps (which Continue brings in
/// batches without asking again), paths relative to the set.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Rest {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub more: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub queued: Vec<super::review::ReviewAction>,
    /// Continue carried it on: the next answer has what is left now.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub continued: bool,
}

impl Rest {
    /// The rest of a request, or `None` when nothing is left.
    pub fn new(more: Option<String>, queued: Vec<super::review::ReviewAction>) -> Option<Self> {
        let more = more.map(|more| more.trim().to_string()).unwrap_or_default();
        (!more.is_empty() || !queued.is_empty()).then_some(Self { more, queued, continued: false })
    }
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
        "Updated" => "Updated",
        "Generating art for" => "Generating art for",
        _ => "Opened",
    }
}

/// What goes to the model of `history` (oldest first): the last
/// [`RECENT_MESSAGES`] as they are, and before them, when there are more,
/// one message summarising the older ones (what the user asked, briefly).
/// Errors are left out.
pub fn capped_history(history: &[(Role, String)]) -> Vec<(Role, String)> {
    let history: Vec<_> = history.iter().filter(|(role, _)| *role != Role::Error).cloned().collect();
    if history.len() <= RECENT_MESSAGES {
        return history;
    }
    let (older, recent) = history.split_at(history.len() - RECENT_MESSAGES);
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
    summary.push(')');
    let mut out = vec![(Role::Agent, summary)];
    out.extend(recent.iter().cloned());
    out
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
    fn what_continue_has_left_round_trips_and_older_files_still_load() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut stored = chat("300", 300, "Add these 21 cards: …");
        stored.messages[0].sent = Some("Add these 21 cards: (the whole paste)".into());
        stored.messages[1].rest = Rest::new(
            Some(" 9 more cards from the notes ".into()),
            vec![super::super::review::ReviewAction::Create { toml: "name = \"Wick Moth\"\n".into() }],
        );
        stored.messages.push(StoredMessage {
            role: "user".into(),
            text: "Continue".into(),
            continuing: true,
            ..Default::default()
        });
        save(root, &stored).unwrap();
        let loaded = load(root, "300").unwrap();
        assert_eq!(loaded, stored);
        let rest = loaded.messages[1].rest.as_ref().unwrap();
        assert_eq!((rest.more.as_str(), rest.queued.len(), rest.continued), ("9 more cards from the notes", 1, false));
        // A chat saved before Continue existed has none of it.
        let old = r#"{"id": "1", "title": "t", "created": 1, "updated": 1, "messages": [
            {"role": "user", "text": "hi", "time": 1},
            {"role": "agent", "text": "Done.", "time": 2, "backend": "Codex CLI"}]}"#;
        std::fs::write(dir.path().join(".mtg/agent/chats/1.json"), old).unwrap();
        let loaded = load(root, "1").unwrap();
        assert!(loaded.messages.iter().all(|m| m.rest.is_none() && !m.continuing && m.sent.is_none()));
        // Nothing left is no rest; an unchanged message saves without the fields.
        assert_eq!(Rest::new(Some("  ".into()), Vec::new()), None);
        let json = serde_json::to_string(&loaded.messages[1]).unwrap();
        assert!(!json.contains("rest") && !json.contains("continuing") && !json.contains("sent"), "{json}");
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
    fn short_history_goes_as_it_is_without_errors() {
        let history =
            vec![(Role::User, "a".to_string()), (Role::Error, "boom".to_string()), (Role::Agent, "b".to_string())];
        assert_eq!(capped_history(&history), vec![(Role::User, "a".into()), (Role::Agent, "b".into())]);
    }

    #[test]
    fn long_history_keeps_the_last_messages_and_summarises_the_rest() {
        let history: Vec<_> = (0..30)
            .map(|i| if i % 2 == 0 { (Role::User, format!("ask {i}")) } else { (Role::Agent, format!("answer {i}")) })
            .collect();
        let capped = capped_history(&history);
        assert_eq!(capped.len(), RECENT_MESSAGES + 1);
        assert_eq!(capped.last().unwrap().1, "answer 29");
        assert_eq!(capped[1].1, "ask 20");
        let summary = &capped[0].1;
        assert!(summary.starts_with("(Summary of the 20 earlier messages"), "{summary}");
        assert!(summary.contains("- ask 0") && summary.contains("- ask 18"), "{summary}");
        assert!(!summary.contains("answer"), "{summary}");
        assert!(!summary.contains("ask 20"), "{summary}");
    }

    #[test]
    fn ago_reads_well() {
        assert_eq!(ago(100, 110), "just now");
        assert_eq!(ago(0, 600), "10 min ago");
        assert_eq!(ago(0, 7200), "2 h ago");
        assert_eq!(ago(0, 200_000), "2 d ago");
    }
}
