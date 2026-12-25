//! Running git the one way both a set's history (`.mtg/`,
//! [`crate::history`]) and its shared repository (`.git`, `crates/sync`)
//! do: apart from the person's own git setup, and its errors with git's
//! message.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Whether git may use a repository in a local folder as a remote: only
/// the tests' stand-ins for GitHub (a bare repository on disk). The app
/// itself talks to GitHub over https, or over ssh with the person's own
/// ssh setup.
const LOCAL_REMOTES: bool = cfg!(any(test, feature = "local-remotes"));

/// What ssh asks when the person's environment names no asker of its own
/// (`SSH_ASKPASS`): nothing it can run, so every question (an unknown
/// host key, a key's passphrase with no agent) is a no at once, ssh's
/// message saying so ("ssh_askpass: exec(/dev/null): Permission denied",
/// then "Host key verification failed"; tried with a real ssh and sshd,
/// 0.1 s). `/dev/null` is there on macOS, every Linux (NixOS too, which
/// has no `/usr/bin/false`) and in Git for Windows' ssh, never a program,
/// and nobody can put one in its place.
pub const NO_ASKPASS: &str = "/dev/null";

/// The settings every app git command pins on its command line, over
/// what a repository's own config says: a set folder can bring that
/// config (`.mtg/history.git/config` in a downloaded folder, a
/// handed-over `.git/config`), and each of these keys there makes git run
/// a program of its choosing or fetch through one. What can't be pinned
/// by a fixed name (`filter.<name>.clean`, `hook.<name>.command`, …) is
/// handled where the repository is opened ([`crate::git_safety`]).
pub const PINS: [&str; 23] = [
    // On every `add`, `diff` and `status`.
    "core.fsmonitor=false",
    // Verifying signatures runs `gpg.program` (`git log` with it on).
    "log.showSignature=false",
    "merge.verifySignatures=false",
    "push.gpgSign=false",
    // Run on a fetch from a repository with alternates.
    "core.alternateRefsCommand=",
    // Asked for a password (a partial clone's download); the person's
    // own `GIT_ASKPASS` still applies.
    "core.askPass=",
    // A submodule, or any repository inside the set's folder, has a
    // config of its own that `status` and `reset` would run git under.
    "diff.ignoreSubmodules=all",
    "submodule.recurse=false",
    "fetch.recurseSubmodules=false",
    "push.recurseSubmodules=no",
    // Transports: https (and http, which never gets the token) and ssh,
    // with the person's own ssh setup (a repository naming its own ssh
    // program is refused, `crate::git_safety`). Not git:// (`core.gitProxy`
    // runs a program), `ext::` (runs one), a local folder (runs its
    // upload-pack under that repository's config) or a remote helper;
    // each named, since a repository's `protocol.<name>.allow` outranks
    // `protocol.allow`.
    "protocol.allow=never",
    "protocol.https.allow=always",
    "protocol.http.allow=always",
    "protocol.ssh.allow=always",
    "protocol.git.allow=never",
    "protocol.ext.allow=never",
    "protocol.fd.allow=never",
    if LOCAL_REMOTES { "protocol.file.allow=always" } else { "protocol.file.allow=never" },
    // No credential helper, the repository's or one for its URL (an empty
    // value clears what came before, `credential.<url>.helper` too): the
    // token goes in a header (`crates/sync`), and nothing else is asked.
    "credential.helper=",
    // Bundles a fetch would download first, from an address the
    // repository (`fetch.bundleURI`, empty turns it off: tried) or the
    // server names; and promisor remotes the server would add.
    "fetch.bundleURI=",
    "transfer.bundleURI=false",
    "promisor.acceptFromServer=None",
    // ssh, when the person's environment names none (`GIT_SSH_COMMAND`,
    // `GIT_SSH` win over this): their `~/.ssh/config` and keys as ever,
    // but a set's address can't reach a host their ssh doesn't already
    // know (checked before any key is offered: no question asked, none
    // answered), and nothing is forwarded to it, their agent above all,
    // nor run here after connecting. Options on the command line win over
    // `~/.ssh/config` (tried with `ssh -G`).
    "core.sshCommand=ssh -o StrictHostKeyChecking=yes -o ForwardAgent=no -o ClearAllForwardings=yes -o \
     PermitLocalCommand=no",
];

/// What every command on a shared set's repository (`<set>/.git`) also
/// pins: git starts no housekeeping of its own there (`git maintenance run
/// --auto` after a commit, fetch or merge, detached by default), which
/// would run under whatever `gc.*` and `maintenance.*` settings the set
/// brought: a `gc.recentObjectsHook` program, pruning at once
/// (`gc.pruneExpire=now`) while the app writes objects it is about to
/// commit. The sync packs the repository itself, under git's defaults
/// (`sync::engine`). The app's own history keeps git's housekeeping: its
/// settings are the app's ([`crate::git_safety::clean_history`]).
pub const SHARED_PINS: [&str; 2] = ["maintenance.auto=false", "gc.auto=0"];

/// Adds [`SHARED_PINS`] to `command`.
pub fn pin_shared(command: &mut Command) {
    for pin in SHARED_PINS {
        command.args(["-c", pin]);
    }
}

/// A `git` command that reads no system or global config and no index
/// or pathspec settings from the environment, and runs no hooks, no
/// file-system monitor and nothing else a repository's config could
/// name by a fixed key ([`PINS`]), signs nothing, keeps line endings as
/// written and writes paths unquoted. Callers add the repository and
/// what else they need.
pub fn command() -> Command {
    let mut command = crate::platform::command("git");
    #[cfg(any(test, feature = "local-remotes"))]
    TEST_ENV.with(|env| {
        for (name, value) in env.borrow().iter() {
            match value {
                Some(value) => command.env(name, value),
                None => command.env_remove(name),
            };
        }
    });
    // git runs in the set's folder, and it, ssh and a remote helper are
    // looked up on PATH from there: an empty or relative entry
    // (`PATH=:/usr/bin`, `.`) would run a `git` or `ssh` the set brought.
    // Absolute entries only.
    if let Some(path) = env_var("PATH") {
        let dirs: Vec<PathBuf> = std::env::split_paths(&path).collect();
        if dirs.iter().any(|dir| !dir.is_absolute())
            && let Ok(kept) = std::env::join_paths(dirs.iter().filter(|dir| dir.is_absolute()))
        {
            command.env("PATH", kept);
        }
    }
    command.env("GIT_CONFIG_NOSYSTEM", "1").env("GIT_CONFIG_GLOBAL", "/dev/null").env_remove("GIT_INDEX_FILE");
    // ssh never asks on the terminal the app may have been started from,
    // where a sync would wait for good: it asks the person's own asker
    // (`SSH_ASKPASS`, a passphrase dialog), or else nobody ([`NO_ASKPASS`]).
    command.env("SSH_ASKPASS", askpass()).env("SSH_ASKPASS_REQUIRE", "force");
    // Pathspecs as the app writes them (`:(exclude,literal)…`, `card::app_dir`).
    for name in ["GIT_LITERAL_PATHSPECS", "GIT_GLOB_PATHSPECS", "GIT_NOGLOB_PATHSPECS", "GIT_ICASE_PATHSPECS"] {
        command.env_remove(name);
    }
    command.args([
        "-c",
        "core.hooksPath=/dev/null",
        "-c",
        "commit.gpgSign=false",
        "-c",
        "core.autocrlf=false",
        "-c",
        "core.quotePath=false",
    ]);
    for pin in PINS {
        command.args(["-c", pin]);
    }
    command
}

#[cfg(any(test, feature = "local-remotes"))]
thread_local! {
    /// What [`with_env`] set for this thread.
    static TEST_ENV: std::cell::RefCell<Vec<(String, Option<OsString>)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Tests only: runs `work` with this thread's git commands started as if
/// the app's own environment held `env` (a variable with `None` not
/// there): the person's own setup, as `GIT_SSH_COMMAND` standing an ssh
/// in for GitHub's, which a test can't set for its process alone.
#[cfg(any(test, feature = "local-remotes"))]
pub fn with_env<T>(env: &[(&str, Option<&std::ffi::OsStr>)], work: impl FnOnce() -> T) -> T {
    struct Restore(Vec<(String, Option<OsString>)>);
    impl Drop for Restore {
        fn drop(&mut self) {
            TEST_ENV.with(|env| *env.borrow_mut() = std::mem::take(&mut self.0));
        }
    }
    let new = env.iter().map(|(name, value)| (name.to_string(), value.map(std::ffi::OsStr::to_os_string))).collect();
    let _restore = Restore(TEST_ENV.with(|env| env.replace(new)));
    work()
}

/// What ssh asks for a passphrase or about a host key: the person's own
/// `SSH_ASKPASS` when their environment names one (a dialog such as
/// ksshaskpass or ssh-askpass: theirs, so a sync they answer works as
/// before), else [`NO_ASKPASS`]. Not one named by a relative path, which
/// ssh would look for from the set's folder, where git runs: a set could
/// put a program there. A set's own settings can't name one: ssh reads it
/// from the environment only.
fn askpass() -> OsString {
    match env_var("SSH_ASKPASS") {
        Some(theirs)
            if !theirs.is_empty()
                && (Path::new(&theirs).is_absolute() || !theirs.to_string_lossy().contains(['/', '\\'])) =>
        {
            theirs
        }
        _ => NO_ASKPASS.into(),
    }
}

/// Whether the GitHub token may go with a git command that reaches `url`
/// (as git will reach it, after the repository's own rewrites): an https
/// address on github.com, the one place git sends its header to
/// (`http.https://github.com/.extraheader`).
pub fn token_allowed(url: &str) -> bool {
    let Some(rest) = url.get(..8).filter(|scheme| scheme.eq_ignore_ascii_case("https://")).map(|_| &url[8..]) else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = authority.rsplit('@').next().unwrap_or_default();
    host.split(':').next().unwrap_or_default().eq_ignore_ascii_case("github.com")
}

/// The one rule for the GitHub token, for every git command that may carry
/// it (a sync's fetch and push, a clone, a partial clone's downloads of
/// old versions, the sync's or the history's): `env`, the token's
/// environment, for a command whose remotes are `urls`, when every one is
/// [`token_allowed`]; else nothing at all. Git would send the header to
/// github.com alone either way, but the environment goes to every program
/// git starts: ssh, a ProxyCommand, the person's `GIT_SSH`.
pub fn token_env(urls: &[&str], env: Vec<(String, String)>) -> Vec<(String, String)> {
    if !urls.is_empty() && urls.iter().all(|url| token_allowed(url)) { env } else { Vec::new() }
}

/// `origin`'s address as a fetch from the repository at `git_dir` reaches
/// it (after `url.<base>.insteadOf`), if it has one: what [`token_env`]
/// is asked about for a partial clone's downloads.
pub fn origin_url(git_dir: &Path) -> Option<String> {
    let mut command = command();
    command.env("GIT_DIR", git_dir).env_remove("GIT_WORK_TREE").args(["remote", "get-url", "origin"]);
    let output = command.output().ok()?;
    let url = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (output.status.success() && !url.is_empty()).then_some(url)
}

/// `name` in the environment the app's git starts in: the app's own, or
/// in tests what [`with_env`] says.
fn env_var(name: &str) -> Option<OsString> {
    #[cfg(any(test, feature = "local-remotes"))]
    if let Some((_, value)) = TEST_ENV.with(|env| env.borrow().iter().find(|(set, _)| set == name).cloned()) {
        return value;
    }
    std::env::var_os(name)
}

/// `output`'s stdout, or an error with its stderr: `git <what> failed: …`.
pub fn check(output: Output, what: &str) -> anyhow::Result<String> {
    if !output.status.success() {
        anyhow::bail!("git {what} failed: {}", String::from_utf8_lossy(&output.stderr).trim());
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;

    #[test]
    fn runs_apart_from_the_persons_git_setup() {
        let dir = tempfile::tempdir().unwrap();
        let get = |key: &str| {
            let output = command().current_dir(dir.path()).args(["config", "--get", key]).output().unwrap();
            check(output, "config").unwrap().trim().to_string()
        };
        assert_eq!(get("core.hooksPath"), "/dev/null");
        assert_eq!(get("core.fsmonitor"), "false");
        assert_eq!(get("protocol.ssh.allow"), "always", "ssh with the person's own setup");
        assert_eq!(get("protocol.ext.allow"), "never");
        assert_eq!(get("credential.helper"), "", "no credential helper, whatever command");
        assert_eq!(get("fetch.bundleURI"), "");
        assert_eq!(get("transfer.bundleURI"), "false");
        assert_eq!(get("promisor.acceptFromServer"), "None");
        assert_eq!(get("core.quotePath"), "false");
        assert_eq!(get("commit.gpgSign"), "false");
        let failed = command().current_dir(dir.path()).args(["log"]).output().unwrap();
        let err = check(failed, "log").unwrap_err().to_string();
        assert!(err.starts_with("git log failed: ") && err.len() > "git log failed: ".len(), "{err}");
    }

    /// ssh never asks on the terminal the app may have been started from:
    /// a sync over ssh fails at once on an unknown host key or a
    /// passphrase without an agent, rather than waiting for good (tried
    /// with a real ssh and sshd: 0.1 s, where before it waited at the
    /// terminal's prompt). The person's own asker, when their environment
    /// names one, is what ssh asks; one named relative to the set's folder
    /// isn't.
    #[test]
    fn ssh_asks_the_persons_own_asker_or_nobody_never_the_terminal() {
        let asked = |env: &[(&str, Option<&OsStr>)]| {
            with_env(env, || {
                let command = command();
                let vars: Vec<(String, String)> = command
                    .get_envs()
                    .filter_map(|(name, value)| Some((name.to_str()?.to_string(), value?.to_str()?.to_string())))
                    .collect();
                let get = |name: &str| vars.iter().find(|(var, _)| var == name).map(|(_, value)| value.clone());
                assert_eq!(get("SSH_ASKPASS_REQUIRE").as_deref(), Some("force"));
                get("SSH_ASKPASS").unwrap()
            })
        };
        assert_eq!(asked(&[("SSH_ASKPASS", None)]), NO_ASKPASS);
        assert_eq!(asked(&[("SSH_ASKPASS", Some(OsStr::new("")))]), NO_ASKPASS);
        assert_eq!(asked(&[("SSH_ASKPASS", Some(OsStr::new("/usr/bin/ksshaskpass")))]), "/usr/bin/ksshaskpass");
        assert_eq!(asked(&[("SSH_ASKPASS", Some(OsStr::new("ssh-askpass")))]), "ssh-askpass");
        assert_eq!(asked(&[("SSH_ASKPASS", Some(OsStr::new("./askpass")))]), NO_ASKPASS, "the set's folder");
        assert_eq!(asked(&[("SSH_ASKPASS", Some(OsStr::new("bin/askpass")))]), NO_ASKPASS, "the set's folder");
    }

    #[test]
    fn the_token_goes_to_https_on_github_only() {
        for url in ["https://github.com/o/r.git", "HTTPS://GitHub.com/o/r", "https://x-access-token@github.com/o/r"] {
            assert!(token_allowed(url), "{url}");
        }
        for url in [
            "git@github.com:o/r.git",
            "ssh://git@github.com/o/r.git",
            "http://github.com/o/r.git",
            "https://github.com.evil.example/o/r.git",
            "https://evil.example/github.com/o/r.git",
            "https://github.com@evil.example/o/r.git",
            "/tmp/remote.git",
            "",
        ] {
            assert!(!token_allowed(url), "{url}");
        }
        let env = vec![("GIT_CONFIG_COUNT".to_string(), "1".to_string())];
        assert_eq!(token_env(&["https://github.com/o/r.git"], env.clone()), env);
        assert!(token_env(&["https://github.com/o/r.git", "git@github.com:o/r.git"], env.clone()).is_empty());
        assert!(token_env(&[], env).is_empty());
    }

    /// A program that notes each run in `marker`: what a set's repository
    /// could make git run.
    #[cfg(unix)]
    pub(crate) fn marker_program(dir: &std::path::Path, marker: &std::path::Path) -> std::path::PathBuf {
        use std::os::unix::fs::PermissionsExt as _;
        let program = dir.join("planted.sh");
        std::fs::write(&program, format!("#!/bin/sh\necho \"$0 $*\" >> '{}'\n", marker.display())).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        program
    }

    /// Adds `text` to the repository config at `config`, as a folder from
    /// elsewhere can bring it.
    pub(crate) fn plant(config: &std::path::Path, text: &str) {
        let mut all = std::fs::read_to_string(config).unwrap();
        all.push_str(text);
        std::fs::write(config, all).unwrap();
    }

    /// `core.fsmonitor` names a program git runs on each look at the work
    /// tree (`add`, `diff`, `status`), and a set folder can bring the
    /// config naming it: `.mtg/history.git/config` in a downloaded or
    /// handed-over folder, its `.git/config`. It never runs.
    #[cfg(unix)]
    #[test]
    fn a_planted_fsmonitor_never_runs() {
        for shared in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let (root, marker) = (dir.path().join("set"), dir.path().join("ran"));
            std::fs::create_dir_all(&root).unwrap();
            std::fs::write(root.join("set.toml"), "name = \"A\"\n").unwrap();
            if shared {
                for args in [&["init", "-q", "--initial-branch=main"][..], &["config", "mtg.sync", "true"]] {
                    check(command().current_dir(&root).args(args).output().unwrap(), args[0]).unwrap();
                }
            }
            let history = crate::history::History::open(&root).unwrap();
            assert!(history.commit("First").unwrap().is_some());
            let config = root.join(if shared { ".git/config" } else { ".mtg/history.git/config" });
            let program = marker_program(dir.path(), &marker);
            plant(&config, &format!("[core]\n\tfsmonitor = \"{}\"\n", program.display()));
            std::fs::write(root.join("set.toml"), "name = \"B\"\n").unwrap();
            assert_eq!(history.uncommitted(&["set.toml".into()]).unwrap().len(), 1, "shared: {shared}");
            assert!(history.commit("Second").unwrap().is_some(), "shared: {shared}");
            let ran = std::fs::read_to_string(&marker).unwrap_or_default();
            assert!(ran.is_empty(), "shared: {shared}: the planted program ran: {ran}");
        }
    }
}
