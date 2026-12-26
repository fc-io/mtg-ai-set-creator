//! Reads an LLM's answer: plain text, then an optional ```actions block of
//! JSON (the protocol in [`super::prompt::SYSTEM_PROMPT`]; the block's JSON
//! is read in [`super::answer_json`]). Each action is
//! checked before it becomes an [`AgentAction`]: file names must be plain
//! names in the card folder, and every card's TOML must parse with the
//! card crate.
//! What doesn't pass becomes an error in the reply, not a write; so does
//! a block whose JSON is broken, though the actions that came whole
//! before the break are still read ([`super::answer_json::salvage`]). A reply
//! makes at most [`MAX_ACTIONS`] card, lore and print changes and asks for
//! at most [`MAX_ART_IMAGES`] images ([`limit`]); the panel takes a big
//! reply in a few at a time ([`batch`]). What the answer says is left (its
//! `"remaining"` and `"more"`) the panel asks for in another round. Art
//! asked for a card the reply creates goes with that card's
//! [`AgentAction::CreateCard`], in the same batch, and set_fields,
//! update_card and copy_art on it change the card before it is written
//! ([`super::new_cards`]); so do they on a card copied from another set
//! (`copy_card_from_set`, [`super::other_sets::copy`]).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, anyhow, bail};
use card::{Card, art, folders, project};
use serde_json::Value;

use super::answer_json::{Block, FENCE, block};
use super::new_cards::{self, NewCards};
use super::{AgentAction, AgentContext, AgentReply};

/// The most card, lore page and print changes one reply may make, all
/// together. They are written a batch at a time, so this only stops a runaway answer; what is over it isn't made.
pub const MAX_ACTIONS: usize = 200;
/// How many cards one batch writes ([`batch`]).
pub const BATCH_WRITES: usize = 12;
/// The most images one reply may ask for (they can cost money), and per
/// card.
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
/// A block whose JSON broke partway gives the actions before the break
/// ([`super::answer_json::salvage`]), and neither its `"remaining"` nor
/// its `"more"`; one whose JSON doesn't parse keeps the answer for a
/// look ([`AgentReply::raw`]).
pub fn parse_reply(context: &AgentContext, answer: &str) -> AgentReply {
    let mut reply = AgentReply::text(visible_text(answer));
    let Some(block) = block(answer) else {
        return reply;
    };
    reply.answer = Some(answer.to_string());
    let value = match block {
        Block::Whole(value) => value,
        Block::CutOff(err) => {
            reply.errors.push(err);
            // How many actions it had begun.
            reply.cut_off = Some(answer[answer.rfind(FENCE).unwrap_or(0)..].matches("\"type\"").count());
            reply.raw = Some(answer.to_string());
            return reply;
        }
        Block::Broken(bad, actions) => {
            reply.errors.push(bad.message());
            reply.bad_json = Some(bad);
            reply.raw = Some(answer.to_string());
            if actions.is_empty() {
                return reply;
            }
            // A bare array: no "remaining" or "more" (they may come after
            // the break, and count the actions lost as made).
            Value::Array(actions)
        }
    };
    let mut actions = value
        .get("actions")
        .and_then(Value::as_array)
        .cloned()
        .or_else(|| value.as_array().cloned())
        .unwrap_or_default();
    if context.fresh.is_none() {
        reply.more = more_note(&value);
        reply.remaining = remaining(&value);
    }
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
    // In Constructed, only what changes decks and formats is read.
    if let Some(play) = &context.play {
        super::play::desk::read(play, &actions, &mut reply);
        limit(&mut reply);
        return reply;
    }
    super::keyword::fold_updates(context, &mut actions);
    // Another set's cards copied: new cards the other actions can name.
    let copies = super::other_sets::copy::expand(context, &mut actions, &mut reply.errors);
    let mut edits = Edits::new();
    let mut desk: Option<super::print::Desk> = None;
    let mut notes: Vec<String> = Vec::new();
    // Renames first: the other actions may name a card by either name.
    let (renames, mut renamed) = super::rename::scan(context, &actions);
    // The actions on cards the answer creates, each read just after its create.
    let new_cards = NewCards::scan(&actions);
    let on_new = new_cards.refs(context, &renames, &actions);
    // The reply's CreateCard for each create_card made: index → index.
    let mut made: BTreeMap<usize, usize> = BTreeMap::new();
    for ix in reading_order(actions.len(), &on_new) {
        let action = &actions[ix];
        let kind = action.get("type").and_then(Value::as_str).unwrap_or_default();
        if let Some(rename) = renamed.remove(&ix) {
            match rename {
                Ok(Some(rename)) => reply.actions.push(rename),
                Ok(None) => {}
                Err(err) => reply.errors.push(new_cards::describe(context, &new_cards, &err)),
            }
            continue;
        }
        if super::print::TYPES.contains(&kind) {
            let desk = desk.get_or_insert_with(|| super::print::Desk::new(&context.root));
            match super::print::parse_action(desk, kind, action) {
                Ok(super::print::Outcome::Change(change)) => reply.actions.push(AgentAction::PrintFiles(change)),
                Ok(super::print::Outcome::Note(note)) => notes.push(note),
                Err(err) => reply.errors.push(format!("{err:#}")),
            }
            continue;
        }
        if kind == "update_card_type" {
            if let Err(err) = super::card_type::add(context, action, &mut reply.actions) {
                reply.errors.push(format!("update_card_type: {err:#}"));
            }
            continue;
        }
        if super::custom_checks::TYPES.contains(&kind) {
            if let Err(err) = super::custom_checks::add(context, kind, action, &mut reply.actions) {
                reply.errors.push(format!("{err:#}"));
            }
            continue;
        }
        if kind == "update_notes" {
            if let Err(err) = super::memory::notes::add(context, action, &mut reply.actions) {
                reply.errors.push(format!("{err:#}"));
            }
            continue;
        }
        if kind == "update_dictionary" {
            if let Err(err) = super::dictionary::add(context, action, &mut reply.actions) {
                reply.errors.push(format!("{err:#}"));
            }
            continue;
        }
        if let Some(create) = on_new.get(&ix) {
            let filename = new_cards::target(kind, action);
            let Some(&at) = made.get(create) else {
                reply.errors.push(match kind {
                    "generate_art" => {
                        format!("generate_art {filename}: its new card wasn't made, so neither is its art")
                    }
                    _ => format!("{kind} {filename}: its new card wasn't made, so this change wasn't either"),
                });
                continue;
            };
            if kind != "generate_art" {
                // A new card opens when it is written.
                if kind != "open"
                    && let Err(err) =
                        edit_new_card(context, &renames, action, *create, &mut reply.actions[at], &mut reply.errors)
                {
                    reply.errors.push(format!("{err:#}"));
                }
                continue;
            }
            let n = match art_count(action, filename) {
                Ok(n) => n,
                Err(err) => {
                    reply.errors.push(format!("{err:#}"));
                    continue;
                }
            };
            // A card and its art come in one batch, so its art must fit in one.
            if let AgentAction::CreateCard { art, .. } = &mut reply.actions[at] {
                match art.iter().sum::<u32>() + n > MAX_ART_IMAGES {
                    true => reply.errors.push(format!(
                        "The agent asked for more than {MAX_ART_IMAGES} images for the new card {filename}; the rest weren't made"
                    )),
                    false => art.push(n),
                }
            }
            continue;
        }
        match parse_action(context, &edits, &renames, None, action, &mut reply.errors) {
            Ok(Some(action)) => {
                // A later action on a file already changed (another face's
                // set_fields) builds on that change, in the same update.
                if let AgentAction::UpdateCard { path, text } = &action {
                    edits.insert(path.clone(), text.clone());
                }
                if merge_into_earlier(&mut reply.actions, &action) {
                    continue;
                }
                if matches!(action, AgentAction::CreateCard { .. }) {
                    made.insert(ix, reply.actions.len());
                }
                reply.actions.push(action);
            }
            Ok(None) => {}
            Err(err) => reply.errors.push(new_cards::describe(context, &new_cards, &err)),
        }
    }
    super::other_sets::copy::attach(&mut reply.actions, &made, copies);
    // Each action names its file as the renames leave it.
    renames.finish(&mut reply.actions);
    // A check's warnings follow the answer's text.
    for note in notes {
        if !reply.text.is_empty() {
            reply.text.push_str("\n\n");
        }
        reply.text.push_str(&note);
    }
    limit(&mut reply);
    reply
}

/// The answer's note of what is left of the request after it: the
/// actions object's `"more"`, when it isn't empty, else a `"remaining"`
/// that says more than its count ("312 cards left: the rest of card/").
fn more_note(value: &Value) -> Option<String> {
    let more = value.get("more").and_then(Value::as_str).map(str::trim).filter(|more| !more.is_empty());
    let said = || {
        let said = value.get("remaining")?.as_str()?.trim();
        (said.parse::<u64>().is_err() && first_number(said).is_some()).then_some(said)
    };
    more.or_else(said).map(String::from)
}

/// How many items the answer says are left: the actions object's
/// `"remaining_count"` or `"remaining"`, a number or a string starting
/// with one ("312 cards left: …").
fn remaining(value: &Value) -> Option<u32> {
    let count = |value: &Value| value.as_u64().or_else(|| first_number(value.as_str()?));
    let n = value.get("remaining_count").and_then(count).or_else(|| value.get("remaining").and_then(count))?;
    Some(n.min(u32::MAX as u64) as u32)
}

/// The first whole number in `text`: 312 in "about 312 cards left".
fn first_number(text: &str) -> Option<u64> {
    let start = text.find(|c: char| c.is_ascii_digit())?;
    let digits: String = text[start..].chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// Keeps what `reply` asks for within one reply's limits, in order: at
/// most [`MAX_ACTIONS`] card, lore and print changes,
/// [`super::rename::MAX_RENAMES`] renames and [`MAX_ART_IMAGES`] images (a
/// new card over the image limit is made without its art). What is over
/// says so in its errors.
pub fn limit(reply: &mut AgentReply) {
    let (mut changes, mut images, mut renames) = (0, 0, 0);
    let (mut dropped, mut dropped_images, mut dropped_renames) = (0, 0, 0);
    let mut kept = Vec::new();
    for mut action in std::mem::take(&mut reply.actions) {
        match &mut action {
            AgentAction::Rename { .. } => {
                match renames < super::rename::MAX_RENAMES {
                    true => {
                        renames += 1;
                        kept.push(action);
                    }
                    false => dropped_renames += 1,
                }
                continue;
            }
            AgentAction::GenerateArt { n, .. } => {
                if images + *n > MAX_ART_IMAGES {
                    dropped_images += *n;
                    continue;
                }
                images += *n;
            }
            AgentAction::CreateCard { art, .. } if changes < MAX_ACTIONS => {
                art.retain(|&n| match images + n > MAX_ART_IMAGES {
                    true => {
                        dropped_images += n;
                        false
                    }
                    false => {
                        images += n;
                        true
                    }
                });
            }
            _ => {}
        }
        if !matches!(action, AgentAction::Open(_) | AgentAction::GenerateArt { .. }) {
            if changes >= MAX_ACTIONS {
                dropped += 1;
                continue;
            }
            changes += 1;
        }
        kept.push(action);
    }
    reply.actions = kept;
    if dropped > 0 {
        reply.cut_off = Some(changes + dropped);
        reply.errors.push(format!(
            "The agent asked for more than {MAX_ACTIONS} changes in one reply; the other {dropped} weren't made"
        ));
    }
    if dropped_images > 0 {
        reply.errors.push(format!(
            "The agent asked for more than {MAX_ART_IMAGES} images in one reply; the other {dropped_images} weren't made"
        ));
    }
    if dropped_renames > 0 {
        let max = super::rename::MAX_RENAMES;
        reply.errors.push(format!(
            "The agent asked for more than {max} renames in one reply; the other {dropped_renames} weren't made"
        ));
    }
}

/// One batch's caps, as [`cost`] counts against them.
const CAPS: [usize; 4] = [BATCH_WRITES, MAX_ART_IMAGES as usize, super::lore::BATCH_LORE, super::print::BATCH_PRINT];

/// What `action` counts against each of [`CAPS`]: a new card is a card
/// write and its art's images.
fn cost(action: &AgentAction) -> [usize; 4] {
    match action {
        AgentAction::CreateCard { art, .. } => [1, art.iter().sum::<u32>() as usize, 0, 0],
        AgentAction::UpdateCard { .. } => [1, 0, 0, 0],
        AgentAction::GenerateArt { n, .. } => [0, *n as usize, 0, 0],
        AgentAction::WriteLore { .. } => [0, 0, 1, 0],
        AgentAction::UpdateCardType { .. } | AgentAction::PrintFiles(_) | AgentAction::RestoreArchived { .. } => {
            [0, 0, 0, 1]
        }
        // Renames always fit ([`batches`] puts them in the last batch), and
        // so do decks: an answer's are small files, written as one step.
        AgentAction::Open(_) | AgentAction::Rename { .. } | AgentAction::Play(_) => [0; 4],
    }
}

/// The first batch of `actions` the panel writes at once, in their order,
/// and the rest: at most [`BATCH_WRITES`] card writes, [`MAX_ART_IMAGES`]
/// images (a new card's art too), [`super::lore::BATCH_LORE`] lore pages
/// and [`super::print::BATCH_PRINT`] print actions (opening a card and
/// renames always fit). A new card and its art are one action, so they always come in
/// the same batch. Once an action waits, the later actions of its kinds
/// wait too, so each kind keeps its order; each action fits in a batch of
/// its own, so every batch makes progress.
pub fn batch(actions: Vec<AgentAction>) -> (Vec<AgentAction>, Vec<AgentAction>) {
    let (mut used, mut closed) = ([0; 4], [false; 4]);
    let (mut now, mut later) = (Vec::new(), Vec::new());
    for action in actions {
        let cost = cost(&action);
        let first = now.is_empty();
        let fits = first || (0..CAPS.len()).all(|k| cost[k] == 0 || (!closed[k] && used[k] + cost[k] <= CAPS[k]));
        for k in (0..CAPS.len()).filter(|&k| cost[k] > 0) {
            match fits {
                true => used[k] += cost[k],
                false => closed[k] = true,
            }
        }
        match fits {
            true => now.push(action),
            false => later.push(action),
        }
    }
    (now, later)
}

/// `actions` in batches ([`batch`]), first to last. The renames all go
/// in the last batch, made together after every other change of the
/// answer ([`super::rename::order`]); the batches before name the files
/// as they are until then.
pub fn batches(actions: Vec<AgentAction>) -> Vec<Vec<AgentAction>> {
    let (renames, mut actions): (Vec<_>, Vec<_>) =
        actions.into_iter().partition(|action| matches!(action, AgentAction::Rename { .. }));
    let mut out = Vec::new();
    while !actions.is_empty() {
        let (now, later) = batch(actions);
        out.push(now);
        actions = later;
    }
    if renames.is_empty() {
        return out;
    }
    let back = super::rename::back_map(&renames);
    let last = out.len().saturating_sub(1);
    for action in out[..last].iter_mut().flatten() {
        super::rename::repath(action, &|path| back.get(path).cloned());
    }
    match out.last_mut() {
        Some(batch) => batch.extend(renames),
        None => out.push(renames),
    }
    out
}

/// Applies `action` (a set_fields, update_card or copy_art on the card the
/// answer's create_card `create` makes) to that card, `new` (its
/// [`AgentAction::CreateCard`]), so it is written as the answer left it.
fn edit_new_card(
    context: &AgentContext,
    renames: &super::rename::Renames,
    action: &Value,
    create: usize,
    new: &mut AgentAction,
    errors: &mut Vec<String>,
) -> anyhow::Result<()> {
    let AgentAction::CreateCard { card, .. } = new else { return Ok(()) };
    if action.get("type").and_then(Value::as_str) == Some("copy_art") {
        let from = action.get("from").and_then(Value::as_str).unwrap_or_default();
        card.art = Some(new_cards::art_source(context, renames, from)?);
        return Ok(());
    }
    // The card as a file of its own, which no file on disk is.
    let path = folders::cards_dir(&context.root).join(format!(".new-card-{create}.toml"));
    let edits = Edits::from([(path.clone(), card.to_toml())]);
    if let Some(AgentAction::UpdateCard { text, .. }) =
        parse_action(context, &edits, renames, Some(&path), action, errors)?
    {
        **card = Card::from_toml(&text)?;
    }
    Ok(())
}

/// The order to read `len` actions in: as given, except that an action on
/// a new card (`on_new`) comes just after its card's create_card.
fn reading_order(len: usize, on_new: &BTreeMap<usize, usize>) -> Vec<usize> {
    let mut order = Vec::with_capacity(len);
    for ix in (0..len).filter(|ix| !on_new.contains_key(ix)) {
        order.push(ix);
        order.extend(on_new.iter().filter(|(_, create)| **create == ix).map(|(art, _)| *art));
    }
    order
}

/// The texts the reply's earlier actions gave card files.
type Edits = std::collections::HashMap<PathBuf, String>;

/// One action, checked; `renames` resolves card names (the old one or the
/// new one of a card the answer renames) to the files as they are now.
/// With `new_card`, the action is on a card the answer creates, held in
/// `edits` at that (unwritten) path.
/// A field the action can't set while its others can (a translated
/// art_prompt, [`untranslated`]) goes in `errors`, and the rest applies.
fn parse_action(
    context: &AgentContext,
    edits: &Edits,
    renames: &super::rename::Renames,
    new_card: Option<&Path>,
    action: &Value,
    errors: &mut Vec<String>,
) -> anyhow::Result<Option<AgentAction>> {
    let kind = action.get("type").and_then(Value::as_str).unwrap_or_default();
    let filename = action.get("filename").and_then(Value::as_str).unwrap_or_default();
    let toml = action.get("toml").and_then(Value::as_str);
    let card_path = |context: &AgentContext, filename: &str| match new_card {
        Some(path) => Ok(path.to_path_buf()),
        None => renames.card_path(context, filename),
    };
    match kind {
        "create_card" => {
            let toml = toml.ok_or_else(|| anyhow!("create_card without toml"))?;
            // A translated art_prompt (or another field that isn't printed)
            // is left out, as for update_card ([`untranslated`]).
            let mut table: toml::Table =
                toml.parse().with_context(|| format!("The new card {filename} isn't valid TOML"))?;
            let refused = drop_untranslated(&mut table);
            errors.extend(refused.iter().map(|err| format!("create_card {filename}: {err}")));
            let text = match refused.is_empty() {
                true => toml.to_string(),
                false => toml::to_string(&table)?,
            };
            let mut card =
                Card::from_toml(&text).with_context(|| format!("The new card {filename} isn't valid TOML"))?;
            if card.name.trim().is_empty() {
                bail!("The new card {filename} has no name");
            }
            // Art only in the set's art folder: another path is dropped, and
            // the card gets a placeholder of its own.
            if let Some(art) = card.art.take_if(|art| !in_art_folder(art)) {
                errors.push(format!("create_card {filename}: {}", outside_art(&art)));
            }
            if let Some(art) = art_leaving("", &card.to_toml()) {
                bail!("create_card {filename}: {}", outside_art(&art));
            }
            add_placeholder_art(&context.root, &mut card);
            Ok(Some(AgentAction::CreateCard {
                card: Box::new(card),
                art: Vec::new(),
                folder: String::new(),
                from: None,
            }))
        }
        "update_card" => {
            let path = card_path(context, filename)?;
            let toml = toml.ok_or_else(|| anyhow!("update_card {filename} without toml"))?;
            let mut new: toml::Table =
                toml.parse().with_context(|| format!("The new text for {filename} isn't valid TOML"))?;
            let refused = drop_untranslated(&mut new);
            errors.extend(refused.iter().map(|err| format!("update_card {filename}: {err}")));
            // Nothing left to change: the file stays as it is.
            if new.is_empty() && !refused.is_empty() {
                return Ok(None);
            }
            let current = current_text(context, edits, &path)?;
            let face = target_face(action, &current, filename)?;
            // The new text may hold only the fields that change (`auto_reminder
            // = true`): it's checked as a card once merged, not alone.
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
                // A file that doesn't parse now is replaced whole, so the new
                // text must be a whole card.
                Err(_) if face == 0 => {
                    // Without what was refused, when anything was.
                    let toml = match refused.is_empty() {
                        true => toml.to_string(),
                        false => toml::to_string(&new)?,
                    };
                    Card::from_toml(&toml)
                        .with_context(|| format!("The new text for {filename} isn't a valid card"))?;
                    format!("{}\n", toml.trim_end())
                }
                Err(_) => bail!("{filename} doesn't parse now, so its face can't be updated"),
            };
            if let Some(art) = art_leaving(&current, &text) {
                bail!("update_card {filename}: {}; the card wasn't changed", outside_art(&art));
            }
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
                // A dotted key is a field in a table: `lang.sv.name` in the
                // face's `[lang.sv]` (`[faces.lang.sv]`), made if missing.
                if key.contains('.') {
                    // Only the printed fields are translated.
                    if let Some(err) = untranslated(key).filter(|_| !is_blank(value)) {
                        errors.push(format!("set_fields {filename}: {err}"));
                        continue;
                    }
                    set_dotted(table, key, value).with_context(|| format!("set_fields {filename}: {key}"))?;
                    continue;
                }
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
                // Other true/false fields (`auto_reminder`) stay booleans, not
                // the text "true".
                if let Value::Bool(on) = value {
                    card::face_edit::set_value(table, key, *on);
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
            if let Some(art) = art_leaving(&current, &text) {
                bail!("set_fields {filename}: {}; the card wasn't changed", outside_art(&art));
            }
            Ok(changed(context, edits, path, text))
        }
        "open" => Ok(Some(AgentAction::Open(card_path(context, filename)?))),
        "create_lore" | "update_lore" => {
            // A page the answer renames, by its new name: the page as it is now.
            let path = action.get("path").and_then(Value::as_str).unwrap_or_default();
            match renames.lore_by_new_name(context, path) {
                Some(now) => {
                    let mut action = action.clone();
                    action["path"] = Value::String(now);
                    super::lore::parse_action(context, kind, &action)
                }
                None => super::lore::parse_action(context, kind, action),
            }
        }
        "create_art_style" => super::art_style::parse_action(context, action),
        "update_art_style" => super::art_style::parse_update(context, action),
        "create_keyword" | "update_keyword" => super::keyword::parse_action(context, kind, action),
        "restore_archived" => super::archived::parse_action(context, action),
        "generate_art" => {
            let path = card_path(context, filename)?;
            Ok(Some(AgentAction::GenerateArt { path, n: art_count(action, filename)? }))
        }
        // Another card's art (or an image) shown on this card: the app copies
        // it to the card's own art when it writes the change.
        "copy_art" => {
            let to = action.get("to").and_then(Value::as_str).unwrap_or_default();
            let path = card_path(context, to)?;
            let from = action.get("from").and_then(Value::as_str).unwrap_or_default();
            let art = super::new_cards::art_source(context, renames, from)?;
            let current = current_text(context, edits, &path)?;
            let face = target_face(action, &current, to)?;
            let mut doc: toml_edit::DocumentMut =
                current.parse().with_context(|| format!("{to} doesn't parse now, so its art can't be set"))?;
            card::face_edit::set_value(card::face_edit::table_mut(&mut doc, face)?, "art", art);
            Ok(changed(context, edits, path, doc.to_string()))
        }
        "" => bail!("The agent asked for an action without a type"),
        other => bail!("The agent asked for an action the app doesn't have: {other}"),
    }
}

/// Sets the dotted `key` (`lang.sv.rules_text`) of a face's `table` to a
/// set_fields value: a string (`""` or null takes it out, and a table it
/// leaves empty), a boolean or a number.
fn set_dotted(table: &mut toml_edit::Table, key: &str, value: &Value) -> anyhow::Result<()> {
    match value {
        Value::Null => drop(card::face_edit::remove_path(table, key)),
        Value::String(text) if text.is_empty() => drop(card::face_edit::remove_path(table, key)),
        Value::String(text) => card::face_edit::set_path(table, key, text.as_str())?,
        Value::Bool(on) => card::face_edit::set_path(table, key, *on)?,
        Value::Number(n) if n.is_i64() => card::face_edit::set_path(table, key, n.as_i64().unwrap_or_default())?,
        other => card::face_edit::set_path(table, key, other.to_string())?,
    }
    Ok(())
}

/// Why the dotted `key` (`lang.sv.art_prompt`) can't be set, when it is a
/// translation's field that isn't one of [`card::lang::FIELDS`]: only the
/// fields printed on the card are translated; the rest (the art prompt,
/// for the image model, in English) have one version, the card's own field.
fn untranslated(key: &str) -> Option<String> {
    let mut parts = key.split('.').skip_while(|part| *part == "faces");
    let (Some("lang"), Some(_), Some(field)) = (parts.next(), parts.next(), parts.next()) else {
        return None;
    };
    if card::lang::FIELDS.contains(&field) {
        return None;
    }
    let why = match field {
        "art_prompt" => "art_prompt stays English, for the image model".to_string(),
        field => format!("{field} has one version, in the card's own field"),
    };
    let (last, rest) = card::lang::FIELDS.split_last()?;
    Some(format!("{key} isn't translated: only {} and {last} are printed ({why})", rest.join(", ")))
}

/// Whether a set_fields value takes its field out (`""` or null).
fn is_blank(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::String(text) => text.trim().is_empty(),
        _ => false,
    }
}

/// Takes out of an update_card's `new` fields each `[lang.*]` field (a
/// face's `[faces.lang.*]` too) that isn't translated ([`untranslated`]),
/// and a table it leaves empty (so the card's own stays); the errors of
/// those that held text.
fn drop_untranslated(new: &mut toml::Table) -> Vec<String> {
    let mut errors = Vec::new();
    drop_untranslated_in(new, "", &mut errors);
    if let Some(faces) = new.get_mut("faces").and_then(toml::Value::as_array_mut) {
        for face in faces.iter_mut().filter_map(toml::Value::as_table_mut) {
            drop_untranslated_in(face, "faces.", &mut errors);
        }
    }
    errors
}

/// [`drop_untranslated`] in one face's `table`, its keys after `prefix`.
fn drop_untranslated_in(table: &mut toml::Table, prefix: &str, errors: &mut Vec<String>) {
    let Some(langs) = table.get_mut("lang").and_then(toml::Value::as_table_mut) else {
        return;
    };
    for (code, lang) in langs.iter_mut() {
        let Some(lang) = lang.as_table_mut() else {
            continue;
        };
        let fields: Vec<String> = lang.keys().cloned().collect();
        for field in fields {
            let Some(err) = untranslated(&format!("{prefix}lang.{code}.{field}")) else {
                continue;
            };
            let blank =
                lang.remove(&field).is_some_and(|value| value.as_str().is_some_and(|text| text.trim().is_empty()));
            if !blank {
                errors.push(err);
            }
        }
    }
    langs.retain(|_, lang| lang.as_table().is_none_or(|lang| !lang.is_empty()));
    if langs.is_empty() {
        table.remove("lang");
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

/// `new`'s fields over `table`'s: "" removes a field, `faces` merges
/// face by face (a face left out, or a field left out of one, is kept).
/// A supplied `art_prompt` replaces the whole value, whether text or a list.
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
/// `card/x.toml` are all `x.toml`; `red/x.toml` is in the subfolder
/// `red/`). Only paths inside the card folder are allowed (no `..`, no
/// hidden parts), so an answer can't write elsewhere.
pub(super) fn card_file_name(filename: &str) -> anyhow::Result<String> {
    let name = filename.trim();
    let name = folders::strip_cards_dir(name).unwrap_or(name);
    if name.is_empty() || name.contains('\\') || name.split('/').any(|part| part.is_empty() || part.starts_with('.')) {
        bail!("“{filename}” isn't a card file name");
    }
    Ok(if name.ends_with(".toml") { name.to_string() } else { format!("{name}.toml") })
}

/// Puts `action`'s text into an earlier action of `actions` writing the
/// same card or lore page, if there is one: a later write replaces the
/// earlier, in its place. False for other actions, or none earlier.
fn merge_into_earlier(actions: &mut [AgentAction], action: &AgentAction) -> bool {
    let earlier = actions.iter_mut().find_map(|earlier| match (earlier, action) {
        (AgentAction::UpdateCard { path, text }, AgentAction::UpdateCard { path: later, .. })
        | (AgentAction::WriteLore { path, text }, AgentAction::WriteLore { path: later, .. })
            if path == later =>
        {
            Some(text)
        }
        _ => None,
    });
    match (earlier, action) {
        (Some(earlier), AgentAction::UpdateCard { text, .. } | AgentAction::WriteLore { text, .. }) => {
            *earlier = text.clone();
            true
        }
        _ => false,
    }
}

/// The existing card file named `filename` in the card folder
/// ([`card_file_name`]), or, for a plain name, the one card in a subfolder
/// with that name ([`card::card_ids`]), else the one card whose file or
/// card name it is with accents folded ([`new_cards::folded_match`]).
pub(super) fn card_path(context: &AgentContext, filename: &str) -> anyhow::Result<PathBuf> {
    let file = card_file_name(filename)?;
    let path = folders::cards_dir(&context.root).join(&file);
    if path.exists() {
        return Ok(path);
    }
    match card::card_ids::lookup(&card::card_ids::ids(&context.root), &file) {
        card::card_ids::Lookup::Found(card) => Ok(card.path.clone()),
        card::card_ids::Lookup::Ambiguous(cards) => {
            let paths: Vec<String> = cards.iter().map(|card| format!("{}.toml", card.rel)).collect();
            bail!("{filename} is ambiguous: write {}", paths.join(" or "))
        }
        card::card_ids::Lookup::Missing => match new_cards::folded_match(context, filename) {
            Some(path) => Ok(path),
            None => Err(new_cards::NoCard(filename.to_string()).into()),
        },
    }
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
    // Never a file behind a link out of the set nobody allowed: the change
    // would put it into the set ([`super::linked::read_to_change`]).
    card::links::check_take(path)?;
    Ok(card::platform::read_text(path)?)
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

fn as_table(value: Option<&toml::Value>) -> Option<&toml::Table> {
    value.and_then(toml::Value::as_table)
}

/// [`field_changes`] of one table (`faces` aside), each line after `prefix`;
/// a table within it field by field (`lang.sv.name`).
fn table_changes(old: &toml::Table, new: &toml::Table, prefix: &str) -> Vec<String> {
    let show = |value: Option<&toml::Value>| match value {
        None => "—".to_string(),
        Some(toml::Value::String(text)) => shorten(&text.replace('\n', " / "), 36),
        Some(other) => shorten(&other.to_string(), 36),
    };
    let mut keys: Vec<&String> = new.keys().collect();
    keys.extend(old.keys().filter(|key| !new.contains_key(*key)));
    let empty = toml::Table::new();
    keys.into_iter()
        .filter(|key| *key != "faces" && old.get(*key) != new.get(*key))
        .flat_map(|key| match (as_table(old.get(key)), as_table(new.get(key))) {
            // A table's fields one by one: `lang.sv.name: — → Fespejare`.
            (Some(_), _) | (_, Some(_)) => {
                let (old, new) = (as_table(old.get(key)).unwrap_or(&empty), as_table(new.get(key)).unwrap_or(&empty));
                table_changes(old, new, &format!("{prefix}{key}."))
            }
            _ => vec![format!("{prefix}{key}: {} → {}", show(old.get(key)), show(new.get(key)))],
        })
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

/// Whether `art` names a file in the set's art folder (`card art/…`, or
/// an older set's `art/…`), the only art the agent may point a card at:
/// never a path that leaves the set ([`card::paths::is_inside`]).
fn in_art_folder(art: &str) -> bool {
    folders::strip_art_dir(art.trim()).is_some() && card::paths::is_inside(art.trim())
}

/// Why the art path `art` was refused, for the person and the model.
fn outside_art(art: &str) -> String {
    format!("art “{art}” isn't a file in the set's art folder, so it was left out")
}

/// An art path `new` (a card file's text) gives one of its faces that
/// `old` didn't have and that isn't in the art folder ([`in_art_folder`]):
/// the agent never points a card outside it. A path the card had already
/// (set by hand) stays.
fn art_leaving(old: &str, new: &str) -> Option<String> {
    let arts = |text: &str| -> Vec<String> {
        Card::from_toml(text)
            .map(|card| card.face_cards().into_iter().filter_map(|face| face.art).collect())
            .unwrap_or_default()
    };
    let had = arts(old);
    arts(new).into_iter().find(|art| !in_art_folder(art) && !had.contains(art))
}

/// Draws a placeholder at a new card's `art` path when there is no file
/// there yet (the workspace, writing a created card): only in the set's
/// art folder ([`in_art_folder`]).
pub fn draw_placeholder_art(root: &Path, card: &Card) {
    let art = card.art.as_deref().filter(|art| in_art_folder(art));
    let Some(target) = art.map(|art| root.join(art.trim())).filter(|target| !target.exists()) else {
        return;
    };
    if let Err(err) = art::write_placeholder(&target, &card.name, card.frame()) {
        eprintln!("couldn't draw placeholder art for {}: {err:#}", card.name);
    }
}

#[cfg(test)]
#[path = "actions_tests.rs"]
mod tests;
