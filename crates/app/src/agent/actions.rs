//! Reads an LLM's answer: plain text, then an optional ```actions block of
//! JSON (the protocol in [`super::prompt::SYSTEM_PROMPT`]). Each action is
//! checked before it becomes an [`AgentAction`]: file names must be plain
//! names in `cards/`, and every card's TOML must parse with the card crate.
//! What doesn't pass becomes an error in the reply, not a write.

use std::path::{Path, PathBuf};

use anyhow::{Context as _, anyhow, bail};
use card::{Card, art, project};
use serde_json::Value;

use super::{AgentAction, AgentContext, AgentReply};

const FENCE: &str = "```actions";

/// The part of a (partial) answer to show while it streams: the text up to
/// the actions block.
pub fn visible_text(answer: &str) -> &str {
    let end = answer.find(FENCE).unwrap_or(answer.len());
    let text = &answer[..end];
    // Don't flash the start of a fence that is still arriving.
    let text = text.trim_end_matches('`');
    text.trim()
}

/// The reply in `answer`, with its actions checked against the project.
/// New cards without art get placeholder art written under `context.root`.
pub fn parse_reply(context: &AgentContext, answer: &str) -> AgentReply {
    let mut reply = AgentReply::text(visible_text(answer));
    let Some(json) = actions_json(answer) else {
        return reply;
    };
    let actions = match serde_json::from_str::<Value>(json) {
        Ok(value) => value
            .get("actions")
            .and_then(Value::as_array)
            .cloned()
            .or_else(|| value.as_array().cloned())
            .unwrap_or_default(),
        Err(err) => {
            reply.errors.push(format!("The agent's actions aren't valid JSON: {err}"));
            return reply;
        }
    };
    for action in &actions {
        match parse_action(context, action) {
            Ok(Some(action)) => reply.actions.push(action),
            Ok(None) => {}
            Err(err) => reply.errors.push(format!("{err:#}")),
        }
    }
    reply
}

/// The JSON inside the last ```actions block, if there is one. A block
/// cut off at the end (no closing fence) still counts.
fn actions_json(answer: &str) -> Option<&str> {
    let start = answer.rfind(FENCE)? + FENCE.len();
    let rest = &answer[start..];
    let end = rest.find("```").unwrap_or(rest.len());
    Some(rest[..end].trim())
}

fn parse_action(context: &AgentContext, action: &Value) -> anyhow::Result<Option<AgentAction>> {
    let kind = action.get("type").and_then(Value::as_str).unwrap_or_default();
    let filename = action.get("filename").and_then(Value::as_str).unwrap_or_default();
    let toml = action.get("toml").and_then(Value::as_str);
    match kind {
        "create_card" => {
            let toml = toml.ok_or_else(|| anyhow!("create_card without toml"))?;
            let mut card = Card::from_toml(toml)
                .with_context(|| format!("The new card {filename} isn't valid TOML"))?;
            if card.name.trim().is_empty() {
                bail!("The new card {filename} has no name");
            }
            add_placeholder_art(&context.root, &mut card);
            Ok(Some(AgentAction::CreateCard(card)))
        }
        "update_card" => {
            let path = card_path(context, filename)?;
            let toml = toml.ok_or_else(|| anyhow!("update_card {filename} without toml"))?;
            let mut card = Card::from_toml(toml)
                .with_context(|| format!("The new text for {filename} isn't valid TOML"))?;
            let mut text = format!("{}\n", toml.trim_end());
            // Models sometimes drop the art path when rewriting a card; the
            // picture shouldn't go with it.
            let old_art = current_text(context, &path)
                .ok()
                .and_then(|old| Card::from_toml(&old).ok())
                .and_then(|old| old.art);
            if card.art.is_none() && old_art.is_some() {
                card.art = old_art;
                text = card.to_toml();
            }
            Ok(changed(context, path, text))
        }
        "set_fields" => {
            let path = card_path(context, filename)?;
            let fields = action
                .get("fields")
                .and_then(Value::as_object)
                .ok_or_else(|| anyhow!("set_fields {filename} without fields"))?;
            let current = current_text(context, &path)?;
            let mut table: toml::Table = current
                .parse()
                .with_context(|| format!("{filename} doesn't parse now, so it can't be edited"))?;
            for (key, value) in fields {
                let value = match value {
                    Value::String(text) => text.clone(),
                    Value::Null => String::new(),
                    other => other.to_string(),
                };
                if value.is_empty() {
                    table.remove(key);
                } else {
                    table.insert(key.clone(), toml::Value::String(value));
                }
            }
            let text = toml::to_string(&table)?;
            let card = Card::from_toml(&text)
                .with_context(|| format!("The edited {filename} isn't a valid card"))?;
            Ok(changed(context, path, card.to_toml()))
        }
        "open" => Ok(Some(AgentAction::Open(card_path(context, filename)?))),
        "" => bail!("An action without a type"),
        other => bail!("Unknown action “{other}”"),
    }
}

/// An update to `path`, unless `text` is what it holds already.
fn changed(context: &AgentContext, path: PathBuf, text: String) -> Option<AgentAction> {
    let same = current_text(context, &path).is_ok_and(|current| current.trim() == text.trim());
    (!same).then_some(AgentAction::UpdateCard { path, text })
}

/// The existing card file named `filename` in `cards/`. Only plain names
/// (or `cards/<name>`) are allowed, so an answer can't write elsewhere.
fn card_path(context: &AgentContext, filename: &str) -> anyhow::Result<PathBuf> {
    let name = filename.trim().trim_start_matches("cards/");
    if name.is_empty() || name.contains(['/', '\\']) || name.starts_with('.') {
        bail!("“{filename}” isn't a card file name");
    }
    let name = if name.ends_with(".toml") {
        name.to_string()
    } else {
        format!("{name}.toml")
    };
    let path = context.root.join(project::CARDS_DIR).join(name);
    if !path.exists() {
        bail!("There is no card file {filename}");
    }
    Ok(path)
}

/// A card file's text: the open tab's if it is open (it may be newer than
/// the file), else the file's.
fn current_text(context: &AgentContext, path: &Path) -> anyhow::Result<String> {
    if let Some((active, text)) = &context.active
        && active == path
    {
        return Ok(text.clone());
    }
    Ok(std::fs::read_to_string(path)?)
}

/// Points a new card without art at `art/<name>.png`, drawing a
/// placeholder there if there is no file yet.
fn add_placeholder_art(root: &Path, card: &mut Card) {
    if card.art.is_some() {
        return;
    }
    let art_path = format!("{}/{}.png", project::ART_DIR, project::slug(&card.name));
    let target = root.join(&art_path);
    if !target.exists() {
        if art::write_placeholder(&target, &card.name, card.frame()).is_err() {
            return;
        }
    }
    card.art = Some(art_path);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project() -> (tempfile::TempDir, AgentContext) {
        let dir = tempfile::tempdir().unwrap();
        let cards = dir.path().join("cards");
        std::fs::create_dir_all(&cards).unwrap();
        std::fs::write(
            cards.join("ember_hound.toml"),
            "name = \"Ember Hound\"\nmana_cost = \"{1}{R}\"\nart = \"art/hound.png\"\n# a note\nwatermark = \"x\"\n",
        )
        .unwrap();
        let context = AgentContext {
            root: dir.path().to_path_buf(),
            ..Default::default()
        };
        (dir, context)
    }

    #[test]
    fn visible_text_hides_the_actions_block() {
        assert_eq!(visible_text("Done.\n```actions\n{\"actions\": ["), "Done.");
        assert_eq!(visible_text("Done.\n``"), "Done.");
        assert_eq!(visible_text("Just text"), "Just text");
    }

    #[test]
    fn parses_create_update_and_set_fields() {
        let (dir, context) = project();
        let answer = r#"Here you go.
```actions
{"actions": [
  {"type": "create_card", "filename": "sky_kite.toml", "toml": "name = \"Sky Kite\"\nmana_cost = \"{U}\"\ntype_line = \"Artifact Creature — Construct\"\npower = \"1\"\ntoughness = \"1\""},
  {"type": "set_fields", "filename": "ember_hound.toml", "fields": {"art_prompt": "A hound of embers", "mana_cost": ""}},
  {"type": "update_card", "filename": "cards/ember_hound.toml", "toml": "name = \"Ember Hound\"\npower = \"3\""}
]}
```"#;
        let reply = parse_reply(&context, answer);
        assert_eq!(reply.text, "Here you go.");
        assert!(reply.errors.is_empty(), "{:?}", reply.errors);
        assert_eq!(reply.actions.len(), 3);
        let AgentAction::CreateCard(card) = &reply.actions[0] else { panic!() };
        assert_eq!(card.name, "Sky Kite");
        assert_eq!(card.art.as_deref(), Some("art/sky_kite.png"));
        assert!(dir.path().join("art/sky_kite.png").exists());
        let AgentAction::UpdateCard { path, text } = &reply.actions[1] else { panic!() };
        assert!(path.ends_with("cards/ember_hound.toml"));
        assert!(text.contains("art_prompt = \"A hound of embers\""));
        assert!(!text.contains("mana_cost"));
        assert!(text.contains("watermark"), "unknown fields are kept: {text}");
        let AgentAction::UpdateCard { text, .. } = &reply.actions[2] else { panic!() };
        assert!(text.contains("power = \"3\""));
        assert!(text.contains("art = \"art/hound.png\""), "the art path is kept: {text}");
    }

    #[test]
    fn rejects_bad_toml_and_paths() {
        let (_dir, context) = project();
        let answer = r#"Oops.
```actions
{"actions": [
  {"type": "create_card", "filename": "x.toml", "toml": "name = "},
  {"type": "update_card", "filename": "../set.toml", "toml": "name = \"X\""},
  {"type": "update_card", "filename": "missing.toml", "toml": "name = \"X\""},
  {"type": "open", "filename": "ember_hound"}
]}
```"#;
        let reply = parse_reply(&context, answer);
        assert_eq!(reply.errors.len(), 3, "{:?}", reply.errors);
        assert_eq!(reply.actions.len(), 1);
        assert!(matches!(reply.actions[0], AgentAction::Open(_)));
    }

    #[test]
    fn invalid_json_is_an_error() {
        let (_dir, context) = project();
        let reply = parse_reply(&context, "Hi\n```actions\n{nope\n```");
        assert_eq!(reply.text, "Hi");
        assert_eq!(reply.errors.len(), 1);
    }
}
