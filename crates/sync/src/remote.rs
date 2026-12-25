//! Where a sync fetches from and pushes to. The app shows and checks
//! `origin`'s address as `remote.origin.url` says it (the GitHub
//! repository in the status bar, the API's "may you push?"), but git
//! fetches from and pushes to that address after the repository's own
//! rewrites (`url.<base>.insteadOf`, `pushInsteadOf`) and push address
//! (`remote.origin.pushurl`, a second `url`). A set folder from elsewhere
//! could set those so the person's edits go to another host, over ssh
//! with their own keys, while the app names the GitHub repository. So a
//! sync goes only where `remote.origin.url` says: each address git would
//! use must be the same repository (`card::git_safety::same_repository`: an https
//! address and the ssh one of the same GitHub repository are, a common
//! pushurl), else the sync is refused, naming the settings ([`check`]).
//!
//! The GitHub token goes only with a fetch or push whose addresses are
//! https on github.com ([`Remote::fetch_token`], [`Remote::push_token`],
//! `card::git::token_env`): git sends it there alone anyway, and over ssh
//! nothing of it is needed, so ssh and what it starts (a ProxyCommand)
//! never see it in their environment.

use anyhow::bail;

use crate::git::{Auth, Repo, Token};

/// `origin`'s addresses as git will use them ([`check`]).
#[derive(Debug)]
pub(crate) struct Remote {
    fetch: String,
    push: Vec<String>,
}

impl Remote {
    /// `auth`'s token for a fetch (or `ls-remote`) from `origin`.
    pub fn fetch_token(&self, auth: Option<&Auth>) -> Option<Token> {
        auth.map(|auth| auth.for_urls(&[self.fetch.as_str()]))
    }

    /// `auth`'s token for a push to `origin`, every push address of it.
    pub fn push_token(&self, auth: Option<&Auth>) -> Option<Token> {
        let urls: Vec<&str> = self.push.iter().map(String::as_str).collect();
        auth.map(|auth| auth.for_urls(&urls))
    }
}

#[cfg(test)]
fn is_https(url: &str) -> bool {
    card::git::token_allowed(url)
}

/// `origin`'s addresses as git will use them, or an error naming the
/// settings that send a fetch or push to another repository than
/// `remote.origin.url` says.
pub(crate) fn check(repo: &Repo) -> anyhow::Result<Remote> {
    // The same check opening the set's history makes, for a partial
    // clone's downloads (`card::git_safety::origin_addresses`).
    let Some((fetch, push)) = card::git_safety::origin_addresses(repo.git_dir())? else {
        bail!("this set isn't shared yet")
    };
    // An `http://` address the person gave: unencrypted, and the token
    // never goes there, so a private repository would fail as if the
    // sign-in were wrong, and a push always would.
    if let Some(plain) = std::iter::once(&fetch).chain(&push).find(|url| card::git_safety::is_plain_http(url)) {
        let https = match crate::setup::github_slug(plain) {
            Some((owner, name)) => crate::setup::github_url(&owner, &name),
            None => "an https or ssh address".to_string(),
        };
        bail!(
            "this set's address, {plain}, is plain http, which isn't encrypted and gets no GitHub sign-in: the app \
             syncs over https or ssh only. Point it at {https} (in Terminal, in the set's folder: git remote \
             set-url origin <address>), then sync again"
        );
    }
    Ok(Remote { fetch, push })
}

/// What ssh said, if a failed fetch or push says ssh refused or asked
/// something the app can't answer, with what to do. Not GitHub refusing
/// the token: signing in again wouldn't help.
pub(crate) fn ssh_problem(message: &str) -> Option<String> {
    let said = [
        "Host key verification failed",
        "Permission denied (publickey",
        "hostname contains invalid characters",
        "No more authentication methods",
        "Too many authentication failures",
        // It asked something with nobody to ask (`card::git::NO_ASKPASS`).
        "ssh_askpass: exec(",
    ];
    said.iter().any(|said| message.contains(said)).then(|| {
        format!(
            "{message}\nThis set syncs over ssh, with your own ssh setup, and the app can't answer ssh's questions. \
             In Terminal, run ssh -T git@github.com (or your remote's host) to trust its host key and check that \
             your key is accepted, and add a key with a passphrase to ssh-agent (ssh-add)."
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use card::git_safety::same_repository;

    #[test]
    fn a_github_repository_in_any_of_its_forms_is_the_same() {
        for (a, b) in [
            ("https://github.com/o/r.git", "git@github.com:o/r.git"),
            ("https://github.com/o/r", "ssh://git@github.com/o/r.git"),
            ("https://github.com/Owner/R.git", "git@github.com:owner/r.git"),
            ("/tmp/remote.git", "/tmp/remote.git"),
        ] {
            assert!(same_repository(a, b), "{a} {b}");
        }
        for (a, b) in [
            ("https://github.com/o/r.git", "git@github.com:o/other.git"),
            ("https://github.com/o/r.git", "ssh://git@elsewhere.example/o/r.git"),
            ("https://github.com/o/r.git", "https://gitlab.com/o/r.git"),
            ("/tmp/remote.git", "/tmp/other.git"),
            ("https://github.com/o/r.git", "http://github.com/o/r.git"),
            ("git@github.com:o/r.git", "http://github.com/o/r"),
        ] {
            assert!(!same_repository(a, b), "{a} {b}");
        }
        assert!(same_repository("http://github.com/o/r.git", "http://github.com/o/r.git"), "the same address");
    }

    #[test]
    fn says_what_to_do_when_ssh_refuses() {
        let denied = "git fetch failed: git@github.com: Permission denied (publickey).\nfatal: Could not read from \
                      remote repository.";
        let told = ssh_problem(denied).unwrap();
        assert!(told.starts_with(denied) && told.contains("ssh -T git@github.com") && told.contains("ssh-add"));
        assert!(ssh_problem("git fetch failed: Host key verification failed.\nfatal: …").is_some());
        let asked = "git fetch failed: ssh_askpass: exec(/dev/null): Permission denied\nConnection closed by UNKNOWN";
        assert!(ssh_problem(asked).is_some_and(|told| told.contains("ssh-add")));
        assert_eq!(ssh_problem("fatal: Authentication failed for 'https://github.com/o/r.git/'"), None);
        assert!(!is_https("ssh://git@github.com/o/r") && is_https("HTTPS://github.com/o/r") && !is_https("http://x"));
        let auth = Auth::new("ghp_x");
        let remote = Remote { fetch: "git@github.com:o/r.git".into(), push: vec!["https://github.com/o/r.git".into()] };
        assert_eq!(format!("{:?}", remote.fetch_token(Some(&auth))), "Some(Token(none))");
        assert_eq!(format!("{:?}", remote.push_token(Some(&auth))), "Some(Token(…))");
    }
}
