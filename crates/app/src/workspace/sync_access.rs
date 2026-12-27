//! Whether the account may push to a shared set's repository. Someone
//! else's set opened without an invitation pulls fine, but GitHub turns
//! every push away (`Outcome::ReadOnly`): the status bar says so instead
//! of asking to sign in again. Asked of GitHub (`can_push`) when the set
//! opens, after a refused push, on each sync while read-only (pushing only
//! once it may) and when the status is clicked; kept for the session in
//! the set's `SyncState`.

use std::path::Path;

use sync::git::Repo;
use sync::github::{self, RepoInfo};

use super::*;
use crate::github::account;

/// The set's repository, which the account may only read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ReadOnly {
    /// `owner/name`, when the remote is on GitHub.
    pub(super) repo: Option<(String, String)>,
}

impl ReadOnly {
    pub(super) fn from_remote(url: Option<&str>) -> Self {
        Self { repo: url.and_then(sync::setup::github_slug) }
    }

    fn owner(&self) -> &str {
        self.repo.as_ref().map_or("the owner", |(owner, _)| owner.as_str())
    }

    /// The status bar's label and tooltip.
    pub(super) fn label(&self, outgoing: usize) -> (String, String) {
        let waiting = if outgoing > 0 { format!(" · ↑ {outgoing}") } else { String::new() };
        let tip = format!(
            "You can see this set and pull others' changes; yours stay on this computer until {} invites you. \
             Click for more",
            self.owner()
        );
        (format!("👁 Read-only · ask the owner to invite you{waiting}"), tip)
    }
}

/// Asks GitHub whether the account may push to the set at `root`'s
/// repository; `None` without a token or a GitHub remote.
pub(super) fn check(root: &Path) -> Option<anyhow::Result<RepoInfo>> {
    let token = account::token()?;
    let (owner, name) = sync::setup::github_slug(&Repo::new(root).config("remote.origin.url")?)?;
    Some(github::get_repo(&token, &owner, &name))
}

/// Whether a sync should push: always unless read-only is known; then
/// only if a check just found it may (an invitation accepted).
pub(super) fn may_push(known_read_only: bool, checked: Option<&anyhow::Result<RepoInfo>>) -> bool {
    !known_read_only || matches!(checked, Some(Ok(repo)) if repo.can_push)
}

/// What a check makes of the cached answer: unchanged when GitHub
/// couldn't be asked.
pub(super) fn after_check(known: Option<ReadOnly>, checked: Option<anyhow::Result<RepoInfo>>) -> Option<ReadOnly> {
    match checked {
        Some(Ok(repo)) if repo.can_push => None,
        Some(Ok(repo)) => Some(ReadOnly { repo: Some((repo.owner, repo.name)) }),
        _ => known,
    }
}

impl Workspace {
    /// Asks GitHub in the background whether the set or collection at `root`
    /// may push; pushes
    /// what waits if it just became able to.
    pub(super) fn check_access(&mut self, root: &Path, cx: &mut Context<Self>) {
        let (root, at) = (root.to_path_buf(), root.to_path_buf());
        let task = cx.background_spawn(async move { check(&root) });
        cx.spawn(async move |this, cx| {
            let checked = task.await;
            this.update(cx, |this, cx| {
                let state = this.sync_of_mut(&at);
                let was = state.read_only.is_some();
                state.read_only = after_check(state.read_only.take(), checked);
                if was && state.read_only.is_none() && state.status.outgoing > 0 {
                    this.sync_now(&at, cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::{ReadOnly, RepoInfo, after_check, may_push};

    fn repo(can_push: bool) -> RepoInfo {
        RepoInfo {
            owner: "fc-io".into(),
            name: "draft-night".into(),
            private: true,
            html_url: "https://github.com/fc-io/draft-night".into(),
            can_push,
            can_admin: false,
        }
    }

    #[test]
    fn pushes_unless_known_read_only_and_not_yet_invited() {
        assert!(may_push(false, None));
        assert!(!may_push(true, None));
        assert!(!may_push(true, Some(&Ok(repo(false)))));
        assert!(!may_push(true, Some(&Err(anyhow::anyhow!("offline")))));
        assert!(may_push(true, Some(&Ok(repo(true)))));
    }

    #[test]
    fn a_check_updates_the_cached_answer() {
        let known = ReadOnly::from_remote(Some("https://github.com/fc-io/draft-night.git"));
        assert_eq!(known.repo, Some(("fc-io".into(), "draft-night".into())));
        assert_eq!(after_check(None, Some(Ok(repo(false)))), Some(known.clone()));
        assert_eq!(after_check(Some(known.clone()), Some(Ok(repo(true)))), None);
        assert_eq!(after_check(Some(known.clone()), Some(Err(anyhow::anyhow!("offline")))), Some(known.clone()));
        assert_eq!(after_check(None, None), None);
    }

    #[test]
    fn the_label_names_the_owner_and_what_waits() {
        let known = ReadOnly::from_remote(Some("https://github.com/fc-io/draft-night.git"));
        let (label, tip) = known.label(0);
        assert_eq!(label, "👁 Read-only · ask the owner to invite you");
        assert!(tip.contains("until fc-io invites you"), "{tip}");
        assert_eq!(known.label(2).0, "👁 Read-only · ask the owner to invite you · ↑ 2");
        assert!(ReadOnly::from_remote(Some("/tmp/remote.git")).label(0).1.contains("until the owner invites"));
    }
}
