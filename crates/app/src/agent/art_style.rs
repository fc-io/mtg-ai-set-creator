//! The agent and art styles (`docs/art-styles.md`): what the prompt says
//! about them ([`prompt_section`]: the set's default and every style's id
//! and one line, so the agent can set a card's `art_style`), the
//! `create_art_style` action ([`parse_action`]: a new file, its path
//! checked with [`card::art_styles::validate_style_path`] so an answer
//! writes only a new `art styles/<id>.toml`), and the quick action that
//! asks for a style from the lore ([`FROM_LORE_PROMPT`]).

use std::fmt::Write as _;

use anyhow::{anyhow, bail};
use card::art_styles::{self, ArtStyle};
use serde_json::Value;

use super::print::PrintChange;
use super::{AgentAction, AgentContext};

/// The most characters of a style's prompt an answer may write.
const MAX_PROMPT_CHARS: usize = 4_000;

/// "Write an art style from the lore" (Set menu, the Art Styles tab).
/// AI prompt: lore-actions
pub const FROM_LORE_PROMPT: &str = "Write a new art style for this set from its lore and cards, as one \
     create_art_style action: a style that makes the set's world look like itself. Give it a short name and a \
     one-line description, and a rich, specific prompt (medium, brushwork or technique, lighting, palette, \
     composition, mood and era cues drawn from the world), an avoid line, and palette, mood and composition notes. \
     Describe the look in your own words: name no living artist and no specific artwork. Don't change any card.";

/// The prompt's art styles: the set's default and one line per style.
pub fn prompt_section(context: &AgentContext) -> String {
    let root = &context.root;
    let mut out = String::new();
    let set_style = context.set.art_style.trim();
    let default = match art_styles::resolve(root, set_style, &[]) {
        art_styles::Resolved::Style(entry) => entry.id,
        art_styles::Resolved::Inline(text) => format!("text, not a style id: \"{text}\""),
    };
    let _ = writeln!(out, "\n# Art styles (art styles/<id>.toml; the set's default: {default})");
    let _ = writeln!(out, "{}", art_styles::summary(root));
    out
}

/// A `create_art_style` action, checked: a new file in `art styles/` with
/// a valid id that no set file or built-in has, a name and a prompt. It
/// goes through the review list as a file write.
pub fn parse_action(context: &AgentContext, action: &Value) -> anyhow::Result<Option<AgentAction>> {
    let text = |key: &str| action.get(key).and_then(Value::as_str).unwrap_or_default().trim().to_string();
    let name = text("name");
    if name.is_empty() {
        bail!("create_art_style without a name");
    }
    let id = match (text("id"), text("path")) {
        (id, _) if !id.is_empty() => id,
        (_, path) if !path.is_empty() => {
            let rel = path.trim_start_matches(&format!("{}/", card::folders::ART_STYLES_DIR)).to_string();
            rel.trim_end_matches(".toml").to_string()
        }
        _ => art_styles::slug(&name),
    };
    let rel = format!("{}/{id}.toml", card::folders::ART_STYLES_DIR);
    let id = art_styles::validate_style_path(&rel)?;
    let path = context.root.join(&rel);
    if path.exists() || art_styles::is_builtin(&id) {
        bail!("create_art_style {id}: a style with that id exists; pick another id");
    }
    let style = ArtStyle {
        name: name.clone(),
        description: text("description"),
        prompt: text("prompt"),
        avoid: text("avoid"),
        palette: text("palette"),
        mood: text("mood"),
        composition: text("composition"),
        ..Default::default()
    };
    if style.prompt.is_empty() {
        bail!("create_art_style {id} without a prompt");
    }
    if style.prompt.chars().count() > MAX_PROMPT_CHARS {
        bail!("create_art_style {id}: the prompt is longer than {MAX_PROMPT_CHARS} characters");
    }
    let toml = style.to_toml();
    ArtStyle::from_toml(&toml).map_err(|err| anyhow!("create_art_style {id}: {err}"))?;
    let mut summary = vec![rel];
    if !style.description.is_empty() {
        summary.insert(0, style.description.clone());
    }
    Ok(Some(AgentAction::PrintFiles(PrintChange {
        title: format!("New art style: {name}"),
        summary,
        writes: vec![(path, Some(toml))],
    })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn context() -> (tempfile::TempDir, AgentContext) {
        let dir = tempfile::tempdir().unwrap();
        art_styles::copy_default(dir.path()).unwrap();
        let context = AgentContext { root: dir.path().to_path_buf(), ..Default::default() };
        (dir, context)
    }

    #[test]
    fn writes_a_new_style_file_inside_the_folder() {
        let (dir, context) = context();
        let action = json!({"type": "create_art_style", "id": "glass-coast", "name": "Glass Coast",
            "description": "Sea glass and fog.", "prompt": "Frosted sea glass light.", "avoid": "Rust."});
        let Some(AgentAction::PrintFiles(change)) = parse_action(&context, &action).unwrap() else { panic!() };
        assert_eq!(change.title, "New art style: Glass Coast");
        let (path, text) = &change.writes[0];
        assert_eq!(*path, dir.path().join("art styles/glass-coast.toml"));
        let style = ArtStyle::from_toml(text.as_deref().unwrap()).unwrap();
        assert_eq!((style.prompt.as_str(), style.avoid.as_str()), ("Frosted sea glass light.", "Rust."));
        // Without an id, the name's slug.
        let action = json!({"name": "Ash Moor", "prompt": "Ash."});
        let Some(AgentAction::PrintFiles(change)) = parse_action(&context, &action).unwrap() else { panic!() };
        assert!(change.writes[0].0.ends_with("art styles/ash-moor.toml"));
    }

    #[test]
    fn refuses_paths_outside_and_existing_styles() {
        let (_dir, context) = context();
        for action in [
            json!({"name": "X", "prompt": "p", "path": "../set.toml"}),
            json!({"name": "X", "prompt": "p", "path": "card/bolt.toml"}),
            json!({"name": "X", "prompt": "p", "id": "../../evil"}),
            json!({"name": "X", "prompt": "p", "id": "Sub/Dir"}),
            json!({"name": "X", "prompt": "p", "id": "mirrodin"}),
            json!({"name": "X", "id": "fine"}),
            json!({"prompt": "p", "id": "fine"}),
        ] {
            assert!(parse_action(&context, &action).is_err(), "{action}");
        }
    }

    #[test]
    fn the_prompt_lists_the_styles_and_the_default() {
        let (_dir, mut context) = context();
        context.set.art_style = "mirrodin".into();
        let section = prompt_section(&context);
        assert!(section.contains("the set's default: mirrodin"), "{section}");
        assert!(section.contains("- ukiyo-e: Ink and wash / ukiyo-e woodblock — "), "{section}");
    }
}
