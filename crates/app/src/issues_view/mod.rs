//! Issues: every lint of the set grouped by kind (its id), worst first,
//! each group with its count and "Fix all (n)" when its lints have
//! one-click fixes (applied at once, one history commit:
//! `workspace/quick_fix.rs`), else "✦ Fix all of this kind" (the agent
//! makes the fixes, with Undo in its chat), a row's "Fix" for its own, with an errors / warnings /
//! suggestions filter and when they were checked. Above them, the cards
//! flagged for review as a group of their own ([`flagged`]): each with its
//! mana cost, the last comments of its review thread (opening the card on
//! its Review view, to reply), Clear Flag and ✦ Review flagged, shown or hidden by
//! the filter's "n flagged" (not lints, so never in the lint counts). A tab of
//! its own that the file tree shows as "Issues" beside `set.toml`, with a
//! count (no file: [`TAB_FILE`] is only its name). The lints come from the
//! workspace's [`SetCards`].

mod render;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use card::Card;
use card::lang::Locale;
use card::lint::Severity;
use gpui_kit::*;

use crate::set_cards::{Issue, SetCards};
use crate::set_overview::OverviewEvent;

/// Issues' tab path: no file, and the file tree's "Issues" row.
pub const TAB_FILE: &str = ".mtg/issues";

/// Rows a group shows before "Show all".
const ROWS_SHOWN: usize = 6;

/// The flagged cards' key in [`IssuesView::expanded`], beside lint ids.
const FLAGGED: &str = "flagged";

/// A card flagged for review: its file, name (as the app lists it,
/// [`crate::card_names`]), mana cost and the last comments of its review
/// thread (`card::reviews::latest`).
#[derive(Clone, Debug, PartialEq)]
pub struct Flagged {
    pub path: PathBuf,
    pub name: String,
    /// `{2}{W}`; a card with faces, theirs joined with ` // `.
    pub cost: String,
    /// The thread's last comments, cut to [`card::reviews::PREVIEW_CHARS`].
    pub comments: Vec<card::reviews::Line>,
    /// How many comments the thread has.
    pub count: usize,
}

/// The card's mana cost as the row shows it: its own, else its faces'.
fn cost(card: &Card) -> String {
    let own = card.mana_cost.as_deref().map(str::trim).filter(|cost| !cost.is_empty());
    match own {
        Some(cost) => cost.to_string(),
        None => card
            .faces
            .iter()
            .filter_map(|face| face.mana_cost.as_deref().map(str::trim).filter(|cost| !cost.is_empty()))
            .collect::<Vec<_>>()
            .join(" // "),
    }
}

/// The flagged ones of `cards` with their threads, in the order given
/// (collector numbers), named as `names` lists them.
pub fn flagged<'a>(
    cards: impl IntoIterator<Item = (&'a PathBuf, &'a Card, &'a [card::reviews::Comment])>,
    names: &Locale,
) -> Vec<Flagged> {
    cards
        .into_iter()
        .filter(|(_, card, _)| card.is_flagged())
        .map(|(path, card, thread)| Flagged {
            path: path.clone(),
            name: names.name(card).to_string(),
            cost: cost(card),
            comments: card::reviews::latest(thread, card::reviews::PREVIEW_COMMENTS, card::reviews::PREVIEW_CHARS),
            count: thread.len(),
        })
        .collect()
}

/// What an issue's row calls what it's on: its card's name as `names`
/// lists it, else the issue's own name (an image's path). The issue keeps
/// the English name for the agent's prompts and fix messages.
pub fn row_name(issue: &Issue, card: Option<&Card>, names: &Locale) -> String {
    match card {
        Some(card) => names.name(card).to_string(),
        None => issue.name.clone(),
    }
}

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
    // Each id's place in `groups`, so an issue finds its group at once.
    let mut at: HashMap<&'static str, usize> = HashMap::new();
    for issue in issues.iter().filter(|issue| shown.contains(&issue.lint.severity)) {
        match at.get(issue.lint.id) {
            Some(&ix) => {
                let group = &mut groups[ix];
                group.severity = group.severity.min(issue.lint.severity);
                group.issues.push(issue.clone());
            }
            None => {
                at.insert(issue.lint.id, groups.len());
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
    /// Whether the flagged cards are shown.
    show_flagged: bool,
    /// The groups showing all their rows.
    expanded: HashSet<&'static str>,
    /// What the last one-click fix did: "Fixed 11 cards (etb-wording)".
    message: Option<SharedString>,
    /// The groups and flagged cards shown, worked out again when the
    /// cards or the severities shown change, not on every draw.
    groups: Vec<Group>,
    flagged: Vec<Flagged>,
    scroll: ScrollHandle,
    _subscription: Subscription,
}

impl EventEmitter<OverviewEvent> for IssuesView {}

impl IssuesView {
    pub fn new(set_cards: Entity<SetCards>, cx: &mut Context<Self>) -> Self {
        let root = set_cards.read(cx).project().read(cx).root.clone();
        let subscription = cx.observe(&set_cards, |this: &mut Self, _, cx| this.refresh(cx));
        let mut this = Self {
            set_cards,
            path: root.join(TAB_FILE),
            shown: vec![Severity::Error, Severity::Warn, Severity::Info],
            show_flagged: true,
            expanded: HashSet::new(),
            message: None,
            groups: Vec::new(),
            flagged: Vec::new(),
            scroll: ScrollHandle::new(),
            _subscription: subscription,
        };
        this.refresh(cx);
        this
    }

    /// Works out the groups and the flagged cards again.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        let set_cards = self.set_cards.read(cx);
        self.groups = groups(set_cards.issues(), &self.shown);
        let names = crate::card_names::locale(&set_cards.project().read(cx).set);
        self.flagged =
            flagged(set_cards.flagged().map(|(path, cached)| (path, &*cached.card, set_cards.thread(path))), names);
        cx.notify();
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
        self.refresh(cx);
    }

    /// Shows or hides the flagged cards.
    pub fn toggle_flagged(&mut self, cx: &mut Context<Self>) {
        self.show_flagged = !self.show_flagged;
        cx.notify();
    }

    /// Shows what a one-click fix did, under the heading.
    pub fn set_message(&mut self, message: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.message = Some(message.into());
        cx.notify();
    }

    #[cfg(test)]
    pub fn set_cards_for_test(&self) -> &Entity<SetCards> {
        &self.set_cards
    }

    #[cfg(test)]
    pub fn message(&self) -> Option<&SharedString> {
        self.message.as_ref()
    }

    /// The groups shown now.
    #[cfg(test)]
    pub fn groups(&self) -> &[Group] {
        &self.groups
    }

    /// The flagged cards, in collector-number order.
    #[cfg(test)]
    pub fn flagged(&self) -> &[Flagged] {
        &self.flagged
    }

    /// The names `issues`' rows show ([`row_name`]).
    fn row_names<'a>(&self, issues: impl Iterator<Item = &'a Issue>, cx: &App) -> Vec<String> {
        let set_cards = self.set_cards.read(cx);
        let names = crate::card_names::locale(&set_cards.project().read(cx).set);
        issues.map(|issue| row_name(issue, set_cards.get(&issue.path).map(|cached| &*cached.card), names)).collect()
    }
}

#[cfg(test)]
mod tests;
