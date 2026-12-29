//! The agent's `update_dictionary`: words for Magic's terms set in (or
//! taken out of) the set's own dictionary, `locales/<code>.toml`, key by
//! key ([`card::lang::edit`]). The answer names only the keys it changes;
//! the file's other keys, comments and order stay. It is written as a
//! print action's files are ([`AgentAction::PrintFiles`]): a review item
//! with each entry's change, a chip, Undo; the set's locale reloads with
//! the file, so type lines redraw in the new words.
//!
//! The request shows the set's own entries ([`own_section`]), so the
//! agent doesn't write what's already there.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use anyhow::{anyhow, bail};
use card::lang::edit::{self, DictionaryEdit};
use serde_json::Value;

use super::print::PrintChange;
use super::{AgentAction, AgentContext};

/// The start of a dictionary action's title, `Update locales/sv.toml`.
pub const TITLE: &str = "Update ";

/// Reads an `update_dictionary` action and adds it to `actions` as the
/// file's new text; a later one for the same file builds on the earlier
/// and replaces it. Nothing is added when it changes nothing.
pub fn add(context: &AgentContext, action: &Value, actions: &mut Vec<AgentAction>) -> anyhow::Result<()> {
    let edit = parse(context, action)?;
    edit.validate()?;
    let code = edit::checked_code(&edit.lang)?;
    let path = edit::path(&context.root, &code);
    let disk = super::linked::read_to_change(&path)?;
    let earlier = actions.iter().position(|action| writes_only(action, &path));
    let old = match earlier.map(|ix| &actions[ix]) {
        Some(AgentAction::PrintFiles(change)) => change.writes[0].1.clone().unwrap_or_default(),
        _ => disk.clone(),
    };
    let text = edit::remember(&old, &edit.apply(&old)?, &code)?;
    let changes = edit::diff(&disk, &text)?;
    let rel = card::paths::rel(&context.root, &path);
    let action = (!changes.is_empty()).then(|| {
        let mut summary = vec![edit::summary(&changes)];
        summary.extend(changes.iter().map(edit::EntryChange::line));
        AgentAction::PrintFiles(PrintChange {
            title: format!("{TITLE}{rel}"),
            summary,
            writes: vec![(path, Some(text))],
        })
    });
    match (earlier, action) {
        (Some(ix), Some(action)) => actions[ix] = action,
        (Some(ix), None) => drop(actions.remove(ix)),
        (None, Some(action)) => actions.push(action),
        (None, None) => {}
    }
    Ok(())
}

/// Whether `action` is a dictionary update of the file at `path`.
fn writes_only(action: &AgentAction, path: &Path) -> bool {
    matches!(action, AgentAction::PrintFiles(change)
        if change.title.starts_with(TITLE) && change.writes.len() == 1 && change.writes[0].0 == path)
}

/// Whether `path` is one of the set's dictionaries (`locales/<code>.toml`).
pub fn is_dictionary(root: &Path, path: &Path) -> bool {
    path.parent() == Some(root.join(card::lang::LOCALES_DIR).as_path())
        && path.extension().is_some_and(|ext| ext == "toml")
}

/// The action's JSON as an edit: `lang` (the set's language when left
/// out), `set` (table → key → word; `"reminder": {"this": {…}}` is
/// `reminder.this`) and `remove` (table → keys).
fn parse(context: &AgentContext, action: &Value) -> anyhow::Result<DictionaryEdit> {
    let lang = match action.get("lang").and_then(Value::as_str) {
        Some(lang) => lang.to_string(),
        None if !context.set.locale.is_english() => context.set.locale.code.clone(),
        None => bail!("update_dictionary needs \"lang\" (the set's language is English)"),
    };
    let mut edit = DictionaryEdit { lang, ..Default::default() };
    if let Some(set) = action.get("set") {
        let set = set.as_object().ok_or_else(|| anyhow!("update_dictionary: \"set\" must be an object of tables"))?;
        for (table, entries) in set {
            let entries =
                entries.as_object().ok_or_else(|| anyhow!("update_dictionary: set.{table} must be an object"))?;
            for (key, word) in entries {
                match (table.as_str(), key.as_str(), word) {
                    ("reminder", "this", Value::Object(this)) => {
                        for (key, word) in this {
                            let word = string(word, "reminder.this", key)?;
                            edit.set.entry("reminder.this".into()).or_default().insert(key.clone(), word);
                        }
                    }
                    _ => {
                        let word = string(word, table, key)?;
                        edit.set.entry(table.clone()).or_default().insert(key.clone(), word);
                    }
                }
            }
        }
    }
    if let Some(remove) = action.get("remove") {
        let remove = remove.as_object().ok_or_else(|| anyhow!("update_dictionary: \"remove\" must be an object"))?;
        for (table, keys) in remove {
            let keys: Vec<String> = match keys {
                Value::String(key) => vec![key.clone()],
                Value::Array(keys) => keys.iter().filter_map(Value::as_str).map(str::to_string).collect(),
                _ => bail!("update_dictionary: remove.{table} must be a list of keys"),
            };
            edit.remove.entry(table.clone()).or_default().extend(keys);
        }
    }
    if edit.is_empty() {
        bail!("update_dictionary with nothing to set or remove");
    }
    Ok(edit)
}

fn string(word: &Value, table: &str, key: &str) -> anyhow::Result<String> {
    word.as_str().map(str::to_string).ok_or_else(|| anyhow!("update_dictionary: {table}.\"{key}\" must be a string"))
}

/// The most entries of the set's own dictionary the request lists.
const MAX_OWN: usize = 150;

/// In a set in another language, the entries its own dictionary
/// (`locales/<code>.toml`) sets over the app's, by table, so the agent
/// knows what's already there: keys only for the tables the request shows
/// whole (keywords, types, glossary), `key = word` for the others. Empty
/// when the set has none.
pub fn own_section(context: &AgentContext) -> String {
    let locale = &context.set.locale;
    if locale.is_english() {
        return String::new();
    }
    let path = edit::path(&context.root, &locale.code);
    let Some(text) = super::linked::read(&path) else { return String::new() };
    let Ok(changes) = edit::diff("", &text) else { return String::new() };
    if changes.is_empty() {
        return String::new();
    }
    let shown_whole = ["supertypes", "types", "keywords", "glossary"];
    let mut tables: BTreeMap<usize, (&str, Vec<String>)> = BTreeMap::new();
    for change in changes.iter().take(MAX_OWN) {
        let ix = edit::TABLES.iter().position(|t| *t == change.table).unwrap_or(edit::TABLES.len());
        let entry = match (shown_whole.contains(&change.table.as_str()), &change.after) {
            (false, Some(word)) => format!("{} = {word}", change.key),
            _ => change.key.clone(),
        };
        tables.entry(ix).or_insert((change.table.as_str(), Vec::new())).1.push(entry);
    }
    let rel = card::paths::rel(&context.root, &path);
    let mut out = format!("The set's own {rel} sets ({} entries; change them with update_dictionary):", changes.len());
    for (table, entries) in tables.values() {
        let _ = write!(out, " [{table}] {};", entries.join(", "));
    }
    if changes.len() > MAX_OWN {
        let _ = write!(out, " … {} more", changes.len() - MAX_OWN);
    }
    format!("{}\n", out.trim_end_matches(';'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context(dir: &Path) -> AgentContext {
        let set =
            card::SetMeta { language: "sv".into(), locale: card::lang::Locale::built_in("sv"), ..Default::default() };
        AgentContext { root: dir.to_path_buf(), set, ..Default::default() }
    }

    #[test]
    fn dictionary_actions_keep_previous_words_for_the_next_lint_pass() {
        let dir = tempfile::tempdir().unwrap();
        let context = context(dir.path());
        let path = edit::path(dir.path(), "sv");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "[subtypes]\nAdventure = 'Färd' # keep\n").unwrap();
        let action = serde_json::json!({"lang":"sv","set":{"subtypes":{"Adventure":"Äventyr"}}});
        let mut actions = Vec::new();
        add(&context, &action, &mut actions).unwrap();
        let AgentAction::PrintFiles(change) = &actions[0] else { panic!() };
        let text = change.writes[0].1.as_deref().unwrap();
        assert!(text.contains("# keep"));
        let dict = card::lang::Locale::from_texts("sv", Some(text)).unwrap().dict;
        assert_eq!(dict.previous["subtypes.Adventure"], ["Sägenfärd", "Färd"]);
    }

    #[test]
    fn writes_only_the_given_keys_and_merges_a_second_action() {
        let dir = tempfile::tempdir().unwrap();
        let context = context(dir.path());
        std::fs::create_dir_all(dir.path().join("locales")).unwrap();
        let path = dir.path().join("locales/sv.toml");
        std::fs::write(&path, "# Ours.\n[glossary]\n\"old term\" = \"gammalt\" # keep?\n").unwrap();
        let mut actions = Vec::new();
        let first = serde_json::json!({"type": "update_dictionary", "lang": "sv",
            "set": {"glossary": {"enters tapped": "kommer in tappat", "if the kicker cost was paid": "om kickerkostnaden betalades"}, "subtypes": {"Elk": "Älg"}},
            "remove": {"glossary": ["old term"]}});
        add(&context, &first, &mut actions).unwrap();
        let second =
            serde_json::json!({"type": "update_dictionary", "set": {"reminder": {"this": {"this elk": "denna älg"}}}});
        add(&context, &second, &mut actions).unwrap();
        let [AgentAction::PrintFiles(change)] = actions.as_slice() else { panic!("{actions:?}") };
        assert_eq!(change.title, "Update locales/sv.toml");
        assert_eq!(
            change.summary[0],
            "1 subtype, 1 reminder \"this\" phrase, 2 glossary terms, 1 glossary term removed"
        );
        assert!(change.summary.contains(&"glossary: enters tapped = kommer in tappat".to_string()));
        let text = change.writes[0].1.as_deref().unwrap();
        assert!(text.starts_with("# Ours.\n[glossary]\n"), "{text}");
        assert!(!text.contains("old term"), "{text}");
        assert!(text.contains("\"this elk\" = \"denna älg\""), "{text}");
        assert!(is_dictionary(dir.path(), &path));
    }

    #[test]
    fn an_unknown_table_is_an_error_the_agent_sees() {
        let dir = tempfile::tempdir().unwrap();
        let reply = super::super::actions::parse_reply(
            &context(dir.path()),
            "Done.\n```actions\n{\"actions\": [{\"type\": \"update_dictionary\", \"lang\": \"sv\", \"set\": {\"creatures\": {\"Elk\": \"Älg\"}}}]}\n```",
        );
        assert!(reply.actions.is_empty());
        assert!(reply.errors.iter().any(|err| err.contains("no table \"creatures\"")), "{:?}", reply.errors);
        assert!(!dir.path().join("locales").exists());
    }

    #[test]
    fn the_system_prompt_has_the_action() {
        let prompt = super::super::prompt::SYSTEM_PROMPT;
        assert!(prompt.contains("{\"type\": \"update_dictionary\", \"lang\": \"sv\""));
        assert!(prompt.contains("Glossary keys are English terms or phrases"));
    }

    #[test]
    fn the_request_lists_the_sets_own_entries() {
        let dir = tempfile::tempdir().unwrap();
        let context = context(dir.path());
        assert_eq!(own_section(&context), "");
        std::fs::create_dir_all(dir.path().join("locales")).unwrap();
        std::fs::write(
            dir.path().join("locales/sv.toml"),
            "[subtypes]\nElk = \"Älg\"\n[glossary]\n\"enters tapped\" = \"kommer in tappat\"\n",
        )
        .unwrap();
        assert_eq!(
            own_section(&context),
            "The set's own locales/sv.toml sets (2 entries; change them with update_dictionary): [subtypes] Elk = Älg; [glossary] enters tapped\n"
        );
    }
}
