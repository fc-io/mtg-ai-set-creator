//! The agent and art styles (`docs/art-styles.md`): what the prompt says
//! about them ([`prompt_section`]: the set's default and every style's id
//! and one line, so the agent can set a card's `art_style`, and the whole
//! file of the open style, the default, the set's own and edited styles
//! and those the message names, so it can edit them), the
//! `create_art_style` action ([`parse_action`]: a new file, its path
//! checked with [`card::art_styles::validate_style_path`] so an answer
//! writes only a new `art styles/<id>.toml`), `update_art_style`
//! ([`parse_update`]: fields of an existing style, a built-in copied into
//! the set first, `new_id` renaming it with the cards and `set.toml`
//! following), and the quick action that asks for a style from the lore
//! ([`FROM_LORE_PROMPT`]).

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail};
use card::art_styles::{self, ArtStyle, Origin};
use serde_json::Value;

use super::print::PrintChange;
use super::{AgentAction, AgentContext};

/// The most characters of a style's prompt an answer may write.
const MAX_PROMPT_CHARS: usize = 4_000;

/// "Write an art style from the lore" (Set menu, the Create New Art Style page).
/// AI prompt: lore-actions
pub const FROM_LORE_PROMPT: &str = "Write a new art style for this set from its lore and cards, as one \
     create_art_style action: a style that makes the set's world look like itself. Give it a short name and a \
     one-line description, and a rich, specific prompt (medium, brushwork or technique, lighting, palette, \
     composition, mood and era cues drawn from the world), an avoid line, and palette, mood and composition notes. \
     Describe the look in your own words: name no living artist and no specific artwork. Describe the look only \
     (medium, line, palette, light, mood, composition, texture), never what is in the picture: no example people, \
     creatures, animals or scenes, which the image model would draw into every card. Who and what is in a picture \
     belongs in each card's own art prompt, extra characters included when the card needs them. Don't change any card.";

/// The most styles the prompt gives in full, besides the open one.
const MAX_FULL: usize = 12;

/// The prompt's art styles: the set's default and one line per style, then
/// the whole file of the styles the agent may be asked to edit: the open
/// style's tab (as the editor has it), the set's default, the set's own
/// and edited styles, and those `message` names by id.
pub fn prompt_section(context: &AgentContext, message: &str) -> String {
    let root = &context.root;
    let mut out = String::new();
    let set_style = context.set.art_style.trim();
    // Never a style file behind a link out of the set nobody allowed.
    let styles = super::linked::art_styles(root);
    let default = match art_styles::resolve_in(&styles, set_style, &[]) {
        art_styles::Resolved::Style(entry) => Some(entry.id),
        art_styles::Resolved::Inline(_) => None,
    };
    let shown_default = match &default {
        Some(id) => id.clone(),
        None => format!("text, not a style id: \"{set_style}\""),
    };
    let _ = writeln!(out, "\n# Art styles (art styles/<id>.toml; the set's default: {shown_default})");
    let _ = writeln!(out, "{}", art_styles::summary_of(&styles));
    let open = context.open_style.as_ref().map(|(path, text)| (art_styles::id_of(path), text));
    let message = message.to_lowercase();
    let named = |id: &str| {
        message.match_indices(id).any(|(at, _)| {
            let word = |ch: Option<char>| ch.is_some_and(|ch| ch.is_ascii_alphanumeric() || ch == '-');
            !word(message[..at].chars().last()) && !word(message[at + id.len()..].chars().next())
        })
    };
    let full: Vec<_> = super::linked::art_styles(root)
        .into_iter()
        .filter(|entry| open.as_ref().is_none_or(|(id, _)| *id != entry.id))
        .filter(|entry| {
            default.as_deref() == Some(entry.id.as_str()) || entry.origin != Origin::BuiltIn || named(&entry.id)
        })
        .take(MAX_FULL)
        .collect();
    if open.is_some() || !full.is_empty() {
        let _ = writeln!(out, "\n## The styles' files (edit one with update_art_style)");
    }
    if let Some((id, text)) = &open {
        let _ = writeln!(out, "\n### {id}: the open style (\"this style\" means it)\n```toml\n{}\n```", text.trim());
    }
    for entry in full {
        let (rel, text) = match &entry.path {
            Some(path) => (card::paths::rel(root, path), super::linked::read(path).unwrap_or_default()),
            None => (
                "built-in, no file in the set yet".into(),
                art_styles::builtin_text(&entry.id).unwrap_or_default().to_string(),
            ),
        };
        let _ = writeln!(out, "\n### {} ({rel})\n```toml\n{}\n```", entry.id, text.trim());
    }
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
        bail!(
            "create_art_style {id}: a style with that id exists; change it with update_art_style, or pick another id"
        );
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

/// An `update_art_style` action, checked: style `id`'s fields given
/// changed (`""` removes one), the rest of its file kept, comments and
/// unknown fields too; a built-in with no file in the set is copied in
/// first. `new_id` renames the file in its folder, and the cards and
/// `set.toml` that use the style follow ([`card::moves::fixups`]); the old
/// file goes to the archive. One file write in the review list.
pub fn parse_update(context: &AgentContext, action: &Value) -> anyhow::Result<Option<AgentAction>> {
    let root = &context.root;
    let text = |key: &str| action.get(key).and_then(Value::as_str).map(|value| value.trim().to_string());
    let id = text("id").or_else(|| text("path").map(|path| path_id(&path))).unwrap_or_default();
    if id.is_empty() {
        bail!("update_art_style without an id");
    }
    let (path, old, copied) =
        art_styles::editable(root, &id).ok_or_else(|| anyhow!("update_art_style: the set has no art style {id}"))?;
    let fields: Vec<(&str, String)> = art_styles::FIELDS.iter().filter_map(|key| Some((*key, text(key)?))).collect();
    if let Some((key, _)) = fields.iter().find(|(_, value)| value.chars().count() > MAX_PROMPT_CHARS) {
        bail!("update_art_style {id}: {key} is longer than {MAX_PROMPT_CHARS} characters");
    }
    let pairs: Vec<(&str, &str)> = fields.iter().map(|(key, value)| (*key, value.as_str())).collect();
    let new_text = art_styles::with_fields(&old, &pairs).map_err(|err| anyhow!("update_art_style {id}: {err}"))?;
    let style = ArtStyle::from_toml(&new_text).map_err(|err| anyhow!("update_art_style {id}: {err}"))?;
    if style.prompt.trim().is_empty() {
        bail!("update_art_style {id}: a style needs a prompt");
    }
    let to = match text("new_id").map(|new| path_id(&new)).filter(|new| !new.is_empty()) {
        Some(new) => rename_target(root, &path, &new)?,
        None => path.clone(),
    };
    let name = if style.name.trim().is_empty() { id.clone() } else { style.name.trim().to_string() };
    let mut summary = Vec::new();
    if copied {
        let builtin = art_styles::builtins().into_iter().find(|entry| entry.id == id);
        let label = builtin.as_ref().map_or(id.as_str(), |entry| entry.label());
        summary.push(format!("Copies the built-in {label} into the set, then edits it"));
    }
    let (changed, removed): (Vec<_>, Vec<_>) = fields.iter().partition(|(_, value)| !value.is_empty());
    let keys = |list: &[&(&str, String)]| list.iter().map(|(key, _)| *key).collect::<Vec<_>>().join(", ");
    if !changed.is_empty() {
        summary.push(format!("Changes {}", keys(&changed)));
    }
    if !removed.is_empty() {
        summary.push(format!("Removes {}", keys(&removed)));
    }
    let mut writes = vec![(to.clone(), Some(new_text))];
    if to != path {
        let new_id = art_styles::id_of(&to);
        let before = card::card_ids::ids(root);
        let moves = [(path.clone(), to.clone())];
        let fixups = card::moves::fixups(root, &moves, &before, &|file| std::fs::read_to_string(file).ok());
        let n = fixups.texts.len();
        summary.push(match n {
            0 => format!("Renames {id} to {new_id}"),
            n => format!("Renames {id} to {new_id}; {n} file{} using it follow", if n == 1 { "" } else { "s" }),
        });
        if !copied {
            writes.push((path.clone(), None));
        }
        writes.extend(fixups.texts.into_iter().map(|(file, text)| (file, Some(text))));
    }
    summary.push(card::paths::rel(root, &to));
    Ok(Some(AgentAction::PrintFiles(PrintChange { title: format!("Change art style: {name}"), summary, writes })))
}

/// A style id from an answer's `id`, `new_id` or `path` (`art styles/x.toml`).
fn path_id(text: &str) -> String {
    let text = text.trim().replace('\\', "/");
    let text = text.strip_prefix(&format!("{}/", card::folders::ART_STYLES_DIR)).unwrap_or(&text);
    text.strip_suffix(".toml").unwrap_or(text).to_string()
}

/// Where `new_id` renames the style file at `path`: a free `<new_id>.toml`
/// in the same folder, not a built-in's id in `art styles/` itself.
fn rename_target(root: &Path, path: &Path, new_id: &str) -> anyhow::Result<PathBuf> {
    let name = new_id.rsplit('/').next().unwrap_or(new_id);
    if !art_styles::is_valid_id(name) {
        bail!("update_art_style: {new_id} isn't a style id (lowercase letters, digits and dashes)");
    }
    let to = path.with_file_name(format!("{name}.toml"));
    let top = path.parent() == Some(card::folders::art_styles_dir(root).as_path());
    if to != path && (to.exists() || (top && art_styles::is_builtin(name))) {
        bail!("update_art_style: a style {name} exists; pick another new_id");
    }
    Ok(to)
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
        let section = prompt_section(&context, "");
        assert!(section.contains("the set's default: mirrodin"), "{section}");
        assert!(section.contains("- ukiyo-e: Ink and wash / ukiyo-e woodblock — "), "{section}");
        // The default in full; a built-in the message doesn't name, not.
        assert!(section.contains("### mirrodin (art styles/mirrodin.toml)\n```toml\nname = "), "{section}");
        assert!(!section.contains("### ukiyo-e"), "{section}");
        let section = prompt_section(&context, "Make ukiyo-e moodier");
        assert!(section.contains("### ukiyo-e (art styles/ukiyo-e.toml)"), "{section}");
        // The set's own styles, and the open one as the editor has it.
        std::fs::write(context.root.join("art styles/0-green.toml"), "name = \"Green\"\nprompt = \"Moss.\"\n").unwrap();
        context.open_style =
            Some((context.root.join("art styles/noir.toml"), "name = \"Noir\"\nprompt = \"Unsaved.\"".into()));
        let section = prompt_section(&context, "");
        assert!(section.contains("### 0-green (art styles/0-green.toml)\n```toml\nname = \"Green\""), "{section}");
        assert!(section.contains(
            "### noir: the open style (\"this style\" means it)\n```toml\nname = \"Noir\"\nprompt = \"Unsaved.\""
        ));
    }

    fn update(context: &AgentContext, action: Value) -> PrintChange {
        let Some(AgentAction::PrintFiles(change)) = parse_update(context, &action).unwrap() else { panic!() };
        change
    }

    #[test]
    fn an_update_keeps_comments_and_unknown_fields_and_removes_with_empty() {
        let (dir, context) = context();
        let path = dir.path().join("art styles/0-green.toml");
        std::fs::write(&path, "# Forest\nname = \"Green\"\nprompt = \"Moss.\" # main\nmood = \"Calm.\"\nseed = 7\n")
            .unwrap();
        let change = update(
            &context,
            json!({"type": "update_art_style", "id": "0-green", "prompt": "Twilight moss.", "mood": "", "palette": "Teal."}),
        );
        assert_eq!(change.title, "Change art style: Green");
        assert_eq!(change.summary, ["Changes prompt, palette", "Removes mood", "art styles/0-green.toml"]);
        assert_eq!(change.writes.len(), 1);
        let (written, text) = &change.writes[0];
        assert_eq!(*written, path);
        assert_eq!(
            text.as_deref().unwrap(),
            "# Forest\nname = \"Green\"\nprompt = \"Twilight moss.\" # main\nseed = 7\npalette = \"Teal.\"\n"
        );
    }

    #[test]
    fn an_update_of_a_builtin_with_no_file_copies_it_in_first() {
        let dir = tempfile::tempdir().unwrap();
        let context = AgentContext { root: dir.path().to_path_buf(), ..Default::default() };
        let change =
            update(&context, json!({"type": "update_art_style", "id": "classic-painterly", "mood": "Wistful."}));
        assert_eq!(change.summary[0], "Copies the built-in Classic MTG painterly into the set, then edits it");
        let (path, text) = &change.writes[0];
        assert_eq!(*path, dir.path().join("art styles/classic-painterly.toml"));
        let text = text.as_deref().unwrap();
        let builtin = art_styles::builtin_text("classic-painterly").unwrap();
        assert_eq!(ArtStyle::from_toml(text).unwrap().mood, "Wistful.");
        assert_eq!(text.lines().next(), builtin.lines().next());
    }

    #[test]
    fn new_id_renames_the_style_and_repoints_its_cards_and_the_set() {
        let (dir, context) = context();
        let root = dir.path();
        std::fs::write(root.join("art styles/0-green.toml"), "name = \"Green\"\nprompt = \"Moss.\"\n").unwrap();
        std::fs::create_dir_all(root.join("card")).unwrap();
        std::fs::write(root.join("card/elf.toml"), "name = \"Elf\"\nart_style = \"0-green\" # mine\n").unwrap();
        std::fs::write(root.join("card/bear.toml"), "name = \"Bear\"\n").unwrap();
        std::fs::write(root.join("set.toml"), "name = \"Set\"\nart_style = \"0-green\"\n").unwrap();
        let change = update(
            &context,
            json!({"type": "update_art_style", "id": "0-green", "new_id": "nordic-twilight", "name": "Nordic Twilight"}),
        );
        assert!(change.summary.contains(&"Renames 0-green to nordic-twilight; 2 files using it follow".to_string()));
        let writes: Vec<(String, Option<String>)> =
            change.writes.into_iter().map(|(path, text)| (card::paths::rel(root, &path), text)).collect();
        assert_eq!(writes[0].0, "art styles/nordic-twilight.toml");
        assert!(writes[0].1.as_deref().unwrap().contains("name = \"Nordic Twilight\""));
        assert_eq!(writes[1], ("art styles/0-green.toml".into(), None));
        assert!(writes.contains(&(
            "card/elf.toml".into(),
            Some("name = \"Elf\"\nart_style = \"nordic-twilight\" # mine\n".into())
        )));
        assert!(
            writes.contains(&("set.toml".into(), Some("name = \"Set\"\nart_style = \"nordic-twilight\"\n".into())))
        );
        assert_eq!(writes.len(), 4);
        // A taken id, a built-in's, or a bad one: refused.
        for new_id in ["noir", "Bad Id"] {
            let action = json!({"type": "update_art_style", "id": "0-green", "new_id": new_id});
            assert!(parse_update(&context, &action).is_err(), "{new_id}");
        }
    }

    #[test]
    fn an_update_of_a_missing_style_or_without_a_prompt_is_an_error() {
        let (_dir, context) = context();
        for action in [
            json!({"type": "update_art_style", "id": "nothing", "mood": "x"}),
            json!({"type": "update_art_style", "mood": "x"}),
            json!({"type": "update_art_style", "id": "noir", "prompt": ""}),
        ] {
            assert!(parse_update(&context, &action).is_err(), "{action}");
        }
    }
}
