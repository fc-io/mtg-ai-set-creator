//! Carrying out an answer's actions on the set's files alone, without a
//! window: what `Workspace::apply_agent_batch` (`workspace/agent_apply.rs`)
//! does to the disk, minus tabs, art jobs and the history commit. The
//! eval runner ([`crate::agent_eval`]) writes answers with it; the
//! workspace shares its helpers ([`own_art`], [`own_art_text`]), so both
//! write a card the same way.
//!
//! Not carried out here: `Open` (no tabs) and `GenerateArt` (no art
//! backend; noted as asked for), and print files that archive a file
//! (noted as failed).

use std::path::{Path, PathBuf};

use anyhow::Context as _;
use card::{Card, art_versions, project as files};

use super::{AgentAction, Applied, rename};

/// What [`apply`] did.
#[derive(Debug, Default)]
pub struct Outcome {
    /// One chip per change, as the chat would show it.
    pub applied: Vec<Applied>,
    /// The actions that failed, a line each.
    pub failed: Vec<String>,
    /// The art the answer asked for, `(card file, images)`; nothing is drawn.
    pub art: Vec<(PathBuf, u32)>,
}

/// Writes `actions` into the set at `root`: renames first, then the rest
/// in order, as the workspace does ([`rename::order`]). An action that
/// fails is noted and the others still go.
pub fn apply(root: &Path, actions: Vec<AgentAction>) -> Outcome {
    let mut out = Outcome::default();
    // A Play library's decks and collections, all together.
    let (play, actions): (Vec<_>, Vec<_>) =
        actions.into_iter().partition(|action| matches!(action, AgentAction::Play(_)));
    apply_play(root, play, &mut out);
    let mut unmade = std::collections::HashMap::new();
    for step in rename::order(actions) {
        let mut action = match step {
            rename::Step::Renames(renames) => {
                unmade = apply_renames(root, renames, &mut out);
                continue;
            }
            rename::Step::Action(action) => action,
        };
        rename::repath(&mut action, &|path| unmade.get(path).cloned());
        if let Err(err) = apply_one(root, action, &mut out) {
            out.failed.push(format!("{err:#}"));
        }
    }
    out
}

/// An answer's changes to the decks and collections of the Play library at
/// `root`, every one or none (`card::play::Library::apply`).
fn apply_play(root: &Path, actions: Vec<AgentAction>, out: &mut Outcome) {
    let changes: Vec<_> = actions
        .into_iter()
        .filter_map(|action| match action {
            AgentAction::Play(edit) => Some(edit.change),
            _ => None,
        })
        .collect();
    if changes.is_empty() {
        return;
    }
    let done = card::play::Library::at(root).apply(&changes).unwrap_or_else(|halted| {
        out.failed.push(format!("{:#}", halted.error));
        halted.done
    });
    out.applied.extend(done.iter().map(|done| super::play::written::chip(root, done)));
}

fn apply_one(root: &Path, action: AgentAction, out: &mut Outcome) -> anyhow::Result<()> {
    match action {
        AgentAction::CreateCard { mut card, art, folder, from } => {
            let set_art = match &from {
                Some(from) => super::other_sets::copy::copy_art(root, &mut card, from)?,
                None => None,
            };
            let copied = own_art(root, &mut card, None)?;
            let path = files::create_card_in(root, &folder, &card)?;
            // Its placeholder art (its folder made as it is written), only
            // in the set's art folder.
            super::actions::draw_placeholder_art(root, &card);
            out.applied.push(Applied::new(if from.is_some() { "Copied" } else { "Created" }, path.clone()));
            out.applied.extend(set_art.into_iter().chain(copied).map(|copy| Applied::new("Copied", copy)));
            out.art.extend(art.into_iter().map(|n| (path.clone(), n)));
        }
        AgentAction::UpdateCard { path, text } => {
            let old = card::platform::read_text(&path)?;
            let text = card::rename::keep_art(root, &old, &text);
            let (text, copied) = own_art_text(root, &path, &old, text)?;
            files::atomic_write(&path, &text)?;
            let mut chip = Applied::new("Updated", path);
            chip.changes = super::actions::field_changes(&old, &text);
            chip.before = Some(old);
            out.applied.push(chip);
            out.applied.extend(copied.map(|copy| Applied::new("Copied", copy)));
        }
        AgentAction::WriteLore { path, text } => {
            // A page there that can't be read isn't a new one: never
            // replaced (nor deleted by Undo as one created).
            let old = card::platform::read_text_to_change(&path)?;
            if let Some(dir) = path.parent() {
                card::links::create_dir_all(dir)?;
            }
            files::atomic_write(&path, &text)?;
            let mut chip = Applied::new(if old.is_some() { "Updated" } else { "Created" }, path);
            chip.changes = match &old {
                Some(old) => super::lore::line_changes(old, &text),
                None => vec![format!("{} lines", text.lines().count())],
            };
            chip.before = old;
            out.applied.push(chip);
        }
        AgentAction::Step(edit) => match edit.step {
            super::set_step::SetStep::Comment { file, text } => {
                out.applied.push(super::set_step::write_comment(root, &file, &text)?)
            }
            super::set_step::SetStep::Write { file, text, .. } => {
                let path = root.join(&file);
                let before = card::platform::read_text_to_change(&path)?;
                files::atomic_write(&path, &text)?;
                let changes = super::set_step::changed(&file, before.as_deref().unwrap_or_default(), &text);
                out.applied.push(super::set_step::written(root, &file, before, text, changes));
            }
            super::set_step::SetStep::Archive { files: gone } => {
                for file in gone {
                    out.applied.push(super::set_step::archive(root, &file, &Default::default())?.0);
                }
            }
            super::set_step::SetStep::FixLints { files: cards, lints } => {
                let set = files::load_set(root)?;
                for file in cards {
                    let before = card::platform::read_text(&root.join(&file))?;
                    if let Some(chip) = super::set_lints::fix_card(root, &set, &file, &before, &lints)? {
                        files::atomic_write(&chip.path, chip.after.as_deref().unwrap_or(&before))?;
                        out.applied.push(chip);
                    }
                }
            }
        },
        AgentAction::UpdateCardType { path, before, text } => {
            use card::card_types::{Definition, edit};
            let file = card::paths::try_rel(root, &path).context("Not a set file")?;
            anyhow::ensure!(edit::existing(root, &file)? == path, "Invalid type file");
            anyhow::ensure!(std::fs::read_to_string(&path)? == before, "{file} changed since the suggestion");
            anyhow::ensure!(
                Definition::parse(&before)?.name == Definition::parse(&text)?.name,
                "Cannot rename a card type"
            );
            files::atomic_write(&path, &text)?;
            let mut chip = Applied::new("Updated", path);
            chip.before = Some(before);
            out.applied.push(chip);
        }
        AgentAction::PrintFiles(change) => {
            for (path, text) in change.writes {
                let Some(text) = text else {
                    out.failed.push(format!("{}: archiving isn't carried out headless", card::paths::rel(root, &path)));
                    continue;
                };
                let old = card::platform::read_text_to_change(&path)?;
                if let Some(dir) = path.parent() {
                    card::links::create_dir_all(dir)?;
                }
                files::atomic_write(&path, &text)?;
                let mut chip = Applied::new(if old.is_some() { "Updated" } else { "Created" }, path);
                chip.before = old;
                out.applied.push(chip);
            }
        }
        // The library's are written together ([`apply_play`]).
        AgentAction::Open(_) | AgentAction::Rename { .. } | AgentAction::Play(_) | AgentAction::Limited(_) => {}
        AgentAction::GenerateArt { path, n } => out.art.push((path, n)),
        AgentAction::RestoreArchived { id, .. } => {
            let archive = card::archive::Archive::new(root);
            let entry = archive.entry(&id).with_context(|| format!("{id} isn't in the archive any more"))?;
            let plan = archive.plan_restore(&entry, |file| std::fs::read_to_string(root.join(file)).ok());
            let path = archive.finish_restore(&plan).with_context(|| format!("Couldn't restore {}", entry.original))?;
            for (file, after) in &plan.fixes {
                files::atomic_write(&root.join(file), after)?;
            }
            out.applied.push(Applied::new("Restored", path));
        }
    }
    Ok(())
}

/// The renames, card files with their art and parts, then lore pages, and
/// the references in other files fixed up. Returns those not made, new
/// path → old, for the other actions to go to the file where it is.
fn apply_renames(
    root: &Path,
    renames: Vec<AgentAction>,
    out: &mut Outcome,
) -> std::collections::HashMap<PathBuf, PathBuf> {
    let renames: Vec<(PathBuf, PathBuf)> = renames
        .into_iter()
        .filter_map(|action| match action {
            AgentAction::Rename { from, to } => Some((from, to)),
            _ => None,
        })
        .collect();
    let mut unmade = std::collections::HashMap::new();
    if renames.is_empty() {
        return unmade;
    }
    let read = |path: &Path| std::fs::read_to_string(path).ok();
    let before = card::card_ids::ids(root);
    let cards_dir = card::folders::cards_dir(root);
    let (cards, pages): (Vec<_>, Vec<_>) = renames.into_iter().partition(|(from, _)| from.starts_with(&cards_dir));
    let mut moves = Vec::new();
    let mut fail = |from: &Path, to: &Path, why: String, out: &mut Outcome| {
        out.failed.push(format!("rename {}: {why}", card::paths::rel(root, from)));
        unmade.insert(to.to_path_buf(), from.to_path_buf());
    };
    for plan in card::rename::plan(root, &cards, &read) {
        match plan.apply() {
            Ok(moved) => {
                let mut chip = Applied::new("Renamed", plan.to.clone());
                chip.moved = moved.clone();
                out.applied.push(chip);
                moves.extend(moved);
            }
            Err(err) => fail(&plan.from, &plan.to, err.to_string(), out),
        }
    }
    for (from, to) in pages {
        if to.exists() {
            fail(&from, &to, "its new name is taken".into(), out);
            continue;
        }
        match card::moves::move_path(&from, &to) {
            Ok(()) => {
                let mut chip = Applied::new("Renamed", to.clone());
                chip.moved = vec![(from.clone(), to.clone())];
                out.applied.push(chip);
                moves.push((from, to));
            }
            Err(err) => fail(&from, &to, err.to_string(), out),
        }
    }
    let fixups = card::moves::fixups(root, &moves, &before, &read);
    for (path, text) in &fixups.texts {
        if let Err(err) = files::atomic_write(path, text) {
            out.failed.push(format!("{}: {err}", card::paths::rel(root, path)));
        }
    }
    card::reviews::follow_ids(root, &fixups.card_ids);
    unmade
}

/// Copies the image the new card's `art` names to the card's own art, when
/// it is another card's ([`art_versions::own_copy`]: the agent reusing a
/// card's image), and points `art` at the copy: the copy's path. So each
/// card owns its art: its versions go beside its own, and Undo archives
/// the copy (its "Copied" chip).
pub fn own_art(root: &Path, card: &mut Card, file: Option<&Path>) -> anyhow::Result<Option<PathBuf>> {
    let Some((from, to)) = art_versions::own_copy(root, card, file) else {
        return Ok(None);
    };
    let target = root.join(&to);
    // Written as a new file renamed into place: never through a link at
    // the copy's name, which a set from someone else can bring.
    std::fs::read(root.join(&from))
        .and_then(|bytes| card::project::atomic_write_bytes(&target, &bytes))
        .with_context(|| format!("couldn't copy {from} to {to}"))?;
    card.art = Some(to);
    Ok(Some(target))
}

/// [`own_art`] for an update to the card file at `path` from `old` to
/// `text`, when it changes the card's `art`: the text pointing at the copy.
pub fn own_art_text(root: &Path, path: &Path, old: &str, text: String) -> anyhow::Result<(String, Option<PathBuf>)> {
    let Ok(mut card) = Card::from_toml(&text) else {
        return Ok((text, None));
    };
    if Card::from_toml(old).is_ok_and(|old| old.art == card.art) {
        return Ok((text, None));
    }
    match own_art(root, &mut card, Some(path))? {
        Some(copy) => Ok((files::set_string_field(&text, "art", card.art.as_deref().unwrap_or_default()), Some(copy))),
        None => Ok((text, None)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANGEL: &str = "name = \"Serra Angel\"\nmana_cost = \"{3}{W}{W}\"\ntype_line = \"Creature — Angel\"\nrules_text = \"Flying, vigilance\"\npower = \"4\"\ntoughness = \"4\"\n";

    fn set() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("set.toml"), "name = \"Test\"\ncode = \"TST\"\n").unwrap();
        std::fs::create_dir_all(dir.path().join("card")).unwrap();
        std::fs::write(dir.path().join("card/serra_angel.toml"), ANGEL).unwrap();
        dir
    }

    #[test]
    fn writes_creates_updates_lore_and_renames_without_a_window() {
        let dir = set();
        let root = dir.path();
        let context = super::super::AgentContext {
            root: root.to_path_buf(),
            set: card::project::load_set(root).unwrap(),
            cards: vec![(root.join("card/serra_angel.toml"), Card::from_toml(ANGEL).unwrap())],
            ..Default::default()
        };
        let answer = r##"Done.
```actions
{"actions": [
  {"type": "create_card", "filename": "ember_hound.toml", "toml": "name = \"Ember Hound\"\nmana_cost = \"{1}{R}\"\ntype_line = \"Creature — Dog\"\npower = \"2\"\ntoughness = \"1\"\n"},
  {"type": "set_fields", "filename": "serra_angel.toml", "fields": {"flavor_text": "Wings at dawn."}},
  {"type": "generate_art", "filename": "ember_hound.toml", "n": 2},
  {"type": "create_lore", "path": "places/forge.md", "markdown": "# The Forge\n"},
  {"type": "rename_card", "filename": "serra_angel.toml", "to": "dawn_angel.toml"}
]}
```"##;
        let reply = super::super::actions::parse_reply(&context, answer);
        assert!(reply.errors.is_empty(), "{:?}", reply.errors);
        let out = apply(root, reply.actions);
        assert!(out.failed.is_empty(), "{:?}", out.failed);
        assert!(root.join("card/ember_hound.toml").is_file());
        let angel = std::fs::read_to_string(root.join("card/dawn_angel.toml")).unwrap();
        assert!(angel.contains("Wings at dawn."), "{angel}");
        assert!(!root.join("card/serra_angel.toml").exists());
        assert!(root.join("lore/places/forge.md").is_file());
        assert_eq!(out.art, vec![(root.join("card/ember_hound.toml"), 2)]);
        let verbs: Vec<_> = out.applied.iter().map(|chip| chip.verb).collect();
        assert!(verbs.contains(&"Renamed") && verbs.contains(&"Created") && verbs.contains(&"Updated"), "{verbs:?}");
    }

    /// A card or lore page there that can't be read (here saved as
    /// Latin-1) is never written over: what the agent made of it would
    /// replace what nobody saw, and Undo would put back nothing or delete
    /// the page as one it made.
    #[test]
    fn a_file_that_cant_be_read_is_never_written_over() {
        let dir = set();
        let root = dir.path();
        let (card, page) = (root.join("card/serra_angel.toml"), root.join("lore/world.md"));
        let latin1 = b"name = \"Serra Angel\"\nflavor_text = \"Bj\xe4ra\"\n".to_vec();
        std::fs::write(&card, &latin1).unwrap();
        std::fs::create_dir_all(root.join("lore")).unwrap();
        std::fs::write(&page, b"# The World\n\nBj\xe4ra.\n").unwrap();
        let out = apply(
            root,
            vec![
                AgentAction::UpdateCard { path: card.clone(), text: ANGEL.to_string() },
                AgentAction::WriteLore { path: page.clone(), text: "# The World\n\nRewritten.\n".to_string() },
            ],
        );
        assert!(out.applied.is_empty(), "{:?}", out.applied);
        assert_eq!(out.failed.len(), 2, "{:?}", out.failed);
        assert_eq!(std::fs::read(&card).unwrap(), latin1);
        assert_eq!(std::fs::read(&page).unwrap(), b"# The World\n\nBj\xe4ra.\n");
    }
}
