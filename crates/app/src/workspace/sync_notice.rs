//! Making a waiting conflict hard to miss, and a git merge or rebase left
//! half-done by hand plain: the status bar's words for both, the banner a
//! set with a waiting conflict opens with (Resolve Now, Force Sync…), and what the
//! Unfinished dialog's buttons do (`docs/github.md`, "Syncing").

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use sync::git::Repo;
use sync::unfinished::{self, HandOp};

use super::*;
use crate::github::dialog::GithubDialog;
use crate::theme;

/// How long something has waited, `secs`: "12 min", "3 hours", "2 days";
/// `None` when it's unknown (0).
pub(super) fn waited(secs: u64) -> Option<String> {
    let (n, unit) = match secs {
        0 => return None,
        1..3600 => ((secs / 60).max(1), "min"),
        3600..86_400 => (secs / 3600, "hour"),
        _ => (secs / 86_400, "day"),
    };
    Some(if unit == "min" { format!("{n} min") } else { format!("{n} {unit}{}", if n == 1 { "" } else { "s" }) })
}

/// The status bar's words for `count` waiting files, waiting since `since`
/// (seconds since the Unix epoch): "⚠ 1 conflict waiting · 2 days".
pub(super) fn conflict_label(count: usize, since: u64, now: u64) -> String {
    let age = waited(if since == 0 { 0 } else { now.saturating_sub(since).max(1) });
    let plural = if count == 1 { "" } else { "s" };
    match age {
        Some(age) => format!("⚠ {count} conflict{plural} waiting · {age}"),
        None => format!("⚠ {count} conflict{plural} waiting"),
    }
}

/// What the status bar adds while folders are held back on this computer
/// (`sync::link_folders`): seen without hovering, and without a sync (the
/// status is read when the set opens and after each edit), so a folder
/// that isn't on GitHub can be found a month later: "📁 1 kept here".
pub(super) fn kept_label(kept: &[String]) -> Option<String> {
    match kept.len() {
        0 => None,
        1 => Some("📁 1 folder kept here".to_string()),
        n => Some(format!("📁 {n} folders kept here")),
    }
}

/// The status bar's words for a merge or rebase left half-done.
pub(super) fn unfinished_label(op: HandOp) -> String {
    format!("⚠ A git {} in this folder isn't finished", op.name())
}

pub(super) fn now() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |since| since.as_secs())
}

impl Workspace {
    /// Below the panes when the set opened with a conflict waiting, until
    /// it's settled, opened or dismissed: what waits, and Resolve Now.
    pub(super) fn render_conflict_banner(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let waits = |root: &PathBuf| self.sync_of(root).banner && self.sync_of(root).status.conflicts > 0;
        let root = self.sync_roots(cx).into_iter().find(waits)?;
        let status = &self.sync_of(&root).status;
        let named = self.sync_name(&root).map(|name| format!("{name}: ")).unwrap_or_default();
        let colors = theme::colors(cx);
        let warn: Hsla = rgb(0xdec184).into();
        let count = status.conflicts;
        let age = waited(if status.conflicts_since == 0 { 0 } else { now().saturating_sub(status.conflicts_since) })
            .map(|age| format!(" for {age}"))
            .unwrap_or_default();
        let text = format!(
            "⚠ {named}{count} file{} changed on both sides {} waited{age}. Everything else syncs; {} your version here, and \
             theirs on GitHub, until you choose.",
            if count == 1 { "" } else { "s" },
            if count == 1 { "has" } else { "have" },
            if count == 1 { "it keeps" } else { "they keep" },
        );
        let (resolve, force, later) = (root.clone(), root.clone(), root);
        Some(
            div()
                .id("conflict-banner")
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .flex_none()
                .px_2()
                .py_1()
                .bg(colors.panel_background)
                .border_t_1()
                .border_color(colors.border)
                .text_size(theme::TEXT_UI_SM_SIZE)
                .child(div().flex_1().min_w_0().text_color(warn).child(text))
                .child(Button::new("conflict-banner-resolve").label("Resolve Now").primary().small().on_click(
                    cx.listener(move |this, _, window, cx| {
                        this.sync_of_mut(&resolve).banner = false;
                        this.open_resolve(&resolve, window, cx);
                    }),
                ))
                .child(
                    Button::new("conflict-banner-force")
                        .label("Force Sync…")
                        .ghost()
                        .small()
                        .on_click(cx.listener(move |this, _, _, cx| this.open_force_sync(&force, cx))),
                )
                .child(Button::new("conflict-banner-later").label("Later").ghost().small().on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.sync_of_mut(&later).banner = false;
                        cx.notify();
                    },
                )))
                .into_any_element(),
        )
    }

    /// Abort that merge (confirmed in the dialog): `git merge --abort` or
    /// `git rebase --abort`, then a sync.
    pub(super) fn abort_unfinished(&mut self, root: &Path, dialog: Entity<GithubDialog>, cx: &mut Context<Self>) {
        let Some(history) = self.history_of(root) else { return };
        let (root, at) = (root.to_path_buf(), root.to_path_buf());
        let task = cx.background_spawn(async move { unfinished::abort(&Repo::new(&root), &history) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| match result {
                Ok(()) => {
                    this.sync.dialog = None;
                    this.notice = Some("Aborted the unfinished git operation: syncing again".into());
                    this.sync_now(&at, cx);
                }
                Err(err) => dialog.update(cx, |dialog, cx| dialog.unfinished_failed(format!("{err:#}"), cx)),
            })
            .ok();
        })
        .detach();
    }

    /// I've Finished It: looks again; syncs if it's gone, says so if not.
    pub(super) fn recheck_unfinished(&mut self, root: &Path, dialog: Entity<GithubDialog>, cx: &mut Context<Self>) {
        let kind = self.sync_kind();
        match unfinished::detect(&Repo::new(root)) {
            Some(op) => dialog.update(cx, |dialog, cx| {
                dialog.unfinished_failed(
                    kind.say(&format!(
                        "It isn't finished yet: Git still has the {} under way. Finish it with `git {}` in the \
                         set's folder, or abort it.",
                        op.name(),
                        if op == HandOp::Merge { "commit" } else { "rebase --continue" },
                    )),
                    cx,
                )
            }),
            None => {
                self.sync.dialog = None;
                self.sync_of_mut(root).problem = None;
                self.sync_now(root, cx);
            }
        }
        self.refresh_sync_status(root, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::{conflict_label, kept_label, unfinished_label, waited};

    #[test]
    fn folders_kept_here_are_in_the_status_bar() {
        assert_eq!(kept_label(&[]), None);
        assert_eq!(kept_label(&["card art".into()]).unwrap(), "📁 1 folder kept here");
        assert_eq!(kept_label(&["a".into(), "b".into()]).unwrap(), "📁 2 folders kept here");
    }
    use sync::unfinished::HandOp;

    #[test]
    fn says_how_long_a_conflict_has_waited() {
        assert_eq!(waited(0), None);
        assert_eq!(waited(5).as_deref(), Some("1 min"));
        assert_eq!(waited(600).as_deref(), Some("10 min"));
        assert_eq!(waited(3600).as_deref(), Some("1 hour"));
        assert_eq!(waited(2 * 86_400 + 5).as_deref(), Some("2 days"));
        assert_eq!(conflict_label(1, 1_000, 1_000 + 2 * 86_400), "⚠ 1 conflict waiting · 2 days");
        assert_eq!(conflict_label(3, 0, 5_000), "⚠ 3 conflicts waiting");
        assert_eq!(unfinished_label(HandOp::Merge), "⚠ A git merge in this folder isn't finished");
        assert_eq!(unfinished_label(HandOp::Rebase), "⚠ A git rebase in this folder isn't finished");
    }
}
