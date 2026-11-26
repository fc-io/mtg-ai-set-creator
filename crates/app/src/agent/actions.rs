//! Reads an LLM's answer: plain text, then an optional ```actions block of
//! JSON (the protocol in [`super::prompt::SYSTEM_PROMPT`]). Each action is
//! checked before it becomes an [`AgentAction`]: file names must be plain
//! names in the card folder, and every card's TOML must parse with the
//! card crate.
//! What doesn't pass becomes an error in the reply, not a write, and a
//! reply writes at most [`MAX_WRITES`] cards and asks for at most
//! [`MAX_ART_IMAGES`] images. Art asked for a card the reply creates goes
//! with that card's [`AgentAction::CreateCard`] ([`new_card_art`]).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, anyhow, bail};
use card::{Card, art, folders, project};
use serde::Deserialize as _;
use serde_json::Value;

use super::{AgentAction, AgentContext, AgentReply};

const FENCE: &str = "```actions";

/// The most cards one reply may create or change; the rest are refused.
pub const MAX_WRITES: usize = 12;
/// The most images one reply may ask for, and per card.
pub const MAX_ART_IMAGES: u32 = 8;
pub const MAX_ART_PER_CARD: u32 = 4;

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
    let Some(value) = actions_value(answer) else {
        return reply;
    };
    let mut actions = match value {
        Ok(value) => value
            .get("actions")
            .and_then(Value::as_array)
            .cloned()
            .or_else(|| value.as_array().cloned())
            .unwrap_or_default(),
        Err(err) => {
            reply.errors.push(err);
            return reply;
        }
    };
    // A fresh value for one field may set only that field.
    if let Some(request) = context.fresh {
        match super::fresh::check(context, request, &actions) {
            Ok(action) => actions = vec![action],
            Err(err) => {
                reply.errors.push(err);
                return reply;
            }
        }
    }
    let (mut writes, mut images, mut lore_writes, mut prints) = (0, 0, 0, 0);
    let mut edits = Edits::new();
    let mut desk: Option<super::print::Desk> = None;
    let mut notes: Vec<String> = Vec::new();
    let new_art = new_card_art(context, &actions);
    // The reply's CreateCard for each create_card made: index → index.
    let mut made: BTreeMap<usize, usize> = BTreeMap::new();
    for ix in reading_order(actions.len(), &new_art) {
        let action = &actions[ix];
        let kind = action.get("type").and_then(Value::as_str).unwrap_or_default();
        if super::print::TYPES.contains(&kind) {
            if kind != "check" {
                prints += 1;
                if prints > super::print::MAX_PRINT_ACTIONS {
                    if prints == super::print::MAX_PRINT_ACTIONS + 1 {
                        reply.errors.push(format!(
                            "The agent asked for more than {} print run and booster changes in one reply; the rest weren't made",
                            super::print::MAX_PRINT_ACTIONS
                        ));
                    }
                    continue;
                }
            }
            let desk = desk.get_or_insert_with(|| super::print::Desk::new(&context.root));
            match super::print::parse_action(desk, kind, action) {
                Ok(super::print::Outcome::Change(change)) => reply.actions.push(AgentAction::PrintFiles(change)),
                Ok(super::print::Outcome::Note(note)) => notes.push(note),
                Err(err) => reply.errors.push(format!("{err:#}")),
            }
            continue;
        }
        if let Some(create) = new_art.get(&ix) {
            let filename = action.get("filename").and_then(Value::as_str).unwrap_or_default();
            let n = match art_count(action, filename) {
                Ok(n) => n,
                Err(err) => {
                    reply.errors.push(format!("{err:#}"));
                    continue;
                }
            };
            let Some(&at) = made.get(create) else {
                reply.errors.push(format!("generate_art {filename}: its new card wasn't made, so neither is its art"));
                continue;
            };
            if take_images(&mut images, n, &mut reply.errors)
                && let AgentAction::CreateCard { art, .. } = &mut reply.actions[at]
            {
                art.push(n);
            }
            continue;
        }
        match parse_action(context, &edits, action) {
            Ok(Some(action)) => {
                // A later action on a file already changed (another face's
                // set_fields) builds on that change, in the same update.
                if let AgentAction::UpdateCard { path, text } = &action {
                    edits.insert(path.clone(), text.clone());
                    let earlier = reply.actions.iter_mut().find_map(|earlier| match earlier {
                        AgentAction::UpdateCard { path: earlier, text } if earlier == path => Some(text),
                        _ => None,
                    });
                    if let Some(earlier) = earlier {
                        *earlier = text.clone();
                        continue;
                    }
                }
                // A later write to the same lore page replaces the earlier.
                if let AgentAction::WriteLore { path, text } = &action {
                    let earlier = reply.actions.iter_mut().find_map(|earlier| match earlier {
                        AgentAction::WriteLore { path: earlier, text } if earlier == path => Some(text),
                        _ => None,
                    });
                    if let Some(earlier) = earlier {
                        *earlier = text.clone();
                        continue;
                    }
                }
                match &action {
                    AgentAction::CreateCard { .. } | AgentAction::UpdateCard { .. } => {
                        writes += 1;
                        if writes > MAX_WRITES {
                            if writes == MAX_WRITES + 1 {
                                reply.errors.push(format!(
                                    "The agent asked for more than {MAX_WRITES} card changes in one reply; the rest weren't made"
                                ));
                            }
                            continue;
                        }
                    }
                    AgentAction::GenerateArt { n, .. } => {
                        if !take_images(&mut images, *n, &mut reply.errors) {
                            continue;
                        }
                    }
                    AgentAction::WriteLore { .. } => {
                        lore_writes += 1;
                        if lore_writes > super::lore::MAX_LORE_WRITES {
                            if lore_writes == super::lore::MAX_LORE_WRITES + 1 {
                                reply.errors.push(format!(
                                    "The agent asked for more than {} lore pages in one reply; the rest weren't written",
                                    super::lore::MAX_LORE_WRITES
                                ));
                            }
                            continue;
                        }
                    }
                    AgentAction::Open(_) | AgentAction::PrintFiles(_) => {}
                }
                if matches!(action, AgentAction::CreateCard { .. }) {
                    made.insert(ix, reply.actions.len());
                }
                reply.actions.push(action);
            }
            Ok(None) => {}
            Err(err) => reply.errors.push(format!("{err:#}")),
        }
    }
    // A check's warnings follow the answer's text.
    for note in notes {
        if !reply.text.is_empty() {
            reply.text.push_str("\n\n");
        }
        reply.text.push_str(&note);
    }
    reply
}

/// Counts `n` more images against a reply's [`MAX_ART_IMAGES`]: false,
/// with an error, when they would be too many.
fn take_images(images: &mut u32, n: u32, errors: &mut Vec<String>) -> bool {
    if *images + n > MAX_ART_IMAGES {
        errors
            .push(format!("The agent asked for more than {MAX_ART_IMAGES} images in one reply; the rest weren't made"));
        return false;
    }
    *images += n;
    true
}

/// Each `generate_art` in `actions` that names no existing card file but
/// a card a `create_card` of them makes, before or after it (by the
/// create's `filename`, or the file the app names the card after,
/// `<slug of its name>.toml`), with that create's index.
fn new_card_art(context: &AgentContext, actions: &[Value]) -> BTreeMap<usize, usize> {
    let field = |action: &Value, key: &str| action.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
    let creates: Vec<(usize, Vec<String>)> = actions
        .iter()
        .enumerate()
        .filter(|(_, action)| field(action, "type") == "create_card")
        .map(|(ix, action)| {
            let mut files: Vec<String> = card_file_name(&field(action, "filename")).into_iter().collect();
            let name = Card::from_toml(&field(action, "toml")).map(|card| card.name).unwrap_or_default();
            if !name.trim().is_empty() {
                files.push(format!("{}.toml", project::slug(&name)));
            }
            (ix, files)
        })
        .collect();
    actions
        .iter()
        .enumerate()
        .filter(|(_, action)| field(action, "type") == "generate_art")
        .filter_map(|(ix, action)| {
            let filename = field(action, "filename");
            if card_path(context, &filename).is_ok() {
                return None;
            }
            let file = card_file_name(&filename).ok()?;
            let (create, _) =
                creates.iter().find(|(_, files)| files.iter().any(|new| new.eq_ignore_ascii_case(&file)))?;
            Some((ix, *create))
        })
        .collect()
}

/// The order to read `len` actions in: as given, except that art for a
/// new card (`new_art`) comes just after its card's create_card.
fn reading_order(len: usize, new_art: &BTreeMap<usize, usize>) -> Vec<usize> {
    let mut order = Vec::with_capacity(len);
    for ix in (0..len).filter(|ix| !new_art.contains_key(ix)) {
        order.push(ix);
        order.extend(new_art.iter().filter(|(_, create)| **create == ix).map(|(art, _)| *art));
    }
    order
}

/// The JSON value in the last ```actions block, if there is one, or the
/// error to show. The JSON parser decides where the value ends, so a ```
/// inside a string (a code block in a lore page's Markdown) can't end the
/// block, and what follows the value (the closing fence, more text) is
/// ignored. A block cut off at the end (no closing fence) still counts
/// when its JSON is whole.
fn actions_value(answer: &str) -> Option<Result<Value, String>> {
    let start = answer.rfind(FENCE)? + FENCE.len();
    let mut json = serde_json::Deserializer::from_str(answer[start..].trim_start());
    Some(Value::deserialize(&mut json).map_err(|err| match err.is_eof() {
        true => format!(
            "The agent's answer looks cut off: its actions stop partway through, so none were made; \
             try asking again, perhaps for fewer changes at once ({err})"
        ),
        false => format!("The agent's actions aren't valid JSON: {err}"),
    }))
}

/// The texts the reply's earlier actions gave card files.
type Edits = std::collections::HashMap<PathBuf, String>;

fn parse_action(context: &AgentContext, edits: &Edits, action: &Value) -> anyhow::Result<Option<AgentAction>> {
    let kind = action.get("type").and_then(Value::as_str).unwrap_or_default();
    let filename = action.get("filename").and_then(Value::as_str).unwrap_or_default();
    let toml = action.get("toml").and_then(Value::as_str);
    match kind {
        "create_card" => {
            let toml = toml.ok_or_else(|| anyhow!("create_card without toml"))?;
            let mut card =
                Card::from_toml(toml).with_context(|| format!("The new card {filename} isn't valid TOML"))?;
            if card.name.trim().is_empty() {
                bail!("The new card {filename} has no name");
            }
            add_placeholder_art(&context.root, &mut card);
            Ok(Some(AgentAction::CreateCard { card, art: Vec::new() }))
        }
        "update_card" => {
            let path = card_path(context, filename)?;
            let toml = toml.ok_or_else(|| anyhow!("update_card {filename} without toml"))?;
            let new: toml::Table =
                toml.parse().with_context(|| format!("The new text for {filename} isn't valid TOML"))?;
            let current = current_text(context, edits, &path)?;
            let face = target_face(action, &current, filename)?;
            if face == 0 {
                Card::from_toml(toml).with_context(|| format!("The new text for {filename} isn't a valid card"))?;
            }
            // Models drop fields when rewriting a card (the art path, the
            // artist, unknown fields); only those set to "" go.
            let text = match current.parse::<toml::Table>() {
                Ok(mut table) => {
                    match face {
                        0 => merge(&mut table, new),
                        face => merge(face_table(&mut table, face, filename)?, new),
                    }
                    let merged = toml::to_string(&table)?;
                    Card::from_toml(&merged)
                        .with_context(|| format!("The updated {filename} isn't a valid card"))?
                        .to_toml()
                }
                // A file that doesn't parse now is replaced whole.
                Err(_) if face == 0 => format!("{}\n", toml.trim_end()),
                Err(_) => bail!("{filename} doesn't parse now, so its face can't be updated"),
            };
            Ok(changed(context, edits, path, text))
        }
        "set_fields" => {
            let path = card_path(context, filename)?;
            let fields = action
                .get("fields")
                .and_then(Value::as_object)
                .ok_or_else(|| anyhow!("set_fields {filename} without fields"))?;
            let current = current_text(context, edits, &path)?;
            let face = target_face(action, &current, filename)?;
            // Only the lines of the fields set change, in the face's table.
            let mut doc: toml_edit::DocumentMut =
                current.parse().with_context(|| format!("{filename} doesn't parse now, so it can't be edited"))?;
            let table = card::face_edit::table_mut(&mut doc, face)?;
            for (key, value) in fields {
                // A list of strings (`lore`, `archetype`) is a TOML array.
                if let Value::Array(items) = value
                    && items.iter().all(Value::is_string)
                {
                    let array: toml_edit::Array = items.iter().filter_map(Value::as_str).collect();
                    match array.is_empty() {
                        true => table.remove(key),
                        false => {
                            card::face_edit::set_value(table, key, array);
                            None
                        }
                    };
                    continue;
                }
                // `"flag": true` is a flag without a note (`card::flags`).
                if let (card::flags::FIELD, Value::Bool(on)) = (key.as_str(), value) {
                    match on {
                        true => card::face_edit::set_value(table, key, true),
                        false => drop(table.remove(key)),
                    }
                    continue;
                }
                let value = match value {
                    Value::String(text) => text.clone(),
                    Value::Null => String::new(),
                    other => other.to_string(),
                };
                if value.is_empty() {
                    table.remove(key);
                } else {
                    card::face_edit::set_value(table, key, value);
                }
            }
            let text = doc.to_string();
            Card::from_toml(&text).with_context(|| format!("The edited {filename} isn't a valid card"))?;
            Ok(changed(context, edits, path, text))
        }
        "open" => Ok(Some(AgentAction::Open(card_path(context, filename)?))),
        "create_lore" | "update_lore" => super::lore::parse_action(context, kind, action),
        "create_art_style" => super::art_style::parse_action(context, action),
        "generate_art" => {
            let path = card_path(context, filename)?;
            Ok(Some(AgentAction::GenerateArt { path, n: art_count(action, filename)? }))
        }
        "" => bail!("The agent asked for an action without a type"),
        other => bail!("The agent asked for an action the app doesn't have: {other}"),
    }
}

/// A generate_art's `n`: 1 (the default) to [`MAX_ART_PER_CARD`].
fn art_count(action: &Value, filename: &str) -> anyhow::Result<u32> {
    let n = action.get("n").and_then(Value::as_u64).unwrap_or(1);
    if n == 0 || n > MAX_ART_PER_CARD as u64 {
        bail!("generate_art {filename}: n must be 1 to {MAX_ART_PER_CARD}");
    }
    Ok(n as u32)
}

/// The face an action's `face` names in the card file `text`: 1 (the
/// front, the default), 2 the first `[[faces]]` table, …, or a face's name
/// (`"front"` and `"back"` too); 0-based.
fn target_face(action: &Value, text: &str, filename: &str) -> anyhow::Result<usize> {
    let target = match action.get("face") {
        None | Some(Value::Null) => return Ok(0),
        Some(Value::String(name)) => name.clone(),
        Some(other) => other.to_string(),
    };
    let card = Card::from_toml(text).with_context(|| format!("{filename} doesn't parse now"))?;
    card::face_edit::resolve(&card, &target)
        .ok_or_else(|| anyhow!("{filename} has no face “{target}” (its faces: {})", card.face_names().join(", ")))
}

/// Face `face`'s `[[faces]]` table in a card's `table` (face ≥ 1).
fn face_table<'a>(table: &'a mut toml::Table, face: usize, filename: &str) -> anyhow::Result<&'a mut toml::Table> {
    table
        .get_mut("faces")
        .and_then(toml::Value::as_array_mut)
        .and_then(|faces| faces.get_mut(face - 1))
        .and_then(toml::Value::as_table_mut)
        .ok_or_else(|| anyhow!("{filename} has no face {}", face + 1))
}

/// `new`'s fields over `table`'s: "" removes a field, and `faces` merges
/// face by face (a face left out, or a field left out of one, is kept).
fn merge(table: &mut toml::Table, new: toml::Table) {
    for (key, value) in new {
        if value.as_str() == Some("") {
            table.remove(&key);
            continue;
        }
        if let (toml::Value::Array(new_faces), Some(toml::Value::Array(faces))) = (&value, table.get_mut(&key))
            && key == "faces"
        {
            for (ix, new_face) in new_faces.iter().enumerate() {
                match (faces.get_mut(ix), new_face.as_table()) {
                    (Some(toml::Value::Table(face)), Some(new_face)) => merge(face, new_face.clone()),
                    (Some(face), _) => *face = new_face.clone(),
                    (None, _) => faces.push(new_face.clone()),
                }
            }
            continue;
        }
        table.insert(key, value);
    }
}

/// An update to `path`, unless `text` is what it holds already.
fn changed(context: &AgentContext, edits: &Edits, path: PathBuf, text: String) -> Option<AgentAction> {
    let same = current_text(context, edits, &path).is_ok_and(|current| current.trim() == text.trim());
    (!same).then_some(AgentAction::UpdateCard { path, text })
}

/// The file in the card folder `filename` names (`x`, `x.toml` and
/// `card/x.toml` are all `x.toml`). Only plain names (or `card/<name>`, or
/// the older `cards/<name>`) are allowed, so an answer can't write
/// elsewhere.
fn card_file_name(filename: &str) -> anyhow::Result<String> {
    let name = filename.trim();
    let name = folders::strip_cards_dir(name).unwrap_or(name);
    if name.is_empty() || name.contains(['/', '\\']) || name.starts_with('.') {
        bail!("“{filename}” isn't a card file name");
    }
    Ok(if name.ends_with(".toml") { name.to_string() } else { format!("{name}.toml") })
}

/// The existing card file named `filename` in the card folder
/// ([`card_file_name`]).
fn card_path(context: &AgentContext, filename: &str) -> anyhow::Result<PathBuf> {
    let path = folders::cards_dir(&context.root).join(card_file_name(filename)?);
    if !path.exists() {
        bail!("There is no card file {filename}");
    }
    Ok(path)
}

/// A card file's text: as an earlier action of the reply left it, else
/// the open tab's if it is open (it may be newer than the file), else the
/// file's.
fn current_text(context: &AgentContext, edits: &Edits, path: &Path) -> anyhow::Result<String> {
    if let Some(text) = edits.get(path) {
        return Ok(text.clone());
    }
    if let Some((active, text)) = &context.active
        && active == path
    {
        return Ok(text.clone());
    }
    Ok(std::fs::read_to_string(path)?)
}

/// The fields that differ between two card texts, as "field: old → new"
/// lines, values shortened, a later face's prefixed with its name
/// ("Ice: rules_text: …"); for the chat's chips.
pub fn field_changes(old: &str, new: &str) -> Vec<String> {
    let parse = |text: &str| text.parse::<toml::Table>().unwrap_or_default();
    let (old, new) = (parse(old), parse(new));
    let mut changes = table_changes(&old, &new, "");
    let faces = |table: &toml::Table| -> Vec<toml::Table> {
        let faces = table.get("faces").and_then(toml::Value::as_array);
        faces.into_iter().flatten().filter_map(|face| face.as_table().cloned()).collect()
    };
    let (old_faces, new_faces) = (faces(&old), faces(&new));
    for ix in 0..old_faces.len().max(new_faces.len()) {
        let (old_face, new_face) = (old_faces.get(ix).cloned(), new_faces.get(ix).cloned());
        let name = [&new_face, &old_face]
            .into_iter()
            .flatten()
            .find_map(|face| face.get("name").and_then(toml::Value::as_str).map(str::to_string))
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| format!("Face {}", ix + 2));
        changes.extend(table_changes(
            &old_face.unwrap_or_default(),
            &new_face.unwrap_or_default(),
            &format!("{name}: "),
        ));
    }
    changes
}

/// [`field_changes`] of one table (`faces` aside), each line after `prefix`.
fn table_changes(old: &toml::Table, new: &toml::Table, prefix: &str) -> Vec<String> {
    let show = |value: Option<&toml::Value>| match value {
        None => "—".to_string(),
        Some(toml::Value::String(text)) => shorten(&text.replace('\n', " / "), 36),
        Some(other) => shorten(&other.to_string(), 36),
    };
    let mut keys: Vec<&String> = new.keys().collect();
    keys.extend(old.keys().filter(|key| !new.contains_key(*key)));
    keys.into_iter()
        .filter(|key| *key != "faces" && old.get(*key) != new.get(*key))
        .map(|key| format!("{prefix}{key}: {} → {}", show(old.get(key)), show(new.get(key))))
        .collect()
}

fn shorten(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let cut: String = text.chars().take(max - 1).collect();
    format!("{}…", cut.trim_end())
}

/// Points a new card without art at `card art/<name>.png`; the
/// placeholder is drawn there when the card is written
/// ([`draw_placeholder_art`]), so a rejected card leaves no image behind.
fn add_placeholder_art(root: &Path, card: &mut Card) {
    if card.art.is_some() {
        return;
    }
    card.art = Some(format!("{}/{}.png", folders::art_dir_name(root), project::slug(&card.name)));
}

/// Draws a placeholder at a new card's `art` path when there is no file
/// there yet (the workspace, writing a created card).
pub fn draw_placeholder_art(root: &Path, card: &Card) {
    let Some(target) = card.art.as_ref().map(|art| root.join(art)).filter(|target| !target.exists()) else {
        return;
    };
    if let Err(err) = art::write_placeholder(&target, &card.name, card.frame()) {
        eprintln!("couldn't draw placeholder art for {}: {err:#}", card.name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project() -> (tempfile::TempDir, AgentContext) {
        let dir = tempfile::tempdir().unwrap();
        let cards = dir.path().join("card");
        std::fs::create_dir_all(&cards).unwrap();
        std::fs::write(
            cards.join("ember_hound.toml"),
            "name = \"Ember Hound\"\nmana_cost = \"{1}{R}\"\nart = \"art/hound.png\"\n# a note\nwatermark = \"x\"\n",
        )
        .unwrap();
        let context = AgentContext { root: dir.path().to_path_buf(), ..Default::default() };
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
        // The two changes to ember_hound.toml are one update (`cards/`, the
        // older folder name, is the same folder).
        assert_eq!(reply.actions.len(), 2);
        let AgentAction::CreateCard { card, art } = &reply.actions[0] else { panic!() };
        assert!(art.is_empty());
        assert_eq!(card.name, "Sky Kite");
        assert_eq!(card.art.as_deref(), Some("card art/sky_kite.png"));
        assert!(!dir.path().join("card art/sky_kite.png").exists(), "drawn when written");
        draw_placeholder_art(dir.path(), card);
        assert!(dir.path().join("card art/sky_kite.png").exists());
        let AgentAction::UpdateCard { path, text } = &reply.actions[1] else { panic!() };
        assert!(path.ends_with("card/ember_hound.toml"));
        assert!(text.contains("art_prompt = \"A hound of embers\""));
        assert!(!text.contains("mana_cost"));
        assert!(text.contains("watermark"), "unknown fields are kept: {text}");
        assert!(text.contains("power = \"3\""), "the update builds on the set_fields: {text}");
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
    fn update_card_keeps_omitted_fields_unless_emptied() {
        let (_dir, context) = project();
        let answer = r#"```actions
{"actions": [{"type": "update_card", "filename": "ember_hound.toml", "toml": "name = \"Ember Hound\"\npower = \"3\"\nwatermark = \"\""}]}
```"#;
        let reply = parse_reply(&context, answer);
        let [AgentAction::UpdateCard { text, .. }] = reply.actions.as_slice() else { panic!("{reply:?}") };
        assert!(text.contains("mana_cost = \"{1}{R}\""), "kept: {text}");
        assert!(text.contains("power = \"3\""));
        assert!(!text.contains("watermark"), "emptied fields go: {text}");
    }

    #[test]
    fn caps_writes_and_images_per_reply() {
        let (_dir, context) = project();
        let creates: Vec<String> = (0..MAX_WRITES + 3)
            .map(|i| format!(r#"{{"type": "create_card", "filename": "c{i}.toml", "toml": "name = \"Card {i}\"\nart = \"art/x.png\""}}"#))
            .collect();
        let art = r#"{"type": "generate_art", "filename": "ember_hound", "n": 4}"#;
        let answer = format!(
            "```actions\n{{\"actions\": [{}, {art}, {art}, {art}, {{\"type\": \"generate_art\", \"filename\": \"ember_hound\", \"n\": 9}}]}}\n```",
            creates.join(",")
        );
        let reply = parse_reply(&context, &answer);
        let created = reply.actions.iter().filter(|a| matches!(a, AgentAction::CreateCard { .. })).count();
        let art = reply.actions.iter().filter(|a| matches!(a, AgentAction::GenerateArt { .. })).count();
        assert_eq!((created, art), (MAX_WRITES, 2));
        assert_eq!(reply.errors.len(), 3, "{:?}", reply.errors);
    }

    const KITE: &str = r#""name = \"Sky Kite\"\nmana_cost = \"{U}\"""#;

    #[test]
    fn art_for_a_card_the_reply_creates_goes_with_it() {
        let (_dir, context) = project();
        // Named as the create's file, after it; or as the app will name
        // the card's file, before it.
        for (art, create_first) in [
            (r#"{"type": "generate_art", "filename": "kite.toml", "n": 2}"#, true),
            (r#"{"type": "generate_art", "filename": "card/sky_kite", "n": 2}"#, false),
        ] {
            let create = format!(r#"{{"type": "create_card", "filename": "kite.toml", "toml": {KITE}}}"#);
            let open = r#"{"type": "open", "filename": "ember_hound"}"#;
            let list = match create_first {
                true => [create.as_str(), art, open].join(", "),
                false => [art, open, create.as_str()].join(", "),
            };
            let reply = parse_reply(&context, &format!("```actions\n[{list}]\n```"));
            assert!(reply.errors.is_empty(), "{art}: {:?}", reply.errors);
            let created: Vec<_> = reply
                .actions
                .iter()
                .filter_map(|action| match action {
                    AgentAction::CreateCard { card, art } => Some((card.name.as_str(), art.clone())),
                    _ => None,
                })
                .collect();
            assert_eq!(created, [("Sky Kite", vec![2])], "{art}");
            assert!(!reply.actions.iter().any(|action| matches!(action, AgentAction::GenerateArt { .. })));
        }
    }

    #[test]
    fn art_for_no_card_is_an_error_and_new_card_art_counts() {
        let (_dir, context) = project();
        let answer = format!(
            r#"```actions
[{{"type": "generate_art", "filename": "ember_hound", "n": 4}},
 {{"type": "create_card", "filename": "sky_kite.toml", "toml": {KITE}}},
 {{"type": "generate_art", "filename": "nobody.toml"}},
 {{"type": "generate_art", "filename": "sky_kite", "n": 5}},
 {{"type": "generate_art", "filename": "sky_kite", "n": 4}},
 {{"type": "generate_art", "filename": "sky_kite", "n": 1}},
 {{"type": "create_card", "filename": "broken.toml", "toml": "name = "}},
 {{"type": "generate_art", "filename": "broken"}}]
```"#
        );
        let reply = parse_reply(&context, &answer);
        // A new card's art is read just after its card.
        let [AgentAction::GenerateArt { n: 4, .. }, AgentAction::CreateCard { art, .. }] = reply.actions.as_slice()
        else {
            panic!("{reply:?}")
        };
        assert_eq!(art, &[4], "8 images in all");
        assert_eq!(reply.errors.len(), 5, "{:?}", reply.errors);
        assert_eq!(reply.errors[0], "generate_art sky_kite: n must be 1 to 4");
        assert!(reply.errors[1].starts_with("The agent asked for more than 8 images"), "{:?}", reply.errors);
        assert_eq!(reply.errors[2], "There is no card file nobody.toml");
        assert!(reply.errors[3].starts_with("The new card broken.toml isn't valid TOML"), "{:?}", reply.errors);
        assert_eq!(reply.errors[4], "generate_art broken: its new card wasn't made, so neither is its art");
    }

    #[test]
    fn lists_changed_fields() {
        let changes = field_changes(
            "name = \"A\"\npower = \"2\"\nflavor_text = \"old\"\n",
            "name = \"A\"\npower = \"3\"\nart_prompt = \"a very long prompt that goes on and on and on forever\"\n",
        );
        assert_eq!(changes[0], "power: 2 → 3");
        assert!(changes[1].starts_with("art_prompt: — → a very long"));
        assert!(changes[1].ends_with('…'));
        assert_eq!(changes[2], "flavor_text: old → —");
    }

    const DELVER: &str = "name = \"Delver of Secrets\" # the front\nlayout = \"transform\"\nrules_text = \"Upkeep.\"\n\n[[faces]]\nname = \"Insectile Aberration\"\nrules_text = \"Flying\"\npower = \"3\"\n";

    fn delver() -> (tempfile::TempDir, AgentContext) {
        let (dir, context) = project();
        std::fs::write(dir.path().join("card/delver_of_secrets.toml"), DELVER).unwrap();
        (dir, context)
    }

    fn only_update(reply: &AgentReply) -> &str {
        let [AgentAction::UpdateCard { text, .. }] = reply.actions.as_slice() else { panic!("{reply:?}") };
        text
    }

    #[test]
    fn set_fields_targets_a_face_by_number_or_name() {
        let (_dir, context) = delver();
        for face in ["2", "\"Insectile Aberration\"", "\"back\""] {
            let answer = format!(
                r#"```actions
{{"actions": [{{"type": "set_fields", "filename": "delver_of_secrets", "face": {face}, "fields": {{"flavor_text": "Bzzt.", "power": ""}}}}]}}
```"#
            );
            let reply = parse_reply(&context, &answer);
            assert!(reply.errors.is_empty(), "{face}: {:?}", reply.errors);
            let text = only_update(&reply);
            // Only the face's lines change; the front keeps its comment.
            assert_eq!(text, DELVER.replace("power = \"3\"\n", "flavor_text = \"Bzzt.\"\n"), "{face}");
            let changes = field_changes(DELVER, text);
            assert_eq!(changes, ["Insectile Aberration: flavor_text: — → Bzzt.", "Insectile Aberration: power: 3 → —"]);
        }
        let answer = r#"```actions
{"actions": [{"type": "set_fields", "filename": "delver_of_secrets", "face": 3, "fields": {"flavor_text": "x"}},
             {"type": "set_fields", "filename": "delver_of_secrets", "face": 1, "fields": {"flavor_text": "Front."}}]}
```"#;
        let reply = parse_reply(&context, answer);
        assert_eq!(reply.errors.len(), 1, "{:?}", reply.errors);
        assert!(reply.errors[0].contains("no face “3”"), "{:?}", reply.errors);
        assert!(only_update(&reply).starts_with("name = \"Delver of Secrets\" # the front\nlayout = \"transform\"\nrules_text = \"Upkeep.\"\nflavor_text = \"Front.\"\n\n[[faces]]"));
    }

    #[test]
    fn set_fields_sets_and_clears_a_flag() {
        let (_dir, context) = delver();
        let answer = r#"```actions
{"actions": [{"type": "set_fields", "filename": "delver_of_secrets", "fields": {"flag": "Check the flip condition"}}]}
```"#;
        let reply = parse_reply(&context, answer);
        assert!(reply.errors.is_empty(), "{:?}", reply.errors);
        let text = only_update(&reply);
        assert_eq!(
            text,
            DELVER.replace(
                "rules_text = \"Upkeep.\"\n",
                "rules_text = \"Upkeep.\"\nflag = \"Check the flip condition\"\n"
            )
        );
        assert_eq!(Card::from_toml(text).unwrap().flag_note(), Some("Check the flip condition"));
        // `true` is a flag without a note; "" clears it.
        let answer = r#"```actions
{"actions": [{"type": "set_fields", "filename": "delver_of_secrets", "fields": {"flag": true}}]}
```"#;
        let reply = parse_reply(&context, answer);
        assert!(only_update(&reply).contains("flag = true\n"), "{}", only_update(&reply));
        std::fs::write(context.root.join("card/delver_of_secrets.toml"), text).unwrap();
        let answer = r#"```actions
{"actions": [{"type": "set_fields", "filename": "delver_of_secrets", "fields": {"flag": ""}}]}
```"#;
        let reply = parse_reply(&context, answer);
        assert_eq!(only_update(&reply), DELVER);
    }

    #[test]
    fn set_fields_on_two_faces_make_one_update() {
        let (_dir, context) = delver();
        let answer = r#"```actions
{"actions": [{"type": "set_fields", "filename": "delver_of_secrets", "face": 1, "fields": {"flavor_text": "Front."}},
             {"type": "set_fields", "filename": "delver_of_secrets", "face": 2, "fields": {"flavor_text": "Back."}}]}
```"#;
        let reply = parse_reply(&context, answer);
        let changes = field_changes(DELVER, only_update(&reply));
        assert_eq!(changes, ["flavor_text: — → Front.", "Insectile Aberration: flavor_text: — → Back."]);
    }

    #[test]
    fn update_card_merges_into_a_face() {
        let (_dir, context) = delver();
        let answer = r#"```actions
{"actions": [{"type": "update_card", "filename": "delver_of_secrets", "face": 2, "toml": "flavor_text = \"Bzzt.\"\npower = \"4\""}]}
```"#;
        let reply = parse_reply(&context, answer);
        let card = Card::from_toml(only_update(&reply)).unwrap();
        assert_eq!(card.rules_text.as_deref(), Some("Upkeep."));
        assert_eq!(card.faces[0].rules_text.as_deref(), Some("Flying"), "kept");
        assert_eq!((card.faces[0].power.as_deref(), card.faces[0].flavor_text.as_deref()), (Some("4"), Some("Bzzt.")));
        // A whole rewrite with [[faces]] merges face by face, too.
        let answer = r#"```actions
{"actions": [{"type": "update_card", "filename": "delver_of_secrets", "toml": "name = \"Delver of Secrets\"\n\n[[faces]]\nname = \"Insectile Aberration\"\nflavor_text = \"Bzzt.\""}]}
```"#;
        let card = Card::from_toml(only_update(&parse_reply(&context, answer))).unwrap();
        assert_eq!(card.faces[0].rules_text.as_deref(), Some("Flying"), "kept");
        assert_eq!(card.faces[0].flavor_text.as_deref(), Some("Bzzt."));
    }

    #[test]
    fn invalid_json_is_an_error() {
        let (_dir, context) = project();
        let reply = parse_reply(&context, "Hi\n```actions\n{nope\n```");
        assert_eq!(reply.text, "Hi");
        assert_eq!(reply.errors.len(), 1);
        assert!(reply.errors[0].starts_with("The agent's actions aren't valid JSON"), "{:?}", reply.errors);
    }

    /// A lore page whose Markdown holds a fenced code block: the ``` in
    /// the JSON string doesn't end the actions block.
    const LORE_WITH_CODE: &str = r##"{"actions": [
  {"type": "create_lore", "path": "print_runs.md", "markdown": "# Print runs\n\n```toml\nname = \"Play\"\n```\n\nMore after the code."},
  {"type": "open", "filename": "ember_hound"}
]}"##;

    #[test]
    fn a_code_fence_inside_a_json_string_doesnt_end_the_block() {
        let (dir, context) = project();
        std::fs::create_dir_all(dir.path().join("lore")).unwrap();
        let reply = parse_reply(&context, &format!("Written up.\n```actions\n{LORE_WITH_CODE}\n```"));
        assert!(reply.errors.is_empty(), "{:?}", reply.errors);
        assert_eq!(reply.text, "Written up.");
        let [AgentAction::WriteLore { text, .. }, AgentAction::Open(_)] = reply.actions.as_slice() else {
            panic!("{reply:?}")
        };
        assert_eq!(text, "# Print runs\n\n```toml\nname = \"Play\"\n```\n\nMore after the code.\n");
    }

    #[test]
    fn text_after_the_closing_fence_is_ignored() {
        let (dir, context) = project();
        std::fs::create_dir_all(dir.path().join("lore")).unwrap();
        let answer = "Opening it.\n```actions\n[{\"type\": \"open\", \"filename\": \"ember_hound\"}]\n```\nAnything else? ```\n{oops";
        let reply = parse_reply(&context, answer);
        assert!(reply.errors.is_empty(), "{:?}", reply.errors);
        assert!(matches!(reply.actions.as_slice(), [AgentAction::Open(_)]), "{reply:?}");
        // An earlier block doesn't count; the last one does.
        let answer = format!("```actions\n{{nope\n```\nInstead:\n```actions\n{LORE_WITH_CODE}\n```\nDone.");
        let reply = parse_reply(&context, &answer);
        assert!(reply.errors.is_empty(), "{:?}", reply.errors);
        assert!(matches!(reply.actions.as_slice(), [AgentAction::WriteLore { .. }, AgentAction::Open(_)]), "{reply:?}");
    }

    #[test]
    fn a_block_without_its_closing_fence_counts_when_whole() {
        let (dir, context) = project();
        std::fs::create_dir_all(dir.path().join("lore")).unwrap();
        let reply = parse_reply(&context, &format!("Done.\n```actions\n{LORE_WITH_CODE}"));
        assert!(reply.errors.is_empty(), "{:?}", reply.errors);
        assert_eq!(reply.actions.len(), 2);
        // Cut off inside the Markdown: no actions, and the error says so.
        let cut = &LORE_WITH_CODE[..LORE_WITH_CODE.find("More after").unwrap()];
        for answer in [format!("Done.\n```actions\n{cut}"), "Done.\n```actions\n".to_string()] {
            let reply = parse_reply(&context, &answer);
            assert_eq!(reply.text, "Done.");
            assert!(reply.actions.is_empty(), "{reply:?}");
            let [error] = reply.errors.as_slice() else { panic!("{reply:?}") };
            assert!(error.starts_with("The agent's answer looks cut off"), "{error}");
            assert!(error.contains("EOF while parsing"), "{error}");
        }
    }

    #[test]
    fn an_unknown_action_is_named_in_an_error() {
        let (_dir, context) = project();
        let answer = r#"```actions
{"actions": [{"type": "create_spoiler", "filename": "play.toml"}, {"type": "open", "filename": "ember_hound"}]}
```"#;
        let reply = parse_reply(&context, answer);
        assert_eq!(reply.errors, ["The agent asked for an action the app doesn't have: create_spoiler"]);
        assert!(matches!(reply.actions.as_slice(), [AgentAction::Open(_)]), "{reply:?}");
    }
}
