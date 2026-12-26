//! A real folder a person put where the set's repository has a link
//! (`crate::link_folders`): held back, the link kept on GitHub, through
//! the app's commits and syncs against a local bare repository.

use super::*;

/// Carol's placeholder `card art` replaced with a folder of her own
/// holding `files` (path in it, bytes).
fn a_folder_in_place(carol: &Person, files: &[(&str, &str)]) {
    std::fs::remove_file(carol.root.join("card art")).unwrap();
    std::fs::create_dir(carol.root.join("card art")).unwrap();
    for (path, bytes) in files {
        carol.write(&format!("card art/{path}"), bytes);
    }
}

/// What GitHub's `main` has under `folder/`.
fn under_on_github(remote: &str, folder: &str) -> Vec<String> {
    let mut command = git::command(None);
    command.arg("--git-dir").arg(remote).args(["ls-tree", "-r", "-z", "--name-only", "main"]);
    let out = git::output(command, "ls-tree").unwrap();
    out.split('\0').filter(|path| path.starts_with(&format!("{folder}/"))).map(String::from).collect()
}

/// Dave, with his own Git (links made as links), replaces the link
/// `card art` with what `with` makes of it, and pushes.
fn dave_replaces_the_link(dir: &Path, remote: &str, with: impl FnOnce(&Path)) {
    let dave = dir.join("dave");
    let mut command = git::command(None);
    command.args(["-c", "core.symlinks=true", "clone", "-q", remote]).arg(&dave);
    git::output(command, "clone").unwrap();
    let dave = Repo::new(&dave);
    std::fs::remove_file(dave.root.join("card art")).unwrap();
    with(&dave.root.join("card art"));
    let who = ["-c", "user.name=Dave", "-c", "user.email=dave@example.com", "-c", "core.symlinks=true"];
    dave.git(&[&who[..], &["add", "-A"][..]].concat()).unwrap();
    dave.git(&[&who[..], &["commit", "-q", "-m", "No more link"][..]].concat()).unwrap();
    dave.git(&["push", "-q", "origin", "HEAD:refs/heads/main"]).unwrap();
}

/// A folder `at` holding `files` (path in it, bytes).
fn folder_of(at: &Path, files: &[(&str, &str)]) {
    for (path, bytes) in files {
        let file = at.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, bytes).unwrap();
    }
}

/// What the sync told Carol, taken.
fn told(person: &Person) -> Option<String> {
    crate::app_dir::describe(&crate::app_dir::take_left_out(&person.root))
}

/// A folder put in a placeholder's place stays on this computer: nothing
/// is committed, the "↑" count is zero, the link stays on GitHub as it
/// was (mode and target), and none of the folder's files go there. The
/// sync says why once, then is quiet, and says so again only when the
/// folder holds something new; the status says it all along.
#[test]
fn a_folder_in_a_links_place_stays_here_and_the_link_on_github() {
    let dir = tempfile::tempdir().unwrap();
    let (_fredrik, carol, remote, _library) = a_set_with_links(dir.path());
    told(&carol);
    let link = on_github(&remote, "card art");
    a_folder_in_place(&carol, &[("Wolf.png", "wolf"), ("old/Bear.png", "bear")]);
    assert_eq!(carol.history.lock().unwrap().changed_files().unwrap(), Vec::<String>::new());
    assert_eq!(status(&carol.repo).outgoing, 0);
    assert_eq!(carol.history.lock().unwrap().commit("Edit").unwrap(), None, "nothing to commit");
    assert_eq!(carol.sync(), Outcome::Synced { pulled: vec![], pushed: false });
    assert_eq!(on_github(&remote, "card art"), link, "the same link, mode and target");
    assert_eq!(under_on_github(&remote, "card art"), Vec::<String>::new());
    assert_eq!(status(&carol.repo).outgoing, 0);
    assert_eq!(status(&carol.repo).kept_folders, ["card art"]); // new API
    let tip = crate::link_folders::kept_tip(&status(&carol.repo).kept_folders).unwrap(); // new API
    assert!(tip.starts_with("“card art” is a folder here") && tip.contains("isn't uploaded"), "{tip}"); // new API
    let said = told(&carol).unwrap();
    assert!(said.starts_with("“card art” is a link in this set's repository"), "{said}");
    assert!(said.contains("stays on this computer") && said.contains("link of your own"), "{said}");
    assert!(!said.contains("was not created"), "no text file was written there: {said}");
    // Quiet the next time.
    assert_eq!(carol.sync(), Outcome::Synced { pulled: vec![], pushed: false });
    assert_eq!(told(&carol), None);
    // Something new in it: said again, and still not uploaded.
    carol.write("card art/Fox.png", "fox");
    assert_eq!(status(&carol.repo).outgoing, 0);
    assert_eq!(carol.sync(), Outcome::Synced { pulled: vec![], pushed: false });
    assert!(told(&carol).is_some_and(|said| said.contains("“card art”")));
    // A file gone from it: nothing a sync would have uploaded.
    std::fs::remove_file(carol.root.join("card art/Fox.png")).unwrap();
    assert_eq!(carol.sync(), Outcome::Synced { pulled: vec![], pushed: false });
    assert_eq!(told(&carol), None);
    assert_eq!(under_on_github(&remote, "card art"), Vec::<String>::new());
    assert_eq!(carol.read("card art/Wolf.png"), "wolf");
    plain_clone_checks_out(dir.path(), &remote).unwrap();
}

/// A card edited beside the folder is committed (every edit's commit,
/// and one of chosen files naming the folder too) and pushed; the folder
/// isn't.
#[test]
fn a_card_edit_beside_the_folder_goes_up_and_the_folder_doesnt() {
    let dir = tempfile::tempdir().unwrap();
    let (_fredrik, carol, remote, _library) = a_set_with_links(dir.path());
    let link = on_github(&remote, "card art");
    a_folder_in_place(&carol, &[("Wolf.png", "wolf")]);
    carol.write("card/serra_angel.toml", ANGEL.replace("Wings.", "Carol's."));
    let chosen = ["card art".to_string(), "card art/Wolf.png".into(), "card/serra_angel.toml".into()];
    carol.history.lock().unwrap().commit_files("Edit", &chosen).unwrap().unwrap();
    let committed = carol.repo.git(&["show", "--name-only", "--format=", "HEAD"]).unwrap();
    assert_eq!(committed.trim(), "card/serra_angel.toml");
    carol.write("card/serra_angel.toml", ANGEL.replace("Wings.", "Carol's, again."));
    assert_eq!(status(&carol.repo).outgoing, 1, "the card only");
    assert!(matches!(carol.sync(), Outcome::Synced { pushed: true, .. }));
    let mut command = git::command(None);
    command.arg("--git-dir").arg(&remote).args(["show", "main:card/serra_angel.toml"]);
    assert!(git::output(command, "show").unwrap().contains("Carol's, again."));
    assert_eq!(on_github(&remote, "card art"), link);
    assert_eq!(under_on_github(&remote, "card art"), Vec::<String>::new());
    assert_eq!(status(&carol.repo).outgoing, 0);
    plain_clone_checks_out(dir.path(), &remote).unwrap();
}

/// The folder replaced by a link of the person's own: recorded and pushed
/// as their link, and nothing is said of a folder any more.
#[test]
fn the_folder_replaced_by_a_link_is_pushed_as_that_link() {
    let dir = tempfile::tempdir().unwrap();
    let (_fredrik, carol, remote, _library) = a_set_with_links(dir.path());
    let link = on_github(&remote, "card art");
    a_folder_in_place(&carol, &[("Wolf.png", "wolf")]);
    assert_eq!(carol.sync(), Outcome::Synced { pulled: vec![], pushed: false });
    told(&carol);
    let hers = dir.path().join("her library");
    std::fs::create_dir_all(&hers).unwrap();
    std::fs::remove_dir_all(carol.root.join("card art")).unwrap();
    symlink(&hers, carol.root.join("card art")).unwrap();
    assert_eq!(status(&carol.repo).outgoing, 1, "her link");
    assert!(matches!(carol.sync(), Outcome::Synced { pushed: true, .. }));
    let entry = on_github(&remote, "card art");
    assert!(entry.starts_with("120000 ") && entry != link, "{entry}");
    let mut command = git::command(None);
    command.arg("--git-dir").arg(&remote).args(["show", "main:card art"]);
    assert_eq!(git::output(command, "show").unwrap(), hers.to_string_lossy());
    assert_eq!(told(&carol), None);
    assert_eq!(carol.sync(), Outcome::Synced { pulled: vec![], pushed: false });
    assert_eq!(told(&carol), None);
    assert!(status(&carol.repo).kept_folders.is_empty()); // new API
    assert!(!carol.root.join(".mtg/sync/kept-folders").exists(), "nothing left behind");
}

/// Dave, with his own Git, replaces the link with a folder for everyone,
/// its files on GitHub. Carol's sync takes theirs past her own folder
/// there: their files are written into it (one of hers with the same name
/// but other bytes moved aside, one the same left as it is), and her own
/// files in it stay held back: no commit takes them, the app's at an edit
/// or at opening the set included, until she moves them out, syncs and
/// puts them back.
#[test]
fn the_link_removed_on_github_with_files_under_it_comes_in_and_hers_stay_held() {
    let dir = tempfile::tempdir().unwrap();
    let (_fredrik, carol, remote, _library) = a_set_with_links(dir.path());
    a_folder_in_place(&carol, &[("Wolf.png", "wolf"), ("Bear.png", "carol's bear"), ("Mine.png", "mine")]);
    assert_eq!(carol.sync(), Outcome::Synced { pulled: vec![], pushed: false });
    told(&carol);
    // Dave's own clone and commit, links made as links.
    let dave = dir.path().join("dave");
    let mut command = git::command(None);
    command.args(["-c", "core.symlinks=true", "clone", "-q", &remote]).arg(&dave);
    git::output(command, "clone").unwrap();
    let dave = Repo::new(&dave);
    std::fs::remove_file(dave.root.join("card art")).unwrap();
    std::fs::create_dir(dave.root.join("card art")).unwrap();
    for (name, bytes) in [("Wolf.png", "wolf"), ("Bear.png", "dave's bear"), ("Up.png", "up")] {
        std::fs::write(dave.root.join("card art").join(name), bytes).unwrap();
    }
    let who = ["-c", "user.name=Dave", "-c", "user.email=dave@example.com", "-c", "core.symlinks=true"];
    dave.git(&[&who[..], &["add", "-A"][..]].concat()).unwrap();
    dave.git(&[&who[..], &["commit", "-q", "-m", "Art in the repository"][..]].concat()).unwrap();
    dave.git(&["push", "-q", "origin", "HEAD:refs/heads/main"]).unwrap();
    // Carol edits a card meanwhile: a merge, not a fast-forward.
    carol.write("card/serra_angel.toml", ANGEL.replace("Wings.", "Carol's."));
    let outcome = carol.sync();
    let Outcome::Synced { pulled, pushed: true } = &outcome else { panic!("{outcome:?}") };
    assert!(pulled.contains(&"card art/Up.png".to_string()), "{pulled:?}");
    let ours = |path: &str| std::fs::read_to_string(carol.root.join("card art").join(path)).ok();
    assert_eq!(ours("Up.png").as_deref(), Some("up"));
    assert_eq!(ours("Wolf.png").as_deref(), Some("wolf"));
    assert_eq!(ours("Bear.png").as_deref(), Some("dave's bear"));
    assert_eq!(ours("Bear-2.png").as_deref(), Some("carol's bear"), "hers, moved aside");
    assert_eq!(ours("Wolf-2.png"), None, "the same bytes: nothing to keep aside");
    assert_eq!(ours("Mine.png").as_deref(), Some("mine"));
    let said = told(&carol).unwrap();
    assert!(
        said.starts_with(
            "GitHub now has a folder “card art”, and its files came into the folder you put there; your own files \
             in it still stay on this computer: they aren't uploaded. To upload them for everyone, move them out of \
             the set's folder, sync, and put them back (GitHub's stay)"
        ),
        "{said}"
    );
    assert!(
        said.ends_with(
            "Your “card art/Bear.png” was renamed “card art/Bear-2.png”: GitHub's file of that name came in where \
             it was, so a card naming “card art/Bear.png” shows GitHub's now"
        ),
        "{said}"
    );
    let index = carol.repo.git(&["ls-files", "-s", "--", "card art"]).unwrap();
    assert!(!index.contains("120000 ") && index.contains("\tcard art/Up.png\n"), "theirs: {index}");
    // Hers stay held back: not counted, not committed at an edit or at
    // opening, not pushed; GitHub's files in it sync as any.
    assert_eq!(carol.history.lock().unwrap().changed_files().unwrap(), Vec::<String>::new());
    assert_eq!(status(&carol.repo).outgoing, 0);
    assert_eq!(status(&carol.repo).kept_folders, ["card art"]); // new API
    *carol.history.lock().unwrap() = History::open(&carol.root).unwrap();
    carol.write("card/serra_angel.toml", ANGEL.replace("Wings.", "Carol's, again."));
    carol.write("card art/Up.png", "up, edited");
    carol.history.lock().unwrap().commit("Edit").unwrap().unwrap();
    let committed = carol.repo.git(&["show", "--name-only", "--format=", "HEAD"]).unwrap();
    assert_eq!(committed.lines().collect::<Vec<_>>(), ["card art/Up.png", "card/serra_angel.toml"]);
    assert!(matches!(carol.sync(), Outcome::Synced { pushed: true, .. }));
    let mut on = under_on_github(&remote, "card art");
    on.sort();
    assert_eq!(on, ["card art/Bear.png", "card art/Up.png", "card art/Wolf.png"]);
    assert_eq!(told(&carol), None, "nothing new of hers in it");
    // Hers moved out, a sync, and back: uploaded.
    let out = dir.path().join("carol's own");
    std::fs::create_dir_all(&out).unwrap();
    for name in ["Bear-2.png", "Mine.png"] {
        std::fs::rename(carol.root.join("card art").join(name), out.join(name)).unwrap();
    }
    assert!(matches!(carol.sync(), Outcome::Synced { pushed: false, .. }));
    for name in ["Bear-2.png", "Mine.png"] {
        std::fs::rename(out.join(name), carol.root.join("card art").join(name)).unwrap();
    }
    assert_eq!(status(&carol.repo).outgoing, 2);
    assert!(matches!(carol.sync(), Outcome::Synced { pushed: true, .. }));
    let mut on = under_on_github(&remote, "card art");
    on.sort();
    let all = ["card art/Bear-2.png", "card art/Bear.png", "card art/Mine.png", "card art/Up.png", "card art/Wolf.png"];
    assert_eq!(on, all);
    assert!(status(&carol.repo).kept_folders.is_empty()); // new API
    plain_clone_checks_out(dir.path(), &remote).unwrap();
}

/// Their link changed on GitHub (Fredrik points it elsewhere), and
/// another edit of his comes in: Carol's folder stays as it is, her index
/// follows their link, and nothing goes up.
#[test]
fn their_link_changed_comes_in_past_the_folder() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, carol, remote, _library) = a_set_with_links(dir.path());
    a_folder_in_place(&carol, &[("Wolf.png", "wolf")]);
    assert_eq!(carol.sync(), Outcome::Synced { pulled: vec![], pushed: false });
    let his = dir.path().join("his library");
    std::fs::create_dir_all(&his).unwrap();
    std::fs::remove_file(fredrik.root.join("card art")).unwrap();
    symlink(&his, fredrik.root.join("card art")).unwrap();
    fredrik.write("card/serra_angel.toml", ANGEL.replace("Wings.", "His."));
    assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }));
    let theirs = on_github(&remote, "card art");
    let outcome = carol.sync();
    let Outcome::Synced { pulled, pushed: false } = &outcome else { panic!("{outcome:?}") };
    assert!(pulled.contains(&"card/serra_angel.toml".to_string()), "{pulled:?}");
    assert_eq!(on_github(&remote, "card art"), theirs);
    assert_eq!(carol.read("card art/Wolf.png"), "wolf");
    let oid = theirs.split(' ').nth(2).unwrap();
    let index = carol.repo.git(&["ls-files", "-s", "--", "card art"]).unwrap();
    assert!(index.starts_with(&format!("120000 {oid} 0\t")), "{index} against {theirs}");
    assert!(carol.read("card/serra_angel.toml").contains("His."));
    assert_eq!(status(&carol.repo).outgoing, 0);
    assert_eq!(carol.sync(), Outcome::Synced { pulled: vec![], pushed: false });
    assert_eq!(under_on_github(&remote, "card art"), Vec::<String>::new());
}

/// The two commands `docs/github.md` gives for replacing the link with
/// the folder for everyone (`git rm --cached`, `git add`): the next sync
/// commits and pushes it, the link gone and the folder's files on GitHub.
#[test]
fn two_git_commands_replace_the_link_with_the_folder_for_everyone() {
    let dir = tempfile::tempdir().unwrap();
    let (_fredrik, carol, remote, _library) = a_set_with_links(dir.path());
    a_folder_in_place(&carol, &[("Wolf.png", "wolf")]);
    assert_eq!(carol.sync(), Outcome::Synced { pulled: vec![], pushed: false });
    carol.repo.git(&["rm", "-q", "--cached", "card art"]).unwrap();
    carol.repo.git(&["add", "card art"]).unwrap();
    assert!(matches!(carol.sync(), Outcome::Synced { pushed: true, .. }));
    assert!(on_github(&remote, "card art").starts_with("040000 "), "{}", on_github(&remote, "card art"));
    assert_eq!(under_on_github(&remote, "card art"), ["card art/Wolf.png"]);
    assert_eq!(status(&carol.repo).outgoing, 0);
    plain_clone_checks_out(dir.path(), &remote).unwrap();
}

/// GitHub puts a file where the link was while Carol's folder is held
/// back: their file comes into her repository, not over her folder, and
/// isn't deleted by her commits; her folder stays here and isn't
/// uploaded; she is told what to do. Her card edit goes up meanwhile. Her
/// folder moved out of the set, the next sync puts their file in its
/// place, and no commit in between records it deleted.
#[test]
fn their_file_in_place_of_the_link_keeps_the_folder_and_their_file() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, carol, remote, _library) = a_set_with_links(dir.path());
    a_folder_in_place(&carol, &[("Wolf.png", "wolf")]);
    assert_eq!(carol.sync(), Outcome::Synced { pulled: vec![], pushed: false });
    told(&carol);
    std::fs::remove_file(fredrik.root.join("card art")).unwrap();
    fredrik.write("card art", "their text");
    assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }));
    let theirs = on_github(&remote, "card art");
    assert!(theirs.starts_with("100644 "), "{theirs}");
    let outcome = carol.sync();
    let Outcome::Synced { pulled, pushed: false } = &outcome else { panic!("{outcome:?}") };
    assert!(pulled.contains(&"card art".to_string()), "{pulled:?}");
    assert_eq!(carol.read("card art/Wolf.png"), "wolf", "her folder stays");
    let index = carol.repo.git(&["ls-files", "-s", "-v", "--", "card art"]).unwrap();
    assert!(index.starts_with(&format!("S 100644 {} 0\t", theirs.split(' ').nth(2).unwrap())), "{index}");
    assert_eq!(status(&carol.repo).outgoing, 0);
    assert_eq!(status(&carol.repo).kept_folders, ["card art"]); // new API
    assert_eq!(carol.history.lock().unwrap().changed_files().unwrap(), Vec::<String>::new());
    let said = told(&carol).unwrap();
    assert!(said.starts_with("GitHub now has a file “card art” where the link was"), "{said}");
    assert!(said.contains("To use their file, move your folder out of the set's folder"), "{said}");
    assert!(said.contains("git rm -q --cached --sparse -- 'card art' && git add -- 'card art'"), "{said}");
    // Her card edit goes up; their file stays theirs.
    carol.write("card/serra_angel.toml", ANGEL.replace("Wings.", "Carol's."));
    assert!(matches!(carol.sync(), Outcome::Synced { pushed: true, .. }));
    assert_eq!(on_github(&remote, "card art"), theirs);
    assert_eq!(under_on_github(&remote, "card art"), Vec::<String>::new());
    assert_eq!(told(&carol), None, "nothing new in the folder");
    // Her folder out of the set; a commit of the app's before the sync
    // records her edit only.
    std::fs::rename(carol.root.join("card art"), dir.path().join("carol's art")).unwrap();
    carol.write("card/serra_angel.toml", ANGEL.replace("Wings.", "Carol's, again."));
    carol.history.lock().unwrap().commit("Edit").unwrap().unwrap();
    let committed = carol.repo.git(&["show", "--name-only", "--format=", "HEAD"]).unwrap();
    assert_eq!(committed.trim(), "card/serra_angel.toml");
    assert!(matches!(carol.sync(), Outcome::Synced { pushed: true, .. }));
    assert_eq!(carol.read("card art"), "their text", "their file in its place");
    assert!(carol.repo.git(&["ls-files", "-v", "--", "card art"]).unwrap().starts_with("H "));
    assert_eq!(on_github(&remote, "card art"), theirs);
    assert_eq!(status(&carol.repo).outgoing, 0);
    assert_eq!(told(&carol), None);
    assert!(!carol.root.join(".mtg/sync/kept-folders").exists(), "nothing left behind");
    plain_clone_checks_out(dir.path(), &remote).unwrap();
}

/// Their folder where Carol's has a folder at a file's name of theirs:
/// nothing moves, and the sync says which path to rename, not git's
/// words; renamed, the next sync brings theirs in.
#[test]
fn a_folder_of_hers_where_theirs_has_a_file_is_named() {
    let dir = tempfile::tempdir().unwrap();
    let (_fredrik, carol, remote, _library) = a_set_with_links(dir.path());
    a_folder_in_place(&carol, &[("Bear.png", "carol's bear"), ("Up 403 denied.png/inside.png", "in the way")]);
    assert_eq!(carol.sync(), Outcome::Synced { pulled: vec![], pushed: false });
    let link = carol.repo.git(&["ls-files", "-s", "--", "card art"]).unwrap();
    let head = carol.repo.rev("HEAD").unwrap();
    dave_replaces_the_link(dir.path(), &remote, |at| {
        folder_of(at, &[("Bear.png", "dave's bear"), ("Up 403 denied.png", "up")]);
    });
    let outcome = carol.sync();
    assert_eq!(
        outcome,
        Outcome::Failed(
            "“card art/Up 403 denied.png” is a folder of yours here, and a file on GitHub, which can't come in over \
             it: rename or move your folder “card art/Up 403 denied.png”, then sync again"
                .into()
        )
    );
    assert_eq!(carol.repo.rev("HEAD").unwrap(), head);
    assert_eq!(carol.repo.git(&["ls-files", "-s", "--", "card art"]).unwrap(), link, "the link in her index");
    assert_eq!(carol.read("card art/Bear.png"), "carol's bear", "nothing moved aside yet");
    assert!(!carol.root.join("card art/Bear-2.png").exists());
    assert_eq!(status(&carol.repo).outgoing, 0);
    // The same at the next try, then renamed: theirs comes in.
    assert!(matches!(carol.sync(), Outcome::Failed(_)));
    std::fs::rename(carol.root.join("card art/Up 403 denied.png"), carol.root.join("card art/Up folder")).unwrap();
    let outcome = carol.sync();
    assert!(matches!(outcome, Outcome::Synced { .. }), "{outcome:?}");
    assert_eq!(carol.read("card art/Up 403 denied.png"), "up");
    assert_eq!(carol.read("card art/Bear.png"), "dave's bear");
    assert_eq!(carol.read("card art/Bear-2.png"), "carol's bear");
}

/// The reverse: a file of Carol's where theirs has a folder.
#[test]
fn a_file_of_hers_where_theirs_has_a_folder_is_named() {
    let dir = tempfile::tempdir().unwrap();
    let (_fredrik, carol, remote, _library) = a_set_with_links(dir.path());
    a_folder_in_place(&carol, &[("old", "a file of hers"), ("old2", "another")]);
    assert_eq!(carol.sync(), Outcome::Synced { pulled: vec![], pushed: false });
    dave_replaces_the_link(dir.path(), &remote, |at| {
        folder_of(at, &[("old/Bear.png", "bear"), ("old/sub/Fox.png", "fox"), ("old2/Wolf.png", "wolf")]);
    });
    assert_eq!(
        carol.sync(),
        Outcome::Failed(
            "“card art/old” is a file of yours here, and a folder on GitHub, which can't come in over it (and one \
             more path like it): rename or move your file “card art/old”, then sync again"
                .into()
        )
    );
    assert_eq!(carol.read("card art/old"), "a file of hers");
}

/// A move git itself refuses all the same (a folder of hers it can't
/// write in) fails the sync and puts everything back: the link in her
/// index, her file moved aside, `HEAD`; nothing of hers goes up.
#[test]
fn a_move_git_refuses_puts_the_folder_and_the_index_back() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = tempfile::tempdir().unwrap();
    let (_fredrik, carol, remote, _library) = a_set_with_links(dir.path());
    a_folder_in_place(&carol, &[("Bear.png", "carol's bear"), ("locked/mine.png", "mine")]);
    assert_eq!(carol.sync(), Outcome::Synced { pulled: vec![], pushed: false });
    let link = carol.repo.git(&["ls-files", "-s", "--", "card art"]).unwrap();
    let head = carol.repo.rev("HEAD").unwrap();
    dave_replaces_the_link(dir.path(), &remote, |at| {
        folder_of(at, &[("Bear.png", "dave's bear"), ("locked/x.png", "x")]);
    });
    let locked = carol.root.join("card art/locked");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555)).unwrap();
    let outcome = carol.sync();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
    let Outcome::Failed(said) = &outcome else { panic!("{outcome:?}") };
    assert!(said.starts_with("couldn't bring in GitHub's changes past your folder “card art”"), "{said}");
    assert_eq!(carol.repo.rev("HEAD").unwrap(), head);
    assert_eq!(carol.repo.git(&["ls-files", "-s", "--", "card art"]).unwrap(), link, "the link back in the index");
    assert_eq!(carol.read("card art/Bear.png"), "carol's bear");
    assert!(!carol.root.join("card art/Bear-2.png").exists());
    assert_eq!(status(&carol.repo).outgoing, 0);
    assert_eq!(carol.history.lock().unwrap().changed_files().unwrap(), Vec::<String>::new());
    let mut on = under_on_github(&remote, "card art");
    on.sort();
    assert_eq!(on, ["card art/Bear.png", "card art/locked/x.png"], "Dave's only");
}

/// Files of Carol's at the names of theirs are moved aside to names
/// nothing has, hers or theirs, in the same pull (art numbered past both
/// sides', a name without an extension too); one with their very bytes
/// is the only thing removed; the sync says what was renamed, and a card
/// naming the old name shows theirs.
#[test]
fn moved_aside_names_are_free_and_told() {
    let dir = tempfile::tempdir().unwrap();
    let (_fredrik, carol, remote, _library) = a_set_with_links(dir.path());
    let hers = [
        ("Bear.png", "carol's bear"),
        ("Bear-2.png", "carol's bear 2"),
        ("notes", "carol's notes"),
        ("Wolf.png", "wolf"),
    ];
    a_folder_in_place(&carol, &hers);
    assert_eq!(carol.sync(), Outcome::Synced { pulled: vec![], pushed: false });
    told(&carol);
    dave_replaces_the_link(dir.path(), &remote, |at| {
        folder_of(
            at,
            &[
                ("Bear.png", "dave's bear"),
                ("Bear-2.png", "dave's bear 2"),
                ("Bear-3.png", "dave's bear 3"),
                ("notes", "dave's notes"),
                ("Wolf.png", "wolf"),
            ],
        );
    });
    let outcome = carol.sync();
    assert!(matches!(outcome, Outcome::Synced { .. }), "{outcome:?}");
    let mut names: Vec<String> = std::fs::read_dir(carol.root.join("card art"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(
        names,
        ["Bear-2.png", "Bear-3.png", "Bear-4.png", "Bear-5.png", "Bear.png", "Wolf.png", "notes", "notes-2"]
    );
    let ours = |name: &str| carol.read(&format!("card art/{name}"));
    assert_eq!(ours("Bear.png"), "dave's bear", "a card naming it shows theirs");
    assert_eq!(ours("Bear-2.png"), "dave's bear 2");
    assert_eq!(ours("Bear-4.png"), "carol's bear 2");
    assert_eq!(ours("Bear-5.png"), "carol's bear");
    assert_eq!(ours("notes"), "dave's notes");
    assert_eq!(ours("notes-2"), "carol's notes");
    assert_eq!(ours("Wolf.png"), "wolf");
    let said = told(&carol).unwrap();
    assert!(
        said.contains("3 of your files were renamed (“card art/Bear-2.png” to “card art/Bear-4.png”, …)"),
        "{said}"
    );
    assert!(said.contains("so cards naming them show GitHub's now"), "{said}");
}

/// `.mtg/sync/kept-folders` only decides whether to tell, and only for
/// this set where it is: one copied in from elsewhere (as a ZIP of a set
/// folder brings it, or one written by an older version) can't silence
/// the note about a folder held back here; one naming a folder that isn't
/// held back holds nothing back and is removed by the next sync; one that
/// is a link is replaced, never written through.
#[test]
fn a_planted_kept_folders_neither_holds_back_nor_silences() {
    use sha2::Digest as _;
    let hash = |text: &str| -> String {
        sha2::Sha256::digest(text.as_bytes()).iter().take(8).map(|byte| format!("{byte:02x}")).collect()
    };
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, carol, _remote, _library) = a_set_with_links(dir.path());
    let plant = |person: &Person, text: &str| {
        std::fs::create_dir_all(person.root.join(".mtg/sync")).unwrap();
        std::fs::write(person.root.join(".mtg/sync/kept-folders"), text).unwrap();
    };
    // Carol's empty folder, with a record made for it elsewhere.
    told(&carol);
    a_folder_in_place(&carol, &[]);
    let elsewhere = "/elsewhere/set\0link\0card art".to_string();
    plant(&carol, &format!("{}\t\n{}\t\nnot a hash\tat all\n", hash("card art"), hash(&elsewhere)));
    assert_eq!(carol.sync(), Outcome::Synced { pulled: vec![], pushed: false });
    let said = told(&carol).unwrap();
    assert!(said.starts_with("“card art” is a link in this set's repository"), "{said}");
    let record = std::fs::read_to_string(carol.root.join(".mtg/sync/kept-folders")).unwrap();
    assert!(!record.contains("not a hash") && record.lines().count() == 1, "{record}");
    // Fredrik holds nothing back: a record changes nothing, and goes.
    plant(&fredrik, &format!("{}\t\n", hash("card art")));
    fredrik.write("card/serra_angel.toml", ANGEL.replace("Wings.", "His."));
    assert!(status(&fredrik.repo).kept_folders.is_empty()); // new API
    assert_eq!(status(&fredrik.repo).outgoing, 1);
    assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }));
    assert_eq!(told(&fredrik), None);
    assert!(!fredrik.root.join(".mtg/sync/kept-folders").exists());
    // A record that is a link to a file outside the set.
    let outside = dir.path().join("outside.txt");
    std::fs::write(&outside, "untouched").unwrap();
    std::fs::remove_file(carol.root.join(".mtg/sync/kept-folders")).unwrap();
    symlink(&outside, carol.root.join(".mtg/sync/kept-folders")).unwrap();
    carol.write("card art/Fox.png", "fox");
    assert!(matches!(carol.sync(), Outcome::Synced { pushed: false, .. }));
    assert_eq!(std::fs::read_to_string(&outside).unwrap(), "untouched");
    assert!(!is_link(&carol.root.join(".mtg/sync/kept-folders")));
    assert!(told(&carol).is_some_and(|said| said.contains("“card art”")));
}

/// On a disk that doesn't tell letter cases apart, Carol's folder `Card
/// Art` in place of the placeholder `card art` is that link's place:
/// held back like `card art`, its files never pushed beside the link, the
/// count zero, and the note said (again when something new is in it).
#[test]
fn a_folder_in_other_letter_cases_is_held_back_too() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("probe"), "").unwrap();
    if dir.path().join("PROBE").symlink_metadata().is_err() {
        eprintln!("this disk tells letter cases apart: nothing to check");
        return;
    }
    let (_fredrik, carol, remote, _library) = a_set_with_links(dir.path());
    told(&carol);
    let link = on_github(&remote, "card art");
    std::fs::remove_file(carol.root.join("card art")).unwrap();
    std::fs::create_dir(carol.root.join("Card Art")).unwrap();
    carol.write("Card Art/Wolf.png", "wolf");
    assert_eq!(status(&carol.repo).kept_folders, ["card art"]);
    assert_eq!(status(&carol.repo).outgoing, 0);
    assert_eq!(carol.history.lock().unwrap().changed_files().unwrap(), Vec::<String>::new());
    assert_eq!(carol.sync(), Outcome::Synced { pulled: vec![], pushed: false });
    assert_eq!(on_github(&remote, "card art"), link);
    let mut command = git::command(None);
    command.arg("--git-dir").arg(&remote).args(["ls-tree", "-r", "--name-only", "main"]);
    let all = git::output(command, "ls-tree").unwrap();
    assert!(!all.to_lowercase().contains("card art/"), "{all}");
    let said = told(&carol).unwrap();
    assert!(said.starts_with("“card art” is a link in this set's repository"), "{said}");
    assert_eq!(carol.sync(), Outcome::Synced { pulled: vec![], pushed: false });
    assert_eq!(told(&carol), None);
    carol.write("Card Art/Fox.png", "fox");
    assert_eq!(status(&carol.repo).outgoing, 0);
    assert_eq!(carol.sync(), Outcome::Synced { pulled: vec![], pushed: false });
    assert!(told(&carol).is_some_and(|said| said.contains("“card art”")));
    plain_clone_checks_out(dir.path(), &remote).unwrap();
}

/// GitHub deletes the link Carol's folder stands in: the folder stays
/// held back, by the app's line in `info/exclude`, written before anything
/// moves: no commit takes its files (at an edit, at opening the set, in a
/// later sync), and the sync says so and how to upload it. Moved out of the
/// set, a sync, and put back: uploaded, the hold gone.
#[test]
fn the_link_deleted_on_github_leaves_the_folder_held() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, carol, remote, _library) = a_set_with_links(dir.path());
    a_folder_in_place(&carol, &[("Wolf.png", "wolf")]);
    assert_eq!(carol.sync(), Outcome::Synced { pulled: vec![], pushed: false });
    told(&carol);
    std::fs::remove_file(fredrik.root.join("card art")).unwrap();
    assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }));
    let outcome = carol.sync();
    assert!(matches!(outcome, Outcome::Synced { pushed: false, .. }), "{outcome:?}");
    assert_eq!(status(&carol.repo).outgoing, 0);
    assert_eq!(status(&carol.repo).kept_folders, ["card art"]); // new API
    // An edit's commit, one at opening, a later sync: none takes it.
    carol.write("card/serra_angel.toml", ANGEL.replace("Wings.", "Hers."));
    carol.history.lock().unwrap().commit("Edit").unwrap().unwrap();
    let committed = carol.repo.git(&["show", "--name-only", "--format=", "HEAD"]).unwrap();
    assert_eq!(committed.trim(), "card/serra_angel.toml", "nothing of the folder");
    assert_eq!(
        told(&carol).unwrap(),
        "GitHub no longer has the link “card art”, and the folder you put in its place still stays on this \
         computer: it isn't uploaded. To upload it for everyone, move it out of the set's folder, sync, and put it \
         back"
    );
    *carol.history.lock().unwrap() = History::open(&carol.root).unwrap();
    assert_eq!(card::history::holds_written(carol.repo.git_dir()), ["card art"], "kept by the opening");
    carol.write("card art/Fox.png", "fox");
    assert_eq!(carol.history.lock().unwrap().commit("Opening").unwrap(), None, "nothing of the folder");
    // A push retried brings their commits in again, committing first.
    let theirs = carol.repo.rev("refs/remotes/origin/main").unwrap();
    integrate(&carol.repo, &carol.history, &theirs).unwrap();
    assert_eq!(carol.repo.git(&["ls-files", "--", "card art"]).unwrap(), "", "nothing of it in the index");
    assert!(matches!(carol.sync(), Outcome::Synced { pushed: true, .. }));
    assert_eq!(under_on_github(&remote, "card art"), Vec::<String>::new(), "nothing of it went up");
    assert!(told(&carol).is_some_and(|said| said.contains("GitHub no longer has the link “card art”")), "Fox is new");
    // Out, a sync, back: uploaded.
    std::fs::rename(carol.root.join("card art"), dir.path().join("carol's art")).unwrap();
    assert!(matches!(carol.sync(), Outcome::Synced { pushed: false, .. }));
    assert!(card::history::holds_written(carol.repo.git_dir()).is_empty(), "the hold gone");
    std::fs::rename(dir.path().join("carol's art"), carol.root.join("card art")).unwrap();
    assert!(matches!(carol.sync(), Outcome::Synced { pushed: true, .. }));
    let mut on = under_on_github(&remote, "card art");
    on.sort();
    assert_eq!(on, ["card art/Fox.png", "card art/Wolf.png"]);
}

/// `HEAD` refused after the files moved (another git holding its branch's
/// lock): the files, the index and Carol's file moved aside go back as
/// they were, so the next sync doesn't record their changes as hers.
#[test]
fn a_head_that_wont_move_puts_the_files_back() {
    let dir = tempfile::tempdir().unwrap();
    let (_fredrik, carol, remote, _library) = a_set_with_links(dir.path());
    a_folder_in_place(&carol, &[("Bear.png", "carol's bear"), ("Wolf.png", "wolf")]);
    assert_eq!(carol.sync(), Outcome::Synced { pulled: vec![], pushed: false });
    let link = carol.repo.git(&["ls-files", "-s", "--", "card art"]).unwrap();
    let head = carol.repo.rev("HEAD").unwrap();
    dave_replaces_the_link(dir.path(), &remote, |at| {
        folder_of(at, &[("Bear.png", "dave's bear"), ("Wolf.png", "wolf"), ("Up.png", "up")]);
    });
    let lock = carol.repo.git_dir().join("refs/heads/main.lock");
    std::fs::write(&lock, "").unwrap();
    let outcome = carol.sync();
    std::fs::remove_file(&lock).unwrap();
    assert_eq!(carol.repo.rev("HEAD").unwrap(), head);
    assert_eq!(carol.repo.git(&["ls-files", "-s", "--", "card art"]).unwrap(), link, "the link back in the index");
    assert_eq!(carol.read("card art/Bear.png"), "carol's bear");
    assert_eq!(carol.read("card art/Wolf.png"), "wolf");
    assert!(!carol.root.join("card art/Up.png").exists(), "theirs gone again");
    assert!(!carol.root.join("card art/Bear-2.png").exists());
    assert_eq!(status(&carol.repo).outgoing, 0);
    let Outcome::Failed(said) = &outcome else { panic!("{outcome:?}") };
    assert!(said.starts_with("couldn't bring in GitHub's changes past your folder “card art”"), "{said}");
    // The next sync brings theirs in; nothing of theirs is recorded as
    // Carol's.
    let outcome = carol.sync();
    assert!(matches!(outcome, Outcome::Synced { .. }), "{outcome:?}");
    assert_eq!(carol.read("card art/Up.png"), "up");
    let who = carol.repo.git(&["log", "--format=%an", "--", "card art/Up.png"]).unwrap();
    assert_eq!(who.trim(), "Dave");
}

/// A sync stopped (a crash) right after the hold was written and the link
/// taken out of the index, before anything else: the folder stays out of
/// every commit all the same. In doubt, held.
#[test]
fn a_crash_between_the_steps_leaves_the_folder_held() {
    let dir = tempfile::tempdir().unwrap();
    let (_fredrik, carol, remote, _library) = a_set_with_links(dir.path());
    a_folder_in_place(&carol, &[("Wolf.png", "wolf")]);
    assert_eq!(carol.sync(), Outcome::Synced { pulled: vec![], pushed: false });
    card::history::write_holds(carol.repo.git_dir(), &["card art".to_string()]).unwrap();
    carol.repo.git(&["update-index", "--force-remove", "--", "card art"]).unwrap();
    carol.write("card/serra_angel.toml", ANGEL.replace("Wings.", "Hers."));
    carol.history.lock().unwrap().commit("Edit").unwrap().unwrap();
    let committed = carol.repo.git(&["show", "--name-only", "--format=", "HEAD"]).unwrap();
    assert!(!committed.contains("card art/"), "{committed}");
    assert!(matches!(carol.sync(), Outcome::Synced { pushed: true, .. }));
    assert_eq!(under_on_github(&remote, "card art"), Vec::<String>::new());
}

/// A hold line planted in `info/exclude` (a ZIP of a set with its `.git`)
/// can only keep a folder from going up, the safe way, and never without a
/// word: the status names it, the sync says it, and moving it out, a sync
/// and back uploads it.
#[test]
fn a_planted_hold_is_named_and_can_be_released() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, _carol, remote, _library) = a_set_with_links(dir.path());
    let text = format!(
        "{}{}",
        card::history::EXCLUDE,
        "# Folders Card Set Creator holds back on this computer, not uploaded until nothing of yours is in one at a sync:\n/notes/\n# (end of the folders Card Set Creator holds back)\n"
    );
    std::fs::write(fredrik.repo.git_dir().join("info/exclude"), text).unwrap();
    fredrik.write("notes/idea.md", "an idea");
    assert_eq!(status(&fredrik.repo).kept_folders, ["notes"]); // new API
    assert_eq!(status(&fredrik.repo).outgoing, 0);
    assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: false, .. }));
    let said = told(&fredrik).unwrap();
    assert!(said.starts_with("The folder “notes” is kept on this computer and isn't uploaded"), "{said}");
    assert!(!said.contains("GitHub no longer has"), "nothing was there on GitHub: {said}");
    assert_eq!(under_on_github(&remote, "notes"), Vec::<String>::new());
    std::fs::rename(fredrik.root.join("notes"), dir.path().join("notes")).unwrap();
    assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: false, .. }));
    std::fs::rename(dir.path().join("notes"), fredrik.root.join("notes")).unwrap();
    assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }));
    assert_eq!(under_on_github(&remote, "notes"), ["notes/idea.md"]);
}

/// The command the note gives for replacing their file with Carol's
/// folder for everyone, run as printed by a plain git (none of the app's
/// settings, her own Terminal): the next sync pushes her folder in place
/// of their file, for an ordinary name and one git or a shell would read
/// otherwise (a leading `-`, a quote, a pattern).
#[test]
fn the_command_in_the_note_replaces_their_file_for_everyone() {
    for name in ["card art", "-it's [a]*"] {
        let dir = tempfile::tempdir().unwrap();
        let (fredrik, carol, remote, library) = a_set_with_links(dir.path());
        if name != "card art" {
            symlink(&library, fredrik.root.join(name)).unwrap();
            assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }));
            assert!(matches!(carol.sync(), Outcome::Synced { .. }));
        }
        std::fs::remove_file(carol.root.join(name)).unwrap();
        std::fs::create_dir(carol.root.join(name)).unwrap();
        std::fs::write(carol.root.join(name).join("Wolf.png"), "wolf").unwrap();
        assert!(matches!(carol.sync(), Outcome::Synced { pushed: false, .. }));
        told(&carol);
        std::fs::remove_file(fredrik.root.join(name)).unwrap();
        std::fs::write(fredrik.root.join(name), "their text").unwrap();
        assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }));
        assert!(matches!(carol.sync(), Outcome::Synced { pushed: false, .. }));
        let said = told(&carol).unwrap();
        let command = said.split("run in Terminal, in the set's folder: ").nth(1).expect(&said);
        let command = command.split(". ").next().unwrap();
        let home = dir.path().join("home");
        std::fs::create_dir_all(&home).unwrap();
        let ran = std::process::Command::new("sh")
            .arg("-c")
            .arg(command)
            .current_dir(&carol.root)
            .env_remove("GIT_CONFIG_PARAMETERS")
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("HOME", &home)
            .output()
            .unwrap();
        assert!(ran.status.success(), "{command}: {}", String::from_utf8_lossy(&ran.stderr));
        assert!(matches!(carol.sync(), Outcome::Synced { pushed: true, .. }), "{name}");
        let mut command = git::command(None);
        command.arg("--git-dir").arg(&remote).args(["ls-tree", "main", "--", &format!(":(literal){name}")]);
        let entry = git::output(command, "ls-tree").unwrap();
        assert!(entry.starts_with("040000 "), "{name}: {entry}");
        assert_eq!(under_on_github(&remote, name), [format!("{name}/Wolf.png")]);
        assert_eq!(status(&carol.repo).outgoing, 0);
    }
}

/// A crash at any step of the move past Carol's folder (her files moved
/// aside; the index changed, their file marked; `HEAD` moved): the next
/// run of the app, committing an edit and syncing, never uploads the
/// folder or records their file deleted, and what was done is told.
#[test]
fn a_crash_at_any_step_of_the_move_leaves_the_folder_held_and_told() {
    for (step, theirs_a_folder, told_of) in
        [("aside", true, "was renamed"), ("entries", false, "GitHub now has a file"), ("head", true, "your own files")]
    {
        let dir = tempfile::tempdir().unwrap();
        let (_fredrik, carol, remote, _library) = a_set_with_links(dir.path());
        a_folder_in_place(&carol, &[("Bear.png", "carol's bear"), ("Mine.png", "mine")]);
        assert_eq!(carol.sync(), Outcome::Synced { pulled: vec![], pushed: false });
        told(&carol);
        dave_replaces_the_link(dir.path(), &remote, |at| {
            if theirs_a_folder {
                folder_of(at, &[("Bear.png", "dave's bear"), ("Up.png", "up")]);
            } else {
                std::fs::write(at, "their text").unwrap();
            }
        });
        crate::link_folders::CRASH_AFTER.with(|at| at.set(Some(step)));
        let outcome = carol.sync();
        crate::link_folders::CRASH_AFTER.with(|at| at.set(None));
        assert!(matches!(outcome, Outcome::Failed(_)), "{step}: {outcome:?}");
        // What the move says it says before the step (their folder);
        // their file's note is the next sync's, as without a crash.
        let mut said = told(&carol).unwrap_or_default();
        if theirs_a_folder {
            assert!(said.contains(told_of), "{step}: {said}");
        }
        // The next run: an edit committed, then a sync.
        *carol.history.lock().unwrap() = History::open(&carol.root).unwrap();
        carol.write("card/serra_angel.toml", ANGEL.replace("Wings.", "Hers."));
        carol.history.lock().unwrap().commit("Edit").unwrap().unwrap();
        // Nothing of the folder, nor their file deleted (in the index ahead
        // of `HEAD`, their file may be recorded as it is on GitHub).
        let committed = carol.repo.git(&["show", "--name-status", "--format=", "HEAD"]).unwrap();
        assert!(!committed.contains("card art/") && !committed.contains("D\tcard art"), "{step}: {committed}");
        let _ = carol.sync();
        said.push_str(&told(&carol).unwrap_or_default());
        assert!(said.contains(told_of), "{step}: {said}");
        let mut command = git::command(None);
        command.arg("--git-dir").arg(&remote).args(["ls-tree", "-r", "--name-only", "main", "--", "card art"]);
        let on = git::output(command, "ls-tree").unwrap();
        assert!(!on.contains("Mine.png") && !on.contains("Bear-2.png"), "{step}: {on}");
        if !theirs_a_folder {
            assert!(on_github(&remote, "card art").starts_with("100644 "), "{step}: their file stays");
        }
    }
}

/// Their file, taken in over Carol's held folder, then removed on GitHub:
/// the note says GitHub no longer has the file (not a link), and the
/// folder stays held.
#[test]
fn their_file_removed_on_github_is_told_as_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, carol, remote, _library) = a_set_with_links(dir.path());
    a_folder_in_place(&carol, &[("Wolf.png", "wolf")]);
    assert_eq!(carol.sync(), Outcome::Synced { pulled: vec![], pushed: false });
    std::fs::remove_file(fredrik.root.join("card art")).unwrap();
    fredrik.write("card art", "their text");
    assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }));
    assert!(matches!(carol.sync(), Outcome::Synced { pushed: false, .. }));
    told(&carol);
    std::fs::remove_file(fredrik.root.join("card art")).unwrap();
    assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }));
    assert!(matches!(carol.sync(), Outcome::Synced { pushed: false, .. }));
    let said = told(&carol).unwrap();
    assert!(said.starts_with("GitHub no longer has the file “card art”"), "{said}");
    assert_eq!(under_on_github(&remote, "card art"), Vec::<String>::new());
    assert_eq!(status(&carol.repo).kept_folders, ["card art"]);
}

/// A link of theirs where Carol has a folder: named as a link, not a file.
#[test]
fn their_link_in_the_way_is_named_as_a_link() {
    let dir = tempfile::tempdir().unwrap();
    let (_fredrik, carol, remote, _library) = a_set_with_links(dir.path());
    a_folder_in_place(&carol, &[("Up.png/inside.png", "in the way")]);
    assert_eq!(carol.sync(), Outcome::Synced { pulled: vec![], pushed: false });
    dave_replaces_the_link(dir.path(), &remote, |at| {
        std::fs::create_dir(at).unwrap();
        symlink("../set.toml", at.join("Up.png")).unwrap();
    });
    let outcome = carol.sync();
    let Outcome::Failed(said) = &outcome else { panic!("{outcome:?}") };
    assert!(said.starts_with("“card art/Up.png” is a folder of yours here, and a link on GitHub"), "{said}");
}

/// Their file comes from a branch on GitHub that never had the link, merged
/// there with plain git keeping the file: the sync's mark on it stays at
/// Carol's next commits (the history, simplified at that merge, shows no
/// link), so neither their file is recorded deleted nor her folder
/// uploaded.
#[test]
fn their_file_merged_from_a_branch_without_the_link_keeps_the_folder_held() {
    let dir = tempfile::tempdir().unwrap();
    let (_fredrik, carol, remote, _library) = a_set_with_links(dir.path());
    a_folder_in_place(&carol, &[("Wolf.png", "wolf")]);
    assert_eq!(carol.sync(), Outcome::Synced { pulled: vec![], pushed: false });
    let dave = dir.path().join("dave");
    let mut command = git::command(None);
    command.args(["-c", "core.symlinks=true", "clone", "-q", &remote]).arg(&dave);
    git::output(command, "clone").unwrap();
    let dave = Repo::new(&dave);
    let who = ["-c", "user.name=Dave", "-c", "user.email=dave@example.com", "-c", "core.symlinks=true"];
    let git = |args: &[&str]| dave.git(&[&who[..], args].concat());
    let added = git(&["log", "--format=%H", "--diff-filter=A", "--", "card art"]).unwrap();
    let before_link = format!("{}^", added.lines().last().unwrap());
    git(&["checkout", "-q", "-b", "side", &before_link]).unwrap();
    std::fs::write(dave.root.join("card art"), "their text").unwrap();
    git(&["add", "card art"]).unwrap();
    git(&["commit", "-q", "-m", "A file of theirs"]).unwrap();
    git(&["checkout", "-q", "main"]).unwrap();
    assert!(!dave.run(&[&who[..], &["merge", "-q", "--no-edit", "side"][..]].concat()).unwrap().status.success());
    // Settled by hand, keeping their file: every unmerged path dropped,
    // their file added at the link's path.
    let unmerged = git(&["ls-files", "-u", "-z"]).unwrap();
    let mut paths: Vec<&str> =
        unmerged.split('\0').filter_map(|entry| entry.split_once('\t').map(|(_, p)| p)).collect();
    paths.dedup();
    for path in paths {
        git(&["rm", "-q", "--cached", "--", path]).unwrap();
    }
    git(&["clean", "-fdq"]).unwrap();
    let at = dave.root.join("card art");
    if at.symlink_metadata().is_ok() {
        std::fs::remove_file(&at).unwrap();
    }
    std::fs::write(&at, "their text").unwrap();
    git(&["add", "card art"]).unwrap();
    git(&["commit", "-q", "--no-edit"]).unwrap();
    git(&["push", "-q", "origin", "HEAD:refs/heads/main"]).unwrap();
    assert!(on_github(&remote, "card art").starts_with("100644 "));
    let outcome = carol.sync();
    assert!(matches!(outcome, Outcome::Synced { pushed: false, .. }), "{outcome:?}");
    let index = carol.repo.git(&["ls-files", "-s", "-v", "--", "card art"]).unwrap();
    assert!(index.starts_with("S 100644 "), "{index}");
    // Told as GitHub's file where the link was: found past the merge.
    let said = told(&carol).unwrap_or_default();
    assert!(said.contains("GitHub now has a file “card art” where the link was"), "{said}");
    // Her next edit, committed, and a sync.
    carol.write("card/serra_angel.toml", ANGEL.replace("Wings.", "Hers."));
    carol.history.lock().unwrap().commit("Edit").unwrap().unwrap();
    let committed = carol.repo.git(&["show", "--name-status", "--format=", "HEAD"]).unwrap();
    assert_eq!(committed.trim(), "M\tcard/serra_angel.toml");
    assert!(matches!(carol.sync(), Outcome::Synced { pushed: true, .. }));
    assert!(on_github(&remote, "card art").starts_with("100644 "), "their file stays");
    assert_eq!(under_on_github(&remote, "card art"), Vec::<String>::new(), "her folder stays here");
}

/// A mark from elsewhere on a file with no link in its history, a folder of
/// Carol's at its path: the folder is held (in doubt), and the note says
/// what it is, not that GitHub put a file where a link was.
#[test]
fn a_marked_file_with_no_link_in_its_history_is_told_as_it_is() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, carol, remote, _library) = a_set_with_links(dir.path());
    fredrik.write("notes", "their notes");
    assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }));
    assert!(matches!(carol.sync(), Outcome::Synced { .. }));
    told(&carol);
    carol.repo.git(&["update-index", "--skip-worktree", "--", "notes"]).unwrap();
    std::fs::remove_file(carol.root.join("notes")).unwrap();
    carol.write("notes/mine.md", "mine");
    assert!(matches!(carol.sync(), Outcome::Synced { pushed: false, .. }));
    let said = told(&carol).unwrap();
    assert!(said.starts_with("“notes” is a file in this set's repository, marked in Git to be left alone"), "{said}");
    assert_eq!(under_on_github(&remote, "notes"), Vec::<String>::new());
    assert!(on_github(&remote, "notes").starts_with("100644 "));
}

/// A name moved aside at the set's top is numbered past every version on
/// disk there, as one in a folder is.
#[test]
fn a_top_level_name_moved_aside_is_numbered_past_the_disks() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("Bear.png"), "mine").unwrap();
    std::fs::write(dir.path().join("Bear-5.png"), "an old version").unwrap();
    let to = crate::link_folders::aside_name(dir.path(), "Bear.png", &[], &Default::default()).unwrap();
    assert_eq!(to, "Bear-6.png");
}

/// A file Carol marked with her own Git to be left alone, then deleted: not
/// written back by the sync (no link ever there, so not the sync's mark);
/// the mark is cleared, her deletion recorded and pushed, and she is told.
#[test]
fn a_file_deleted_under_the_persons_own_mark_stays_deleted() {
    let dir = tempfile::tempdir().unwrap();
    let (fredrik, carol, remote, _library) = a_set_with_links(dir.path());
    fredrik.write("lore/notes.md", "# Notes\n");
    assert!(matches!(fredrik.sync(), Outcome::Synced { pushed: true, .. }));
    assert!(matches!(carol.sync(), Outcome::Synced { .. }));
    told(&carol);
    carol.repo.git(&["update-index", "--skip-worktree", "--", "lore/notes.md"]).unwrap();
    std::fs::remove_file(carol.root.join("lore/notes.md")).unwrap();
    assert!(matches!(carol.sync(), Outcome::Synced { pushed: true, .. }));
    assert!(!carol.root.join("lore/notes.md").exists(), "not written back");
    assert_eq!(on_github(&remote, "lore/notes.md"), "", "her deletion went up");
    let said = told(&carol).unwrap_or_default();
    assert!(said.contains("“lore/notes.md” was marked in Git to be left alone"), "{said}");
}
