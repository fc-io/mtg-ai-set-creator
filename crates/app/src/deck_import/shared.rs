//! The account's own and shared sets on GitHub, for a card whose line names
//! a set that isn't on this computer: matched by the set's code alone, the
//! one each repository's `set.toml` says. A repository is never guessed.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context as _, Result};

use super::*;

/// A set in a repository of the account's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SharedSet {
    pub owner: String,
    pub name: String,
    pub set_name: String,
    pub code: String,
}

/// Where the account's sets are: GitHub, or a test's.
pub trait Shared: Send + Sync {
    fn list(&self) -> Result<Vec<SharedSet>>;
    /// Downloads one into a new folder of `dir`; the folder.
    fn fetch(&self, set: &SharedSet, dir: &Path) -> Result<PathBuf>;
}

struct TheShared(Arc<dyn Shared>);

impl Global for TheShared {}

/// Asks `shared` instead of GitHub.
#[cfg(test)]
pub fn set_shared(shared: Arc<dyn Shared>, cx: &mut App) {
    cx.set_global(TheShared(shared));
}

pub(super) fn signed_in(cx: &App) -> bool {
    cx.has_global::<TheShared>() || crate::github::account::get(cx).signed_in
}

fn source(cx: &App) -> Arc<dyn Shared> {
    match cx.try_global::<TheShared>() {
        Some(shared) => shared.0.clone(),
        None => Arc::new(OnGitHub(crate::github::account::get(cx).identity())),
    }
}

struct OnGitHub(Option<sync::setup::Identity>);

impl Shared for OnGitHub {
    fn list(&self) -> Result<Vec<SharedSet>> {
        let token = crate::github::account::token().context("Sign in to GitHub first.")?;
        let sets = sync::github::list_set_codes(&token)?;
        Ok(sets.into_iter().map(|(owner, name, set_name, code)| SharedSet { owner, name, set_name, code }).collect())
    }

    fn fetch(&self, set: &SharedSet, dir: &Path) -> Result<PathBuf> {
        let token = crate::github::account::token().context("Sign in to GitHub first.")?;
        let identity = match self.0.clone() {
            Some(identity) => identity,
            None => {
                let user = sync::github::user(&token)?;
                sync::setup::Identity::github(&user.login, user.id, user.name.as_deref())
            }
        };
        std::fs::create_dir_all(dir)?;
        let taken = std::fs::read_dir(dir)?.flatten().filter_map(|entry| entry.file_name().into_string().ok());
        let folder = dir.join(card::play::plain_name(&set.name, &taken.collect::<Vec<_>>(), "Set", " set"));
        let url = sync::setup::github_url(&set.owner, &set.name);
        sync::setup::clone(&url, &folder, Some(&sync::git::Auth::new(&token)), &identity)?;
        Ok(folder)
    }
}

/// What is known of the account's sets.
pub(super) enum Github {
    Busy(String),
    Sets(Vec<SharedSet>),
}

impl DeckImport {
    /// The one set of the account's that has the code `row`'s line names.
    pub(super) fn on_github(&self, row: &Row) -> Option<SharedSet> {
        let Some(Github::Sets(sets)) = &self.github else { return None };
        let code = row.entry.set.as_deref()?;
        let mut found = sets.iter().filter(|set| set.code.eq_ignore_ascii_case(code));
        found.next().filter(|_| found.next().is_none()).cloned()
    }

    /// Look in My GitHub Sets.
    pub(super) fn look_on_github(&mut self, cx: &mut Context<Self>) {
        self.github = Some(Github::Busy("Looking in your GitHub sets…".to_owned()));
        let source = source(cx);
        let list = cx.background_spawn(async move { source.list() });
        cx.spawn(async move |this, cx| {
            let list = list.await;
            this.update(cx, |this, cx| {
                match list {
                    Ok(sets) => {
                        this.github = Some(Github::Sets(sets));
                        let rows = this.draft.iter().flat_map(|draft| draft.missing());
                        if !rows.into_iter().any(|row| this.on_github(row).is_some()) {
                            this.error = Some("None of your GitHub sets has the code a missing card names.".to_owned());
                        }
                    }
                    Err(err) => {
                        this.github = None;
                        this.error = Some(format!("{err:#}"));
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Downloads `set` into the sets folder, for the collection to have.
    pub(super) fn download(&mut self, set: SharedSet, window: &mut Window, cx: &mut Context<Self>) {
        let sets = match self.github.take() {
            Some(Github::Sets(sets)) => sets,
            busy => return self.github = busy,
        };
        self.github = Some(Github::Busy(format!("Downloading {}…", set.set_name)));
        let (source, library) = (source(cx), self.library.clone());
        let dir = crate::project::sets_dir();
        let fetched = cx.background_spawn(async move {
            let root = source.fetch(&set, &dir)?;
            crate::recent::remember(&root, &set.set_name, &set.code);
            let code = library.know_set(&root, &set.set_name, &set.code)?;
            anyhow::Ok(code)
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = fetched.await;
            this.update_in(cx, |this, window, cx| {
                this.github = Some(Github::Sets(sets));
                match result {
                    Ok(code) => this.add_set(&code, window, cx),
                    Err(err) => this.error = Some(format!("{err:#}")),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }
}
