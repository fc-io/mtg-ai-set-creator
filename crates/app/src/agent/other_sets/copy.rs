//! `copy_card_from_set`: another set's card brought into the open set
//! (`docs/agent.md`, "Other sets").
//!
//! ```json
//! {"type": "copy_card_from_set", "set": "SWE", "card": "giant_of_hesterslid",
//!  "as": "Giant of the Fells", "with_art": true, "with_keywords": false, "with_style": false}
//! ```
//!
//! Before the answer's actions are read, each becomes a `create_card` of
//! the card's TOML ([`expand`]), so the answer's other actions find it by
//! its file or name in the same answer, as any new card
//! ([`super::super::new_cards`]). The copy leaves out what belongs to the
//! other set: its `art` and art versions (`with_art`, the default, copies
//! the image the card shows as the new card's own art when it is written:
//! [`CopiedFrom::art`]), its collector number (the new card gets the next
//! after the set's highest, [`super::super::numbers`]), its flag, part
//! overrides and lore links to pages this set doesn't have. Its `[lang.*]`
//! translations come along. A set keyword it uses that this set doesn't
//! have is noted, or copied with `with_keywords`; an art style this set
//! doesn't have is dropped (it draws in the set's default), or copied with
//! `with_style`. The other set is only read.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::{Context as _, anyhow, bail};
use card::keywords::files as keyword_files;
use card::{Card, art_versions, folders, project};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{OtherSet, find, find_card, read_inside, safe_path};
use crate::agent::print::PrintChange;
use crate::agent::{AgentAction, AgentContext};

/// Where a new card was copied from, with what the workspace copies when it
/// writes it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CopiedFrom {
    /// The other set's code (or name): "SWE".
    pub set: String,
    /// The card's name there.
    pub card: String,
    /// The image the card shows there, to copy as the new card's own art.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub art: Option<PathBuf>,
    /// What the copy left out or needs: "uses Stonecast, which this set
    /// doesn't have".
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

impl CopiedFrom {
    /// The chip's lines: "Giant of Hesterslid from SWE", then the notes.
    pub fn changes(&self) -> Vec<String> {
        std::iter::once(format!("{} from {}", self.card, self.set)).chain(self.notes.iter().cloned()).collect()
    }
}

/// A copy worked out: where it came from and the keyword and style files
/// it brings along.
pub(in crate::agent) struct Plan {
    from: CopiedFrom,
    writes: Vec<PrintChange>,
}

/// Turns each `copy_card_from_set` of `actions` into the `create_card` of
/// its copy, in place; one that can't be made goes in `errors` and out of
/// `actions`. The plans of the copies, by their index in `actions`.
pub(in crate::agent) fn expand(
    context: &AgentContext,
    actions: &mut Vec<Value>,
    errors: &mut Vec<String>,
) -> BTreeMap<usize, Plan> {
    let mut plans = BTreeMap::new();
    let mut brought = BTreeSet::new();
    let mut out = Vec::with_capacity(actions.len());
    for action in std::mem::take(actions) {
        if action.get("type").and_then(Value::as_str) != Some("copy_card_from_set") {
            out.push(action);
            continue;
        }
        match plan(context, &action, &mut brought) {
            Ok((create, plan)) => {
                plans.insert(out.len(), plan);
                out.push(create);
            }
            Err(err) => errors.push(format!("copy_card_from_set: {err:#}")),
        }
    }
    *actions = out;
    plans
}

/// Gives each copy's [`AgentAction::CreateCard`] (made from the
/// `create_card` at its index, `made`: index → its place in `actions`) its
/// [`CopiedFrom`], and the files it brings along after it.
pub(in crate::agent) fn attach(
    actions: &mut Vec<AgentAction>,
    made: &BTreeMap<usize, usize>,
    plans: BTreeMap<usize, Plan>,
) {
    let mut inserts: Vec<(usize, Vec<PrintChange>)> = Vec::new();
    for (ix, plan) in plans {
        let Some(&at) = made.get(&ix) else { continue };
        if let Some(AgentAction::CreateCard { from, .. }) = actions.get_mut(at) {
            *from = Some(Box::new(plan.from));
            inserts.push((at, plan.writes));
        }
    }
    inserts.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
    for (at, writes) in inserts {
        for (n, change) in writes.into_iter().enumerate() {
            actions.insert(at + 1 + n, AgentAction::PrintFiles(change));
        }
    }
}

/// A flag of the action: `key`'s boolean, else `default`.
fn flag(action: &Value, key: &str, default: bool) -> bool {
    action.get(key).and_then(Value::as_bool).unwrap_or(default)
}

/// The `create_card` of one copy and its plan. `brought`: the keywords and
/// styles earlier copies of the answer bring already.
fn plan(context: &AgentContext, action: &Value, brought: &mut BTreeSet<String>) -> anyhow::Result<(Value, Plan)> {
    let field = |key: &str| action.get(key).and_then(Value::as_str).unwrap_or_default().trim().to_string();
    let set = find(&context.other_sets, &field("set"))?;
    let wanted = field("card");
    if wanted.is_empty() {
        bail!("no card named (\"card\": its file or name in {})", set.key());
    }
    let (file, card) = find_card(set, &wanted)?;
    let path = folders::cards_dir(&set.root).join(&file);
    let text = read_inside(&set.root, &path).ok_or_else(|| anyhow!("{} {file} can't be read", set.key()))?;
    let mut doc: toml_edit::DocumentMut =
        text.parse().with_context(|| format!("{} {file} doesn't parse", set.key()))?;
    let mut from = CopiedFrom { set: set.key().to_string(), card: card.name.clone(), ..Default::default() };
    // What belongs to the other set's files and numbering.
    for key in
        ["art", "printed_art", "card_image", "parts", "collector_number", card::magic_set::ID, card::flags::FIELD]
    {
        doc.remove(key);
    }
    if let Some(faces) = doc.get_mut("faces").and_then(|faces| faces.as_array_of_tables_mut()) {
        for face in faces.iter_mut() {
            for key in ["art", "printed_art", "card_image", "parts", card::magic_set::ID] {
                face.remove(key);
            }
        }
    }
    if crate::magic_set::warn_of_copy(&set.root, &context.root) {
        from.notes.push(
            "a real Magic card: its text and art are Wizards of the Coast's, so take it out before sharing this set"
                .to_owned(),
        );
    }
    let renamed = field("as");
    if !renamed.is_empty() {
        doc["name"] = toml_edit::value(renamed.clone());
        // Its translated names were the old name's.
        if let Some(langs) = doc.get_mut("lang").and_then(|lang| lang.as_table_like_mut()) {
            for (_, lang) in langs.iter_mut() {
                if let Some(lang) = lang.as_table_like_mut() {
                    lang.remove("name");
                }
            }
        }
        from.notes.push(format!("renamed {renamed}; its translated names left out"));
    }
    if flag(action, "with_art", true) {
        match art_source(set, &card) {
            Ok(Some(image)) => from.art = Some(image),
            Ok(None) => from.notes.push(format!("it has no art in {}, so it gets placeholder art", set.key())),
            Err(why) => from.notes.push(format!("its art isn't copied ({why}), so it gets placeholder art")),
        }
    }
    let mut writes = Vec::new();
    lore_links(context, &mut doc, &mut from);
    if let Some(change) =
        art_style(context, set, &card, &mut doc, flag(action, "with_style", false), &mut from, brought)
    {
        writes.push(change);
    }
    writes.extend(keywords(context, set, &card, flag(action, "with_keywords", false), &mut from, brought));
    let name = if renamed.is_empty() { card.name.clone() } else { renamed };
    let create = json!({
        "type": "create_card",
        "filename": format!("{}.toml", project::slug(&name)),
        "toml": doc.to_string(),
    });
    Ok((create, Plan { from, writes }))
}

/// The image `card` shows in `set` ([`art_versions::primary_art`]), when
/// it is an image file inside the set ([`safe_path`]); `None` when it shows
/// none, and why not when its art is somewhere it isn't copied from (behind
/// a link out of that set, allowed there or not), written out safely.
fn art_source(set: &OtherSet, card: &Card) -> Result<Option<PathBuf>, String> {
    let Some(rel) = art_versions::primary_art(&set.root, card) else { return Ok(None) };
    let path = safe_path(&set.root, &rel).map_err(|err| card::links::shown(&format!("{err:#}")))?;
    Ok((art_versions::is_image(&path) && path.is_file()).then_some(path))
}

/// Leaves out the card's lore links to pages this set doesn't have.
fn lore_links(context: &AgentContext, doc: &mut toml_edit::DocumentMut, from: &mut CopiedFrom) {
    let Some(links) = doc.get_mut("lore").and_then(|lore| lore.as_array_mut()) else { return };
    let lore = folders::lore_dir(&context.root);
    let before = links.len();
    links.retain(|link| link.as_str().is_some_and(|link| lore.join(format!("{link}.md")).is_file()));
    if links.len() < before {
        from.notes.push(format!("{} lore link(s) to pages this set doesn't have left out", before - links.len()));
    }
    if links.is_empty() {
        doc.remove("lore");
    }
}

/// The card's `art_style` when this set doesn't have it: copied (its file
/// in `set`'s art styles/) with `copy`, else dropped so the set's default
/// applies.
fn art_style(
    context: &AgentContext,
    set: &OtherSet,
    card: &Card,
    doc: &mut toml_edit::DocumentMut,
    copy: bool,
    from: &mut CopiedFrom,
    brought: &mut BTreeSet<String>,
) -> Option<PrintChange> {
    let id = card.art_style.as_deref().map(str::trim).filter(|id| !id.is_empty())?;
    let theirs = card::art_styles::find(&set.root, id)?;
    if card::art_styles::find(&context.root, id).is_some() || brought.contains(&format!("style:{id}")) {
        return None;
    }
    let file = theirs.path.as_deref().and_then(|path| Some((card::paths::try_rel(&set.root, path)?, path)));
    let text = file.and_then(|(rel, path)| Some((rel.clone(), read_inside(&set.root, path)?)));
    match (copy, text) {
        (true, Some((rel, text))) => {
            brought.insert(format!("style:{id}"));
            Some(PrintChange {
                title: format!("Copied art style: {} from {}", theirs.label(), set.key()),
                summary: vec![rel.clone()],
                writes: vec![(context.root.join(rel), Some(text))],
            })
        }
        _ => {
            doc.remove("art_style");
            from.notes.push(format!("its art style “{id}” isn't in this set, so it draws in the set's default"));
            None
        }
    }
}

/// The set keywords of `set` the card uses that this set doesn't have:
/// copied with `copy` (a keyword file each, at the same place in
/// keywords/), else noted.
fn keywords(
    context: &AgentContext,
    set: &OtherSet,
    card: &Card,
    copy: bool,
    from: &mut CopiedFrom,
    brought: &mut BTreeSet<String>,
) -> Vec<PrintChange> {
    let mut out = Vec::new();
    for entry in keyword_files::list(&set.root) {
        let name = entry.keyword.name.trim().to_string();
        if entry.error.is_some() || name.is_empty() || !card::keywords::preview::uses(card, &entry.keyword) {
            continue;
        }
        if keyword_files::find_by_name(&context.root, &name).is_some() || brought.contains(&format!("keyword:{name}")) {
            continue;
        }
        let text = read_inside(&set.root, &entry.path);
        match (copy, text, card::paths::try_rel(&set.root, &entry.path)) {
            (true, Some(text), Some(rel)) => {
                brought.insert(format!("keyword:{name}"));
                let path = free_keyword_path(&context.root, &rel, &name);
                out.push(PrintChange {
                    title: format!("Copied keyword: {name} from {}", set.key()),
                    summary: vec![card::paths::rel(&context.root, &path)],
                    writes: vec![(path, Some(text))],
                });
            }
            _ => from.notes.push(format!("uses {name}, which this set doesn't have")),
        }
    }
    out
}

/// Where a keyword file `rel` (`keywords/mechanics/stonecast.toml`) of
/// another set goes in the set at `root`: the same place, else a free name
/// beside it.
fn free_keyword_path(root: &Path, rel: &str, name: &str) -> PathBuf {
    let path = root.join(rel);
    match path.exists() || keyword_files::validate_path(rel).is_err() {
        true => keyword_files::free_path(&folders::keywords_dir(root), name),
        false => path,
    }
}

/// Copies a copied card's art ([`CopiedFrom::art`]) into the set at `root`
/// as the card's own (its first version, as [`art_versions::own_copy`]
/// names copies), and points `art` at it; the copy's path. Not when an
/// action of the answer gave the card other art that is there (`copy_art`).
pub fn copy_art(root: &Path, card: &mut Card, from: &CopiedFrom) -> anyhow::Result<Option<PathBuf>> {
    let Some(source) = from.art.as_deref().filter(|source| art_versions::is_image(source) && source.is_file()) else {
        return Ok(None);
    };
    if card.art.as_deref().is_some_and(|art| root.join(art).is_file()) {
        return Ok(None);
    }
    let own = Card { art: None, ..card.clone() };
    let number = art_versions::next_card_version(root, &own);
    let to = art_versions::copy_version_path(root, &own, number, Some(source));
    let target = root.join(&to);
    // Never through a link at the copy's name (`project::atomic_write_bytes`).
    std::fs::read(source)
        .and_then(|bytes| card::project::atomic_write_bytes(&target, &bytes))
        .with_context(|| format!("couldn't copy the art of {} to {to}", from.card))?;
    card.art = Some(to);
    Ok(Some(target))
}
