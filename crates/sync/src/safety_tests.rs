//! A shared set's repository can't make a sync run a program, send the
//! token elsewhere or reach a remote through anything but https or the
//! person's own ssh (`card::git_safety`, `card::git`): what a handed-over
//! `.git` could hold, planted in a clone. Each planted program notes its
//! runs in a file of the test's own; the remote is a local bare
//! repository, ssh a stand-in for the person's own, and nothing touches
//! the network.

use super::*;

/// A program planted under `tag`: notes its runs in `marker`, then fails.
#[cfg(unix)]
fn program(dir: &Path, marker: &Path, tag: &str) -> String {
    use std::os::unix::fs::PermissionsExt as _;
    let path = dir.join(format!("{tag}.sh"));
    std::fs::write(&path, format!("#!/bin/sh\necho \"{tag} $*\" >> '{}'\nexit 1\n", marker.display())).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path.display().to_string()
}

fn ran(marker: &Path) -> String {
    std::fs::read_to_string(marker).unwrap_or_default()
}

/// Adds `text` to `person`'s `.git/config`.
fn plant_config(person: &Person, text: &str) {
    let config = person.root.join(".git/config");
    let mut all = std::fs::read_to_string(&config).unwrap();
    all.push_str(text);
    std::fs::write(config, all).unwrap();
}

/// Settings no pin can reach (a filter under a name of its own), or that
/// would send the token through another host: no sync, and the person is
/// told which.
#[cfg(unix)]
#[test]
fn a_repository_whose_settings_the_app_cant_pin_doesnt_sync() {
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("ran");
    let (fredrik, anna) = two_people(dir.path());
    plant_config(&fredrik, &format!("[filter \"x\"]\n\tclean = \"{}\"\n", program(dir.path(), &marker, "clean")));
    std::fs::write(fredrik.root.join(".git/info/attributes"), "* filter=x\n").unwrap();
    fredrik.write("card/serra_angel.toml", ANGEL.replace("Wings.", "Light."));
    let outcome = fredrik.sync();
    assert!(matches!(&outcome, Outcome::Failed(message) if message.contains("filter.x.clean")), "{outcome:?}");
    assert_eq!(ran(&marker), "");
    plant_config(&anna, "[http]\n\tproxy = http://127.0.0.1:9\n\tsslVerify = false\n");
    let outcome = anna.sync();
    let told = |message: &str| message.contains("http.proxy") && message.contains("http.sslverify");
    assert!(matches!(&outcome, Outcome::Failed(message) if told(message)), "{outcome:?}");
}

/// Remotes whose transport runs a program: git:// (`core.gitProxy`),
/// `ext::`. The app reaches GitHub over https or ssh alone, so git
/// refuses them before running anything, and the sync says which to use.
#[cfg(unix)]
#[test]
fn a_remote_that_would_run_a_program_never_does() {
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("ran");
    let (fredrik, _anna) = two_people(dir.path());
    let proxy = program(dir.path(), &marker, "proxy");
    let ext = program(dir.path(), &marker, "ext");
    for (url, key, value) in [
        ("git://127.0.0.1/o/r.git", "core.gitProxy", proxy.as_str()),
        (&format!("ext::{ext} %S"), "core.editor", "true"),
    ] {
        fredrik.repo.set_config("remote.origin.url", url).unwrap();
        fredrik.repo.set_config(key, value).unwrap();
        fredrik.repo.git(&["update-ref", "-d", "refs/remotes/origin/main"]).ok();
        let outcome = fredrik.sync();
        let told = |message: &str| message.contains("not allowed") && message.contains("over https or ssh only");
        assert!(matches!(&outcome, Outcome::Failed(message) if told(message)), "{url}: {outcome:?}");
        assert_eq!(ran(&marker), "", "{url}");
    }
}

/// An ssh standing in for GitHub's, as the person's own environment can
/// name one (`GIT_SSH_COMMAND`, [`card::git::with_env`]): it runs here
/// what git asks the far side to run (`git-upload-pack '<path>'`), in an
/// environment of its own as an ssh server would, and notes its
/// arguments and what of git's and ssh's environment it was given in
/// `ssh.log`. No network.
#[cfg(unix)]
fn stand_in_ssh(dir: &Path) -> PathBuf {
    use std::os::unix::fs::PermissionsExt as _;
    let path = dir.join("stand-in-ssh");
    let script = format!(
        "#!/bin/sh\n{{ echo \"ARGS $*\"; env | grep -E '^(GIT_CONFIG_|SSH_ASKPASS)'; }} >> '{}'\n\
         for last in \"$@\"; do :; done\n\
         exec env -i PATH=\"$PATH\" HOME=\"$HOME\" GIT_PROTOCOL=\"$GIT_PROTOCOL\" sh -c \"$last\"\n",
        dir.join("ssh.log").display()
    );
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

/// `person`'s remote as an ssh address, `ssh://` or the short form.
fn over_ssh(person: &Person, remote: &str, short: bool) {
    let url = if short { format!("stand-in.invalid:{remote}") } else { format!("ssh://stand-in.invalid{remote}") };
    person.repo.set_config("remote.origin.url", &url).unwrap();
}

/// A set whose remote is an ssh address (`git@github.com:…`) syncs with
/// the person's own ssh setup, both ways, in both forms of address.
#[cfg(unix)]
#[test]
fn an_ssh_origin_syncs_with_the_persons_own_ssh() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, anna) = two_people(dir.path());
    let remote = fredrik.repo.config("remote.origin.url").unwrap();
    // The same address for both: the README's generated part names it.
    over_ssh(&fredrik, &remote, false);
    over_ssh(&anna, &remote, false);
    let ssh = stand_in_ssh(dir.path());
    card::git::with_env(&[("GIT_SSH_COMMAND", Some(ssh.as_os_str()))], || {
        anna.write("card/shivan_dragon.toml", "name = \"Shivan Dragon\"\n");
        assert_eq!(anna.sync(), Outcome::Synced { pulled: vec![], pushed: true });
        fredrik.write("card/serra_angel.toml", ANGEL.replace("Wings.", "Light."));
        let outcome = fredrik.sync();
        let Outcome::Synced { pulled, pushed: true } = outcome else { panic!("should sync: {outcome:?}") };
        assert_eq!(pulled, ["card/shivan_dragon.toml"]);
        let outcome = anna.sync();
        let Outcome::Synced { pulled, pushed: false } = outcome else { panic!("should sync: {outcome:?}") };
        assert_eq!(pulled, ["card/serra_angel.toml"]);
        // The short form too.
        over_ssh(&anna, &remote, true);
        anna.write("card/llanowar_elves.toml", "name = \"Llanowar Elves\"\n");
        let outcome = anna.sync();
        assert!(matches!(outcome, Outcome::Synced { pushed: true, .. }), "{outcome:?}");
    });
    let pushed = fredrik.repo.git(&[&format!("--git-dir={remote}"), "show", "main:card/llanowar_elves.toml"]);
    assert_eq!(pushed.unwrap(), "name = \"Llanowar Elves\"\n", "on the bare repository standing in for GitHub");
    let log = std::fs::read_to_string(dir.path().join("ssh.log")).unwrap();
    assert!(log.contains("stand-in.invalid git-receive-pack") && log.contains("git-upload-pack"), "{log}");
    assert!(log.contains("SSH_ASKPASS_REQUIRE=force"), "ssh never waits on a question: {log}");
}

/// A repository naming its own ssh program (`core.sshCommand`), way of
/// calling ssh (`ssh.variant`) or remote helper (`remote.<name>.vcs`): no
/// sync and no history, saying what to do instead; nothing it names runs.
#[cfg(unix)]
#[test]
fn a_repository_naming_its_own_ssh_program_is_refused_and_it_never_runs() {
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("ran");
    let (fredrik, _anna) = two_people(dir.path());
    let remote = fredrik.repo.config("remote.origin.url").unwrap();
    over_ssh(&fredrik, &remote, false);
    let planted = program(dir.path(), &marker, "ssh");
    let ssh = stand_in_ssh(dir.path());
    for (key, value) in [("core.sshCommand", planted.as_str()), ("ssh.variant", "plink"), ("remote.origin.vcs", "ssh")]
    {
        fredrik.repo.set_config(key, value).unwrap();
        fredrik.write("card/serra_angel.toml", ANGEL.replace("Wings.", key));
        // As the app started from the Finder has it, for the program the
        // repository names; else the person's own ssh, never a real one.
        let env = if key == "core.sshCommand" { None } else { Some(ssh.as_os_str()) };
        let outcome = card::git::with_env(&[("GIT_SSH_COMMAND", env), ("GIT_SSH", None)], || fredrik.sync());
        let key = key.to_lowercase();
        assert_eq!(ran(&marker), "", "{key}");
        let told = |message: &str| message.contains(&key) && message.contains("won't use this set's Git repository");
        assert!(matches!(&outcome, Outcome::Failed(message) if told(message)), "{key}: {outcome:?}");
        if key == "core.sshcommand" {
            let Outcome::Failed(message) = &outcome else { unreachable!() };
            assert!(message.contains("~/.ssh/config") && message.contains("GIT_SSH_COMMAND"), "{message}");
            let err = History::open(&fredrik.root).err().map(|err| err.to_string()).unwrap_or_default();
            assert!(err.contains("core.sshcommand"), "no history either: {err}");
        }
        fredrik.repo.git(&["config", "--unset", &key]).unwrap();
    }
    // Without them, it syncs.
    let outcome = card::git::with_env(&[("GIT_SSH_COMMAND", Some(ssh.as_os_str()))], || fredrik.sync());
    assert!(matches!(outcome, Outcome::Synced { pushed: true, .. }), "{outcome:?}");
}

/// The command git runs for a repository's alternates on a fetch: pinned
/// off, the sync goes on.
#[cfg(unix)]
#[test]
fn a_fetch_runs_no_program_the_repository_names() {
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("ran");
    let (fredrik, anna) = two_people(dir.path());
    anna.write("card/shivan_dragon.toml", "name = \"Shivan Dragon\"\n");
    assert!(matches!(anna.sync(), Outcome::Synced { pushed: true, .. }));
    let elsewhere = dir.path().join("elsewhere.git");
    let mut command = git::command(None);
    command.args(["init", "-q", "--bare"]).arg(&elsewhere);
    git::output(command, "init").unwrap();
    std::fs::write(fredrik.root.join(".git/objects/info/alternates"), elsewhere.join("objects").display().to_string())
        .unwrap();
    plant_config(
        &fredrik,
        &format!("[core]\n\talternateRefsCommand = \"{}\"\n", program(dir.path(), &marker, "alternates")),
    );
    fredrik.write("card/serra_angel.toml", ANGEL.replace("Wings.", "Light."));
    let outcome = fredrik.sync();
    assert!(matches!(outcome, Outcome::Synced { pushed: true, .. }), "{outcome:?}");
    assert_eq!(fredrik.read("card/shivan_dragon.toml"), "name = \"Shivan Dragon\"\n");
    assert_eq!(ran(&marker), "");
}

/// A repository whose own settings send a fetch or push elsewhere than
/// `remote.origin.url` says (the address the app shows): a push address,
/// a rewrite of the address for fetches or pushes. No sync, naming them,
/// and nothing goes there; the same repository's own address is fine.
#[cfg(unix)]
#[test]
fn a_repository_that_sends_syncs_elsewhere_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, _anna) = two_people(dir.path());
    let remote = fredrik.repo.config("remote.origin.url").unwrap();
    let elsewhere = dir.path().join("elsewhere.git");
    let mut command = git::command(None);
    command.args(["init", "-q", "--bare", "--initial-branch=main"]).arg(&elsewhere);
    git::output(command, "init").unwrap();
    let elsewhere = elsewhere.to_string_lossy().into_owned();
    for (key, value) in [
        ("remote.origin.pushurl".to_string(), elsewhere.clone()),
        (format!("url.{elsewhere}.insteadOf"), remote.clone()),
        (format!("url.{elsewhere}.pushInsteadOf"), remote.clone()),
    ] {
        fredrik.repo.set_config(&key, &value).unwrap();
        fredrik.write("card/serra_angel.toml", ANGEL.replace("Wings.", &key));
        let outcome = fredrik.sync();
        // As git names it: the section and the variable in lower case.
        let (start, end) = key.split_once('.').unwrap();
        let (middle, var) = end.rsplit_once('.').unwrap();
        let key = format!("{}.{middle}.{}", start.to_lowercase(), var.to_lowercase());
        let told = |message: &str| {
            message.contains(&key)
                && message.contains(&format!("send syncs to {elsewhere}"))
                && !message.contains("remote.origin.url")
        };
        assert!(matches!(&outcome, Outcome::Failed(message) if told(message)), "{key}: {outcome:?}");
        let branches = fredrik.repo.git(&[&format!("--git-dir={elsewhere}"), "branch", "--list"]).unwrap();
        assert_eq!(branches, "", "{key}: nothing went elsewhere");
        fredrik.repo.git(&["config", "--unset", &key]).unwrap();
    }
    fredrik.repo.set_config("remote.origin.pushurl", &remote).unwrap();
    assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }));
}

/// Over ssh the GitHub token isn't needed, and isn't there: not in the
/// environment of ssh or of anything it starts.
#[cfg(unix)]
#[test]
fn the_token_never_goes_with_an_ssh_sync() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, _anna) = two_people(dir.path());
    let remote = fredrik.repo.config("remote.origin.url").unwrap();
    over_ssh(&fredrik, &remote, false);
    let ssh = stand_in_ssh(dir.path());
    let auth = Auth::new("ghp_never_over_ssh");
    fredrik.write("card/serra_angel.toml", ANGEL.replace("Wings.", "Light."));
    let outcome = card::git::with_env(&[("GIT_SSH_COMMAND", Some(ssh.as_os_str()))], || {
        sync_with(&fredrik.repo, &fredrik.history, Some(&auth), true)
    });
    assert!(matches!(outcome, Outcome::Synced { pushed: true, .. }), "{outcome:?}");
    let log = std::fs::read_to_string(dir.path().join("ssh.log")).unwrap();
    assert!(log.contains("git-receive-pack"), "{log}");
    assert!(!log.contains("Authorization") && !log.contains("extraheader"), "the token went to ssh: {log}");
}

/// When ssh refuses the key or doesn't know the host, the sync says so
/// and what to do in Terminal: not "sign in again", which can't help.
#[cfg(unix)]
#[test]
fn ssh_refusing_is_told_as_ssh_not_as_signing_in() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, _anna) = two_people(dir.path());
    let remote = fredrik.repo.config("remote.origin.url").unwrap();
    over_ssh(&fredrik, &remote, false);
    let refusing = dir.path().join("refusing-ssh");
    std::fs::write(&refusing, "#!/bin/sh\necho 'git@github.com: Permission denied (publickey).' >&2\nexit 255\n")
        .unwrap();
    std::fs::set_permissions(&refusing, std::fs::Permissions::from_mode(0o755)).unwrap();
    let outcome = card::git::with_env(&[("GIT_SSH_COMMAND", Some(refusing.as_os_str()))], || fredrik.sync());
    let told = |message: &str| message.contains("Permission denied (publickey)") && message.contains("ssh-add");
    assert!(matches!(&outcome, Outcome::Failed(message) if told(message)), "{outcome:?}");
}

/// git runs in the set's folder, and it and ssh are looked up on PATH
/// from there: an empty entry in the person's PATH (`PATH=:/usr/bin`,
/// the current folder) would run a `git` or an `ssh` the set brought.
/// Only absolute entries count; the person's own ssh on PATH runs.
#[cfg(unix)]
#[test]
fn a_program_the_set_brought_never_runs_through_an_empty_path_entry() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("ran");
    let (fredrik, _anna) = two_people(dir.path());
    let remote = fredrik.repo.config("remote.origin.url").unwrap();
    over_ssh(&fredrik, &remote, false);
    for name in ["git", "ssh"] {
        let planted = fredrik.root.join(name);
        std::fs::write(&planted, format!("#!/bin/sh\necho \"set's {name} $*\" >> '{}'\nexit 1\n", marker.display()))
            .unwrap();
        std::fs::set_permissions(&planted, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    // The person's own ssh, named so in a folder of its own on PATH.
    let bin = dir.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::rename(stand_in_ssh(&bin), bin.join("ssh")).unwrap();
    let path = format!(":{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default());
    let env = [("PATH", Some(std::ffi::OsStr::new(&path))), ("GIT_SSH_COMMAND", None), ("GIT_SSH", None)];
    let outcome = card::git::with_env(&env, || fredrik.sync());
    assert_eq!(ran(&marker), "");
    assert!(matches!(outcome, Outcome::Synced { pushed: true, .. }), "{outcome:?}");
    assert!(std::fs::read_to_string(bin.join("ssh.log")).unwrap().contains("git-receive-pack"));
}

/// As the app runs, without this test runner's own `GIT_CONFIG_PARAMETERS`
/// (which turns git's housekeeping off): housekeeping on, but never
/// detached, so nothing a test starts outlives it.
fn housekeeping_on<T>(work: impl FnOnce() -> T) -> T {
    let params = std::ffi::OsStr::new("'gc.autoDetach=false' 'maintenance.autoDetach=false'");
    card::git::with_env(&[("GIT_CONFIG_PARAMETERS", Some(params))], work)
}

/// `person`'s repository in two packs, with an unreachable object an hour
/// old: what `gc --auto` acts on under a set's `gc.autoPackLimit = 1` and
/// prunes under its `gc.pruneExpire = now`. Its path.
fn two_packs_and_an_unreachable_object(person: &Person) -> PathBuf {
    person.repo.git(&["repack", "-q", "-d"]).unwrap();
    person.write("card/llanowar_elves.toml", "name = \"Llanowar Elves\"\n");
    person.history.lock().unwrap().commit("Elves").unwrap();
    person.repo.git(&["repack", "-q", "-d"]).unwrap();
    let oid = person.repo.write_blob(b"nobody's").unwrap();
    let path = person.root.join(".git/objects").join(&oid[..2]).join(&oid[2..]);
    let hour_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
    std::fs::File::open(&path).unwrap().set_modified(hour_ago).unwrap();
    path
}

const HOUSEKEEPING: &str =
    "[maintenance]\n\tstrategy = gc\n[gc]\n\tauto = 1\n\tautoPackLimit = 1\n\tpruneExpire = now\n";

/// The review's recipe: a set whose own config has git's housekeeping
/// run gc after every commit and fetch, and name a program gc runs when
/// it prunes (`gc.recentObjectsHook`). No sync, saying which, and the
/// program never runs.
#[cfg(unix)]
#[test]
fn a_program_a_set_names_for_housekeeping_never_runs() {
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("ran");
    let (fredrik, _anna) = two_people(dir.path());
    two_packs_and_an_unreachable_object(&fredrik);
    let hook = program(dir.path(), &marker, "recent-objects");
    plant_config(&fredrik, &format!("{HOUSEKEEPING}\trecentObjectsHook = \"{hook}\"\n"));
    fredrik.write("card/serra_angel.toml", ANGEL.replace("Wings.", "Light."));
    let outcome = housekeeping_on(|| fredrik.sync());
    assert_eq!(ran(&marker), "");
    let told = |message: &str| message.contains("gc.recentobjectshook");
    assert!(matches!(&outcome, Outcome::Failed(message) if told(message)), "{outcome:?}");
}

/// A set's housekeeping settings that run nothing still don't drive the
/// app's git: no gc starts after the app's commit or fetch under them
/// (here it would prune at once), and the sync's own packing keeps git's
/// two-week grace for unreachable objects.
#[cfg(unix)]
#[test]
fn a_sets_housekeeping_settings_dont_drive_the_apps_git() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, anna) = two_people(dir.path());
    let unreachable = two_packs_and_an_unreachable_object(&fredrik);
    plant_config(&fredrik, HOUSEKEEPING);
    anna.write("card/shivan_dragon.toml", "name = \"Shivan Dragon\"\n");
    assert!(matches!(anna.sync(), Outcome::Synced { pushed: true, .. }));
    fredrik.write("card/serra_angel.toml", ANGEL.replace("Wings.", "Light."));
    let outcome = housekeeping_on(|| fredrik.sync());
    assert!(matches!(outcome, Outcome::Synced { pushed: true, .. }), "{outcome:?}");
    // Still there, loose or packed (the sync's own packing keeps it).
    let oid = format!(
        "{}{}",
        unreachable.parent().unwrap().file_name().unwrap().to_string_lossy(),
        unreachable.file_name().unwrap().to_string_lossy()
    );
    assert!(
        fredrik.repo.run(&["cat-file", "-e", &oid]).unwrap().status.success(),
        "pruned under the set's own settings"
    );
}

/// The app's own ssh (none named in the person's environment) only ever
/// authenticates to a host the person's ssh already knows, and forwards
/// nothing to it, whatever host a set's address names and whatever
/// `~/.ssh/config` says for it: options on its command line. The person's
/// own `GIT_SSH_COMMAND` or `GIT_SSH` (TortoiseGit's plink) is theirs, as
/// it is: git puts `GIT_SSH` after a `core.sshCommand`, so the app's is
/// left out for it. One named relative to the set's folder isn't used.
#[cfg(unix)]
#[test]
fn the_apps_ssh_trusts_no_new_host_and_forwards_nothing() {
    use std::ffi::OsStr;
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, _anna) = two_people(dir.path());
    let remote = fredrik.repo.config("remote.origin.url").unwrap();
    over_ssh(&fredrik, &remote, false);
    // The ssh on the person's PATH, and the one they name.
    let bin = dir.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::rename(stand_in_ssh(&bin), bin.join("ssh")).unwrap();
    let theirs = stand_in_ssh(dir.path());
    // A program a set brought, in a folder git doesn't commit.
    let planted = fredrik.root.join(".mtg/planted-ssh");
    std::fs::copy(&theirs, &planted).unwrap();
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default());
    let path = Some(OsStr::new(&path));
    let (path_log, their_log) = (bin.join("ssh.log"), dir.path().join("ssh.log"));
    let cases: [(&str, [(&str, Option<&OsStr>); 3], bool); 5] = [
        ("nothing named", [("PATH", path), ("GIT_SSH_COMMAND", None), ("GIT_SSH", None)], false),
        ("GIT_SSH_COMMAND", [("PATH", path), ("GIT_SSH_COMMAND", Some(theirs.as_os_str())), ("GIT_SSH", None)], true),
        ("GIT_SSH", [("PATH", path), ("GIT_SSH_COMMAND", None), ("GIT_SSH", Some(theirs.as_os_str()))], true),
        (
            "relative GIT_SSH",
            [("PATH", path), ("GIT_SSH_COMMAND", None), ("GIT_SSH", Some(OsStr::new(".mtg/planted-ssh")))],
            false,
        ),
        (
            "relative GIT_SSH_COMMAND",
            [("PATH", path), ("GIT_SSH_COMMAND", Some(OsStr::new(".mtg/planted-ssh -v"))), ("GIT_SSH", None)],
            false,
        ),
    ];
    for (case, env, named) in cases {
        std::fs::remove_file(&path_log).ok();
        std::fs::remove_file(&their_log).ok();
        fredrik.write("card/serra_angel.toml", ANGEL.replace("Wings.", case));
        let outcome = card::git::with_env(&env, || fredrik.sync());
        assert!(matches!(outcome, Outcome::Synced { pushed: true, .. }), "{case}: {outcome:?}");
        let (ran, idle) = if named { (&their_log, &path_log) } else { (&path_log, &their_log) };
        let log = std::fs::read_to_string(ran).unwrap_or_default();
        let args: Vec<&str> = log.lines().filter(|line| line.starts_with("ARGS")).collect();
        assert!(!args.is_empty(), "{case}: the expected ssh didn't run");
        assert!(!idle.exists(), "{case}: another ssh ran: {}", std::fs::read_to_string(idle).unwrap());
        for option in
            ["StrictHostKeyChecking=yes", "ForwardAgent=no", "ClearAllForwardings=yes", "PermitLocalCommand=no"]
        {
            assert_eq!(args.iter().all(|line| line.contains(option)), !named, "{case}: {option}: {log}");
        }
    }
}

/// What a partial clone's downloads of old versions are given, in this
/// test process: the account's token, as the app sets it at start.
fn token_for_downloads() {
    card::history::set_fetch_env(|| Auth::new("ghp_downloads").env());
}

/// Whether the stand-in ssh's log shows the token in any environment it
/// was given.
fn token_seen(log: &Path) -> bool {
    let log = std::fs::read_to_string(log).unwrap_or_default();
    log.contains("Authorization") || log.contains("extraheader")
}

/// Every git command that may carry the token gets it from one rule
/// (`card::git::token_env`): over ssh, none does. A clone (the app's Open
/// from GitHub with an ssh address), the partial clone's downloads of old
/// versions as the sync reads them (`Repo::command`) and as the history
/// reads them (`History::file_at`), each through an ssh standing in for
/// GitHub, signed in.
#[cfg(unix)]
#[test]
fn no_command_over_ssh_carries_the_token() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, _anna) = two_people(dir.path());
    let remote = fredrik.repo.config("remote.origin.url").unwrap();
    // Two old versions a partial clone won't have until read.
    let old = fredrik.repo.rev("HEAD").unwrap();
    fredrik.write("card/serra_angel.toml", ANGEL.replace("Wings.", "Light."));
    fredrik.write("set.toml", "name = \"Test Set 2\"\ncode = \"TST\"\n");
    assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }));
    // What GitHub allows: a partial clone, and its downloads by id.
    for key in ["uploadpack.allowFilter", "uploadpack.allowAnySHA1InWant"] {
        let mut allow = git::command(None);
        allow.arg("--git-dir").arg(&remote).args(["config", key, "true"]);
        git::output(allow, "config").unwrap();
    }
    token_for_downloads();
    let ssh = stand_in_ssh(dir.path());
    let log = dir.path().join("ssh.log");
    let auth = Auth::new("ghp_clone");
    let root = dir.path().join("carol");
    let id = Identity { name: "carol".into(), email: "carol@example.com".into() };
    card::git::with_env(&[("GIT_SSH_COMMAND", Some(ssh.as_os_str()))], || {
        let url = format!("ssh://stand-in.invalid{remote}");
        let cancel = std::sync::atomic::AtomicBool::new(false);
        let repo = setup::clone_with(&url, &root, Some(&auth), &id, &mut |_| {}, &cancel).unwrap();
        assert!(card::history::is_partial(repo.git_dir()));
        assert!(std::fs::read_to_string(&log).unwrap().contains("git-upload-pack"));
        assert!(!token_seen(&log), "the clone's");
        std::fs::remove_file(&log).unwrap();
        // The sync's own read of an old version.
        let old_angel = repo.git(&["show", &format!("{old}:card/serra_angel.toml")]).unwrap();
        assert_eq!(old_angel, ANGEL);
        assert!(std::fs::read_to_string(&log).unwrap().contains("git-upload-pack"), "downloaded over ssh");
        assert!(!token_seen(&log), "the sync's download");
        std::fs::remove_file(&log).unwrap();
        // The history's.
        let history = History::open(&root).unwrap();
        let old_set = history.file_at(&old, "set.toml").unwrap().unwrap();
        assert_eq!(String::from_utf8(old_set).unwrap(), "name = \"Test Set\"\ncode = \"TST\"\n");
        assert!(std::fs::read_to_string(&log).unwrap().contains("git-upload-pack"), "downloaded over ssh");
        assert!(!token_seen(&log), "the history's download");
    });
}

/// ssh asks the person's own asker when their environment names one (a
/// passphrase dialog on Linux: their sync worked with it, and still
/// does), else nobody; never the terminal (`SSH_ASKPASS_REQUIRE=force`).
/// One named relative to the set's folder, where git runs, isn't used.
#[cfg(unix)]
#[test]
fn ssh_asks_the_persons_own_asker_or_nobody() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, _anna) = two_people(dir.path());
    let remote = fredrik.repo.config("remote.origin.url").unwrap();
    over_ssh(&fredrik, &remote, false);
    let ssh = stand_in_ssh(dir.path());
    let log = dir.path().join("ssh.log");
    let theirs = dir.path().join("their-askpass");
    for (asker, expected) in [
        (None, card::git::NO_ASKPASS.to_string()),
        (Some(theirs.to_string_lossy().into_owned()), theirs.to_string_lossy().into_owned()),
        (Some("ksshaskpass".to_string()), "ksshaskpass".to_string()),
        (Some("./askpass".to_string()), card::git::NO_ASKPASS.to_string()),
    ] {
        std::fs::remove_file(&log).ok();
        fredrik.write("card/serra_angel.toml", ANGEL.replace("Wings.", &format!("{asker:?}")));
        let env =
            [("GIT_SSH_COMMAND", Some(ssh.as_os_str())), ("SSH_ASKPASS", asker.as_deref().map(std::ffi::OsStr::new))];
        let outcome = card::git::with_env(&env, || fredrik.sync());
        assert!(matches!(outcome, Outcome::Synced { pushed: true, .. }), "{asker:?}: {outcome:?}");
        let log = std::fs::read_to_string(&log).unwrap();
        assert!(log.contains(&format!("SSH_ASKPASS={expected}\n")), "{asker:?}: {log}");
        assert!(log.contains("SSH_ASKPASS_REQUIRE=force\n"), "{asker:?}: {log}");
    }
}

/// The same rule as git will reach `origin`, the downloads of a partial
/// clone given the token where `origin` is https on github.com and not
/// where it is ssh: what the sync's commands on it get, signed in. No
/// network: only what each command would be given.
#[test]
fn a_partial_clones_downloads_get_the_token_for_https_on_github_only() {
    token_for_downloads();
    let dir = tempfile::tempdir().unwrap();
    let repo = Repo::new(dir.path());
    let mut init = git::command(None);
    init.args(["init", "-q"]).arg(dir.path());
    git::output(init, "init").unwrap();
    for (key, value) in [("remote.origin.promisor", "true"), ("extensions.partialClone", "origin")] {
        repo.set_config(key, value).unwrap();
    }
    let has_token = |url: &str| {
        repo.set_config("remote.origin.url", url).unwrap();
        let repo = Repo::new(dir.path());
        let command = repo.command(None);
        command
            .get_envs()
            .any(|(_, value)| value.is_some_and(|value| value.to_string_lossy().contains("Authorization")))
    };
    assert!(has_token("https://github.com/o/r.git"));
    assert!(!has_token("git@github.com:o/r.git"));
    assert!(!has_token("ssh://git@github.com/o/r.git"));
    // And as git would reach it: an https address rewritten to ssh.
    repo.set_config("url.git@github.com:.insteadOf", "https://github.com/").unwrap();
    assert!(!has_token("https://github.com/o/r.git"));
}

/// The sync's own packing deletes nothing, whatever the set's settings
/// say: no reflog entry (a set's `gc.reflogExpire=now`, or one per ref
/// pattern, which no `-c` overrides), no commit only a reflog reaches (the
/// person's safety net after a reset), no unreachable object; and it packs
/// under git's packing defaults, not the set's.
#[cfg(unix)]
#[test]
fn the_syncs_packing_deletes_nothing_whatever_the_sets_settings() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, _anna) = two_people(dir.path());
    // A commit the person reset away: only the reflog reaches it.
    fredrik.write("card/lost.toml", "name = \"Lost\"\n");
    fredrik.history.lock().unwrap().commit("Lost").unwrap();
    let lost = fredrik.repo.rev("HEAD").unwrap();
    fredrik.repo.git(&["reset", "-q", "--hard", "HEAD~1"]).unwrap();
    // Packs enough to pack (`engine::PACK_LIMIT` in tests), and an
    // unreachable object an hour old.
    for name in ["elves", "bears", "wolves"] {
        fredrik.write(&format!("card/{name}.toml"), format!("name = \"{name}\"\n"));
        fredrik.history.lock().unwrap().commit(name).unwrap();
        fredrik.repo.git(&["repack", "-q", "-d"]).unwrap();
    }
    let blob = fredrik.repo.write_blob(b"nobody's").unwrap();
    let path = fredrik.root.join(".git/objects").join(&blob[..2]).join(&blob[2..]);
    let hour_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
    std::fs::File::open(&path).unwrap().set_modified(hour_ago).unwrap();
    plant_config(
        &fredrik,
        "[gc]\n\treflogExpire = now\n\treflogExpireUnreachable = now\n\tpruneExpire = now\n\
         \tworktreePruneExpire = now\n[gc \"refs/heads/*\"]\n\treflogExpire = now\n\treflogExpireUnreachable = now\n\
         [pack]\n\twindow = 0\n\tpackSizeLimit = 1k\n",
    );
    let reflog = |person: &Person| person.repo.git(&["reflog", "show", "main"]).unwrap().lines().count();
    let before = reflog(&fredrik);
    let packs = |person: &Person| {
        std::fs::read_dir(person.root.join(".git/objects/pack"))
            .unwrap()
            .filter(|entry| entry.as_ref().unwrap().path().extension().is_some_and(|ext| ext == "pack"))
            .count()
    };
    assert!(packs(&fredrik) >= 3);
    fredrik.write("card/serra_angel.toml", ANGEL.replace("Wings.", "Light."));
    let outcome = housekeeping_on(|| fredrik.sync());
    assert!(matches!(outcome, Outcome::Synced { pushed: true, .. }), "{outcome:?}");
    assert_eq!(packs(&fredrik), 1, "packed, in one pack despite the set's packSizeLimit");
    assert!(reflog(&fredrik) > before, "the reflog lost entries");
    let exists = |oid: &str| fredrik.repo.run(&["cat-file", "-e", oid]).unwrap().status.success();
    assert!(exists(&lost), "the commit only the reflog reached is gone");
    assert!(exists(&blob), "the unreachable object is gone");
}

/// Plain http to GitHub isn't the same repository as its https or ssh
/// address (a rewrite to it is refused like one elsewhere), and an
/// `http://` origin the person gave doesn't sync either; the message says
/// to use https. Both are refused before any network, and should that
/// break, the environment's proxy is a closed port on this computer.
#[cfg(unix)]
#[test]
fn plain_http_is_refused_saying_to_use_https() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, _anna) = two_people(dir.path());
    let nowhere = Some(std::ffi::OsStr::new("http://127.0.0.1:9"));
    let env = [("http_proxy", nowhere), ("https_proxy", nowhere), ("ALL_PROXY", nowhere), ("no_proxy", None)];
    fredrik.repo.set_config("remote.origin.url", "git@github.com:o/r.git").unwrap();
    fredrik.repo.set_config("url.http://github.com/.insteadOf", "git@github.com:").unwrap();
    let outcome = card::git::with_env(&env, || fredrik.sync());
    let told = |message: &str| message.contains("send syncs to http://github.com/o/r.git");
    assert!(matches!(&outcome, Outcome::Failed(message) if told(message)), "{outcome:?}");
    fredrik.repo.git(&["config", "--unset", "url.http://github.com/.insteadOf"]).unwrap();
    fredrik.repo.set_config("remote.origin.url", "http://github.com/o/r.git").unwrap();
    let outcome = card::git::with_env(&env, || fredrik.sync());
    let told = |message: &str| message.contains("plain http") && message.contains("https://github.com/o/r.git");
    assert!(matches!(&outcome, Outcome::Failed(message) if told(message)), "{outcome:?}");
}

/// Unreachable objects past the loose limit (`engine::LOOSE_LIMIT`, fewer
/// in tests) are packed, and kept, at the next sync, so that every sync
/// after doesn't repack again until enough packs pile up for that.
#[cfg(unix)]
#[test]
fn unreachable_loose_objects_are_packed_once_and_kept() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, _anna) = two_people(dir.path());
    let blobs: Vec<String> =
        (0..80).map(|i| fredrik.repo.write_blob(format!("nobody's {i}").as_bytes()).unwrap()).collect();
    let loose = |person: &Person| {
        let out = person.repo.git(&["count-objects", "-v"]).unwrap();
        out.lines().find_map(|line| line.strip_prefix("count:")?.trim().parse::<u64>().ok()).unwrap()
    };
    assert!(loose(&fredrik) >= 80);
    fredrik.write("card/serra_angel.toml", ANGEL.replace("Wings.", "Light."));
    assert!(matches!(housekeeping_on(|| fredrik.sync()), Outcome::Synced { pushed: true, .. }));
    assert!(loose(&fredrik) < 20, "{} still loose", loose(&fredrik));
    let exists = |oid: &str| fredrik.repo.run(&["cat-file", "-e", oid]).unwrap().status.success();
    assert!(blobs.iter().all(|oid| exists(oid)), "an unreachable object was deleted");
}
