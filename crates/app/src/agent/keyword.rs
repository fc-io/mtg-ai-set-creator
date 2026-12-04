//! The agent and the set's keywords (`docs/keywords.md`): what the prompt
//! says about them ([`prompt_section`]: each keyword file with how it's
//! written, its reminder text and rules note), and the `create_keyword`
//! and `update_keyword` actions ([`parse_action`]): a keyword file in
//! `keywords/` (its path checked with
//! [`card::keywords::files::validate_path`]), through the review list as a
//! file write; an update's `new_name` rewrites the set's cards that use
//! the keyword too ([`card::keywords::rename`]).

use std::fmt::Write as _;

use anyhow::{anyhow, bail};
use card::keywords::Keyword;
use card::keywords::files as keyword_files;
use serde_json::Value;

use super::print::PrintChange;
use super::{AgentAction, AgentContext};

/// The most characters of a reminder or rules note an answer may write.
const MAX_TEXT_CHARS: usize = 2_000;

/// The prompt's keywords: one line per keyword file.
pub fn prompt_section(context: &AgentContext) -> String {
    let summary = keyword_files::summary(&context.root);
    let mut out = String::new();
    let _ = writeln!(out, "\n# The set's keywords (keywords/<id>.toml)");
    let _ = writeln!(out, "{}", if summary.is_empty() { "None yet." } else { summary.as_str() });
    out
}

/// A `create_keyword` (a new file) or `update_keyword` (an existing one,
/// by `path` or `name`, `new_name` renaming it; fields left out are kept,
/// "" removes one) action, checked.
pub fn parse_action(context: &AgentContext, kind: &str, action: &Value) -> anyhow::Result<Option<AgentAction>> {
    let field = |key: &str| action.get(key).map(|value| value.as_str().unwrap_or_default().trim().to_string());
    let path_given = field("path").filter(|path| !path.is_empty());
    let name = field("name").unwrap_or_default();
    let (path, old_text, base) = match kind {
        "create_keyword" => {
            if name.is_empty() {
                bail!("create_keyword without a name");
            }
            if keyword_files::find_by_name(&context.root, &name).is_some() {
                bail!("create_keyword {name}: the set has a keyword of that name; use update_keyword");
            }
            let rel = path_given
                .unwrap_or_else(|| format!("{}/{}.toml", card::folders::KEYWORDS_DIR, keyword_files::slug(&name)));
            keyword_files::validate_path(&rel)?;
            let path = context.root.join(&rel);
            if path.exists() {
                bail!("create_keyword {rel}: the file exists; pick another path or use update_keyword");
            }
            (path, None, Keyword { auto_reminder: true, ..Default::default() })
        }
        _ => {
            let entry = match &path_given {
                Some(rel) => {
                    keyword_files::validate_path(rel)?;
                    let path = context.root.join(rel);
                    let text = std::fs::read_to_string(&path).map_err(|_| anyhow!("update_keyword: no file {rel}"))?;
                    keyword_files::entry_from_text(&path, &text)
                        .map_err(|err| anyhow!("update_keyword {rel}: {err}"))?
                }
                None => keyword_files::find_by_name(&context.root, &name)
                    .ok_or_else(|| anyhow!("update_keyword: the set has no keyword named {name}"))?,
            };
            let text = std::fs::read_to_string(&entry.path).unwrap_or_default();
            (entry.path.clone(), Some(text), entry.keyword)
        }
    };
    let (base_name, base_pattern) = (base.name.clone(), base.pattern.clone());
    let mut keyword = base;
    for (key, slot) in [
        ("name", &mut keyword.name),
        ("pattern", &mut keyword.pattern),
        ("reminder", &mut keyword.reminder),
        ("rules", &mut keyword.rules),
        ("example", &mut keyword.example),
    ] {
        // An update finds the keyword by name; new_name renames it.
        let given = match (key, kind) {
            ("name", "update_keyword") => field("new_name"),
            _ => field(key),
        };
        if let Some(value) = given {
            if key == "name" && value.is_empty() {
                continue;
            }
            if value.chars().count() > MAX_TEXT_CHARS {
                bail!("{kind}: {key} is longer than {MAX_TEXT_CHARS} characters");
            }
            *slot = value;
        }
    }
    // A new name: the pattern's words follow, and the cards with them.
    let mut writes = Vec::new();
    if old_text.is_some() && keyword.name.trim() != base_name.trim() {
        let old = Keyword { name: base_name.clone(), pattern: base_pattern.clone(), ..keyword.clone() };
        if field("pattern").is_none() {
            keyword.pattern = card::keywords::rename::renamed(&old, &keyword.name).pattern;
        }
        for card in card::card_ids::ids(&context.root) {
            let Ok(text) = std::fs::read_to_string(&card.path) else { continue };
            if let Some(renamed) = card::keywords::rename::rename_in_card(&text, &old, &keyword) {
                writes.push((card.path, Some(renamed)));
            }
        }
    }
    if let Some(on) = action.get("auto_reminder").and_then(Value::as_bool) {
        keyword.auto_reminder = on;
    }
    // Translations: {"lang": {"sv": {"name": "Sköld", "reminder": "…"}}},
    // the fields given changed ("" removes one), the rest kept.
    if let Some(langs) = action.get("lang").and_then(Value::as_object) {
        for (code, fields) in langs {
            let code = card::lang::code(code);
            let own = keyword.lang.entry(code.clone()).or_default();
            for (key, slot) in [("name", &mut own.name), ("pattern", &mut own.pattern), ("reminder", &mut own.reminder)]
            {
                if let Some(value) = fields.get(key).and_then(Value::as_str) {
                    if value.chars().count() > MAX_TEXT_CHARS {
                        bail!("{kind}: lang.{code}.{key} is longer than {MAX_TEXT_CHARS} characters");
                    }
                    *slot = value.trim().to_string();
                }
            }
        }
    }
    let text = match &old_text {
        Some(old) => keyword_files::with_fields(old, &keyword),
        None => keyword.to_toml(),
    };
    Keyword::from_toml(&text).map_err(|err| anyhow!("{kind} {}: {err}", keyword.name))?;
    let rel = path.strip_prefix(&context.root).unwrap_or(&path).to_string_lossy().replace('\\', "/");
    let mut summary = vec![rel];
    if !keyword.reminder.is_empty() {
        summary.insert(0, format!("{} ({})", keyword.written(), keyword.reminder));
    }
    let title = match old_text {
        Some(_) if !writes.is_empty() => format!(
            "Rename keyword {base_name} to {} on {} card{}",
            keyword.name,
            writes.len(),
            if writes.len() == 1 { "" } else { "s" }
        ),
        Some(_) => format!("Change keyword: {}", keyword.name),
        None => format!("New keyword: {}", keyword.name),
    };
    writes.insert(0, (path, Some(text)));
    Ok(Some(AgentAction::PrintFiles(PrintChange { title, summary, writes })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn context() -> (tempfile::TempDir, AgentContext) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("keywords/mechanics")).unwrap();
        std::fs::write(
            dir.path().join("keywords/mechanics/pack.toml"),
            "# Pack\nname = \"Pack\"\npattern = \"Pack {N}\"\nreminder = \"Old.\"\n",
        )
        .unwrap();
        let context = AgentContext { root: dir.path().to_path_buf(), ..Default::default() };
        (dir, context)
    }

    fn write(action: Value, context: &AgentContext) -> (std::path::PathBuf, String) {
        let kind = action["type"].as_str().unwrap().to_string();
        let Some(AgentAction::PrintFiles(change)) = parse_action(context, &kind, &action).unwrap() else { panic!() };
        let (path, text) = change.writes[0].clone();
        (path, text.unwrap())
    }

    #[test]
    fn creates_and_updates_keyword_files() {
        let (dir, context) = context();
        let (path, text) = write(
            json!({"type": "create_keyword", "name": "Swarm", "pattern": "Swarm {N}",
                "reminder": "Create {N:a} Insect{N:s}.", "rules": "Tokens.", "auto_reminder": false}),
            &context,
        );
        assert_eq!(path, dir.path().join("keywords/swarm.toml"));
        let swarm = Keyword::from_toml(&text).unwrap();
        assert_eq!((swarm.pattern.as_str(), swarm.auto_reminder), ("Swarm {N}", false));
        // By name, in its subfolder, comments and other fields kept.
        let (path, text) =
            write(json!({"type": "update_keyword", "name": "pack", "reminder": "Find {N:words}."}), &context);
        assert_eq!(path, dir.path().join("keywords/mechanics/pack.toml"));
        assert_eq!(text, "# Pack\nname = \"Pack\"\npattern = \"Pack {N}\"\nreminder = \"Find {N:words}.\"\n");
        let (_, text) =
            write(json!({"type": "update_keyword", "path": "keywords/mechanics/pack.toml", "pattern": ""}), &context);
        assert!(!text.contains("pattern"));
        let (_, text) = write(json!({"type": "update_keyword", "name": "Pack", "new_name": "Herd"}), &context);
        assert!(text.contains("name = \"Herd\""));
        assert!(text.contains("pattern = \"Herd {N}\""), "{text}");
        assert!(prompt_section(&context).contains("- Pack (keywords/mechanics/pack.toml): written \"Pack {N}\""));
    }

    #[test]
    fn renaming_a_keyword_rewrites_its_cards() {
        let (dir, context) = context();
        std::fs::create_dir_all(dir.path().join("card")).unwrap();
        std::fs::write(dir.path().join("card/wolf.toml"), "name = \"Wolf\"\nrules_text = \"Trample, Pack 2\"\n")
            .unwrap();
        std::fs::write(dir.path().join("card/bear.toml"), "name = \"Bear\"\nrules_text = \"Trample\"\n").unwrap();
        let action = json!({"type": "update_keyword", "name": "Pack", "new_name": "Herd"});
        let Some(AgentAction::PrintFiles(change)) = parse_action(&context, "update_keyword", &action).unwrap() else {
            panic!()
        };
        assert_eq!(change.title, "Rename keyword Pack to Herd on 1 card");
        assert_eq!(change.writes.len(), 2);
        assert_eq!(change.writes[1].0, dir.path().join("card/wolf.toml"));
        assert_eq!(change.writes[1].1.as_deref(), Some("name = \"Wolf\"\nrules_text = \"Trample, Herd 2\"\n"));
    }

    #[test]
    fn refuses_bad_paths_and_duplicates() {
        let (_dir, context) = context();
        for action in [
            json!({"type": "create_keyword", "name": "Pack"}),
            json!({"type": "create_keyword", "pattern": "X"}),
            json!({"type": "create_keyword", "name": "X", "path": "../set.toml"}),
            json!({"type": "create_keyword", "name": "X", "path": "card/x.toml"}),
            json!({"type": "update_keyword", "name": "Nope"}),
            json!({"type": "update_keyword", "path": "keywords/nope.toml"}),
        ] {
            let kind = action["type"].as_str().unwrap().to_string();
            assert!(parse_action(&context, &kind, &action).is_err(), "{action}");
        }
    }
}
