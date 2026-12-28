//! An answer's steps on a set ([`crate::agent::set_step`]) carried out in
//! its window, taken back and made again.

use anyhow::Context as _;
use gpui_kit::*;

use super::Workspace;
use crate::agent::Applied;
use crate::agent::set_settings;
use crate::agent::set_step::{self, SetStep};

impl Workspace {
    pub(super) fn make_agent_step(
        &mut self,
        step: SetStep,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<Vec<Applied>> {
        let root = self.root(cx);
        match step {
            SetStep::Comment { file, text } => {
                let chip = set_step::write_comment(&root, &file, &text)?;
                self.reviews_changed(cx);
                Ok(vec![chip])
            }
            SetStep::Write { file, text, .. } => {
                let path = root.join(&file);
                let before = self.text_to_change(&path, cx)?;
                self.write_text(&path, &text, window, cx);
                let now = self.current_text(&path, cx);
                anyhow::ensure!(now.as_ref() == Some(&text), "it couldn't be written");
                if set_settings::is_settings(&file) {
                    self.files_changed([path].into(), window, cx);
                }
                self.refresh_entries_soon(cx);
                let changes = set_step::changed(&file, before.as_deref().unwrap_or_default(), &text);
                Ok(vec![set_step::written(&root, &file, before, text, changes)])
            }
            SetStep::Archive { files } => {
                let gone = files.iter().find(|file| !root.join(file).is_file());
                anyhow::ensure!(gone.is_none(), "{} isn't there any more", gone.map_or("", String::as_str));
                let mut applied = Vec::new();
                for file in files {
                    match self.archive_agent_file(&file, window, cx) {
                        Ok((chip, _)) => applied.push(chip),
                        Err(err) if applied.is_empty() => return Err(err),
                        // Those before it are archived: kept, for Undo.
                        Err(err) => {
                            let name = crate::agent::archiving::name_of(&root, &file).unwrap_or(file);
                            self.notice = Some(format!("{name} and those after it weren't archived: {err:#}").into());
                            break;
                        }
                    }
                }
                Ok(applied)
            }
            SetStep::FixLints { files, lints } => {
                let set = self.project.read(cx).set.clone();
                let mut applied = Vec::new();
                for file in files {
                    let path = root.join(&file);
                    // Archived or renamed since: the others are fixed.
                    let Some(before) = self.text_to_change(&path, cx)? else { continue };
                    if let Some(chip) = crate::agent::set_lints::fix_card(&root, &set, &file, &before, &lints)? {
                        self.write_text(&path, chip.after.as_deref().unwrap_or(&before), window, cx);
                        applied.push(chip);
                    }
                }
                let written = applied.iter().map(|chip| chip.path.clone()).collect();
                let set_cards = self.set_cards(cx);
                set_cards.update(cx, |set_cards, cx| set_cards.files_changed(&written, cx));
                Ok(applied)
            }
        }
    }

    /// Moves the set's `file` to the archive with what goes with it, its tabs
    /// closed and the print runs that had the card changed, as deleting it in
    /// the sidebar does, but here and now; its chip and entry.
    pub(super) fn archive_agent_file(
        &mut self,
        file: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<(Applied, String)> {
        let root = self.root(cx);
        self.write_all(cx);
        let texts = self.open_texts(cx);
        let (chip, fixups) = set_step::archive(&root, file, &texts)?;
        let entry = set_step::archived_as(&chip).context("it has no entry in the archive")?;
        let with = card::archive::Archive::new(&root).entry(&entry).map(|entry| entry.with).unwrap_or_default();
        self.close_path(&root.join(file), window, cx);
        for file in &with {
            self.close_path(&root.join(file), window, cx);
        }
        self.sync_fixed_tabs(&root, &fixups, |_, _| None, window, cx);
        if with.iter().any(|file| file.starts_with(card::card_parts::PARTS_DIR)) {
            card_render::invalidate_template(&root);
        }
        if file.starts_with(card::folders::KEYWORDS_DIR) {
            self.files_changed([root.join(file)].into(), window, cx);
        }
        self.reload_archive_view(cx);
        self.refresh_entries_soon(cx);
        Ok((chip, entry))
    }

    /// Takes a comment out of its thread again, or (`back`) puts it back.
    pub(super) fn turn_agent_comment(
        &mut self,
        chip: &Applied,
        back: bool,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<()> {
        set_step::turn_comment(&self.root(cx), chip, back)?;
        self.reviews_changed(cx);
        Ok(())
    }
}
