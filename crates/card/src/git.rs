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
    // Git for Windows unsets these before starting any program: a set
    // could name `SSH_ASKPASS_REQUIRE` or `GIT_TERMINAL_PROMPT` there. Its
    // default; other gits read no such setting.
    "core.unsetenvvars=PERL5LIB",
];

/// The app's own ssh, pinned when the person's environment names none
/// ([`ssh_from_environment`]): their `~/.ssh/config` and keys as ever, but
/// a set's address can't reach a host their ssh doesn't already know
/// (checked before any key is offered: no question asked, none answered),
/// and nothing is forwarded to it, their agent above all, nor run here
/// after connecting. Options on the command line win over `~/.ssh/config`
/// (tried with `ssh -G`).
pub const OWN_SSH: &str = "core.sshCommand=ssh -o StrictHostKeyChecking=yes -o ForwardAgent=no -o \
                           ClearAllForwardings=yes -o PermitLocalCommand=no";

/// What every command on a shared set's repository (`<set>/.git`) also
/// pins: git starts no housekeeping of its own there (`git maintenance run
/// --auto` after a commit, fetch or merge, detached by default), which
/// would run under whatever `gc.*` and `maintenance.*` settings the set
/// brought: a `gc.recentObjectsHook` program, pruning at once
/// (`gc.pruneExpire=now`) while the app writes objects it is about to
/// commit. The sync packs the repository itself, under git's defaults
/// (`sync::engine`). The app's own history keeps git's housekeeping: its
/// settings are the app's ([`crate::git_safety::clean_history`]).
///
/// And git writes no symbolic link into the set's folder: a link in the
/// repository becomes a small plain file holding its text, as Git for
/// Windows does by default, whatever the repository's own config says; on
/// every command, since `status`, `add` and `commit` without it take such
/// a file for a type change (`sync::links`).
pub const SHARED_PINS: [&str; 3] = ["maintenance.auto=false", "gc.auto=0", "core.symlinks=false"];

/// Adds [`SHARED_PINS`] to `command`.
pub fn pin_shared(command: &mut Command) {
    for pin in SHARED_PINS {
        command.args(["-c", pin]);
    }
}

/// The ignore file git reads beside a repository's `info/exclude` when no
/// config names one, as git finds it (its `xdg_config_home("ignore")`):
/// `$XDG_CONFIG_HOME/git/ignore` when that is set and not empty, else
/// `$HOME/.config/git/ignore`; none without either. `var` reads the
/// environment git starts in. On Windows, Git for Windows sets `HOME`
/// itself when it isn't set: `%HOMEDRIVE%%HOMEPATH%` when that is a
/// folder, else `%USERPROFILE%`. Not in a `test-writes` build, which
/// reads none ([`excludes_file`]).
#[cfg(any(test, feature = "local-remotes", not(feature = "test-writes")))]
fn git_default_excludes_file(var: impl Fn(&str) -> Option<OsString>) -> Option<OsString> {
    if let Some(mut xdg) = var("XDG_CONFIG_HOME").filter(|dir| !dir.is_empty()) {
        xdg.push("/git/ignore");
        return Some(xdg);
    }
    let home = var("HOME").or_else(|| {
        if !cfg!(windows) {
            return None;
        }
        let drive_path = var("HOMEDRIVE").zip(var("HOMEPATH")).map(|(mut drive, path)| {
            drive.push(path);
            drive
        });
        drive_path.filter(|home| Path::new(home).is_dir()).or_else(|| var("USERPROFILE"))
    });
    home.map(|mut home| {
        home.push("/.config/git/ignore");
        home
    })
}

/// What the app's git reads as its ignore file, pinned on every command
/// (`core.excludesFile`): git's default one ([`git_default_excludes_file`]),
/// what applied before the pin, never one a set's own config names (a ZIP's
/// `.git/config` could name one ignoring every card) nor one the person's
/// global config names (which the app's git never reads: a pattern there
/// would otherwise stop files being recorded from one day to the next).
/// Tests read no ignore file of the machine's: none, unless a test points
/// `HOME` or `XDG_CONFIG_HOME` somewhere of its own ([`with_env`]).
fn excludes_file() -> OsString {
    #[cfg(any(test, feature = "local-remotes"))]
    let file = git_default_excludes_file(|name| {
        TEST_ENV.with(|env| env.borrow().iter().find(|(set, _)| set == name).and_then(|(_, value)| value.clone()))
    });
    #[cfg(all(not(any(test, feature = "local-remotes")), feature = "test-writes"))]
    return OsString::new();
    #[cfg(not(any(test, feature = "local-remotes", feature = "test-writes")))]
    let file = git_default_excludes_file(|var| std::env::var_os(var));
    #[cfg(any(test, feature = "local-remotes", not(feature = "test-writes")))]
    file.unwrap_or_default()
}

/// A `git` command that reads no system or global config and no index
/// or pathspec settings from the environment, and runs no hooks, no
/// file-system monitor and nothing else a repository's config could
/// name by a fixed key ([`PINS`]), signs nothing, keeps line endings as
/// written and writes paths unquoted. Callers add the repository and
/// what else they need.
pub fn command() -> Command {
    let mut command = crate::platform::command(crate::git_check::program());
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
    // Rooted entries only ([`entry_from_the_folder`]), and never an empty or
    // missing PATH, which means the current folder to `execvp` (Cygwin's,
    // which Git for Windows' ssh and sh use, even when PATH is unset).
    let windows = cfg!(windows);
    match env_var("PATH") {
        Some(path) => {
            let dirs: Vec<PathBuf> = std::env::split_paths(&path).collect();
            let from_folder = |dir: &&PathBuf| entry_from_the_folder(&dir.to_string_lossy(), windows);
            if dirs.iter().any(|dir| from_folder(&dir)) {
                let kept: Vec<&PathBuf> = dirs.iter().filter(|dir| !from_folder(dir)).collect();
                match std::env::join_paths(kept) {
                    Ok(kept) if !kept.is_empty() => command.env("PATH", kept),
                    _ => command.env("PATH", default_path()),
                };
            }
        }
        None => {
            command.env("PATH", default_path());
        }
    }
    command.env("GIT_CONFIG_NOSYSTEM", "1").env("GIT_CONFIG_GLOBAL", "/dev/null").env_remove("GIT_INDEX_FILE");
    command.env("LC_ALL", "C").env_remove("LANGUAGE"); // Messages in English, as the app reads them.
    // ssh never asks on the terminal the app may have been started from,
    // where a sync would wait for good: it asks the person's own asker
    // (`SSH_ASKPASS`, a passphrase dialog), or else nobody ([`NO_ASKPASS`]).
    command.env("SSH_ASKPASS", askpass()).env("SSH_ASKPASS_REQUIRE", "force");
    // ssh as the person's environment names it, else the app's own.
    if !ssh_from_environment(&mut command) {
        command.args(["-c", OWN_SSH]);
    }
    // Pathspecs as the app writes them (`:(exclude,literal)…`, `card::app_dir`).
    for name in ["GIT_LITERAL_PATHSPECS", "GIT_GLOB_PATHSPECS", "GIT_NOGLOB_PATHSPECS", "GIT_ICASE_PATHSPECS"] {
        command.env_remove(name);
    }
    // git's default ignore file, never one a set's config names
    // ([`excludes_file`]).
    let mut excludes = OsString::from("core.excludesFile=");
    excludes.push(excludes_file());
    command.arg("-c").arg(excludes);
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
/// ksshaskpass or ssh-askpass, Git for Windows' `/mingw64/bin/git-askpass.exe`:
/// theirs, so a sync they answer works as before), else [`NO_ASKPASS`].
/// Not one ssh would look for from the set's folder, where git runs
/// ([`program_from_the_folder`]): a set could put a program there. A set's
/// own settings can't name one: ssh reads it from the environment only.
fn askpass() -> OsString {
    match env_var("SSH_ASKPASS") {
        Some(theirs) if !theirs.is_empty() && !program_from_the_folder(&theirs.to_string_lossy(), cfg!(windows)) => {
            theirs
        }
        _ => NO_ASKPASS.into(),
    }
}

/// Whether `path` starts at a root rather than at the folder a command
/// runs in: `/x` everywhere; on `windows` also `\x`, `C:\x`, `C:/x`
/// and a share, `\\server\share\x` (and MSYS's `/usr/bin/x`, rooted in
/// Git for Windows' own folder). Not `std::path::Path::is_absolute`,
/// which on Windows takes `/usr/bin/x` for relative, and on another
/// platform knows nothing of Windows' forms.
pub fn rooted(path: &str, windows: bool) -> bool {
    let bytes = path.as_bytes();
    let drive =
        bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && matches!(bytes[2], b'/' | b'\\');
    path.starts_with('/') || windows && (path.starts_with('\\') || drive)
}

/// Whether a program named `program` would be looked up from the folder a
/// command runs in, on Unix or `windows`: a path with a separator (`/`,
/// on Windows `\` too) that isn't [`rooted`] (`./x`, `bin/x`), or on
/// Windows a drive-relative one (`C:x`, which is that drive's current
/// folder). Not a bare name: git searches PATH alone for one (on Windows
/// too: Git for Windows' `path_lookup` skips empty entries and never tries
/// the current folder), and so does `execvp` (Cygwin's, which Git for
/// Windows' ssh and sh use, as long as PATH isn't empty); and PATH holds
/// rooted entries only ([`command`]).
pub fn program_from_the_folder(program: &str, windows: bool) -> bool {
    let bytes = program.as_bytes();
    let drive_relative = windows && bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':';
    let separator = program.contains('/') || windows && program.contains('\\');
    (drive_relative || separator) && !rooted(program, windows)
}

/// Whether a PATH entry names a folder relative to the one a command
/// runs in: one that isn't [`rooted`] (an empty one, `.`, `bin`, on
/// Windows `C:bin`).
pub fn entry_from_the_folder(entry: &str, windows: bool) -> bool {
    !rooted(entry, windows)
}

/// The PATH a command gets when the person's has no rooted entry at all,
/// or none: the system's programs, never the current folder.
fn default_path() -> OsString {
    if cfg!(windows) {
        let root = env_var("SystemRoot").unwrap_or_else(|| OsString::from("C:\\Windows"));
        Path::new(&root).join("System32").into_os_string()
    } else {
        OsString::from("/usr/bin:/bin")
    }
}

/// The PATH git is looked for on ([`crate::git_check`]): the person's, or
/// the system's programs without one.
pub(crate) fn path() -> Option<OsString> {
    let rooted = |path: &OsString| {
        std::env::split_paths(path).any(|dir| !entry_from_the_folder(&dir.to_string_lossy(), cfg!(windows)))
    };
    Some(env_var("PATH").filter(rooted).unwrap_or_else(default_path))
}

/// Whether the person's environment names the ssh git runs: a
/// `GIT_SSH_COMMAND` (which git puts before any `core.sshCommand`) or a
/// `GIT_SSH` (which git puts after one, so the app's own, [`OWN_SSH`], is
/// left out for it: TortoiseGit's and PuTTY's plink, with their keys and
/// known hosts). Not one that names its program by a relative path, which
/// git would look for from the set's folder, where it runs: a set could put
/// a program there. That one, or an empty one, is taken out of `command`'s
/// environment. A set's own settings can't name one: `core.sshCommand` and
/// `ssh.variant` are refused ([`crate::git_safety`]).
fn ssh_from_environment(command: &mut Command) -> bool {
    let mut named = false;
    for (name, shell) in [("GIT_SSH_COMMAND", true), ("GIT_SSH", false)] {
        match env_var(name) {
            Some(value) if !value.is_empty() && !runs_from_the_set(&value.to_string_lossy(), shell) => named = true,
            Some(_) => {
                command.env_remove(name);
            }
            None => {}
        }
    }
    named
}

/// Whether `program` (`GIT_SSH`'s program, or `GIT_SSH_COMMAND`'s command
/// line when `shell`) would be looked up from the folder git runs in
/// ([`program_from_the_folder`]), or, for a command line, can't be told
/// ([`ssh_command_program`]), which counts as the same: the variable is
/// left out and the app's own ssh used.
fn runs_from_the_set(program: &str, shell: bool) -> bool {
    if !shell {
        return program_from_the_folder(program, cfg!(windows));
    }
    match ssh_command_program(program) {
        Some(program) => {
            let home = program.starts_with('~')
                || ["$HOME", "${HOME}"].iter().any(|home| {
                    program.strip_prefix(home).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
                });
            !home && (program.contains(['$', '`']) || program_from_the_folder(&program, cfg!(windows)))
        }
        None => true,
    }
}

/// The program a shell command line (`GIT_SSH_COMMAND`, which git runs
/// with `sh -c`) starts, as written: its first word after any `NAME=value`
/// words and an `env` or `exec` in front, quotes taken off; `None` where
/// that can't be told without being a shell: quotes left open, an operator
/// outside quotes (`;`, `&`, `|`, `<`, `>`, parentheses, a line end, a
/// backquote), or an option to `env` or `exec`. Only the program is told:
/// its arguments (a relative `-F`, `-i` or `ProxyCommand`) are the person's
/// to get right, as they were when the app ran git in the set's folder
/// before.
pub fn ssh_command_program(command: &str) -> Option<String> {
    let mut words: Vec<String> = Vec::new();
    let (mut word, mut in_word) = (String::new(), false);
    let mut chars = command.chars();
    while let Some(c) = chars.next() {
        match c {
            '\'' => {
                in_word = true;
                loop {
                    match chars.next()? {
                        '\'' => break,
                        c => word.push(c),
                    }
                }
            }
            '"' => {
                in_word = true;
                loop {
                    match chars.next()? {
                        '"' => break,
                        '\\' => word.push(chars.next()?),
                        c => word.push(c),
                    }
                }
            }
            '\\' => {
                in_word = true;
                word.push(chars.next()?);
            }
            ';' | '&' | '|' | '<' | '>' | '(' | ')' | '\n' | '`' => return None,
            c if c.is_whitespace() => {
                if in_word {
                    words.push(std::mem::take(&mut word));
                    in_word = false;
                }
            }
            c => {
                in_word = true;
                word.push(c);
            }
        }
    }
    if in_word {
        words.push(word);
    }
    let assignment = |word: &str| {
        word.split_once('=').is_some_and(|(name, _)| {
            !name.is_empty()
                && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                && !name.starts_with(char::is_numeric)
        })
    };
    let mut words = words.into_iter().peekable();
    while words.next_if(|word| assignment(word)).is_some() {}
    // `env` and `exec`, as many as there are, each with its own
    // `NAME=value` words; not one with options.
    while words.next_if(|word| matches!(word.as_str(), "env" | "exec")).is_some() {
        while words.next_if(|word| assignment(word)).is_some() {}
        if words.peek().is_some_and(|word| word.starts_with('-')) {
            return None;
        }
    }
    words.next()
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

/// Tests only: writes `text` at `path` as a program (mode 755), through a
/// child, never this process: a file this process has open for writing
/// is inherited by whatever another test's thread starts at that moment,
/// and running it then fails with "Text file busy" on Linux.
#[cfg(all(any(test, feature = "local-remotes"), unix))]
pub fn write_program(path: &std::path::Path, text: &str) {
    use std::io::Write as _;
    let mut writer = std::process::Command::new("/bin/sh")
        .args(["-c", r#"cat > "$0" && chmod 755 "$0""#])
        .arg(path)
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    writer.stdin.take().unwrap().write_all(text.as_bytes()).unwrap();
    assert!(writer.wait().unwrap().success(), "couldn't write {}", path.display());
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
        // A repository named outright, not found from the folder: the temp
        // folder can be inside one (an agent's TMPDIR in its checkout).
        let missing = dir.path().join("missing");
        let failed = command().current_dir(dir.path()).arg("--git-dir").arg(&missing).arg("log").output().unwrap();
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

    /// Where a program or a PATH entry is looked up from, for both
    /// platforms' forms on every platform (a rule over strings): a rooted
    /// path never from the folder git runs in, a relative one always, a
    /// bare name on PATH. On Windows, MSYS's `/usr/bin/ksshaskpass` is
    /// rooted (Git for Windows' own `SSH_ASKPASS` has that form), which
    /// `Path::is_absolute` took for relative there.
    #[test]
    fn what_is_looked_up_from_the_sets_folder_on_each_platform() {
        for (program, unix, windows) in [
            ("/usr/bin/ksshaskpass", false, false),
            ("/mingw64/bin/git-askpass.exe", false, false),
            ("ssh-askpass", false, false),
            ("plink.exe", false, false),
            ("./askpass", true, true),
            ("bin/ssh", true, true),
            ("~/ssh", true, true),
            ("C:\\Program Files\\TortoiseGit\\bin\\TortoiseGitPlink.exe", false, false),
            ("C:/Program Files/PuTTY/plink.exe", true, false),
            ("\\\\server\\share\\plink.exe", false, false),
            ("//server/share/plink.exe", false, false),
            ("\\tools\\plink.exe", false, false),
            ("bin\\plink.exe", false, true),
            (".\\plink.exe", false, true),
            ("C:plink.exe", false, true),
            ("c:bin\\plink.exe", false, true),
        ] {
            assert_eq!(program_from_the_folder(program, false), unix, "{program} on Unix");
            assert_eq!(program_from_the_folder(program, true), windows, "{program} on Windows");
        }
        for (entry, unix, windows) in [
            ("/usr/bin", false, false),
            ("C:\\Windows\\System32", true, false),
            ("C:/Program Files/Git/cmd", true, false),
            ("\\\\server\\tools", true, false),
            ("", true, true),
            (".", true, true),
            ("bin", true, true),
            ("C:bin", true, true),
        ] {
            assert_eq!(entry_from_the_folder(entry, false), unix, "{entry:?} on Unix");
            assert_eq!(entry_from_the_folder(entry, true), windows, "{entry:?} on Windows");
        }
    }

    /// PATH keeps its rooted entries in order, and is never left empty or
    /// missing, which `execvp` takes for the current folder.
    #[test]
    fn path_keeps_rooted_entries_and_is_never_empty() {
        let path_of = |path: Option<&str>| {
            with_env(&[("PATH", path.map(OsStr::new))], || {
                let command = command();
                command
                    .get_envs()
                    .find(|(name, _)| *name == "PATH")
                    .map(|(_, value)| value.map(|value| value.to_string_lossy().into_owned()))
            })
        };
        if cfg!(windows) {
            return;
        }
        assert_eq!(path_of(Some(":/usr/local/bin:bin:/usr/bin")), Some(Some("/usr/local/bin:/usr/bin".into())));
        let theirs = "/opt/homebrew/bin:/usr/bin";
        assert_eq!(path_of(Some(theirs)), Some(Some(theirs.into())), "the person's own, untouched");
        assert_eq!(path_of(Some(".:bin")), Some(Some("/usr/bin:/bin".into())));
        assert_eq!(path_of(Some("")), Some(Some("/usr/bin:/bin".into())));
        assert_eq!(path_of(None), Some(Some("/usr/bin:/bin".into())));
    }

    /// The app's own ssh ([`OWN_SSH`]) unless the person's environment
    /// names one: `GIT_SSH_COMMAND`, or `GIT_SSH`, which git would put
    /// after a pinned `core.sshCommand` (tried). One naming its program
    /// relative to the set's folder, or empty, is taken out instead.
    #[test]
    fn the_persons_own_ssh_wins_over_the_apps() {
        // Whether the app's own ssh is pinned, and whether `name` is still
        // in the command's environment.
        let pinned = |env: &[(&str, Option<&OsStr>)], name: &str| {
            with_env(env, || {
                let command = command();
                let own = command.get_args().any(|arg| arg == OWN_SSH);
                let kept = command.get_envs().any(|(var, value)| var == name && value.is_some());
                (own, kept)
            })
        };
        assert_eq!(pinned(&[("GIT_SSH_COMMAND", None), ("GIT_SSH", None)], "GIT_SSH"), (true, false));
        for (name, value) in [
            ("GIT_SSH", "/opt/TortoiseGit/bin/TortoiseGitPlink"),
            ("GIT_SSH", "plink"),
            ("GIT_SSH_COMMAND", "ssh -i ~/.ssh/work"),
            ("GIT_SSH_COMMAND", "~/bin/ssh -i key"),
            ("GIT_SSH_COMMAND", "$HOME/bin/ssh"),
            ("GIT_SSH_COMMAND", "\"/usr/local/bin/ssh\" -v"),
            // A relative -F, -i or ProxyCommand is the person's own to get right.
            ("GIT_SSH_COMMAND", "ssh -F cfg"),
            ("GIT_SSH_COMMAND", "FOO=1 ssh -i ~/.ssh/work"),
            ("GIT_SSH_COMMAND", "exec /usr/bin/ssh"),
            ("GIT_SSH_COMMAND", "env GIT_TRACE=1 ssh"),
            ("GIT_SSH_COMMAND", "${HOME}/bin/ssh -v"),
            ("GIT_SSH_COMMAND", "ssh -o 'ProxyCommand=nc -X 5 %h %p'"),
        ] {
            let other = if name == "GIT_SSH" { "GIT_SSH_COMMAND" } else { "GIT_SSH" };
            let env = [(name, Some(OsStr::new(value))), (other, None)];
            assert_eq!(pinned(&env, name), (false, true), "{name}={value}");
        }
        for (name, value) in [
            ("GIT_SSH", "bin/ssh"),
            ("GIT_SSH", "./ssh"),
            ("GIT_SSH", "~/ssh"),
            ("GIT_SSH", ""),
            ("GIT_SSH_COMMAND", "bin/ssh -v"),
            ("GIT_SSH_COMMAND", "'./my ssh' -v"),
            ("GIT_SSH_COMMAND", ""),
            // What the first word alone missed, and what can't be told.
            ("GIT_SSH_COMMAND", "FOO=1 bin/ssh"),
            ("GIT_SSH_COMMAND", "env bin/ssh"),
            ("GIT_SSH_COMMAND", "exec bin/ssh"),
            ("GIT_SSH_COMMAND", "$PWD/ssh"),
            ("GIT_SSH_COMMAND", "\"$PWD\"/ssh"),
            ("GIT_SSH_COMMAND", "env -u X ssh"),
            ("GIT_SSH_COMMAND", "ssh; ./x"),
            ("GIT_SSH_COMMAND", "cd bin && ./ssh"),
            ("GIT_SSH_COMMAND", "`pwd`/ssh"),
            ("GIT_SSH_COMMAND", "\"ssh"),
        ] {
            let other = if name == "GIT_SSH" { "GIT_SSH_COMMAND" } else { "GIT_SSH" };
            let env = [(name, Some(OsStr::new(value))), (other, None)];
            assert_eq!(pinned(&env, name), (true, false), "{name}={value}");
        }
    }

    /// The program of a shell command line, as `sh -c` would start it, or
    /// nothing where that can't be told without being a shell.
    #[test]
    fn the_program_of_an_ssh_command_line() {
        for (line, program) in [
            ("ssh", Some("ssh")),
            ("  ssh -i ~/.ssh/k", Some("ssh")),
            ("FOO=1 BAR=x ssh", Some("ssh")),
            ("env FOO=1 exec bin/ssh -v", Some("bin/ssh")),
            ("'/opt/my tools/ssh' -v", Some("/opt/my tools/ssh")),
            ("\"C:/Program Files/OpenSSH/ssh.exe\"", Some("C:/Program Files/OpenSSH/ssh.exe")),
            ("my\\ ssh -v", Some("my ssh")),
            ("ssh -o \"ProxyCommand=ssh -W %h:%p bastion\"", Some("ssh")),
            ("env -i ssh", None),
            ("ssh | tee x", None),
            ("ssh >log", None),
            ("(ssh)", None),
            ("'ssh", None),
            ("", None),
            ("FOO=1", None),
        ] {
            assert_eq!(ssh_command_program(line).as_deref(), program, "{line:?}");
        }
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

    /// git's default ignore file, found as git finds it.
    #[test]
    fn gits_default_ignore_file_is_found_as_git_finds_it() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |name: &str| pairs.iter().find(|(key, _)| *key == name).map(|(_, value)| OsString::from(value))
        };
        let found = |pairs| git_default_excludes_file(env(pairs)).map(|file| file.to_string_lossy().into_owned());
        assert_eq!(found(&[("XDG_CONFIG_HOME", "/x"), ("HOME", "/h")]).unwrap(), "/x/git/ignore");
        assert_eq!(found(&[("XDG_CONFIG_HOME", ""), ("HOME", "/h")]).unwrap(), "/h/.config/git/ignore");
        assert_eq!(found(&[("HOME", "/h")]).unwrap(), "/h/.config/git/ignore");
        if !cfg!(windows) {
            assert_eq!(found(&[("USERPROFILE", "/u")]), None);
        }
        // Tests read none of the machine's own.
        assert_eq!(excludes_file(), OsString::new());
    }

    /// A program that notes each run in `marker`: what a set's repository
    /// could make git run.
    #[cfg(unix)]
    pub(crate) fn marker_program(dir: &std::path::Path, marker: &std::path::Path) -> std::path::PathBuf {
        let program = dir.join("planted.sh");
        super::write_program(&program, &format!("#!/bin/sh\necho \"$0 $*\" >> '{}'\n", marker.display()));
        program
    }

    /// Adds `text` to the repository config at `config`, as a folder from
    /// elsewhere can bring it.
    #[cfg(unix)]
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
