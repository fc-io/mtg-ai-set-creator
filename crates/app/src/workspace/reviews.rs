//! Review threads (`card::reviews`, `docs/features.md`): a card tab's
//! Review view sends a comment, Resolve or Reopen ([`ReviewAction`]); the
//! comment is written as a file of its own by the signed-in GitHub
//! account ([`author`]), the card's flag set or cleared through its tab,
//! and the history commits it at once ("Comment on card/x.toml"). A
//! constructed deck's Review is this one too: its thread is in its
//! collection's folder and its commits the library's ("Comment on deck Burn").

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

/// The folder whose git config names who comments on the file at `path`
/// of the set or library at `root`: a deck's own collection, which may be a
/// repository of its own; else `root`.
pub fn home(root: &Path, path: &Path) -> PathBuf {
    let collection = path.parent().and_then(Path::parent).filter(|_| {
        let rel = card::paths::try_rel(root, path);
        rel.and_then(|rel| card::play::key_of_rel(&rel)).is_some_and(|key| card::play::split_key(&key).is_some())
    });
    collection.unwrap_or(root).to_path_buf()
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
/// default for shared sets. Asked again only when a config file git reads
/// it from has changed ([`config_stamp`]): running git takes tens of
/// milliseconds, and every message to the agent asks who sends it.
pub fn git_user_name(root: &Path) -> Option<String> {
    use std::collections::HashMap;
    use std::sync::Mutex;
    /// Each folder's name, with the config it was read from.
    type Known = HashMap<PathBuf, (ConfigStamp, Option<String>)>;
    static KNOWN: Mutex<Option<Known>> = Mutex::new(None);
    let stamp = config_stamp(root);
    if let Some(stamp) = &stamp
        && let Some((known, name)) = KNOWN.lock().ok().and_then(|known| known.as_ref()?.get(root).cloned())
        && known == *stamp
    {
        return name;
    }
    // Without a git, asked again later: it may come while the app runs.
    if !card::git_check::installed() {
        return None;
    }
    let name = ask_git_user_name(root);
    if let (Some(stamp), Ok(mut known)) = (stamp, KNOWN.lock()) {
        known.get_or_insert_with(HashMap::new).insert(root.to_path_buf(), (stamp, name.clone()));
    }
    name
}

/// The folders git was asked in, for tests to count.
#[cfg(test)]
pub(super) static ASKED_GIT: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

fn ask_git_user_name(root: &Path) -> Option<String> {
    #[cfg(test)]
    ASKED_GIT.lock().unwrap().push(root.to_path_buf());
    let output = card::platform::command(card::git_check::program())
        .args(["config", "user.name"])
        .current_dir(root)
        .output()
        .ok()?;
    let name = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (output.status.success() && !name.is_empty() && name != card::history::DEFAULT_NAME).then_some(name)
}

/// The environment git reads its config by, and each config file's size and
/// time.
#[derive(Clone, PartialEq)]
struct ConfigStamp {
    env: Vec<Option<std::ffi::OsString>>,
    files: Vec<(PathBuf, Option<(std::time::SystemTime, u64)>)>,
}

/// What `git config user.name` in `root` would read, to tell when to ask
/// again: the repository's config (the first `.git` folder up from
/// `root`), the global ones, the system one and the variables that move
/// them. `None` (always ask) for a repository whose `.git` is a file (a
/// worktree or submodule, whose config is elsewhere). A file another
/// includes isn't followed.
fn config_stamp(root: &Path) -> Option<ConfigStamp> {
    const VARS: [&str; 8] = [
        "HOME",
        "XDG_CONFIG_HOME",
        "GIT_CONFIG_GLOBAL",
        "GIT_CONFIG_SYSTEM",
        "GIT_CONFIG_NOSYSTEM",
        "GIT_CONFIG_COUNT",
        "GIT_CONFIG_PARAMETERS",
        "GIT_DIR",
    ];
    let env: Vec<_> = VARS.iter().map(std::env::var_os).collect();
    let mut paths = Vec::new();
    for dir in root.ancestors() {
        let git = dir.join(".git");
        match std::fs::metadata(&git) {
            Ok(meta) if meta.is_dir() => {
                paths.push(git.join("config"));
                break;
            }
            Ok(_) => return None,
            Err(_) => {}
        }
    }
    let home = dirs::home_dir().unwrap_or_default();
    match std::env::var_os("GIT_CONFIG_GLOBAL") {
        Some(global) => paths.push(PathBuf::from(global)),
        None => {
            paths.push(home.join(".gitconfig"));
            let xdg = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".config"));
            paths.push(xdg.join("git/config"));
        }
    }
    paths.push(std::env::var_os("GIT_CONFIG_SYSTEM").map(PathBuf::from).unwrap_or_else(|| "/etc/gitconfig".into()));
    let files = paths
        .into_iter()
        .map(|path| {
            let meta = std::fs::metadata(&path).ok().and_then(|meta| Some((meta.modified().ok()?, meta.len())));
            (path, meta)
        })
        .collect();
    Some(ConfigStamp { env, files })
}

impl Workspace {
    /// What the history calls the card or deck at `path`:
    /// "card/serra_angel.toml", "deck Burn".
    pub(super) fn review_subject(&self, path: &Path, cx: &App) -> String {
        match self.deck_key_of(path) {
            Some(key) => format!("deck {}", self.deck_name(&key)),
            None => card::paths::rel(&self.root(cx), path),
        }
    }

    /// Carries out the Review view's `action` on the card or deck at `path`.
    pub(super) fn review_action(
        &mut self,
        path: PathBuf,
        action: &ReviewAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let root = self.root(cx);
        let author = author(&home(&root, &path), cx);
        let flagged = self.card_tab_for(&path, cx).is_some_and(|tab| tab.read(cx).is_flagged(cx));
        // A deck's waiting edits are saved before its flag changes, and may
        // become a deck of their own: the comment goes with the flag. What
        // can't be saved is said when the flag is changed.
        let path = match self.deck_key_of(&path) {
            Some(key) if flagged == matches!(action, ReviewAction::Resolve) => {
                self.settle_deck(&key, cx).ok().and_then(|key| self.deck_file(&key)).unwrap_or(path)
            }
            _ => path,
        };
        let rel = self.review_subject(&path, cx);
        let (text, kind, message) = match action {
            ReviewAction::Send(text) => (text.clone(), Kind::Comment, format!("Comment on {rel}")),
            ReviewAction::Resolve => (format!("{} resolved", author.label()), Kind::Resolves, format!("Resolve {rel}")),
            ReviewAction::Reopen => (format!("{} reopened", author.label()), Kind::Reopens, format!("Reopen {rel}")),
        };
        if let Err(err) = reviews::write(&root, &path, &author, &text, card::archive::now(), kind) {
            self.notice = Some(format!("Couldn't write the comment: {err:#}").into());
            cx.notify();
            return;
        }
        match action {
            ReviewAction::Send(_) | ReviewAction::Reopen if !flagged => {
                self.change_flags(std::slice::from_ref(&path), Some(""), window, cx);
            }
            ReviewAction::Resolve if flagged => {
                self.change_flags(std::slice::from_ref(&path), None, window, cx);
            }
            _ => {}
        }
        self.reviews_changed(cx);
        self.commit_history(Some(message), cx);
        cx.notify();
    }

    /// Opens the card or deck at `path` on its Review view.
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
