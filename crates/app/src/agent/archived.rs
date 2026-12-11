//! The set's archive (`card::archive`, `<set>/.mtg/archive/`: the files
//! deleted in the app) as the agent sees it: not at all, unless the
//! message is about it. The system prompt tells the model to leave
//! `.mtg/` alone ([`super::prompt::SYSTEM_PROMPT`]); a message that
//! mentions the archive, deleting or restoring ([`mentions_archive`]) gets
//! a list of the archive's entries ([`prompt_section`]), and the model
//! brings one back with `restore_archived` ([`parse_action`]), which the
//! workspace carries out as the Archive tab's Restore does, undoably.

use std::fmt::Write as _;
use std::path::Path;

use anyhow::bail;
use card::archive::{Archive, Entry};
use serde_json::Value;

use super::{AgentAction, AgentContext};

/// The most entries the list shows, newest first.
const ENTRIES: usize = 200;

/// The words (lower case; a word containing one counts) that make a
/// message about the archive: English and Swedish.
const WORDS: [&str; 7] = ["archive", "deleted", "restore", "undelete", "arkiv", "raderad", "återställ"];

/// Whether `message` is about archived or deleted files, or getting one
/// back: then the request lists the archive.
pub fn mentions_archive(message: &str) -> bool {
    let message = message.to_lowercase();
    WORDS.iter().any(|word| message.contains(word))
}

/// The archive's entries, one line each, for a request about them; empty
/// when the archive is.
pub fn prompt_section(root: &Path) -> String {
    let entries = Archive::new(root).list();
    if entries.is_empty() {
        return "# Archive\nThe archive is empty: nothing deleted to restore.\n\n".into();
    }
    let mut out = format!(
        "# Archive ({}): deleted files, newest first; bring one back with restore_archived. id | kind | original path | card | deleted (UTC)\n",
        entries.len()
    );
    for entry in entries.iter().take(ENTRIES) {
        let card = entry.card.as_deref().unwrap_or("-");
        let date = card::archive::utc_date(entry.deleted_at);
        let _ = writeln!(out, "{} | {} | {} | {card} | {date}", entry.id, entry.kind.label(), entry.original);
    }
    if entries.len() > ENTRIES {
        let _ = writeln!(out, "... and {} older", entries.len() - ENTRIES);
    }
    out.push('\n');
    out
}

/// A `restore_archived` action: the entry named by its `id`, else by the
/// file's original `path` (or `filename`, or a card's `name`), the newest
/// that matches.
pub fn parse_action(context: &AgentContext, action: &Value) -> anyhow::Result<Option<AgentAction>> {
    let text = |key: &str| action.get(key).and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty());
    let entries = Archive::new(&context.root).list();
    let found = match (text("id"), text("path").or(text("filename")), text("name")) {
        (Some(id), _, _) => entries.into_iter().find(|entry| entry.id == id),
        (None, Some(path), _) => find_by_path(entries, path),
        (None, None, Some(name)) => {
            entries.into_iter().find(|entry| entry.card.as_deref().is_some_and(|card| card.eq_ignore_ascii_case(name)))
        }
        (None, None, None) => bail!("restore_archived needs the archive entry's \"id\""),
    };
    let Some(entry) = found else {
        let what = text("id").or(text("path")).or(text("filename")).or(text("name")).unwrap_or_default();
        bail!("restore_archived: {what} isn't in the archive");
    };
    Ok(Some(AgentAction::RestoreArchived { id: entry.id, original: entry.original }))
}

/// The newest entry whose original path is `path` (or ends with it, a
/// plain file name in the card folder).
fn find_by_path(entries: Vec<Entry>, path: &str) -> Option<Entry> {
    let path = path.trim_start_matches("./");
    let exact = entries.iter().position(|entry| entry.original == path);
    let index = exact.or_else(|| entries.iter().position(|entry| entry.file_name() == path))?;
    entries.into_iter().nth(index)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set_with_archived_card() -> (tempfile::TempDir, Entry) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("card")).unwrap();
        std::fs::write(dir.path().join("card/bolt.toml"), "name = \"Bolt\"\n").unwrap();
        let entry = Archive::new(dir.path()).archive("card/bolt.toml", Some("Bolt".into()), vec![]).unwrap();
        (dir, entry)
    }

    #[test]
    fn archive_words_in_english_and_swedish() {
        for message in [
            "Restore Bolt",
            "what's in the archive?",
            "the deleted cards",
            "Unarchive it",
            "Återställ Bolt",
            "vilka kort är arkiverade",
        ] {
            assert!(mentions_archive(message), "{message}");
        }
        for message in ["Make a red dragon", "Rework the open card", "translate the set"] {
            assert!(!mentions_archive(message), "{message}");
        }
    }

    #[test]
    fn the_section_lists_each_entry_on_a_line() {
        let (dir, entry) = set_with_archived_card();
        let section = prompt_section(dir.path());
        let date = card::archive::utc_date(entry.deleted_at);
        assert!(section.contains(&format!("{} | card | card/bolt.toml | Bolt | {date}", entry.id)), "{section}");
    }

    #[test]
    fn the_request_lists_the_archive_only_when_the_message_is_about_it() {
        let (dir, entry) = set_with_archived_card();
        let context = AgentContext { root: dir.path().to_path_buf(), ..Default::default() };
        let plain = super::super::prompt::user_prompt(&context, &[], "Make a red dragon");
        assert!(!plain.contains("# Archive") && !plain.contains(&entry.id), "no archive by default");
        let asked = super::super::prompt::user_prompt(&context, &[], "Bring back the deleted Bolt");
        assert!(asked.contains("# Archive (1)") && asked.contains(&entry.id), "{asked}");
    }

    #[test]
    fn the_system_prompt_keeps_the_model_out_of_the_archive() {
        let prompt = super::super::prompt::SYSTEM_PROMPT;
        assert!(prompt.contains(".mtg/ in the set's folder is the app's internal folder"));
        assert!(prompt.contains(".mtg/archive/ holds the files deleted (archived)"));
        assert!(prompt.contains("Never read, count, reference, copy from or edit them"));
        assert!(prompt.contains("\"type\": \"restore_archived\""));
    }

    #[test]
    fn restore_archived_finds_the_entry_by_id_path_file_or_name() {
        let (dir, entry) = set_with_archived_card();
        let context = AgentContext { root: dir.path().to_path_buf(), ..Default::default() };
        let wanted = Some(AgentAction::RestoreArchived { id: entry.id.clone(), original: "card/bolt.toml".into() });
        for action in [
            serde_json::json!({"type": "restore_archived", "id": entry.id}),
            serde_json::json!({"type": "restore_archived", "path": "card/bolt.toml"}),
            serde_json::json!({"type": "restore_archived", "filename": "bolt.toml"}),
            serde_json::json!({"type": "restore_archived", "name": "bolt"}),
        ] {
            assert_eq!(parse_action(&context, &action).unwrap(), wanted, "{action}");
        }
        let missing = serde_json::json!({"type": "restore_archived", "id": "nope"});
        assert!(parse_action(&context, &missing).unwrap_err().to_string().contains("isn't in the archive"));
    }
}
