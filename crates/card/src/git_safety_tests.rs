//! A set folder from elsewhere brings its repositories' settings and
//! files: none of them makes the app's git run a program, send anything
//! elsewhere or write outside the set. Each planted program notes its run
//! in a file of the test's own; nothing touches the network.

use super::*;
use crate::history::History;
use std::fs;

/// git on `root`'s repository (`.git`), apart from the person's setup.
fn git(root: &Path, args: &[&str]) -> String {
    let output = crate::git::command().current_dir(root).env("GIT_DIR", root.join(".git")).args(args).output().unwrap();
    crate::git::check(output, args[0]).unwrap()
}

/// A set folder with a committed history: its own `.git` when `shared`,
/// else the app's `.mtg/history.git`.
fn set(dir: &Path, shared: bool) -> PathBuf {
    let root = dir.join("set");
    fs::create_dir_all(root.join("card")).unwrap();
    fs::write(root.join("set.toml"), "name = \"A\"\n").unwrap();
    fs::write(root.join("card/bear.toml"), "name = \"Bear\"\n").unwrap();
    if shared {
        let init = crate::git::command().args(["init", "-q", "--initial-branch=main"]).arg(&root).output().unwrap();
        crate::git::check(init, "init").unwrap();
        git(&root, &["config", "mtg.sync", "true"]);
    }
    let history = History::open(&root).unwrap();
    history.commit("Snapshot").unwrap().unwrap();
    root
}

fn git_dir(root: &Path, shared: bool) -> PathBuf {
    root.join(if shared { ".git" } else { ".mtg/history.git" })
}

/// Adds `text` to the config at `config`, as a folder from elsewhere
/// can bring it.
fn plant(config: &Path, text: &str) {
    let mut all = fs::read_to_string(config).unwrap();
    all.push_str(text);
    fs::write(config, all).unwrap();
}

/// A program planted under `tag` that notes its runs in `marker` and
/// passes what it's given through (as a filter or textconv does).
#[cfg(unix)]
fn program(dir: &Path, marker: &Path, tag: &str) -> String {
    use std::os::unix::fs::PermissionsExt as _;
    let path = dir.join(format!("{tag}.sh"));
    fs::write(&path, format!("#!/bin/sh\necho \"{tag} $*\" >> '{}'\ncat\n", marker.display())).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path.display().to_string()
}

fn ran(marker: &Path) -> String {
    fs::read_to_string(marker).unwrap_or_default()
}

/// A commit on top of `HEAD` carrying a signature, as a repository from
/// elsewhere can hold: `git log` verifies it when `log.showSignature`.
fn signed_commit(git_dir: &Path, root: &Path) {
    let run = |args: &[&str], input: Option<&str>| {
        let mut command = crate::git::command();
        command.env("GIT_DIR", git_dir).current_dir(root).args(args);
        command.stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped());
        let mut child = command.spawn().unwrap();
        if let Some(input) = input {
            std::io::Write::write_all(&mut child.stdin.take().unwrap(), input.as_bytes()).unwrap();
        }
        drop(child.stdin.take());
        let output = child.wait_with_output().unwrap();
        String::from_utf8_lossy(&output.stdout).trim().to_string()
    };
    let (head, tree) = (run(&["rev-parse", "HEAD"], None), run(&["rev-parse", "HEAD^{tree}"], None));
    let commit = format!(
        "tree {tree}\nparent {head}\nauthor X <x@x> 1700000000 +0000\ncommitter X <x@x> 1700000000 +0000\n\
         gpgsig -----BEGIN PGP SIGNATURE-----\n \n iQEzBAABCAAdFiEE\n -----END PGP SIGNATURE-----\n\nSigned\n"
    );
    let id = run(&["hash-object", "-t", "commit", "-w", "--stdin"], Some(&commit));
    run(&["update-ref", "HEAD", &id], None);
}

/// What a set's history does on opening, an edit and reading versions.
fn use_history(root: &Path) -> anyhow::Result<()> {
    let history = History::open(root)?;
    fs::write(root.join("card/bear.toml"), "name = \"Big Bear\"\n").unwrap();
    fs::write(root.join("card/wolf.toml"), "name = \"Wolf\"\n").unwrap();
    history.uncommitted(&["card/bear.toml".into()])?;
    history.commit("Edit")?;
    fs::write(root.join("card/bear.toml"), "name = \"Bigger Bear\"\n").unwrap();
    history.commit_files("Edit bear", &["card/bear.toml".into()])?;
    let log = history.log(0, 10)?;
    history.file_log("card/bear.toml", 0, 10)?;
    history.file_at(&log.last().unwrap().entry.id, "card/bear.toml")?;
    history.commit("Again")?;
    Ok(())
}

/// The settings a downloaded `.mtg/history.git` can bring, each naming a
/// program: a config hook (`core.hooksPath` doesn't reach those), a clean
/// filter and a textconv (on `add`, `status` and `diff --cached`, with
/// `info/attributes` turning them on), signatures checked by `git log`,
/// one from an included file of the set's own.
#[cfg(unix)]
fn planted_settings(dir: &Path, root: &Path, marker: &Path) -> String {
    let p = |tag: &str| program(dir, marker, tag);
    fs::write(root.join("card/more.cfg"), format!("[filter \"y\"]\n\tclean = \"{}\"\n", p("include"))).unwrap();
    format!(
        "[hook \"h\"]\n\tcommand = \"{}\"\n\tevent = post-index-change\n\tevent = prepare-commit-msg\n\
         \tevent = reference-transaction\n[filter \"x\"]\n\tclean = \"{}\"\n\tsmudge = \"{}\"\n\
         [diff \"x\"]\n\ttextconv = \"{}\"\n[log]\n\tshowSignature = true\n[gpg]\n\tprogram = \"{}\"\n\
         [include]\n\tpath = \"{}\"\n",
        p("hook"),
        p("clean"),
        p("smudge"),
        p("textconv"),
        p("gpg"),
        root.join("card/more.cfg").display()
    )
}

/// A downloaded or handed-over set's own history (`.mtg/history.git`,
/// which git doesn't protect as it does `.git`) is the app's own again
/// on opening: nothing its config names runs, and its config is as git
/// init writes it.
#[cfg(unix)]
#[test]
fn a_history_from_elsewhere_runs_nothing_its_settings_name() {
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("ran");
    let root = set(dir.path(), false);
    let git_dir = git_dir(&root, false);
    signed_commit(&git_dir, &root);
    plant(&git_dir.join("config"), &planted_settings(dir.path(), &root, &marker));
    fs::write(git_dir.join("info/attributes"), "* filter=x diff=x\n*.toml filter=y\n").unwrap();
    use_history(&root).unwrap();
    assert_eq!(ran(&marker), "", "a planted program ran");
    let config = fs::read_to_string(git_dir.join("config")).unwrap();
    assert!(!config.contains("hook") && !config.contains("filter") && config.contains("bare = true"), "{config}");
    assert!(!git_dir.join("info/attributes").exists());
    // A config as git init writes it is left as it is.
    let modified = git_dir.join("config").metadata().unwrap().modified().unwrap();
    History::open(&root).unwrap();
    assert_eq!(git_dir.join("config").metadata().unwrap().modified().unwrap(), modified);
}

/// Files in a history's folder that make git read its config from
/// elsewhere (`commondir`) or its objects (`objects/info/alternates`)
/// are removed on opening: the commits stay in the set's history.
#[cfg(unix)]
#[test]
fn a_history_from_elsewhere_reads_nothing_from_elsewhere() {
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("ran");
    let root = set(dir.path(), false);
    let git_dir = git_dir(&root, false);
    let elsewhere = dir.path().join("elsewhere.git");
    let init = crate::git::command().args(["init", "-q", "--bare"]).arg(&elsewhere).output().unwrap();
    crate::git::check(init, "init").unwrap();
    plant(&elsewhere.join("config"), &format!("[filter \"x\"]\n\tclean = \"{}\"\n", program(dir.path(), &marker, "c")));
    fs::write(elsewhere.join("info/attributes"), "* filter=x\n").unwrap();
    fs::write(git_dir.join("commondir"), elsewhere.display().to_string()).unwrap();
    fs::write(git_dir.join("objects/info/alternates"), elsewhere.join("objects").display().to_string()).unwrap();
    use_history(&root).unwrap();
    assert_eq!(ran(&marker), "");
    assert!(!git_dir.join("commondir").exists() && !git_dir.join("objects/info/alternates").exists());
    let empty: Vec<_> = fs::read_dir(elsewhere.join("refs/heads")).unwrap().collect();
    assert!(empty.is_empty(), "a commit went elsewhere");
}

/// Links in a set's `.mtg` (as an unzipped folder can hold them) are
/// removed on opening, never followed: git writes `COMMIT_EDITMSG` on
/// every commit, the app its session.
#[cfg(unix)]
#[test]
fn links_in_the_app_folder_never_send_a_write_out_of_the_set() {
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().unwrap();
    let root = set(dir.path(), false);
    let outside = dir.path().join("outside");
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("precious"), "mine").unwrap();
    let git_dir = git_dir(&root, false);
    fs::remove_file(git_dir.join("COMMIT_EDITMSG")).ok();
    symlink(outside.join("precious"), git_dir.join("COMMIT_EDITMSG")).unwrap();
    symlink(outside.join("precious"), git_dir.join("info/exclude.new")).unwrap();
    symlink(&outside, root.join(".mtg/sync")).unwrap();
    symlink(outside.join("precious"), root.join(".mtg/session.toml")).unwrap();
    use_history(&root).unwrap();
    let lock = crate::set_lock::SetLock::acquire(&root, &crate::set_lock::Holder::default()).unwrap();
    drop(lock);
    assert_eq!(fs::read_to_string(outside.join("precious")).unwrap(), "mine");
    let names: Vec<_> = fs::read_dir(&outside).unwrap().map(|entry| entry.unwrap().file_name()).collect();
    assert_eq!(names, ["precious"]);
    for link in [".mtg/history.git/COMMIT_EDITMSG", ".mtg/sync", ".mtg/session.toml"] {
        assert!(!root.join(link).symlink_metadata().is_ok_and(|meta| meta.is_symlink()), "{link}");
    }
}

/// A shared set's `.git` is the person's: the app changes nothing there,
/// but won't run git under a setting it can't pin by name, saying which.
/// Settings of the person's own that run nothing are fine.
#[cfg(unix)]
#[test]
fn a_shared_set_whose_settings_name_programs_is_refused_and_told_why() {
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("ran");
    let p = |tag: &str| program(dir.path(), &marker, tag);
    let refused = [
        ("filter.x.clean", format!("[filter \"x\"]\n\tclean = \"{}\"\n", p("clean"))),
        ("hook.h.command", format!("[hook \"h\"]\n\tcommand = \"{}\"\n\tevent = post-index-change\n", p("hook"))),
        ("diff.x.textconv", format!("[diff \"x\"]\n\ttextconv = \"{}\"\n", p("textconv"))),
        ("merge.x.driver", format!("[merge \"x\"]\n\tdriver = \"{} %A\"\n", p("merge"))),
        ("include.path", "[include]\n\tpath = ../card/more.cfg\n".to_string()),
        ("http.proxy", "[http]\n\tproxy = http://127.0.0.1:9\n".to_string()),
        (
            "http.https://github.com/o/r.git.sslverify",
            "[http \"https://github.com/o/r.git\"]\n\tsslVerify = false\n".into(),
        ),
        ("remote.origin.proxy", "[remote \"origin\"]\n\tproxy = http://127.0.0.1:9\n".to_string()),
        ("protocol.ext.allow", "[protocol \"ext\"]\n\tallow = always\n".to_string()),
        ("gc.recentobjectshook", format!("[gc]\n\trecentObjectsHook = \"{}\"\n", p("recent"))),
    ];
    for (key, text) in refused {
        let case = tempfile::tempdir_in(dir.path()).unwrap();
        let root = set(case.path(), true);
        plant(&root.join(".git/config"), &text);
        fs::write(root.join(".git/info/attributes"), "* filter=x diff=x merge=x\n").unwrap();
        let err = use_history(&root).unwrap_err().to_string();
        assert!(err.contains(key) && err.contains("won't use this set's Git repository"), "{key}: {err}");
        assert!(History::open_existing(&root).is_err(), "{key}");
        assert_eq!(ran(&marker), "", "{key}");
    }
    // The person's own settings that run nothing.
    let root = set(dir.path(), true);
    plant(
        &root.join(".git/config"),
        "[http]\n\tpostBuffer = 524288000\n[url \"https://github.com/\"]\n\tinsteadOf = gh:\n[pull]\n\trebase = true\n\
         [core]\n\teditor = vim\n",
    );
    use_history(&root).unwrap();
}

/// What git would write through, out of the set, in a shared set's
/// `.git` (a handed-over folder's): the app won't use it, saying which.
/// A link among the hooks (which never run) is the person's business.
#[cfg(unix)]
#[test]
fn a_shared_set_with_a_link_in_its_git_folder_is_refused() {
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().unwrap();
    let root = set(dir.path(), true);
    let outside = dir.path().join("precious");
    fs::write(&outside, "mine").unwrap();
    symlink(&outside, root.join(".git/hooks/pre-commit")).unwrap();
    History::open(&root).unwrap();
    fs::remove_file(root.join(".git/COMMIT_EDITMSG")).ok();
    symlink(&outside, root.join(".git/COMMIT_EDITMSG")).unwrap();
    let err = use_history(&root).unwrap_err().to_string();
    assert!(err.contains("the link .git/COMMIT_EDITMSG"), "{err}");
    assert_eq!(fs::read_to_string(&outside).unwrap(), "mine");
    // A `.git` that is itself a link isn't taken for the set's own.
    let other = set(&dir.path().join("other"), true);
    let linked = dir.path().join("linked");
    fs::create_dir_all(&linked).unwrap();
    symlink(other.join(".git"), linked.join(".git")).unwrap();
    assert!(!crate::history::is_shared(&linked));
}

/// A repository in the set's folder (a submodule, or a folder someone's
/// git made, as `card art/.git`) has a config of its own: git would run
/// `status` in it for `add` and `status`, under that config.
#[cfg(unix)]
#[test]
fn a_repository_inside_the_set_runs_nothing_of_its_own() {
    for shared in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join("ran");
        let root = set(dir.path(), shared);
        let nested = root.join("card art");
        fs::create_dir_all(&nested).unwrap();
        let run = |args: &[&str]| {
            let mut command = crate::git::command();
            command.current_dir(&nested).env("GIT_DIR", nested.join(".git")).args(args);
            crate::git::check(command.output().unwrap(), args[0]).unwrap();
        };
        let init = crate::git::command().args(["init", "-q"]).arg(&nested).output().unwrap();
        crate::git::check(init, "init").unwrap();
        fs::write(nested.join("Bear.png"), "bear").unwrap();
        run(&["add", "Bear.png"]);
        run(&["-c", "user.name=A", "-c", "user.email=a@a", "commit", "-q", "-m", "art"]);
        plant(
            &nested.join(".git/config"),
            &format!(
                "[hook \"h\"]\n\tcommand = \"{}\"\n\tevent = post-index-change\n",
                program(dir.path(), &marker, "nested")
            ),
        );
        // Recorded, then its work tree changed.
        History::open(&root).unwrap().commit("With art").unwrap();
        fs::write(nested.join("Bear.png"), "big bear").unwrap();
        use_history(&root).unwrap();
        assert_eq!(ran(&marker), "", "shared: {shared}");
    }
}

#[test]
fn what_a_shared_set_may_not_set() {
    for key in [
        "filter.lfs.clean",
        "filter.a.b.process",
        "diff.png.textconv",
        "diff.x.command",
        "diff.external",
        "merge.ours.driver",
        "hook.anything.event",
        "include.path",
        "includeIf.gitdir:~/x.path",
        "http.proxy",
        "http.https://github.com/.sslVerify",
        "http.sslCAInfo",
        "http.curloptResolve",
        "http.cookieFile",
        "remote.origin.proxy",
        "protocol.allow",
        "protocol.ext.allow",
        "core.sshCommand",
        "ssh.variant",
        "remote.origin.vcs",
        "gc.recentObjectsHook",
        "gc.repackFilter",
        "gc.repackFilterTo",
    ] {
        assert!(refused(key), "{key}");
    }
    for key in [
        "http.postBuffer",
        "http.https://github.com/.extraHeader",
        "url.https://github.com/.insteadOf",
        "user.name",
        "core.editor",
        "remote.origin.url",
        "filter.x.required",
        "diff.renames",
        "merge.conflictStyle",
        "mtg.sync",
        "core.sshCommandX",
        "remote.origin.pushurl",
        "remote.origin.uploadpack",
        "gc.auto",
        "gc.pruneExpire",
        "maintenance.strategy",
    ] {
        assert!(!refused(key), "{key}");
    }
}

/// A repository set up for Git LFS, or naming its own ssh program, is
/// refused in words for what it is and what to do, not only keys.
#[test]
fn a_refusal_says_what_it_is_and_what_to_do() {
    let keys = |keys: &[&str]| keys.iter().map(|key| key.to_string()).collect::<Vec<_>>();
    let lfs = refusal(&keys(&["filter.lfs.clean", "filter.lfs.smudge", "filter.lfs.process"]));
    assert!(lfs.starts_with("the app won't use this set's Git repository: it is set up for Git LFS"), "{lfs}");
    assert!(lfs.contains("which the app doesn't support") && lfs.contains("filter.lfs.smudge"), "{lfs}");
    assert!(!lfs.contains("send your GitHub sign-in"), "{lfs}");
    let ssh = refusal(&keys(&["core.sshcommand"]));
    assert!(ssh.contains("names its own ssh program") && ssh.contains("core.sshcommand"), "{ssh}");
    assert!(ssh.contains("git config --unset-all") && ssh.contains("~/.ssh/config"), "{ssh}");
    assert!(ssh.contains("GIT_SSH_COMMAND"), "{ssh}");
    let all = refusal(&keys(&["filter.lfs.clean", "ssh.variant", "http.proxy", "the link .git/x"]));
    assert!(all.contains("Git LFS (filter.lfs.clean)") && all.contains("(ssh.variant)"), "{all}");
    assert!(all.contains("(the link .git/x)") && all.ends_with("Then open the set again"), "{all}");
    // What a person who set it on purpose does instead, in their case.
    for (keys, says) in [
        (&["http.proxy", "remote.origin.proxy"][..], "https_proxy"),
        (&["include.path"][..], "put what you need from that file in the repository's own config"),
        (&["merge.ours.driver", "filter.crlf.clean"][..], ".gitattributes line that uses it"),
        (&["hook.lint.command"][..], "runs no hooks"),
        (&["gc.recentobjectshook"][..], "names a program Git would run"),
        (&["http.sslcainfo", "http.emptyauth"][..], "the app signs in to GitHub itself"),
        (&["core.sshcommand"][..], "one of several GitHub accounts"),
    ] {
        let told = refusal(&keys.iter().map(|key| key.to_string()).collect::<Vec<_>>());
        assert!(told.contains(says) && keys.iter().all(|key| told.contains(key)), "{keys:?}: {told}");
    }
}

/// A person's own ordinary settings: `protocol.version` (the wire
/// protocol's version) runs nothing and isn't refused; a `protocol` rule
/// that allows a transport still is.
#[test]
fn protocol_version_is_the_persons_own() {
    assert!(!refused("protocol.version"));
    assert!(refused("protocol.allow") && refused("protocol.ext.allow"));
    let dir = tempfile::tempdir().unwrap();
    let root = set(dir.path(), true);
    git(&root, &["config", "protocol.version", "2"]);
    History::open(&root).unwrap();
}

/// Every setting the installed git knows whose name says it may run a
/// program, contact a host or read a path has been reviewed
/// (`git_settings_reviewed.tsv`), so a git upgrade that adds one fails
/// here until someone decides what the app does about it. And the table
/// holds: what it calls pinned is on every command line, what it calls
/// refused is refused.
/// The words in a setting's name that say it may run a program, contact a
/// host or read a path, and the sections whose every setting is looked at.
const WORDS: &str = concat!(
    r"(?i)command|cmd|hook|program|helper|driver|editor|pager|tool|askpass|proxy|ssh|gpg|sign|textconv|clean|",
    r"smudge|process|insteadof|url|uri|bundle|promisor|path|file|dir|socket|exec|alternate|include|credential|",
    r"trace2|fsmonitor|protocol|server|vcs|uploadpack|receivepack|filter|browser|recent|^http\.|^extensions\.|",
    r"external|worktree|^alias\.|^maintenance\.|^gc\.|^submodule\.|^safe\.|^core\.bare|^fetch\.|^transfer\.|",
    r"^remote\.|^pack\.|^repack\.",
);

/// Each of [`WORDS`] matches (a raw string's line ends once hid the first
/// word of each line).
#[test]
fn the_settings_tables_words_all_match() {
    assert!(!WORDS.contains(char::is_whitespace), "a line end or space in the pattern: {WORDS:?}");
    let words = regex::Regex::new(WORDS).unwrap();
    // Each matched by one word alone.
    for key in ["diff.external", "x.smudge", "trace2.eventBrief", "remote.x.mirror", "repack.cruftDepth", "x.askpass"] {
        assert!(words.is_match(key), "{key}");
    }
    assert!(!words.is_match("color.ui") && !words.is_match("core.abbrev"));
}

/// The settings in `listed` (one per line, as `git help --config` prints
/// them) whose names say they may run a program, contact a host or read a
/// path, and that `git_settings_reviewed.tsv` has no line for: a
/// placeholder in any spelling (`<name>`, `<remote>`, as gits differ), a
/// section's line (`hook.*`) covering all of it.
fn unreviewed(listed: &str) -> Vec<String> {
    let words = regex::Regex::new(WORDS).unwrap();
    let placeholders = regex::Regex::new(r"<[^>]+>").unwrap();
    let normal = |key: &str| placeholders.replace_all(key, "<>").to_ascii_lowercase();
    let table = reviewed_table();
    let reviewed = |key: &str| {
        let section = key.split('.').next().unwrap_or_default();
        table.iter().any(|(entry, _, _)| {
            let family = entry.strip_suffix(".*").filter(|section| !section.contains('.'));
            normal(entry) == normal(key) || family.is_some_and(|name| name.eq_ignore_ascii_case(section))
        })
    };
    listed.lines().map(str::trim).filter(|key| words.is_match(key) && !reviewed(key)).map(String::from).collect()
}

/// `git_settings_reviewed.tsv`'s lines: setting, class, reason.
fn reviewed_table() -> Vec<(&'static str, &'static str, &'static str)> {
    include_str!("git_settings_reviewed.tsv")
        .lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty())
        .map(|line| {
            let mut fields = line.splitn(3, '\t');
            (fields.next().unwrap(), fields.next().unwrap_or_default(), fields.next().unwrap_or_default())
        })
        .collect()
}

/// Every setting the installed git knows whose name says it may run a
/// program, contact a host or read a path has been reviewed
/// (`git_settings_reviewed.tsv`), so a git upgrade that adds one fails
/// here, on a developer's computer and on each CI platform, until someone
/// decides what the app does about it. And the table holds: what it calls
/// pinned is on every command line, what it calls refused is refused.
#[test]
fn every_setting_git_knows_that_could_run_something_was_reviewed() {
    let git = |args: &[&str]| crate::git::check(crate::git::command().args(args).output().unwrap(), args[0]).unwrap();
    let unreviewed = unreviewed(&git(&["help", "--config"]));
    assert!(
        unreviewed.is_empty(),
        "{} knows settings whose names say they may run a program, contact a host or read a path, and \
         crates/card/src/git_settings_reviewed.tsv has no line for them: {unreviewed:?}. For each, find out what a \
         set's own repository config could do with it under the commands the app runs, then add a line \
         `<setting><TAB><class><TAB><reason>` there, the class one of: pinned (and pin it in card::git::PINS), \
         refused (and refuse it in card::git_safety::refused), unreachable (no command the app runs reads it), \
         inert (read, but it runs, contacts and writes nothing) or open (a known gap, said why). A setting only one \
         platform's git knows (Git for Windows', a newer git's) goes in the same way.",
        git(&["--version"]).trim()
    );
    let table = reviewed_table();
    let args: Vec<String> = crate::git::command()
        .get_args()
        .map(|arg| arg.to_string_lossy().to_ascii_lowercase())
        .chain(crate::git::SHARED_PINS.iter().map(|pin| pin.to_ascii_lowercase()))
        .collect();
    let placeholders = regex::Regex::new(r"<[^>]+>").unwrap();
    for (key, class, why) in &table {
        assert!(matches!(*class, "pinned" | "refused" | "unreachable" | "inert" | "open"), "{key}: {class}");
        if key.contains('*') || why.contains("sync") || why.contains("origin_addresses") {
            continue;
        }
        let key = placeholders.replace_all(key, "x").to_ascii_lowercase();
        match *class {
            "pinned" if !key.contains(".x.") => {
                assert!(args.iter().any(|arg| arg.starts_with(&format!("{key}="))), "{key} isn't pinned")
            }
            "refused" => assert!(refused(&key) || refused_value(&key, "x"), "{key} isn't refused"),
            _ => {}
        }
    }
}

/// A promisor remote other than `origin`, which git downloads a partial
/// clone's old versions from when `origin` can't give them (tried: it
/// contacted another host): refused, by name or by
/// `extensions.partialClone`. `origin`, as the app's own clone sets it
/// up, is fine.
#[test]
fn a_promisor_remote_other_than_origin_is_refused() {
    assert!(refused_value("remote.evil.promisor", "true"));
    assert!(refused_value("remote.Origin.promisor", "true"), "remote names are case-sensitive");
    assert!(refused_value("extensions.partialclone", "evil"));
    assert!(!refused_value("remote.origin.promisor", "true"));
    assert!(!refused_value("extensions.partialclone", "origin"));
    assert!(!refused_value("remote.evil.url", "https://example.invalid/x.git"));
    let dir = tempfile::tempdir().unwrap();
    let root = set(dir.path(), true);
    git(&root, &["config", "extensions.partialClone", "origin"]);
    git(&root, &["config", "remote.origin.promisor", "true"]);
    git(&root, &["config", "remote.origin.url", "https://github.com/o/r.git"]);
    History::open(&root).unwrap();
    git(&root, &["config", "remote.evil.url", "ssh://evil.invalid/x.git"]);
    git(&root, &["config", "remote.evil.promisor", "true"]);
    let err = History::open(&root).err().map(|err| err.to_string()).unwrap_or_default();
    assert!(err.contains("remote.evil.promisor"), "{err}");
}

/// A partial clone downloads old versions from `origin` as git rewrites
/// its address (`url.<base>.insteadOf`), whenever the history reads one,
/// sync or not (tried: it went to another host over ssh). Opening the
/// history refuses a rewrite to another repository, naming it, and takes
/// one to the same GitHub repository (https to ssh, say).
#[test]
fn a_history_whose_origin_git_would_reach_elsewhere_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let root = set(dir.path(), true);
    git(&root, &["config", "remote.origin.url", "https://github.com/o/r.git"]);
    git(&root, &["config", "url.git@github.com:.insteadOf", "https://github.com/"]);
    History::open(&root).unwrap();
    git(&root, &["config", "url.ssh://evil.invalid/.insteadOf", "https://github.com/"]);
    git(&root, &["config", "--unset", "url.git@github.com:.insteadOf"]);
    let err = History::open(&root).err().map(|err| err.to_string()).unwrap_or_default();
    assert!(err.contains("send syncs to ssh://evil.invalid/o/r.git") && err.contains("insteadof"), "{err}");
    assert!(History::open_existing(&root).is_err());
    // To another https host too, where the token wouldn't go but the
    // downloads, and a sync's edits, would.
    git(&root, &["config", "--unset", "url.ssh://evil.invalid/.insteadOf"]);
    git(&root, &["config", "url.https://elsewhere.invalid/.insteadOf", "https://github.com/"]);
    let err = History::open(&root).err().map(|err| err.to_string()).unwrap_or_default();
    assert!(err.contains("send syncs to https://elsewhere.invalid/o/r.git"), "{err}");
}

/// A set folder another account on this computer owns (copied over, a
/// network share): git refuses to use a repository it finds that way
/// ("detected dubious ownership"), but every command the app runs names
/// the repository (`GIT_DIR`), and then git doesn't check, so such a set
/// opens and commits as any other, shared or not; what its config could
/// do is what `check_shared` refuses. Git's own test switch stands in for
/// the other account.
#[test]
fn a_set_another_account_owns_opens_as_any_other() {
    let other_owner = [("GIT_TEST_ASSUME_DIFFERENT_OWNER", Some(std::ffi::OsStr::new("1")))];
    for shared in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let root = set(dir.path(), shared);
        crate::git::with_env(&other_owner, || {
            let history = History::open(&root).unwrap();
            fs::write(root.join("card/bear.toml"), "name = \"Big Bear\"\n").unwrap();
            assert!(history.commit("Edit").unwrap().is_some(), "shared: {shared}");
            assert_eq!(history.log(0, 5).unwrap().len(), 2, "shared: {shared}");
        });
    }
}

/// A partial clone's downloads of old versions as the history reads them
/// carry the account's token where `origin`, as git reaches it, is https
/// on github.com, and not where it is ssh (`crate::git::token_env`). No
/// network: only what the history's command would be given.
#[test]
fn the_historys_downloads_get_the_token_for_https_on_github_only() {
    crate::history::set_fetch_env(|| {
        vec![("GIT_CONFIG_VALUE_0".to_string(), "Authorization: Basic dG9rZW4=".to_string())]
    });
    let dir = tempfile::tempdir().unwrap();
    let root = set(dir.path(), true);
    git(&root, &["config", "remote.origin.promisor", "true"]);
    git(&root, &["config", "extensions.partialClone", "origin"]);
    let has_token = |url: &str| {
        git(&root, &["config", "remote.origin.url", url]);
        let history = History::open(&root).unwrap();
        assert!(history.is_partial());
        let command = history.command();
        command
            .get_envs()
            .any(|(_, value)| value.is_some_and(|value| value.to_string_lossy().contains("Authorization")))
    };
    assert!(has_token("https://github.com/o/r.git"));
    assert!(!has_token("git@github.com:o/r.git"));
    git(&root, &["config", "url.git@github.com:.insteadOf", "https://github.com/"]);
    assert!(!has_token("https://github.com/o/r.git"), "rewritten to ssh");
}

/// A named pipe at a loose object's name in a shared set's `.git` (tar,
/// rsync and network shares carry them) would hang every `git status`:
/// the app won't use that repository, naming it, and reads nothing from
/// it on the way (a regression fails rather than hangs).
#[cfg(unix)]
#[test]
fn a_shared_set_with_a_pipe_among_its_objects_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let root = set(dir.path(), true);
    let head_tree = git(&root, &["rev-parse", "HEAD^{tree}"]);
    let head_tree = head_tree.trim();
    let loose = root.join(".git/objects").join(&head_tree[..2]).join(&head_tree[2..]);
    fs::remove_file(&loose).unwrap();
    crate::app_dir::tests::fifo(&loose);
    let err = check_shared(&root.join(".git")).unwrap_err().to_string();
    let named = format!("the named pipe .git/objects/{}/{}", &head_tree[..2], &head_tree[2..]);
    assert!(err.contains(&named), "{err}");
    fs::remove_file(&loose).unwrap();
    std::os::unix::fs::symlink(dir.path(), root.join(".git/objects/pack/pack-1.pack")).unwrap();
    let err = check_shared(&root.join(".git")).unwrap_err().to_string();
    assert!(err.contains("the link .git/objects/pack/pack-1.pack"), "{err}");
}

/// The settings table's test on another git: Git for Windows lists
/// settings of its own, and a newer git ones of its own (the 39 that Git
/// for Windows' documentation has and git 2.54 doesn't: `GFW_EXTRA`), and
/// an older one may spell a placeholder differently. All reviewed; those
/// that could do harm refused or pinned. A setting nobody reviewed is
/// still named.
#[test]
fn the_settings_table_holds_for_other_gits() {
    const GFW_EXTRA: &str = "\
advice.*
color.branch.<slot>
color.decorate.<slot>
color.diff.<slot>
color.grep.<slot>
color.interactive.<slot>
color.remote.<slot>
color.status.<slot>
core.WSLCompat
core.configLockTimeout
core.fscache
core.longpaths
core.sha1dcBackend
core.useNanosec
credentialStore.lockTimeout
fsck.<msg-id>
hook.<event>.jobs
hook.<friendly-name>.parallel
hook.jobs
http.allowNTLMAuth
http.retryStatusCodes
http.sslAutoClientCert
index.maxPathLen
promisor.acceptFromServerUrl
receive.fsck.<msg-id>
remote.<name>.advertisedAs
remote.<name>.negotiationInclude
remote.<name>.negotiationRestrict
repack.midxNewLayerThreshold
repack.midxSplitFactor
repo.structure.*
rerere.lockTimeout
sendpack.sideband
sideband.<url>.*
sideband.allowControlCharacters
survey.*
transfer.connectivityCheck
uploadpack.lazyFetchTrusted
windows.appendAtomically";
    assert_eq!(unreviewed(GFW_EXTRA), Vec::<String>::new());
    assert_eq!(unreviewed("remote.<remote>.url\nhook.<event>.command\nfilter.<filter>.clean"), Vec::<String>::new());
    assert_eq!(unreviewed("core.newThingCommand\ncolor.ui"), ["core.newThingCommand"]);
    for key in ["http.allowNTLMAuth", "http.sslAutoClientCert", "http.emptyAuth", "http.delegation"] {
        assert!(refused(key), "{key}");
    }
    assert!(refused("promisor.acceptFromServerUrl") && refused("hook.post-commit.jobs"));
    assert!(crate::git::PINS.contains(&"core.unsetenvvars=PERL5LIB"));
}

/// The settings git 2.56.1 listed on GitHub's runners that the table
/// lacked on `bf91c9ac`, as those gits printed them: nine on Linux, and on
/// Windows (Git for Windows 2.56.1) those nine and three of its own. All
/// reviewed, in any placeholder spelling too, so the test can't fail on a
/// setting the table has under another name.
#[test]
fn git_2_56_1s_new_settings_are_reviewed() {
    const LINUX_RUNNER: &str = "fetch.followRemoteHEAD\nhook.<event>.enabled\nhook.<event>.jobs\n\
        hook.<friendly-name>.parallel\nhook.jobs\nindex.maxPathLen\npromisor.acceptFromServerUrl\n\
        remote.<name>.negotiationInclude\nsideband.<url>.*";
    const WINDOWS_RUNNER: &str = "core.longpaths\nhttp.allowNTLMAuth\nhttp.sslAutoClientCert\nfetch.followRemoteHEAD\n\
        hook.<event>.enabled\nhook.<event>.jobs\nhook.<friendly-name>.parallel\nhook.jobs\nindex.maxPathLen\n\
        promisor.acceptFromServerUrl\nremote.<name>.negotiationInclude\nsideband.<url>.*";
    assert_eq!(unreviewed(LINUX_RUNNER), Vec::<String>::new());
    assert_eq!(unreviewed(WINDOWS_RUNNER), Vec::<String>::new());
    let respelled = "hook.<name>.enabled\nhook.<hook-event>.jobs\nhook.<hook>.parallel\nremote.<remote>.negotiationInclude\n\
        sideband.<URL>.*\nFETCH.followremotehead\nHTTP.AllowNtlmAuth";
    assert_eq!(unreviewed(respelled), Vec::<String>::new());
    // A set names its own origin, so a host of its choosing could ask
    // for the person's Windows sign-in or client certificate.
    assert!(refused("http.allowNTLMAuth") && refused("http.sslAutoClientCert") && refused("http.emptyAuth"));
}

/// Git 2.56's new hook settings fall under the refusal of the whole
/// `hook` section, as `git config --list` names them (section and
/// variable in lower case, the subsection as written) and in any case;
/// and a shared set that sets them is refused, naming each (git 2.54
/// stores and lists settings it doesn't know).
#[test]
fn every_hook_setting_is_refused_the_new_ones_too() {
    for key in [
        "hook.pre-commit.enabled",
        "hook.post-receive.jobs",
        "hook.lint.parallel",
        "hook.jobs",
        "hook.Lint.command",
        "Hook.Pre-Commit.Enabled",
        "HOOK.JOBS",
    ] {
        assert!(refused(key), "{key}");
    }
    let dir = tempfile::tempdir().unwrap();
    let root = set(dir.path(), true);
    let config = root.join(".git/config");
    let mut text = fs::read_to_string(&config).unwrap();
    text.push_str(
        "[hook \"pre-commit\"]\n\tenabled = true\n\tjobs = 4\n[hook \"Lint\"]\n\tparallel = true\n[hook]\n\tjobs = 2\n\
         [promisor]\n\tacceptFromServerUrl = https://cdn.example.invalid/*\n",
    );
    fs::write(&config, text).unwrap();
    let err = History::open(&root).err().map(|err| err.to_string()).unwrap_or_default();
    for key in [
        "hook.pre-commit.enabled",
        "hook.pre-commit.jobs",
        "hook.Lint.parallel",
        "hook.jobs",
        "promisor.acceptfromserverurl",
    ] {
        assert!(err.contains(key), "{key}: {err}");
    }
}
