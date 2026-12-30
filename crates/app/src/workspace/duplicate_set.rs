//! File ▸ Duplicate Set… (`docs/features.md`, "Sets"; `docs/github.md`,
//! "Duplicating a set"): the open set copied into the sets folder
//! under a new name and code ([`card::duplicate`]), opened in this window
//! with a fresh history of its own; shared as a new private repository
//! ([`sync::setup::share_duplicate`]) and the people asked for invited, if
//! the dialog says so. The original is left as it is.

use sync::engine::Outcome;
use sync::git::Repo;

use super::*;
use crate::set_dialog::{Kind, Original, Request, SetDialog};

actions!(workspace, [DuplicateSet]);

/// What a finished duplicate left to do here.
struct Duplicated {
    dir: PathBuf,
    /// The first sync of a shared copy.
    outcome: Option<Outcome>,
    /// The repository's `owner/name`, if shared.
    repo: Option<String>,
    /// "anna: …" for each invitation that failed.
    failed: Vec<String>,
    /// The links made again in the copy ([`card::duplicate::copy_content`]).
    links: Vec<card::duplicate::CopiedLink>,
}

impl Workspace {
    pub(super) fn duplicate_set(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.root(cx);
        let repo = card::history::is_shared(&root)
            .then(|| Repo::new(&root).config("remote.origin.url"))
            .flatten()
            .and_then(|url| sync::setup::github_slug(&url));
        let project = self.project.read(cx);
        let magic = card::magic_set::is_real(&root);
        let mut code = project.set.code.clone();
        if magic {
            let own = self.own_sets();
            let base: String = code.chars().filter(char::is_ascii_alphanumeric).take(5).collect();
            let base = if base.is_empty() { "SET" } else { &base };
            code = (2..1000)
                .map(|n| format!("{base}{n}"))
                .find(|s| crate::magic_set::code_problem(&own, s).is_none())
                .unwrap_or_default();
        }
        let original = Original { name: project.display_name(), code, repo, magic };
        self.show_set_dialog(Kind::Duplicate(original), window, cx);
    }

    /// Makes the duplicate the dialog asked for (in the background), then
    /// opens it.
    pub(super) fn run_duplicate(
        &mut self,
        request: Request,
        dialog: Entity<SetDialog>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Before a repository is made for it.
        if request.share
            && let Err(err) = card::magic_set::check_shareable(&self.root(cx))
        {
            return dialog.update(cx, |dialog, cx| dialog.failed(format!("{err:#}"), cx));
        }
        if card::magic_set::is_real(&self.root(cx))
            && let Some(problem) =
                crate::magic_set::code_problem(&self.own_sets(), request.code.as_deref().unwrap_or(""))
        {
            return dialog.update(cx, |dialog, cx| dialog.failed(problem, cx));
        }
        // The last edits are the copy's too.
        self.write_all(cx);
        self.commit_history_now(None);
        let from = self.root(cx);
        let what = if request.share { "Copying the set and creating its repository…" } else { "Copying the set…" };
        dialog.update(cx, |dialog, cx| dialog.working(what, cx));
        let identity = crate::github::account::get(cx).identity();
        let token = crate::github::account::token();
        let task = cx.background_spawn(async move { duplicate(&from, &request, identity, token) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |this, window, cx| {
                match result {
                    Ok(done) => {
                        this.open_project(done.dir.clone(), window, cx);
                        if let Some(outcome) = done.outcome {
                            this.sync_finished(&this.root(cx), outcome, cx);
                        }
                        let shared = done.repo.map(|repo| format!(", shared as {repo}")).unwrap_or_default();
                        let mut notice = format!("Now working in the copy{shared} (the original is unchanged)");
                        if let Some(links) = card::duplicate::links_notice(&done.links) {
                            notice = format!("{notice}. {links}");
                        }
                        this.notice = Some(notice.into());
                        if done.failed.is_empty() {
                            this.close_set_dialog(window, cx);
                        } else {
                            dialog.update(cx, |dialog, cx| dialog.invites_failed(done.failed, cx));
                        }
                    }
                    Err(err) => dialog.update(cx, |dialog, cx| dialog.failed(format!("{err:#}"), cx)),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

/// Copies the set at `from` as `request` says; shares it and sends the
/// invitations if asked. The repository is made first, so a name GitHub
/// refuses leaves nothing behind on disk.
fn duplicate(
    from: &Path,
    request: &Request,
    identity: Option<sync::setup::Identity>,
    token: Option<String>,
) -> anyhow::Result<Duplicated> {
    let repo = match (request.share, &token) {
        (false, _) => None,
        (true, None) => anyhow::bail!("Sign in to GitHub to share the copy"),
        (true, Some(token)) => {
            // Before a repository is made on GitHub for it.
            sync::git::ready()?;
            let name = sync::github::repo_name(&request.name);
            Some(sync::github::create_repo(token, &name, true, &sync::github::set_description(&request.name))?)
        }
    };
    if let Some(parent) = request.dir.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let parent = request.dir.parent().ok_or_else(|| anyhow::anyhow!("Choose a folder for the copy."))?;
    let staging = tempfile::Builder::new().prefix(".copying-").tempdir_in(parent)?;
    let links = card::duplicate::copy_content(from, staging.path())?;
    card::duplicate::rename(staging.path(), &request.name, request.code.as_deref())?;
    anyhow::ensure!(!request.dir.exists(), "The copy's folder already exists.");
    std::fs::rename(staging.path(), &request.dir)?;
    let (Some(repo), Some(token)) = (repo, token) else {
        return Ok(Duplicated { dir: request.dir.clone(), outcome: None, repo: None, failed: Vec::new(), links });
    };
    let identity = match identity {
        Some(identity) => identity,
        None => {
            let user = sync::github::user(&token)?;
            sync::setup::Identity::github(&user.login, user.id, user.name.as_deref())
        }
    };
    let url = sync::setup::github_url(&repo.owner, &repo.name);
    let history = sync::setup::share_duplicate(&request.dir, &url, &identity)?;
    let auth = sync::git::Auth::new(token.clone());
    let outcome = sync::engine::sync(&Repo::new(&request.dir), &history, Some(&auth));
    let failed = request
        .invites
        .iter()
        .filter_map(|who| {
            sync::github::invite(&token, &repo.owner, &repo.name, who).err().map(|err| format!("{who}: {err:#}"))
        })
        .collect();
    Ok(Duplicated { dir: request.dir.clone(), outcome: Some(outcome), repo: Some(repo.full_name()), failed, links })
}
