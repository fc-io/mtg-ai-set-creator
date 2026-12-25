//! Running git on a shared set's repository (`<set>/.git`), as the set's
//! history does (`card::history`): the git CLI, with the user's and the
//! system's config, hooks and signing left out, so syncing never runs
//! anything else and never asks for a password in a terminal. GitHub's
//! token goes in an `Authorization` header for `https://github.com/` only,
//! passed in the environment (`GIT_CONFIG_*`), never in the arguments or
//! the repository's config. A transfer that stalls is given up on (as
//! offline, [`is_offline`]) rather than waited for forever; one that
//! keeps moving, a big first push of a set with art, has no time limit.

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use anyhow::{Context as _, bail};
use base64::Engine as _;
use card::git::check;

/// What to tell a user whose computer has no git.
#[cfg(target_os = "macos")]
pub const NO_GIT: &str = "Git isn't installed. Install Apple's Command Line Tools: open Terminal and run \
     `xcode-select --install`, then try again.";
/// What to tell a user whose computer has no git.
#[cfg(windows)]
pub const NO_GIT: &str = "Git isn't installed. Install Git for Windows from https://git-scm.com/download/win \
     (or run `winget install Git.Git`), then restart the app.";
/// What to tell a user whose computer has no git.
#[cfg(not(any(target_os = "macos", windows)))]
pub const NO_GIT: &str = "Git isn't installed. Install it with your package manager (`sudo apt install git`, \
     `sudo dnf install git`), then try again.";

/// Whether a working git is installed (macOS's `/usr/bin/git` is a stub
/// until the Command Line Tools are).
pub fn available() -> bool {
    card::platform::command("git")
        .arg("--version")
        .stdin(Stdio::null())
        .output()
        .is_ok_and(|output| output.status.success())
}

/// A GitHub token, for fetching, pushing and cloning over HTTPS.
#[derive(Clone)]
pub struct Auth {
    token: String,
}

impl Auth {
    pub fn new(token: impl Into<String>) -> Self {
        Self { token: token.into() }
    }

    pub fn token(&self) -> &str {
        &self.token
    }

    /// The environment that gives git the token for github.com, for a
    /// command run elsewhere (a partial clone's lazy fetches in
    /// `card::history`, [`card::history::set_fetch_env`]).
    pub fn env(&self) -> Vec<(String, String)> {
        vec![
            ("GIT_CONFIG_COUNT".into(), "1".into()),
            ("GIT_CONFIG_KEY_0".into(), "http.https://github.com/.extraheader".into()),
            ("GIT_CONFIG_VALUE_0".into(), self.header()),
        ]
    }

    /// The token for a command whose remotes, as git will reach them, are
    /// `urls`: the token where all of them are https on github.com, else
    /// none ([`card::git::token_env`], the one rule). The only way to give
    /// [`command`] a token.
    pub fn for_urls(&self, urls: &[&str]) -> Token {
        Token(card::git::token_env(urls, self.env()))
    }

    /// The header git sends to github.com (as `actions/checkout` does).
    fn header(&self) -> String {
        let basic = base64::engine::general_purpose::STANDARD.encode(format!("x-access-token:{}", self.token));
        format!("Authorization: Basic {basic}")
    }
}

impl std::fmt::Debug for Auth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Auth(…)")
    }
}

/// The token's environment for one command, made by [`Auth::for_urls`]:
/// empty unless that command's remotes are https on github.com.
pub struct Token(Vec<(String, String)>);

impl std::fmt::Debug for Token {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if self.0.is_empty() { "Token(none)" } else { "Token(…)" })
    }
}

/// A git command with the app's settings: no system or global config, no
/// hooks, no signing, no prompts, no credential helpers, no waiting
/// forever on a stalled transfer; `token` where [`Auth::for_urls`] gave
/// one.
pub fn command(token: Option<&Token>) -> Command {
    let mut command = card::git::command();
    // Every command here is on a shared set's repository, or makes one.
    card::git::pin_shared(&mut command);
    command
        .env("GIT_TERMINAL_PROMPT", "0")
        // `git status` from the status bar mustn't take the index's lock
        // from under the history's commits.
        .env("GIT_OPTIONAL_LOCKS", "0")
        // Nobody to ask for an https password: the token is the sign-in.
        // ssh's asker (`SSH_ASKPASS`): `card::git::command`.
        .env("GIT_ASKPASS", card::git::NO_ASKPASS)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .stdin(Stdio::null())
        // No credential helpers: `card::git::PINS`.
        .args([
            "-c",
            "merge.renames=false",
            // Nothing (under 1 byte a second) for five minutes: the
            // connection is dead. As low and as long as that: while GitHub
            // takes in a big push (or packs a big fetch) it sends only
            // keepalives, 5 bytes every 5 seconds, which curl mostly reads
            // as 0 bytes a second (now and then as 1, which restarts the
            // clock), so a higher limit or a shorter time could cut a
            // working transfer short.
            "-c",
            "http.lowSpeedLimit=1",
            "-c",
            "http.lowSpeedTime=300",
        ]);
    if let Some(token) = token {
        command.envs(token.0.iter().cloned());
    }
    command
}

/// Runs `command`; its stdout, or an error with its stderr.
pub fn output(mut command: Command, what: &str) -> anyhow::Result<String> {
    let output = command.output().with_context(|| NO_GIT.to_string())?;
    check(output, what)
}

/// A shared set's repository: its folder and `.git`.
#[derive(Clone, Debug)]
pub struct Repo {
    pub root: PathBuf,
    git_dir: PathBuf,
    /// `origin`'s address as a fetch reaches it, once asked
    /// ([`card::git::origin_url`]): whether a partial clone's downloads
    /// may carry the token.
    origin: std::sync::OnceLock<Option<String>>,
}

impl Repo {
    /// The repository of the set at `root` (its `.git`, which needn't
    /// exist yet).
    pub fn new(root: &Path) -> Self {
        Self { root: root.to_path_buf(), git_dir: root.join(".git"), origin: std::sync::OnceLock::new() }
    }

    pub fn git_dir(&self) -> &Path {
        &self.git_dir
    }

    pub fn exists(&self) -> bool {
        self.git_dir.join("HEAD").is_file()
    }

    /// A command on this repository, with `token` if given. In a partial
    /// clone, one without still has the account's token for the old
    /// versions' files git may fetch from `origin` (a merge's, Force
    /// Sync's counting), where `origin` is https on github.com
    /// ([`card::git::token_env`]).
    pub fn command(&self, token: Option<&Token>) -> Command {
        let mut command = command(token);
        command.env("GIT_DIR", &self.git_dir).env("GIT_WORK_TREE", &self.root).current_dir(&self.root);
        if token.is_none() && card::history::is_partial(&self.git_dir) {
            let origin = self.origin.get_or_init(|| card::git::origin_url(&self.git_dir));
            let urls: Vec<&str> = origin.iter().map(String::as_str).collect();
            command.envs(card::git::token_env(&urls, card::history::fetch_env()));
        }
        command
    }

    /// Runs git with `args`; the whole output, success or not.
    pub fn run(&self, args: &[&str]) -> anyhow::Result<Output> {
        self.command(None).args(args).output().with_context(|| NO_GIT.to_string())
    }

    /// Runs git with `args`; its stdout, or an error with its stderr.
    pub fn git(&self, args: &[&str]) -> anyhow::Result<String> {
        check(self.run(args)?, args.first().unwrap_or(&""))
    }

    /// [`Self::git`] for a fetch, `ls-remote` or push: with `token` if
    /// given ([`Auth::for_urls`] for where it goes), else with none at all,
    /// not even a partial clone's ([`card::history::fetch_env`]).
    pub fn git_auth(&self, token: Option<&Token>, args: &[&str]) -> anyhow::Result<String> {
        let mut command = command(token);
        command.env("GIT_DIR", &self.git_dir).env("GIT_WORK_TREE", &self.root).current_dir(&self.root);
        let output = command.args(args).output().with_context(|| NO_GIT.to_string())?;
        check(output, args.first().unwrap_or(&""))
    }

    /// Runs git with `input` on stdin; its stdout.
    pub fn git_with_input(&self, args: &[&str], input: &[u8], env: &[(&str, &Path)]) -> anyhow::Result<String> {
        use std::io::Write as _;
        let mut command = self.command(None);
        command.args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        for (key, value) in env {
            command.env(key, value);
        }
        let mut child = command.spawn().with_context(|| NO_GIT.to_string())?;
        let mut stdin = child.stdin.take().expect("piped stdin");
        let input = input.to_vec();
        let writer = std::thread::spawn(move || stdin.write_all(&input));
        let output = child.wait_with_output()?;
        writer.join().ok();
        check(output, args.first().unwrap_or(&""))
    }

    /// Runs git with extra environment (a temporary index).
    pub fn git_env(&self, args: &[&str], env: &[(&str, &Path)]) -> anyhow::Result<String> {
        let mut command = self.command(None);
        command.args(args);
        for (key, value) in env {
            command.env(key, value);
        }
        output(command, args.first().unwrap_or(&""))
    }

    /// The commit `rev` names, if it exists.
    pub fn rev(&self, rev: &str) -> Option<String> {
        let output = self.run(&["rev-parse", "-q", "--verify", &format!("{rev}^{{commit}}")]).ok()?;
        output.status.success().then(|| String::from_utf8_lossy(&output.stdout).trim().to_string())
    }

    /// Whether commit `a` is an ancestor of (or is) `b`.
    pub fn is_ancestor(&self, a: &str, b: &str) -> bool {
        self.run(&["merge-base", "--is-ancestor", a, b]).is_ok_and(|output| output.status.success())
    }

    /// How many commits `a` has that `b` hasn't.
    pub fn count(&self, a: &str, b: &str) -> usize {
        self.git(&["rev-list", "--count", &format!("{b}..{a}")])
            .ok()
            .and_then(|out| out.trim().parse().ok())
            .unwrap_or(0)
    }

    /// The bytes of blob `oid`.
    pub fn blob(&self, oid: &str) -> anyhow::Result<Vec<u8>> {
        let output = self.run(&["cat-file", "blob", oid])?;
        if !output.status.success() {
            bail!("git cat-file failed: {}", String::from_utf8_lossy(&output.stderr).trim());
        }
        Ok(output.stdout)
    }

    /// The bytes of each blob of `oids` that exists, read through one
    /// `git cat-file --batch` rather than a process per blob.
    pub fn blobs(&self, oids: &[&str]) -> anyhow::Result<std::collections::HashMap<String, Vec<u8>>> {
        use std::io::Write as _;
        let mut found = std::collections::HashMap::new();
        if oids.is_empty() {
            return Ok(found);
        }
        let mut command = self.command(None);
        command.args(["cat-file", "--batch"]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = command.spawn().with_context(|| NO_GIT.to_string())?;
        let mut stdin = child.stdin.take().expect("piped stdin");
        let input: String = oids.iter().map(|oid| format!("{oid}\n")).collect();
        let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()));
        let output = child.wait_with_output()?;
        writer.join().ok();
        if !output.status.success() {
            bail!("git cat-file failed: {}", String::from_utf8_lossy(&output.stderr).trim());
        }
        // "<oid> <type> <size>\n<bytes>\n" each, or "<oid> missing\n".
        let mut rest = output.stdout.as_slice();
        while let Some(end) = rest.iter().position(|&byte| byte == b'\n') {
            let header = String::from_utf8_lossy(&rest[..end]).into_owned();
            rest = &rest[end + 1..];
            let mut parts = header.split(' ');
            let (Some(oid), Some(kind), Some(size)) = (parts.next(), parts.next(), parts.next()) else { continue };
            let Ok(size) = size.parse::<usize>() else { bail!("git cat-file: unexpected \"{header}\"") };
            let Some(bytes) = rest.get(..size) else { bail!("git cat-file: {oid} cut short") };
            if kind == "blob" {
                found.insert(oid.to_string(), bytes.to_vec());
            }
            rest = rest.get(size + 1..).unwrap_or_default();
        }
        Ok(found)
    }

    /// The blob `path` has in commit `rev`, if any.
    pub fn blob_at(&self, rev: &str, path: &str) -> Option<String> {
        let out = self.git(&["rev-parse", "-q", "--verify", &format!("{rev}:{path}")]).ok()?;
        Some(out.trim().to_string()).filter(|oid| !oid.is_empty())
    }

    /// Writes `bytes` as a blob; its id.
    pub fn write_blob(&self, bytes: &[u8]) -> anyhow::Result<String> {
        Ok(self.git_with_input(&["hash-object", "-w", "--stdin"], bytes, &[])?.trim().to_string())
    }

    /// A config value of the repository's own.
    pub fn config(&self, key: &str) -> Option<String> {
        let out = self.git(&["config", "--get", key]).ok()?;
        Some(out.trim().to_string()).filter(|value| !value.is_empty())
    }

    pub fn set_config(&self, key: &str, value: &str) -> anyhow::Result<()> {
        self.git(&["config", key, value]).map(drop)
    }
}

/// Whether `stderr` from a fetch or push says the network is down (rather
/// than that GitHub refused).
pub fn is_offline(message: &str) -> bool {
    let message = message.to_lowercase();
    [
        "could not resolve host",
        "failed to connect",
        "couldn't connect",
        "network is unreachable",
        "operation timed out",
        "connection timed out",
        "connection refused",
        "unable to access",
        // A transfer that stalled (`http.lowSpeedTime`, curl's error 28).
        "operation too slow",
    ]
    .iter()
    .any(|needle| message.contains(needle))
        && !is_auth_error(&message)
        && !is_no_write_access(&message)
}

/// Whether `stderr` says the token was refused: a bad, expired or missing
/// one, which signing in again fixes. Not [`is_no_write_access`].
pub fn is_auth_error(message: &str) -> bool {
    let message = message.to_lowercase();
    !is_no_write_access(&message)
        && [
            "authentication failed",
            "could not read username",
            "invalid username or token",
            "bad credentials",
            "403",
            "401",
            "permission to",
            "denied",
        ]
        .iter()
        .any(|needle| message.contains(needle))
}

/// Whether `stderr` says GitHub knows the account but it may only read
/// the repository ("Permission to owner/repo.git denied to anna", a 403
/// on push): only an invitation from the owner helps, not signing in.
pub fn is_no_write_access(message: &str) -> bool {
    let message = message.to_lowercase();
    (message.contains("permission to") && message.contains("denied to"))
        || message.contains("write access to repository not granted")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_token_never_shows() {
        let auth = Auth::new("ghp_secret");
        assert_eq!(format!("{auth:?}"), "Auth(…)");
        let token = auth.for_urls(&["https://github.com/o/r.git"]);
        assert_eq!(format!("{token:?}"), "Token(…)");
        let command = command(Some(&token));
        let args: Vec<_> = command.get_args().map(|arg| arg.to_string_lossy().into_owned()).collect();
        assert!(args.iter().all(|arg| !arg.contains("ghp_secret") && !arg.contains("Authorization")));
        assert!(auth.header().starts_with("Authorization: Basic "));
        let in_env = |command: &Command| {
            command.get_envs().any(|(_, value)| value.is_some_and(|value| value.to_string_lossy().contains("Basic")))
        };
        assert!(in_env(&command), "in the environment, for https on github.com");
        assert!(!in_env(&super::command(Some(&auth.for_urls(&["git@github.com:o/r.git"])))), "never for ssh");
    }

    #[test]
    fn tells_offline_from_refused() {
        assert!(is_offline(
            "fatal: unable to access 'https://github.com/a/b.git/': Could not resolve host: github.com"
        ));
        assert!(!is_offline("remote: Permission to a/b.git denied to x. fatal: unable to access …: 403"));
        assert!(is_auth_error("fatal: Authentication failed for 'https://github.com/a/b.git/'"));
    }

    // What git prints when a transfer stalls past `http.lowSpeedTime`.
    const STALLED_FETCH: &str = "git fetch failed: fatal: unable to access 'https://github.com/fc-io/draft-night.git/': \
        Operation too slow. Less than 1 bytes/sec transferred the last 300 seconds";
    const STALLED_PUSH: &str = "git push failed: error: RPC failed; curl 28 Operation too slow. Less than 1 \
        bytes/sec transferred the last 300 seconds\nsend-pack: unexpected disconnect while reading sideband packet\n\
        fatal: the remote end hung up unexpectedly";

    #[test]
    fn a_stalled_transfer_gives_up_as_offline() {
        let args: Vec<_> = command(None).get_args().map(|arg| arg.to_string_lossy().into_owned()).collect();
        assert!(args.contains(&"http.lowSpeedLimit=1".to_string()), "{args:?}");
        assert!(args.contains(&"http.lowSpeedTime=300".to_string()), "{args:?}");
        for message in [STALLED_FETCH, STALLED_PUSH] {
            assert!(is_offline(message), "{message}");
            assert!(!is_auth_error(message), "{message}");
        }
    }

    // What git prints when GitHub turns a token or a push away.
    const NO_WRITE_HTTPS: &str = "git push failed: remote: Permission to fc-io/draft-night.git denied to anna.\n\
        fatal: unable to access 'https://github.com/fc-io/draft-night.git/': The requested URL returned error: 403";
    const NO_WRITE_FINE_GRAINED: &str = "git push failed: remote: Write access to repository not granted.\n\
        fatal: unable to access 'https://github.com/fc-io/draft-night.git/': The requested URL returned error: 403";
    const NO_WRITE_SSH: &str = "git push failed: ERROR: Permission to fc-io/draft-night.git denied to anna.\n\
        fatal: Could not read from remote repository.";
    const BAD_TOKEN: &str = "git fetch failed: remote: Invalid username or token. Password authentication is not \
        supported for Git operations.\nfatal: Authentication failed for 'https://github.com/fc-io/draft-night.git/'";
    const NO_TOKEN: &str =
        "git fetch failed: fatal: could not read Username for 'https://github.com': terminal prompts disabled";
    const UNAUTHORIZED: &str = "git fetch failed: fatal: unable to access 'https://github.com/fc-io/draft-night.git/': \
        The requested URL returned error: 401";

    #[test]
    fn tells_no_write_access_from_a_refused_token() {
        for message in [NO_WRITE_HTTPS, NO_WRITE_FINE_GRAINED, NO_WRITE_SSH] {
            assert!(is_no_write_access(message), "{message}");
            assert!(!is_auth_error(message), "{message}");
            assert!(!is_offline(message), "{message}");
        }
        for message in [BAD_TOKEN, NO_TOKEN, UNAUTHORIZED] {
            assert!(is_auth_error(message), "{message}");
            assert!(!is_no_write_access(message), "{message}");
            assert!(!is_offline(message), "{message}");
        }
    }
}
