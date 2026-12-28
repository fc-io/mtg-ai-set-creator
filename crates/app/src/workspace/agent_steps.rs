//! An answer's steps on a set ([`crate::agent::set_step`]) carried out in
//! its window, taken back and made again.

use gpui_kit::*;

use super::Workspace;
use crate::agent::Applied;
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
