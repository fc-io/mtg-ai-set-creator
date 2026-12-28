//! An answer's steps on a set ([`crate::agent::set_step`]) carried out in
//! its window, taken back and made again.

use gpui_kit::*;

use super::Workspace;
use crate::agent::Applied;
use crate::agent::set_step::{self, SetStep};

impl Workspace {
    pub(super) fn make_agent_step(&mut self, step: SetStep, cx: &mut Context<Self>) -> anyhow::Result<Vec<Applied>> {
        let root = self.root(cx);
        match step {
            SetStep::Comment { file, text } => {
                let chip = set_step::write_comment(&root, &file, &text)?;
                self.reviews_changed(cx);
                Ok(vec![chip])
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
