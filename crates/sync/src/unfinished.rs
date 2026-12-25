//! A git merge or rebase someone started by hand in the set's folder (`git
//! merge`, `git pull` in a terminal) and didn't finish. The app's own
//! merges never leave one (they're made in memory), so one found is always
//! someone else's: the sync waits ([`crate::engine::Outcome::Unfinished`])
//! until it's finished or aborted ([`abort`]).

use std::sync::Mutex;

use anyhow::bail;
use card::history::History;

use crate::git::Repo;

/// What was left half-done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HandOp {
    /// `MERGE_HEAD`: a `git merge` or `git pull`.
    Merge,
    /// `rebase-merge` or `rebase-apply`: a `git rebase` or `git pull --rebase`.
    Rebase,
}

impl HandOp {
    /// "merge", "rebase".
    pub fn name(self) -> &'static str {
        match self {
            HandOp::Merge => "merge",
            HandOp::Rebase => "rebase",
        }
    }
}

/// The half-done merge or rebase in the set's folder, if any.
pub fn detect(repo: &Repo) -> Option<HandOp> {
    let dir = repo.git_dir();
    if dir.join("rebase-merge").exists() || dir.join("rebase-apply").exists() {
        Some(HandOp::Rebase)
    } else if dir.join("MERGE_HEAD").exists() {
        Some(HandOp::Merge)
    } else {
        None
    }
}

/// Aborts it: `git merge --abort` or `git rebase --abort`, which put the
/// files back as they were before it started.
pub fn abort(repo: &Repo, history: &Mutex<History>) -> anyhow::Result<()> {
    let _guard = history.lock().map_err(|_| anyhow::anyhow!("the history is poisoned"))?;
    // Links it puts back come as placeholders (`crate::links`): told.
    let before = crate::links::placeholders(repo);
    match detect(repo) {
        Some(HandOp::Merge) => repo.git(&["merge", "--abort"]).map(drop)?,
        Some(HandOp::Rebase) => repo.git(&["rebase", "--abort"]).map(drop)?,
        None => bail!("there's no merge or rebase to abort"),
    }
    crate::links::not_created_since(repo, &before);
    Ok(())
}
