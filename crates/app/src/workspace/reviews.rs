//! Review threads (`card::reviews`, `docs/features.md`): a card tab's
//! Review view sends a comment, Resolve or Reopen ([`ReviewAction`]); the
//! comment is written as a file of its own by the signed-in GitHub
//! account ([`author`]), the card's flag set or cleared through its tab,
//! and the history commits it at once ("Comment on card/x.toml").

use std::path::{Path, PathBuf};

use card::reviews::{self, Author, Comment, Kind};
use gpui_kit::*;

use super::Workspace;
use crate::card_tab::review_view::ReviewAction;

/// Who writes a comment: the GitHub account's login (and name), else the
/// set's git user.name (not the app's own default), else "You".
pub fn author(root: &Path, cx: &App) -> Author {
    author_or(cx, || git_user_name(root))
}

/// [`author`] with the git user.name from `git_name` (asked only when
/// not signed in), for a caller that keeps it.
pub fn author_or(cx: &App, git_name: impl FnOnce() -> Option<String>) -> Author {
    if let Some(user) = crate::github::account::get(cx).user {
        return Author { login: Some(user.login), name: user.name };
    }
    Author { login: None, name: git_name() }
}

/// Whether `me` ([`author`]) wrote `comment`: the same GitHub login (in
/// any case), or, when `me` isn't signed in, a comment without a login
/// under the same name (both without one: "You").
pub fn is_own(comment: &Comment, me: &Author) -> bool {
    match &me.login {
        Some(login) => comment.login.as_ref().is_some_and(|theirs| theirs.eq_ignore_ascii_case(login)),
        None => comment.login.is_none() && comment.name == me.name,
    }
}

/// `git config user.name` in the set's folder, unless it is the app's
/// default for shared sets.
pub fn git_user_name(root: &Path) -> Option<String> {
    let output = std::process::Command::new("git").args(["config", "user.name"]).current_dir(root).output().ok()?;
    let name = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (output.status.success() && !name.is_empty() && name != card::history::DEFAULT_NAME).then_some(name)
}

impl Workspace {
    /// Carries out the Review view's `action` on the card at `path`.
    pub(super) fn review_action(
        &mut self,
        path: PathBuf,
        action: &ReviewAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let root = self.root(cx);
        let author = author(&root, cx);
        let card = self.card_tab_for(&path, cx).and_then(|tab| tab.read(cx).card().cloned());
        let flagged = card.as_ref().is_some_and(|card| card.is_flagged());
        let rel = card::paths::rel(&root, &path);
        let (text, kind, message) = match action {
            ReviewAction::Send(text) => (text.clone(), Kind::Comment, format!("Comment on {rel}")),
            ReviewAction::Resolve => {
                // The flag's note goes with the flag: kept in the thread.
                let note =
                    card.as_ref().and_then(|card| card.flag_note()).map(|note| format!(" (flag note: “{note}”)"));
                (
                    format!("{} resolved{}", author.label(), note.unwrap_or_default()),
                    Kind::Resolves,
                    format!("Resolve {rel}"),
                )
            }
            ReviewAction::Reopen => (format!("{} reopened", author.label()), Kind::Reopens, format!("Reopen {rel}")),
        };
        if let Err(err) = reviews::write(&root, &path, &author, &text, card::archive::now(), kind) {
            self.notice = Some(format!("Couldn't write the comment: {err:#}").into());
            cx.notify();
            return;
        }
        match action {
            ReviewAction::Send(_) | ReviewAction::Reopen if !flagged => {
                self.set_flags(std::slice::from_ref(&path), Some(""), window, cx)
            }
            ReviewAction::Resolve if flagged => self.set_flags(std::slice::from_ref(&path), None, window, cx),
            _ => {}
        }
        self.reviews_changed(cx);
        self.commit_history(Some(message), cx);
        cx.notify();
    }

    /// Opens the card at `path` on its Review view.
    pub(super) fn open_review(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.open_path(path.clone(), window, cx);
        if let Some(tab) = self.card_tab_for(&path, cx) {
            tab.update(cx, |tab, cx| tab.show_review(window, cx));
        }
    }

    /// A comment file came, went or moved: the card tabs and the set's
    /// views read their threads again.
    pub(super) fn reviews_changed(&mut self, cx: &mut Context<Self>) {
        for tab in self.all_items() {
            if let super::TabItem::Card(tab) = tab {
                tab.update(cx, |tab, cx| tab.refresh_review(cx));
            }
        }
        if let Some((set_cards, _)) = &self.set_cards {
            set_cards.update(cx, |set_cards, cx| set_cards.reload_threads(cx));
        }
    }

    /// Whether the card at `path` shows its Review view.
    #[cfg(test)]
    pub(super) fn shows_review(&self, path: &Path, cx: &App) -> bool {
        self.card_tab_for(path, cx).is_some_and(|tab| tab.read(cx).view() == crate::card_tab::CardView::Review)
    }
}
