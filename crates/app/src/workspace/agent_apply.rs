//! Carrying out an agent answer's actions: writing its new cards,
//! updates, lore, print files and renames, starting its art, and its
//! history commit, marked with who asked and which AI (`crate::attribution`;
//! `docs/agent.md`, "Applied changes").

use std::path::Path;

use anyhow::Context as _;
use card::attribution::AgentMark;
use card::project as files;
use gpui_kit::*;

use super::{Workspace, history};
use crate::agent::apply_files::{own_art, own_art_text};
use crate::agent::{AgentAction, Applied};

/// An agent batch being carried out ([`Workspace::apply_agent_batch`]).
struct Batch {
    /// What it did so far, a chip each.
    applied: Vec<Applied>,
    /// Whether a card was opened, and a lore page.
    card_opened: bool,
    lore_opened: bool,
    /// Whether a file came: the tree's search index is read again once,
    /// after the last.
    created: bool,
    /// The new cards whose placeholder art is drawn, after the last.
    placeholders: Vec<card::Card>,
}

impl Workspace {
    /// Every card file of the set at `root` that parses, read now: the
    /// cards of [`Self::agent_context`]. Reading and parsing a big set's
    /// takes tens of milliseconds, so a message reads them off the main
    /// thread, as it is sent.
    pub fn agent_cards(root: &Path, set: &card::SetMeta) -> Vec<(std::path::PathBuf, card::Card)> {
        files::card_files(root)
            .into_iter()
            .filter_map(|path| {
                let text = card::platform::read_text(&path).ok()?;
                Some((path, set.parse_card(&text).ok()?))
            })
            .collect()
    }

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
        // A tab whose file couldn't be read may read by now (fixed outside,
        // the watcher not yet run): looked at again, so a stale mark refuses
        // nothing. Then every file the batch rewrites is checked first: one
        // that can't be read refuses the whole batch, nothing written.
        self.check_play_actions(&actions)?;
        if self.is_constructed() {
            return self.apply_play_batch(actions, mark, window, cx);
        }
        if self.kind() == super::WorkspaceKind::Limited {
            return self.apply_limited_batch(actions, cx);
        }
        if actions.iter().any(|a| !matches!(a, AgentAction::Open(_))) {
            card::magic_set::managed::editable(&self.root(cx))?;
        }
        self.reread_unreadable_tabs(window, cx);
        // Checked as it will be carried out: an update of a card the batch
        // renames goes to the file's old path ([`crate::agent::rename::order`]).
        let steps = crate::agent::rename::order(actions);
        self.check_agent_batch(&steps, cx)?;
        let root = self.root(cx);
        let mut batch = Batch {
            applied: Vec::new(),
            // The first card made, changed or given art opens; the rest are
            // chips, as lore pages are (a tab for each of a dozen new cards
            // would crowd the tabs and slow every change after).
            card_opened: !open,
            lore_opened: !open,
            created: false,
            placeholders: Vec::new(),
        };
        // A write that fails stops it: what it wrote before is kept, a
        // history step and chips, so Undo reaches it.
        let stopped = self.apply_agent_steps(steps, &mut batch, window, cx).err();
        let Batch { applied, created, placeholders, .. } = batch;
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
        match stopped {
            None => Ok(applied),
            Some(error) if applied.is_empty() => Err(error),
            Some(error) => Err(anyhow::Error::new(crate::agent::Stopped { applied, error })),
        }
    }

    /// Takes in again the files of tabs that couldn't read theirs: one that
    /// reads by now is a tab like any other.
    fn reread_unreadable_tabs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tabs: Vec<_> = self
            .all_items()
            .filter_map(|item| match item {
                super::TabItem::Card(tab) if tab.read(cx).unreadable().is_some() => Some(tab.clone()),
                _ => None,
            })
            .collect();
        for tab in tabs {
            tab.update(cx, |tab, cx| tab.reload_from_disk(window, cx));
        }
    }

    /// `Err` when a file the batch would rewrite (a card, a lore page, a
    /// print file, the notes or a dictionary) is there but can't be read,
    /// by its tab or now: the batch is refused before anything is written.
    fn check_agent_batch(&self, steps: &[crate::agent::rename::Step], cx: &App) -> anyhow::Result<()> {
        let mut refused = Vec::new();
        let actions = steps.iter().filter_map(|step| match step {
            crate::agent::rename::Step::Action(action) => Some(action),
            crate::agent::rename::Step::Renames(_) => None,
        });
        for action in actions {
            let paths: Vec<&Path> = match action {
                AgentAction::UpdateCard { path, .. } | AgentAction::WriteLore { path, .. } => vec![path],
                AgentAction::PrintFiles(change) => {
                    change.writes.iter().filter(|(_, text)| text.is_some()).map(|(path, _)| path.as_path()).collect()
                }
                _ => Vec::new(),
            };
            refused.extend(paths.into_iter().filter_map(|path| self.text_to_change(path, cx).err()));
        }
        match refused.is_empty() {
            true => Ok(()),
            false => {
                let refused: Vec<String> = refused.iter().map(|err| format!("{err:#}")).collect();
                anyhow::bail!("nothing of it was written: {}", refused.join("; "))
            }
        }
    }

    /// The batch's actions, carried out in order ([`Self::apply_agent_batch`]);
    /// the first that fails stops it, what came before kept in `batch`.
    fn apply_agent_steps(
        &mut self,
        steps: Vec<crate::agent::rename::Step>,
        batch: &mut Batch,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<()> {
        let root = self.root(cx);
        // With renames: the changes to files first, by their old paths,
        // then the renames together, then new cards, art and tabs.
        let mut unmade = std::collections::HashMap::new();
        for step in steps {
            let mut action = match step {
                crate::agent::rename::Step::Renames(renames) => {
                    unmade = self.apply_agent_renames(renames, &mut batch.applied, window, cx);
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
                    batch.placeholders.push(*card);
                    self.refresh_tree_rows(cx);
                    batch.created = true;
                    if !std::mem::replace(&mut batch.card_opened, true) {
                        self.open_path(path.clone(), window, cx);
                    }
                    match &from {
                        // "Copied card/giant.toml": Giant of Hesterslid from SWE.
                        Some(from) => {
                            let mut chip = Applied::new("Copied", path.clone());
                            chip.changes = from.changes();
                            batch.applied.push(chip);
                        }
                        None => batch.applied.push(Applied::new("Created", path.clone())),
                    }
                    batch.applied.extend(set_art.into_iter().chain(copied).map(|copy| Applied::new("Copied", copy)));
                    // Its art, on the file it was written to.
                    for n in art {
                        batch.applied.push(self.generate_agent_art(&path, n, false, window, cx)?);
                    }
                }
                AgentAction::UpdateCard { path, text } => {
                    let open = self.card_tab_for(&path, cx);
                    // Never what the agent made of nothing over a card that
                    // couldn't be read (nor an empty "before" for Undo).
                    let old = self.text_to_change(&path, cx)?.unwrap_or_default();
                    // Worked out before a rename moved its art: keeps it.
                    let text = self.agent_flag_note(&root, &path, card::rename::keep_art(&root, &old, &text), cx);
                    let (text, copied) = own_art_text(&root, &path, &old, text)?;
                    match open {
                        Some(tab) => tab.update(cx, |tab, cx| tab.set_text(&text, window, cx)),
                        None => files::atomic_write(&path, &text)
                            .with_context(|| format!("couldn't write {}", card::paths::rel(&root, &path)))?,
                    }
                    if !std::mem::replace(&mut batch.card_opened, true) {
                        self.open_path(path.clone(), window, cx);
                    }
                    let mut chip = Applied::new("Updated", path);
                    chip.changes = crate::agent::actions::field_changes(&old, &text);
                    chip.before = Some(old);
                    chip.after = Some(text);
                    batch.applied.push(chip);
                    batch.applied.extend(copied.map(|copy| Applied::new("Copied", copy)));
                }
                AgentAction::WriteLore { path, text } => {
                    // The first page written opens; the rest are chips.
                    batch.applied.push(self.write_agent_lore(path, text, !batch.lore_opened, window, cx)?);
                    batch.lore_opened = true;
                    batch.created = true;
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
                    batch.applied.push(chip);
                }
                AgentAction::PrintFiles(change) => batch.applied.extend(self.write_agent_print(change, window, cx)?),
                AgentAction::Open(path) => {
                    self.open_path(path.clone(), window, cx);
                    batch.applied.push(Applied::new("Opened", path));
                }
                AgentAction::GenerateArt { path, n } => {
                    let open = !std::mem::replace(&mut batch.card_opened, true);
                    batch.applied.push(self.generate_agent_art(&path, n, open, window, cx)?);
                }
                AgentAction::Step(edit) => batch.applied.extend(self.make_agent_step(edit.step, window, cx)?),
                // Refused above in an editor.
                AgentAction::Rename { .. } | AgentAction::Play(_) | AgentAction::Limited(_) => {}
                AgentAction::RestoreArchived { id, .. } => {
                    batch.applied.extend(self.restore_agent_archived(&id, window, cx)?)
                }
            }
        }
        Ok(())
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
            assert_eq!(this.undo_agent_reply(&mut chips.clone(), window, cx), 1);
            assert_eq!(this.current_text(&path, cx).as_deref(), Some(RUNE));
            assert!(this.project.read(cx).set.card_types.has_field("strength"));
        });
        assert_eq!(fs::read_to_string(stone).unwrap(), body);
        assert_eq!(fs::read_to_string(path).unwrap(), RUNE);
    }

    /// A three-card batch whose second card's tab couldn't read its file
    /// (here saved as Latin-1) writes nothing and says why: it wrote the
    /// first card, then stopped, with no history step and no chips, so
    /// Undo couldn't reach what it wrote. Once that file reads (fixed, the
    /// watcher not yet run), the whole batch goes through. A batch a
    /// failing write stops partway keeps what it wrote: its chips, its
    /// history step, and Undo puts it back.
    #[cfg(unix)]
    #[gpui_kit::test]
    fn a_batch_never_stops_halfway_unrecorded(cx: &mut gpui_kit::TestAppContext) {
        use std::os::unix::fs::PermissionsExt as _;
        let (workspace, cx, _dir) = workspace(&["alpha", "beta"], cx);
        let root = workspace.read_with(cx, |this, cx| this.root(cx));
        let [alpha, beta] = ["alpha", "beta"].map(|name| root.join(format!("card/{name}.toml")));
        let gamma = root.join("card/locked/gamma.toml");
        fs::create_dir_all(gamma.parent().unwrap()).unwrap();
        fs::write(&gamma, "name = \"gamma\"\ntype_line = \"Creature\"\n").unwrap();
        let update = |path: &std::path::Path| AgentAction::UpdateCard {
            path: path.to_path_buf(),
            text: format!("name = \"{}\"\ntype_line = \"Instant\"\n", path.file_stem().unwrap().to_string_lossy()),
        };
        let batch = || vec![update(&alpha), update(&beta), update(&gamma)];
        let apply = |cx: &mut gpui_kit::VisualTestContext| {
            workspace
                .update_in(cx, |this, window, cx| this.apply_agent_actions(batch(), &Default::default(), window, cx))
        };
        let original = fs::read_to_string(&alpha).unwrap();

        // beta's tab couldn't read its file: nothing of the batch written.
        fs::write(&beta, b"name = \"b\xe4ta\"\n").unwrap();
        workspace.update_in(cx, |this, window, cx| this.open_path(beta.clone(), window, cx));
        cx.run_until_parked();
        let err = format!("{:#}", apply(cx).expect_err("applied over beta"));
        assert!(err.contains("beta.toml"), "{err}");
        assert_eq!(fs::read_to_string(&alpha).unwrap(), original, "nothing written");

        // beta fixed outside, the watcher not yet run: the batch goes through.
        fs::write(&beta, "name = \"beta\"\n").unwrap();
        let applied = apply(cx).expect("the whole batch");
        assert_eq!(applied.iter().filter(|chip| chip.verb == "Updated").count(), 3);
        workspace.update(cx, |this, cx| this.write_all(cx));
        cx.run_until_parked();
        for path in [&alpha, &beta, &gamma] {
            assert!(fs::read_to_string(path).unwrap().contains("Instant"), "{}", path.display());
        }

        // A write that fails stops it partway: what it wrote is kept, for Undo.
        for path in [&alpha, &beta, &gamma] {
            fs::write(path, format!("name = \"{}\"\n", path.file_stem().unwrap().to_string_lossy())).unwrap();
        }
        // The watcher's reload, as after any change outside.
        workspace.update_in(cx, |this, window, cx| {
            for path in [&alpha, &beta, &gamma] {
                if let Some(tab) = this.card_tab_for(path, cx) {
                    tab.update(cx, |tab, cx| tab.reload_from_disk(window, cx));
                }
            }
        });
        workspace.update(cx, |this, _| this.commit_history_now(Some("Test set")));
        let locked = gamma.parent().unwrap().to_path_buf();
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).unwrap();
        let err = apply(cx).expect_err("gamma can't be written");
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
        let stopped = err.downcast::<crate::agent::Stopped>().expect("what it wrote, with the error");
        let verbs: Vec<_> = stopped.applied.iter().map(|chip| chip.path.clone()).collect();
        assert_eq!(verbs, [alpha.clone(), beta.clone()]);
        assert!(fs::read_to_string(&alpha).unwrap().contains("Instant"));
        cx.run_until_parked();
        let message = workspace.read_with(cx, |this, _| {
            let history = this.history.clone().unwrap();
            let history = history.lock().unwrap();
            history.log(0, 1).unwrap().remove(0).entry.message
        });
        assert_ne!(message, "Test set", "a history step of its own");
        let undone =
            workspace.update_in(cx, |this, window, cx| this.undo_agent_reply(&mut stopped.applied.clone(), window, cx));
        assert_eq!(undone, 2);
        workspace.update(cx, |this, cx| this.write_all(cx));
        cx.run_until_parked();
        assert_eq!(fs::read_to_string(&alpha).unwrap(), "name = \"alpha\"\n", "undone");
    }

    /// A batch renaming a card and updating it by its new name is checked
    /// at the paths it writes: the update goes to the old file, before the
    /// rename moves it, and that file can't be read (here saved as
    /// Latin-1), so the whole batch is refused, nothing written. The check
    /// read the new path (not there yet) and passed, and the batch stopped
    /// at that update, alpha's change already written.
    #[gpui_kit::test]
    fn a_batch_is_checked_at_the_paths_its_renames_send_it_to(cx: &mut gpui_kit::TestAppContext) {
        let (workspace, cx, _dir) = workspace(&["alpha", "beta"], cx);
        let root = workspace.read_with(cx, |this, cx| this.root(cx));
        let (alpha, beta, renamed) =
            (root.join("card/alpha.toml"), root.join("card/beta.toml"), root.join("card/bjara.toml"));
        let alpha_text = fs::read_to_string(&alpha).unwrap();
        let latin1 = b"name = \"B\xe9ta\"\ntype_line = \"Creature\"\n".to_vec();
        fs::write(&beta, &latin1).unwrap();
        let actions = vec![
            AgentAction::UpdateCard { path: alpha.clone(), text: "name = \"alpha\"\ntype_line = \"Instant\"\n".into() },
            AgentAction::Rename { from: beta.clone(), to: renamed.clone() },
            AgentAction::UpdateCard {
                path: renamed.clone(),
                text: "name = \"Bjara\"\ntype_line = \"Instant\"\n".into(),
            },
        ];
        let result = workspace
            .update_in(cx, |this, window, cx| this.apply_agent_actions(actions, &Default::default(), window, cx));
        let err = result.expect_err("applied over beta");
        assert!(err.downcast_ref::<crate::agent::Stopped>().is_none(), "refused whole, not stopped partway: {err:#}");
        assert!(format!("{err:#}").contains("beta.toml"), "{err:#}");
        assert_eq!(fs::read_to_string(&alpha).unwrap(), alpha_text, "nothing written");
        assert_eq!(fs::read(&beta).unwrap(), latin1);
        assert!(!renamed.exists());
    }
}
