//! Carrying out an agent answer's actions: writing its new cards,
//! updates, lore, print files and renames, starting its art, and its
//! history commit, marked with who asked and which AI (`crate::attribution`;
//! `docs/agent.md`, "Applied changes").

use std::path::{Path, PathBuf};

use anyhow::Context as _;
use card::attribution::AgentMark;
use card::{Card, art_versions, project as files};
use gpui_kit::*;

use super::{Workspace, history};
use crate::agent::{AgentAction, Applied};

impl Workspace {
    /// Carries out what the agent's reply asks for, and says what it did;
    /// its history commit carries `mark` (who asked, which AI).
    pub fn apply_agent_actions(
        &mut self,
        actions: Vec<AgentAction>,
        mark: &AgentMark,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<Vec<Applied>> {
        self.apply_agent_batch(actions, true, mark, window, cx)
    }

    /// [`Self::apply_agent_actions`], opening the first card and lore page
    /// only when `open` (a big answer's later batches open none).
    pub fn apply_agent_batch(
        &mut self,
        actions: Vec<AgentAction>,
        open: bool,
        mark: &AgentMark,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<Vec<Applied>> {
        let root = self.root(cx);
        let mut applied = Vec::new();
        let mut lore_opened = !open;
        // Whether a file came: the tree's search index is read again once, after the last.
        let mut created = false;
        // The new cards whose placeholder art is drawn, after the loop.
        let mut placeholders = Vec::new();
        // The first card made, changed or given art opens; the rest are
        // chips, as lore pages are (a tab for each of a dozen new cards
        // would crowd the tabs and slow every change after).
        let mut card_opened = !open;
        // With renames: the changes to files first, by their old paths,
        // then the renames together, then new cards, art and tabs.
        let mut unmade = std::collections::HashMap::new();
        for step in crate::agent::rename::order(actions) {
            let mut action = match step {
                crate::agent::rename::Step::Renames(renames) => {
                    unmade = self.apply_agent_renames(renames, &mut applied, window, cx);
                    continue;
                }
                crate::agent::rename::Step::Action(action) => action,
            };
            crate::agent::rename::repath(&mut action, &|path| unmade.get(path).cloned());
            match action {
                AgentAction::CreateCard { mut card, art, folder, from } => {
                    // Another set's card brings the image it shows there.
                    let set_art = match &from {
                        Some(from) => crate::agent::other_sets::copy::copy_art(&root, &mut card, from)?,
                        None => None,
                    };
                    // Another card's art it shows becomes its own copy.
                    let copied = own_art(&root, &mut card, None)?;
                    let path = files::create_card_in(&root, &folder, &card)?;
                    self.agent_flag_note_on_disk(&root, &path, cx);
                    placeholders.push(card);
                    self.refresh_tree_rows(cx);
                    created = true;
                    if !std::mem::replace(&mut card_opened, true) {
                        self.open_path(path.clone(), window, cx);
                    }
                    match &from {
                        // "Copied card/giant.toml": Giant of Hesterslid from SWE.
                        Some(from) => {
                            let mut chip = Applied::new("Copied", path.clone());
                            chip.changes = from.changes();
                            applied.push(chip);
                        }
                        None => applied.push(Applied::new("Created", path.clone())),
                    }
                    applied.extend(set_art.into_iter().chain(copied).map(|copy| Applied::new("Copied", copy)));
                    // Its art, on the file it was written to.
                    for n in art {
                        applied.push(self.generate_agent_art(&path, n, false, window, cx)?);
                    }
                }
                AgentAction::UpdateCard { path, text } => {
                    let open = self.card_tab_for(&path, cx);
                    let old = match &open {
                        Some(tab) => tab.read(cx).text(cx),
                        None => std::fs::read_to_string(&path).unwrap_or_default(),
                    };
                    // Worked out before a rename moved its art: keeps it.
                    let text = self.agent_flag_note(&root, &path, card::rename::keep_art(&root, &old, &text), cx);
                    let (text, copied) = own_art_text(&root, &path, &old, text)?;
                    match open {
                        Some(tab) => tab.update(cx, |tab, cx| tab.set_text(&text, window, cx)),
                        None => files::atomic_write(&path, &text)?,
                    }
                    if !std::mem::replace(&mut card_opened, true) {
                        self.open_path(path.clone(), window, cx);
                    }
                    let mut chip = Applied::new("Updated", path);
                    chip.changes = crate::agent::actions::field_changes(&old, &text);
                    chip.before = Some(old);
                    applied.push(chip);
                    applied.extend(copied.map(|copy| Applied::new("Copied", copy)));
                }
                AgentAction::WriteLore { path, text } => {
                    // The first page written opens; the rest are chips.
                    applied.push(self.write_agent_lore(path, text, !lore_opened, window, cx)?);
                    lore_opened = true;
                    created = true;
                }
                AgentAction::UpdateCardType { path, before, text } => {
                    use card::card_types::{Definition, edit};
                    let file = card::paths::try_rel(&root, &path).context("Not a set file")?;
                    anyhow::ensure!(edit::existing(&root, &file)? == path, "Invalid type file");
                    anyhow::ensure!(
                        std::fs::read_to_string(&path)? == before
                            && self.current_text(&path, cx).as_ref() == Some(&before),
                        "{file} changed since the suggestion. Ask again."
                    );
                    let old = Definition::parse(&before)?;
                    let new = Definition::parse(&text)?;
                    anyhow::ensure!(old.name == new.name, "Cannot rename a card type");
                    // Cards can change between the request and a saved review.
                    if old.counter != new.counter {
                        let set = &self.project.read(cx).set;
                        for card in files::card_files(&root) {
                            let source = self.current_text(&card, cx).context("Cannot read card")?;
                            let card = set.parse_card(&source).with_context(|| {
                                format!("Check {} before editing counters", card::paths::rel(&root, &card))
                            })?;
                            edit::check_card(&old, &new, &card)?;
                        }
                    }
                    files::atomic_write(&path, &text)?;
                    self.files_changed([path.clone()].into(), window, cx);
                    let mut chip = Applied::new("Updated", path);
                    chip.changes = crate::agent::card_type::changes(&before, &text)
                        .into_iter()
                        .map(|change| change.field)
                        .collect();
                    chip.before = Some(before);
                    applied.push(chip);
                }
                AgentAction::PrintFiles(change) => applied.extend(self.write_agent_print(change, window, cx)?),
                AgentAction::Open(path) => {
                    self.open_path(path.clone(), window, cx);
                    applied.push(Applied::new("Opened", path));
                }
                AgentAction::GenerateArt { path, n } => {
                    let open = !std::mem::replace(&mut card_opened, true);
                    applied.push(self.generate_agent_art(&path, n, open, window, cx)?);
                }
                AgentAction::Rename { .. } => {}
                AgentAction::RestoreArchived { id, .. } => {
                    applied.extend(self.restore_agent_archived(&id, window, cx)?)
                }
            }
        }
        if created {
            self.refresh_entries_soon(cx);
        }
        // The new cards' placeholders, drawn in the background (a few
        // milliseconds each): the cards show them when they come, as any
        // new art.
        let drawn = cx.background_spawn(async move {
            for card in &placeholders {
                crate::agent::actions::draw_placeholder_art(&root, card);
            }
        });
        // The reply is one step in the history, placeholders included.
        let root = self.root(cx);
        match history::describe_reply(&applied, &root) {
            Some(message) => {
                self.write_all(cx);
                self.commit_history_after(drawn, Some(message), Some(mark.clone()), cx);
            }
            None => drawn.detach(),
        }
        cx.notify();
        Ok(applied)
    }

    /// Starts the agent's request for `n` versions of the art of the card
    /// at `path`, opens the card if `open`, and returns its chip.
    fn generate_agent_art(
        &mut self,
        path: &Path,
        n: u32,
        open: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<Applied> {
        self.generate_art(path, n, window, cx)?;
        if open {
            self.open_path(path.to_path_buf(), window, cx);
        }
        let mut chip = Applied::new("Generating art for", path.to_path_buf());
        chip.changes = vec![format!("{n} image{} with {}", if n == 1 { "" } else { "s" }, self.art_backend.name())];
        Ok(chip)
    }
}

/// Copies the image the new card's `art` names to the card's own art, when
/// it is another card's ([`art_versions::own_copy`]: the agent reusing a
/// card's image), and points `art` at the copy: the copy's path. So each
/// card owns its art: its versions go beside its own, and Undo archives
/// the copy (its "Copied" chip).
fn own_art(root: &Path, card: &mut Card, file: Option<&Path>) -> anyhow::Result<Option<PathBuf>> {
    let Some((from, to)) = art_versions::own_copy(root, card, file) else {
        return Ok(None);
    };
    let target = root.join(&to);
    if let Some(dir) = target.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::copy(root.join(&from), &target).with_context(|| format!("couldn't copy {from} to {to}"))?;
    card.art = Some(to);
    Ok(Some(target))
}

/// [`own_art`] for an update to the card file at `path` from `old` to
/// `text`, when it changes the card's `art`: the text pointing at the copy.
fn own_art_text(root: &Path, path: &Path, old: &str, text: String) -> anyhow::Result<(String, Option<PathBuf>)> {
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
    use super::super::tests::workspace;
    use crate::agent::AgentAction;
    use card::card_types::{DIR, RUNE};
    use std::fs;

    #[gpui_kit::test]
    fn agent_card_type_checks_live_edits_reloads_and_undoes(cx: &mut gpui_kit::TestAppContext) {
        let (workspace, cx, _dir) = workspace(&["stone"], cx);
        let root = workspace.read_with(cx, |this, cx| this.root(cx));
        let path = root.join("card types/rune.toml");
        fs::create_dir_all(root.join(DIR)).unwrap();
        fs::write(&path, RUNE).unwrap();
        let stone = root.join("card/stone.toml");
        let body = "name='Stone'\ntype_line='Rune'\ngalder=3\n";
        fs::write(&stone, body).unwrap();
        let text = RUNE.replace("legacy_field = \"strength\"\n", "");
        let edit = AgentAction::UpdateCardType { path: path.clone(), before: RUNE.into(), text: text.clone() };
        workspace.update_in(cx, |this, window, cx| {
            this.files_changed([path.clone(), stone.clone()].into(), window, cx);
            this.open_path(path.clone(), window, cx);
            let newer = format!("{RUNE}# newer\n");
            fs::write(&path, &newer).unwrap();
            assert!(this.apply_agent_actions(vec![edit.clone()], &Default::default(), window, cx).is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), newer);
            fs::write(&path, RUNE).unwrap();
            fs::write(&stone, body.replace("galder", "strength")).unwrap();
            assert!(this.apply_agent_actions(vec![edit.clone()], &Default::default(), window, cx).is_err());
            fs::write(&stone, body).unwrap();
        });
        let chips = workspace.update_in(cx, |this, window, cx| {
            let chips = this.apply_agent_actions(vec![edit], &Default::default(), window, cx).unwrap();
            assert_eq!(this.current_text(&path, cx).unwrap(), text);
            assert!(!this.project.read(cx).set.card_types.has_field("strength"));
            assert_eq!(chips[0].changes, ["counter.legacy_field"]);
            chips
        });
        cx.run_until_parked();
        workspace.update_in(cx, |this, window, cx| {
            assert_eq!(this.undo_agent_reply(&chips, window, cx), 1);
            assert_eq!(this.current_text(&path, cx).as_deref(), Some(RUNE));
            assert!(this.project.read(cx).set.card_types.has_field("strength"));
        });
        assert_eq!(fs::read_to_string(stone).unwrap(), body);
        assert_eq!(fs::read_to_string(path).unwrap(), RUNE);
    }
}
