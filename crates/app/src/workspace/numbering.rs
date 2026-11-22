//! Keeping the set numbered: when the cards change (a card added by
//! hand, the agent or a sync, duplicated, deleted, archived, restored, or
//! a field the order goes by edited) and when a set opens, the cards get
//! their collector numbers again ([`card::numbering`]) once the set has
//! been still for [`numbering::DELAY`] ([`numbering::Stillness`]): only
//! the `collector_number` lines that differ are written, as one "Renumber
//! cards" commit in the history, and open tabs follow without taking
//! focus.

use std::path::PathBuf;
use std::time::Instant;

use card::numbering::{self, Plan};
use card::project as files;
use gpui_kit::*;

use super::{TabItem, Workspace};
use crate::card_tab::SaveState;

impl Workspace {
    /// After a change to `paths`: renumbers once the set is still, if a
    /// card file came, went or changed.
    pub(super) fn cards_changed(&mut self, paths: &[PathBuf], window: &mut Window, cx: &mut Context<Self>) {
        if numbering::is_relevant(&self.root(cx), paths) {
            self.schedule_renumber(window, cx);
        }
    }

    /// Renumbers once the set has been still for [`numbering::DELAY`]
    /// from now.
    pub(super) fn schedule_renumber(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.renumber_still.changed(Instant::now());
        if self.renumber_idle.is_some() {
            return;
        }
        self.renumber_idle = Some(cx.spawn_in(window, async move |this, cx| {
            loop {
                let Ok(Some(wait)) = this.update(cx, |this, _| this.renumber_still.wait(Instant::now())) else {
                    return;
                };
                if wait.is_zero() {
                    break;
                }
                cx.background_executor().timer(wait).await;
            }
            this.update_in(cx, |this, window, cx| {
                this.renumber_idle = None;
                this.renumber(window, cx)
            })
            .ok();
        }));
    }

    /// Writes the numbers that changed. Waits while a tab has edits to
    /// write; does nothing while a card file doesn't parse (its next edit
    /// tries again).
    fn renumber(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.renumber_still.take_due(Instant::now()) {
            return;
        }
        let unwritten = self.all_items().any(|tab| match tab {
            TabItem::Card(tab) => *tab.read(cx).save_state() == SaveState::Pending,
            _ => false,
        });
        if unwritten {
            self.schedule_renumber(window, cx);
            return;
        }
        let Plan::Rewrite(rewrites) = numbering::plan(&self.root(cx)) else { return };
        // Edits before it are their own commit.
        self.commit_history_now(None);
        let mut written = Vec::new();
        for rewrite in rewrites {
            match files::atomic_write(&rewrite.path, &rewrite.text) {
                Ok(()) => written.push(rewrite.path),
                Err(err) => self.notice = Some(format!("Couldn't renumber {}: {err}", rewrite.path.display()).into()),
            }
        }
        if written.is_empty() {
            return;
        }
        self.commit_history_now(Some("Renumber cards"));
        for path in &written {
            for tab in self.card_tabs_for(path, cx) {
                tab.update(cx, |tab, cx| tab.reload_from_disk(window, cx));
            }
        }
        cx.notify();
    }
}
