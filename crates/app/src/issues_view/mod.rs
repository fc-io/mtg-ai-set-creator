//! Issues: every lint of the set grouped by kind (its id), worst first,
//! each group with its count and "Fix all (n)" when its lints have
//! one-click fixes (applied at once, one history commit:
//! `workspace/quick_fix.rs`), else "✦ Fix all of this kind" (the agent
//! proposes fixes into the review list), a row's "Fix" for its own, with an errors / warnings /
//! suggestions filter and when they were checked; then the flagged cards
//! with their notes, Edit Note… / Clear Flag and ✦ Review flagged. A tab of
//! its own that the file tree shows as "Issues" beside `set.toml`, with a
//! count (no file: [`TAB_FILE`] is only its name). The lints come from the
//! workspace's [`SetCards`].

mod render;

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use card::lint::Severity;
use gpui_kit::*;

use crate::set_cards::{Issue, SetCards};
use crate::set_overview::OverviewEvent;

/// Issues' tab path: no file, and the file tree's "Issues" row.
pub const TAB_FILE: &str = ".mtg/issues";

/// Rows a group shows before "Show all".
const ROWS_SHOWN: usize = 6;

/// The lints of one kind.
#[derive(Clone, Debug)]
pub struct Group {
    pub id: &'static str,
    pub severity: Severity,
    pub issues: Vec<Issue>,
}

impl Group {
    /// Whether the agent can be asked to fix it: some are on cards (not
    /// images that match no card).
    pub fn fixable(&self) -> bool {
        self.issues.iter().any(|issue| card::project::is_card_file(&issue.path))
    }

    /// How many of its cards have a one-click fix (`card::lint::Fix`): with
    /// any, "Fix all (n)" applies them instead of asking the agent.
    pub fn quick_fixes(&self) -> usize {
        let cards: HashSet<&Path> = self
            .issues
            .iter()
            .filter(|issue| issue.lint.fix.is_some() && card::project::is_card_file(&issue.path))
            .map(|issue| issue.path.as_path())
            .collect();
        cards.len()
    }
}

/// `issues` of the severities `shown` grouped by id: the worst severity
/// first, then the biggest groups, then by id; each group in the order
/// given (collector numbers).
pub fn groups(issues: &[Issue], shown: &[Severity]) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for issue in issues.iter().filter(|issue| shown.contains(&issue.lint.severity)) {
        match groups.iter_mut().find(|group| group.id == issue.lint.id) {
            Some(group) => {
                group.severity = group.severity.min(issue.lint.severity);
                group.issues.push(issue.clone());
            }
            None => {
                groups.push(Group { id: issue.lint.id, severity: issue.lint.severity, issues: vec![issue.clone()] })
            }
        }
    }
    groups.sort_by(|a, b| a.severity.cmp(&b.severity).then(b.issues.len().cmp(&a.issues.len())).then(a.id.cmp(b.id)));
    groups
}

/// The tree row's count: errors, else warnings, and its severity; none
/// without either.
pub fn badge(counts: [usize; 3]) -> Option<(usize, Severity)> {
    if counts[0] > 0 {
        Some((counts[0], Severity::Error))
    } else if counts[1] > 0 {
        Some((counts[1], Severity::Warn))
    } else {
        None
    }
}

pub struct IssuesView {
    set_cards: Entity<SetCards>,
    path: PathBuf,
    /// The severities shown.
    shown: Vec<Severity>,
    /// The groups showing all their rows.
    expanded: HashSet<&'static str>,
    /// What the last one-click fix did: "Fixed 11 cards (etb-wording)".
    message: Option<SharedString>,
    scroll: ScrollHandle,
    _subscription: Subscription,
}

impl EventEmitter<OverviewEvent> for IssuesView {}

impl IssuesView {
    pub fn new(set_cards: Entity<SetCards>, cx: &mut Context<Self>) -> Self {
        let root = set_cards.read(cx).project().read(cx).root.clone();
        let subscription = cx.observe(&set_cards, |_, _, cx| cx.notify());
        Self {
            set_cards,
            path: root.join(TAB_FILE),
            shown: vec![Severity::Error, Severity::Warn, Severity::Info],
            expanded: HashSet::new(),
            message: None,
            scroll: ScrollHandle::new(),
            _subscription: subscription,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Shows or hides a severity's lints.
    pub fn toggle(&mut self, severity: Severity, cx: &mut Context<Self>) {
        match self.shown.iter().position(|s| *s == severity) {
            Some(ix) => drop(self.shown.remove(ix)),
            None => self.shown.push(severity),
        }
        cx.notify();
    }

    /// Shows what a one-click fix did, under the heading.
    pub fn set_message(&mut self, message: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.message = Some(message.into());
        cx.notify();
    }

    #[cfg(test)]
    pub fn message(&self) -> Option<&SharedString> {
        self.message.as_ref()
    }

    /// The groups shown now.
    pub fn groups(&self, cx: &App) -> Vec<Group> {
        groups(self.set_cards.read(cx).issues(), &self.shown)
    }
}

#[cfg(test)]
mod tests;
