//! Keeping the set numbered: when the cards change (a card added by
//! hand, the agent or a sync, duplicated, deleted, archived, restored, or
//! a field the order goes by edited) and when a set opens, the cards get
//! their collector numbers again ([`card::numbering`]) once the set has
//! been still for [`numbering::DELAY`] ([`numbering::Stillness`]): only
//! the `collector_number` lines that differ are written, in the
//! background, as one "Renumber cards" commit in the history, and open
//! tabs follow without taking focus. Stillness is timed on the executor's
//! clock, the one its timer waits on: the real time in the app, and in a
//! test only what the test advances, so a slow machine never renumbers a
//! test's set midway.

use std::path::{Path, PathBuf};

use card::numbering::{self, Plan, Written};
use gpui_kit::*;

use super::history::{SharedHistory, commit};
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
        self.renumber_still.changed(cx.background_executor().now());
        self.wait_to_renumber(window, cx);
    }

    /// Renumbers once the set is still, unless that wait (or a
    /// renumbering) is already under way: it sees the change too.
    fn wait_to_renumber(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.renumber_idle.is_some() {
            return;
        }
        self.renumber_idle = Some(cx.spawn_in(window, async move |this, cx| {
            loop {
                let now = cx.background_executor().now();
                let Ok(Some(wait)) = this.update(cx, |this, _| this.renumber_still.wait(now)) else {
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

    /// Writes the numbers that changed, in the background (a big set's
    /// renumbering reads every card and can write hundreds). Waits while a
    /// tab has edits to write; does nothing while a card file doesn't
    /// parse (its next edit tries again).
    fn renumber(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.renumber_still.take_due(cx.background_executor().now()) {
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
        let root = self.root(cx);
        let history = self.history.clone();
        let work = cx.background_spawn(async move { renumber_files(&root, history.as_ref()) });
        // Changes meanwhile wait for it ([`Self::wait_to_renumber`]).
        self.renumber_idle = Some(cx.spawn_in(window, async move |this, cx| {
            let done = work.await;
            this.update_in(cx, |this, window, cx| {
                this.renumber_idle = None;
                this.renumbered(done, window, cx);
            })
            .ok();
        }));
    }

    /// After [`renumber_files`]: open tabs follow, without taking focus;
    /// a change that came meanwhile renumbers again once the set is still.
    fn renumbered(&mut self, done: Written, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((path, err)) = done.failed.first() {
            self.notice = Some(format!("Couldn't renumber {}: {err}", path.display()).into());
        }
        for path in &done.written {
            for tab in self.card_tabs_for(path, cx) {
                tab.update(cx, |tab, cx| tab.reload_from_disk(window, cx));
            }
        }
        let now = cx.background_executor().now();
        if !done.skipped.is_empty() {
            self.renumber_still.changed(now);
        }
        if self.renumber_still.wait(now).is_some() {
            self.wait_to_renumber(window, cx);
        }
        cx.notify();
    }
}

/// [`renumber_files`] without a history, at once.
#[cfg(test)]
pub(crate) fn renumber_now(root: &Path) {
    renumber_files(root, None);
}

/// Renumbers the set at `root` on disk (off the main thread): the edits
/// before it are committed first, then the numbers that changed are
/// written, each unless its file changed since it was read
/// ([`numbering::write`]), as one "Renumber cards" commit.
fn renumber_files(root: &Path, history: Option<&SharedHistory>) -> Written {
    // A real Magic card has the number printed on it.
    if card::magic_set::managed::is_original(root) {
        return Written::default();
    }
    let Ok(texts) = numbering::card_texts(root) else { return Written::default() };
    let Plan::Rewrite(rewrites) = numbering::plan_texts(&texts) else { return Written::default() };
    let snapshot = |message| {
        if let Some(history) = history
            && let Err(err) = commit(history, message, None)
        {
            eprintln!("mtg-ai-set-creator: history: {err:#}");
        }
    };
    snapshot(None);
    let done = numbering::write(&rewrites, &texts);
    if !done.written.is_empty() {
        snapshot(Some("Renumber cards"));
    }
    done
}
