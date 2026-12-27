//! What a set folder's repositories may make git do. A set folder can come
//! from anywhere: a GitHub "Download ZIP" of a repository that tracks a
//! `.mtg/history.git/` (git protects only `.git`), a folder someone hands
//! over, a shared Dropbox folder. Git reads a repository's own config and
//! files whatever the app pins on its command lines ([`crate::git`]), and
//! they can name programs git runs (`filter.<name>.clean` on every `add`, a
//! textconv on `diff --cached`, a merge driver, a config hook
//! `hook.<name>.command` on every index write, though `core.hooksPath` is
//! pinned), send the GitHub token through another host (a proxy with
//! `http.sslVerify=false`), or send git's writes out of the set (a
//! `commondir`, a link at `COMMIT_EDITMSG` or `objects`).
//!
//! Two repositories, two rules (`docs/github.md`, "What the app won't
//! use"):
//! - The app's own history, `.mtg/history.git`, is nobody's but the app's,
//!   so each opening makes it the app's own again ([`clean_history`]): its
//!   config as `git init` writes it here whenever it holds anything else,
//!   and none of the files that make git read from elsewhere. Links in
//!   `.mtg` go too (`crate::app_dir::clear_links`). Not refused: a set
//!   moved, restored or copied to another computer keeps its history.
//! - A shared set's `.git` is the person's and may hold settings they
//!   chose, so the app changes nothing there. What can be pinned by a fixed
//!   name is, on every command line ([`crate::git`]). What can't (drivers
//!   and hooks under names of their own, includes, proxies and TLS
//!   settings, protocol rules) or a link in its folder makes the app
//!   refuse to use the repository, naming them and how to remove them
//!   ([`check_shared`]).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::{Context as _, bail};

/// Files in a repository's folder that make git read its config, objects,
/// attributes or history from elsewhere. The app's history has none.
const ELSEWHERE: [&str; 7] = [
    "commondir",
    "gitdir",
    "config.worktree",
    "objects/info/alternates",
    "objects/info/http-alternates",
    "info/grafts",
    "info/attributes",
];

/// Makes the app's own history at `git_dir` (`.mtg/history.git`) its own
/// again: none of [`ELSEWHERE`]'s files, and its config as `git init
/// --bare` writes it here when it holds any key `git init` doesn't write
/// (or isn't one git can read). Writes nothing when there's nothing to
/// change, so a history in a folder this user can't write still reads.
pub fn clean_history(git_dir: &Path) -> anyhow::Result<()> {
    for file in ELSEWHERE {
        let path = git_dir.join(file);
        match path.symlink_metadata() {
            Ok(meta) if meta.is_dir() => std::fs::remove_dir_all(&path),
            Ok(_) => std::fs::remove_file(&path),
            Err(_) => continue,
        }
        .with_context(|| format!("couldn't remove {}", path.display()))?;
    }
    let config = git_dir.join("config");
    if is_init_config(&config) {
        return Ok(());
    }
    let parent = git_dir.parent().context("a history has a folder")?;
    let fresh = parent.join(unique(".history-config"));
    let output = crate::git::command()
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .args(["init", "-q", "--bare"])
        .arg(&fresh)
        .output()
        .with_context(crate::git_check::not_started)?;
    let made = crate::git::check(output, "init").and_then(|_| Ok(std::fs::read(fresh.join("config"))?));
    std::fs::remove_dir_all(&fresh).ok();
    if config.symlink_metadata().is_ok_and(|meta| meta.is_dir()) {
        std::fs::remove_dir_all(&config)?;
    }
    crate::app_dir::write_replacing(&config, &made?)?;
    eprintln!(
        "mtg-ai-set-creator: {} held settings the app doesn't write; it's as git init writes it again",
        config.display()
    );
    Ok(())
}

/// Whether the config file at `config` holds only what `git init --bare`
/// writes, with values git init writes.
fn is_init_config(config: &Path) -> bool {
    let Ok(output) = crate::git::command()
        .env_remove("GIT_DIR")
        .args(["config", "--no-includes", "--list", "-z", "--file"])
        .arg(config)
        .output()
    else {
        return false;
    };
    if !output.status.success() || !config.symlink_metadata().is_ok_and(|meta| meta.is_file()) {
        return false;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    text.split('\0').filter(|entry| !entry.is_empty()).all(|entry| {
        let (key, value) = entry.split_once('\n').unwrap_or((entry, ""));
        match key.to_ascii_lowercase().as_str() {
            "core.repositoryformatversion" => value == "0",
            "core.bare" => value == "true",
            "core.filemode" | "core.ignorecase" | "core.precomposeunicode" | "core.symlinks" => {
                matches!(value, "true" | "false")
            }
            _ => false,
        }
    })
}

/// A name for a file or folder of this process's own, `<stem>-<pid>-<n>`.
pub(crate) fn unique(stem: &str) -> String {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    format!("{stem}-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed))
}

/// Whether the app may use the shared set's repository at `git_dir`
/// (`<set>/.git`): an error naming what it won't use ([`refused`], links
/// and the like in its folder) and how to remove it, if any.
pub fn check_shared(git_dir: &Path) -> anyhow::Result<()> {
    let mut found = refused_settings(git_dir)?;
    found.extend(odd_entries(git_dir));
    if !found.is_empty() {
        bail!(refusal(&found));
    }
    // Old versions a partial clone downloads as they are read come from
    // `origin` as git rewrites its address: never from elsewhere.
    origin_addresses(git_dir)?;
    Ok(())
}

/// The GitHub `owner/name` of a remote URL (`https://github.com/o/r.git`,
/// `git@github.com:o/r.git`, `ssh://git@github.com/o/r`).
pub fn github_slug(url: &str) -> Option<(String, String)> {
    let rest = url
        .strip_prefix("https://github.com/")
        .or_else(|| url.strip_prefix("http://github.com/"))
        .or_else(|| url.strip_prefix("git@github.com:"))
        .or_else(|| url.strip_prefix("ssh://git@github.com/"))?;
    let rest = rest.trim_end_matches('/').trim_end_matches(".git");
    let (owner, name) = rest.split_once('/')?;
    (!owner.is_empty() && !name.is_empty() && !name.contains('/')).then(|| (owner.to_string(), name.to_string()))
}

/// Whether `a` and `b` name the same repository: the same GitHub
/// `owner/name` in any of its encrypted forms (https, ssh), else the same
/// address. Not an `http://` one for another address: a rewrite of
/// `origin` to plain http would send a sync unencrypted (and without the
/// token, which goes to https alone), so it is refused as one elsewhere.
pub fn same_repository(a: &str, b: &str) -> bool {
    if is_plain_http(a) || is_plain_http(b) {
        return a == b;
    }
    match (github_slug(a), github_slug(b)) {
        (Some((owner_a, name_a)), Some((owner_b, name_b))) => {
            owner_a.eq_ignore_ascii_case(&owner_b) && name_a.eq_ignore_ascii_case(&name_b)
        }
        _ => a == b,
    }
}

/// Whether `url` is a plain, unencrypted `http://` address.
pub fn is_plain_http(url: &str) -> bool {
    url.get(..7).is_some_and(|scheme| scheme.eq_ignore_ascii_case("http://"))
}

/// `origin`'s addresses as git will use them, its fetch address and its
/// push addresses, after the repository's own rewrites (`url.<base>.
/// insteadOf`, `pushInsteadOf`) and push address (`remote.origin.
/// pushurl`, a second `url`); none when it has no `origin`. An error
/// naming those settings when they send a fetch or push to another
/// repository than `remote.origin.url` says, the address the app shows
/// and checks: a set folder from elsewhere could otherwise send the
/// person's edits, or the downloads of old versions, to a host of its
/// choosing, over ssh with their own keys.
pub fn origin_addresses(git_dir: &Path) -> anyhow::Result<Option<(String, Vec<String>)>> {
    let git = |args: &[&str]| -> anyhow::Result<String> {
        let mut command = crate::git::command();
        command.env("GIT_DIR", git_dir).env_remove("GIT_WORK_TREE").args(args);
        crate::git::check(command.output().with_context(crate::git_check::not_started)?, args[0])
    };
    let Ok(configured) = git(&["config", "--get", "remote.origin.url"]) else { return Ok(None) };
    let configured = configured.trim().to_string();
    let fetch = git(&["remote", "get-url", "origin"])?.trim().to_string();
    let push: Vec<String> =
        git(&["remote", "get-url", "--push", "--all", "origin"])?.lines().map(String::from).collect();
    let elsewhere: Vec<&String> =
        std::iter::once(&fetch).chain(&push).filter(|url| !same_repository(url, &configured)).collect();
    if elsewhere.is_empty() {
        return Ok(Some((fetch, push)));
    }
    let keys = git(&[
        "config",
        "--name-only",
        "--get-regexp",
        r"^(url\..*\.(insteadof|pushinsteadof)|remote\.origin\.(pushurl|url))$",
    ])
    .unwrap_or_default();
    // `remote.origin.url` itself only where it has a second value.
    let urls = keys.lines().filter(|key| *key == "remote.origin.url").count();
    let mut keys: Vec<&str> = keys.lines().filter(|key| *key != "remote.origin.url" || urls > 1).collect();
    keys.dedup();
    let mut addresses: Vec<&str> = elsewhere.iter().map(|url| url.as_str()).collect();
    addresses.dedup();
    bail!(
        "the app won't use this set's Git repository: its settings ({}) send syncs to {} rather than to its \
         address, {configured}, the one the app shows. Remove them (in Terminal, in the set's folder: git config \
         --unset-all <name>), then try again",
        keys.join(", "),
        addresses.join(", ")
    )
}

/// What the app says when it won't use a repository for `found`, in
/// words for what each is and what a person who set it on purpose does
/// instead: Git LFS, an ssh program, a proxy, an include, a program Git
/// would run, a sign-in or certificate setting, anything else.
pub fn refusal(found: &[String]) -> String {
    let mut groups: [Vec<&String>; 7] = Default::default();
    for key in found {
        groups[kind(key)].push(key);
    }
    let [lfs, ssh, proxy, include, program, sign_in, other] = &groups;
    let mut parts = Vec::new();
    if !lfs.is_empty() {
        parts.push(format!(
            "is set up for Git LFS ({}), which keeps large files outside the repository and which the app doesn't \
             support: use Git with Git LFS yourself for this set, or keep it in a repository without LFS",
            listed(lfs)
        ));
    }
    if !ssh.is_empty() {
        parts.push(format!(
            "names its own ssh program or way of calling ssh ({}), and a set folder from elsewhere could name any \
             program there: remove it, and pick your key in ~/.ssh/config (a Host github.com entry with an \
             IdentityFile line) or, for one of several GitHub accounts, in GIT_SSH_COMMAND (ssh -i ~/.ssh/<key>) in \
             the environment the app starts in",
            listed(ssh)
        ));
    }
    if !proxy.is_empty() {
        parts.push(format!(
            "sends Git's connections through a proxy ({}): remove it, and set the proxy in the environment the app \
             starts in instead (https_proxy), which the app's Git uses, with GitHub's certificate still checked",
            listed(proxy)
        ));
    }
    if !include.is_empty() {
        parts.push(format!(
            "reads more settings from another file ({}), which the app doesn't follow: remove it, and put what you \
             need from that file in the repository's own config",
            listed(include)
        ));
    }
    if !program.is_empty() {
        parts.push(format!(
            "names a program Git would run, under a name of its own ({}): the app merges, compares and commits a \
             set's files itself and runs no hooks, so remove it, and the .gitattributes line that uses it if any \
             (your own Git still runs the hooks in .git/hooks)",
            listed(program)
        ));
    }
    if !sign_in.is_empty() {
        parts.push(format!(
            "changes how Git checks a server's certificate or signs in to it ({}): the app signs in to GitHub \
             itself, so remove it",
            listed(sign_in)
        ));
    }
    if !other.is_empty() {
        parts.push(format!(
            "has settings or links that could make Git run programs, send your GitHub sign-in elsewhere or write \
             outside the set ({}): remove them",
            listed(other)
        ));
    }
    format!(
        "the app won't use this set's Git repository: it {}. In Terminal, in the set's folder, git config \
         --unset-all <name> removes a setting. Then open the set again",
        parts.join("; it also ")
    )
}

/// Which part of [`refusal`] `key` goes in: Git LFS, ssh, a proxy, an
/// include, a program, a sign-in or certificate setting, anything else.
fn kind(key: &str) -> usize {
    let key = key.to_ascii_lowercase();
    let (section, rest) = key.split_once('.').unwrap_or((key.as_str(), ""));
    let (named, var) = match rest.rsplit_once('.') {
        Some((_, var)) => (true, var),
        None => (false, rest),
    };
    match section {
        "filter" if key.starts_with("filter.lfs.") => 0,
        "ssh" => 1,
        "core" if var == "sshcommand" => 1,
        "http" | "remote" if var.starts_with("proxy") => 2,
        "include" | "includeif" => 3,
        "filter" | "diff" | "merge" | "hook" => 4,
        "gc" if var == "recentobjectshook" => 4,
        "remote" if named && var == "vcs" => 4,
        "http"
            if var.starts_with("ssl")
                || var.starts_with("schannel")
                || var.contains("cookie")
                || matches!(var, "pinnedpubkey" | "emptyauth" | "allowntlmauth" | "delegation") =>
        {
            5
        }
        _ => 6,
    }
}

/// `keys`, the first 8 of them.
fn listed(keys: &[&String]) -> String {
    let mut listed: Vec<&str> = keys.iter().take(8).map(|key| key.as_str()).collect();
    let more = format!("and {} more", keys.len().saturating_sub(8));
    if keys.len() > 8 {
        listed.push(&more);
    }
    listed.join(", ")
}

/// The keys of the repository's own config (`.git/config`, what it
/// includes, its worktree config) that the app won't run git under
/// ([`refused`], [`refused_value`]).
fn refused_settings(git_dir: &Path) -> anyhow::Result<Vec<String>> {
    let output = crate::git::command()
        .env("GIT_DIR", git_dir)
        .env_remove("GIT_WORK_TREE")
        .args(["config", "--list", "--show-scope", "--includes", "-z"])
        .output()
        .with_context(crate::git_check::not_started)?;
    if !output.status.success() {
        bail!("this set's Git settings can't be read: {}", String::from_utf8_lossy(&output.stderr).trim());
    }
    let text = String::from_utf8_lossy(&output.stdout);
    // `<scope>\0<key>\n<value>\0` each.
    let mut tokens = text.split('\0').filter(|token| !token.is_empty());
    let mut keys: Vec<String> = Vec::new();
    while let (Some(scope), Some(entry)) = (tokens.next(), tokens.next()) {
        let (key, value) = entry.split_once('\n').unwrap_or((entry, ""));
        let local = matches!(scope, "local" | "worktree");
        if local && (refused(key) || refused_value(key, value)) && !keys.iter().any(|seen| seen == key) {
            keys.push(key.to_string());
        }
    }
    Ok(keys)
}

/// Whether the app won't run git with `key` set to `value` in a person's
/// repository: a promisor remote other than `origin` (`extensions.
/// partialClone`, `remote.<name>.promisor`), which git downloads a partial
/// clone's old versions from when `origin` can't give them, from wherever
/// that remote's address says.
pub fn refused_value(key: &str, value: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    if lower == "extensions.partialclone" {
        return value != "origin";
    }
    // `remote.<name>.promisor`: the name as written (remote names are
    // case-sensitive).
    lower.starts_with("remote.")
        && lower.ends_with(".promisor")
        && key.get("remote.".len()..key.len() - ".promisor".len()).is_some_and(|name| name != "origin")
}

/// Whether the app won't run git under config key `key` in a person's
/// repository: it names a program git runs under a name of the
/// repository's choosing (no command-line pin can reach every name), reads
/// more config from elsewhere, sends traffic through another host or
/// weakens TLS (the token goes to github.com in a header), or allows a
/// transport the app pins off. An ssh program of the repository's own
/// (`core.sshCommand`) or way of calling one (`ssh.variant`), and a
/// remote helper (`remote.<name>.vcs` runs `git-remote-<vcs>`), too: no
/// pin can set those aside without breaking a person who chose them, and
/// the refusal says what to do instead ([`refusal`]). Not a remote's
/// `uploadpack` or `receivepack`: over ssh they are run on the far side,
/// and the app allows no local remote ([`crate::git`]; tests stand a
/// local one in for GitHub).
pub fn refused(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    let (section, rest) = key.split_once('.').unwrap_or((key.as_str(), ""));
    // The variable is the last part: a subsection (a driver's name, a
    // URL) may hold dots.
    let (named, var) = match rest.rsplit_once('.') {
        Some((_, var)) => (true, var),
        None => (false, rest),
    };
    match section {
        "filter" => named && matches!(var, "clean" | "smudge" | "process"),
        "diff" => named && matches!(var, "textconv" | "command") || !named && var == "external",
        "merge" => named && var == "driver",
        "hook" | "include" | "includeif" | "ssh" => true,
        // Which transports git may use (`protocol.allow`, `protocol.<name>.
        // allow`; the app pins its own); not `protocol.version`, the wire
        // protocol's version, which runs nothing.
        "protocol" => var == "allow",
        "core" => !named && var == "sshcommand",
        "http" => {
            var.starts_with("proxy")
                || var.starts_with("ssl")
                || var.starts_with("schannel")
                || matches!(var, "curloptresolve" | "cookiefile" | "savecookies" | "pinnedpubkey")
                // Hand the person's Windows or Kerberos sign-in to the
                // host a set names as its origin.
                || matches!(var, "delegation" | "emptyauth" | "allowntlmauth")
        }
        // Promisor remotes a server advertises, accepted even with
        // `promisor.acceptFromServer=None` pinned (a newer git's).
        "promisor" => !named && var == "acceptfromserverurl",
        "remote" => named && (var.starts_with("proxy") || var == "vcs"),
        // A program gc runs when it prunes (an empty value on the command
        // line doesn't clear it: tried), and a filter that moves objects
        // out of the repository, to a path of its own.
        "gc" => !named && matches!(var, "recentobjectshook" | "repackfilter" | "repackfilterto"),
        _ => false,
    }
}

/// What in a repository's folder git would read or write through to
/// somewhere else, or wait on for good: links, named pipes, and anything
/// but a file in its object folders (`objects/<xx>`, `objects/pack`, where
/// git reads each object it needs: a pipe at a loose object's name hangs
/// every `git status`), relative to it, `/` between parts, each saying what
/// it is ("the link .git/x"). Not a socket elsewhere (git's own file-system
/// monitor keeps one there, `fsmonitor--daemon.ipc`, and nothing writes
/// through one), nor anything in `hooks/` (git runs none of it and writes
/// nothing there). Each entry is judged by the type its folder's listing
/// gives (`DirEntry::file_type`), with no `stat` of its own, so the
/// objects cost a listing. At most 20.
pub fn odd_entries(git_dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut stack: Vec<(PathBuf, String)> = vec![(git_dir.to_path_buf(), String::new())];
    while let Some((dir, rel)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        let objects = is_object_folder(&rel);
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
            let Ok(kind) = entry.file_type() else { continue };
            #[cfg(unix)]
            let pipe = std::os::unix::fs::FileTypeExt::is_fifo(&kind);
            #[cfg(not(unix))]
            let pipe = false;
            let what = if kind.is_symlink() {
                Some("the link")
            } else if pipe {
                Some("the named pipe")
            } else if objects && !kind.is_file() && !kind.is_dir() {
                Some("the special file")
            } else {
                None
            };
            if let Some(what) = what {
                found.push(format!("{what} .git/{path}"));
                if found.len() >= 20 {
                    return found;
                }
            } else if kind.is_dir() && path != "hooks" {
                stack.push((entry.path(), path));
            }
        }
    }
    found.sort();
    found
}

/// Whether `rel` (relative to a repository's folder) is one of its object
/// folders: `objects/<xx>` or `objects/pack`.
fn is_object_folder(rel: &str) -> bool {
    rel.strip_prefix("objects/")
        .is_some_and(|rest| rest == "pack" || rest.len() == 2 && rest.bytes().all(|b| b.is_ascii_hexdigit()))
}

#[cfg(test)]
#[path = "git_safety_tests.rs"]
mod tests;
