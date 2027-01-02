//! A set that brings `card art` as a link to a folder outside it.
#![cfg(unix)]

use super::*;
use std::os::unix::fs::symlink;

/// A set, and beside it a folder of someone's with `keep.txt` and
/// `old.png`, which the set's `card art` links to.
struct Fixture {
    _dir: tempfile::TempDir,
    root: PathBuf,
    outside: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("set");
        let outside = dir.path().join("library");
        std::fs::create_dir_all(root.join("card")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(root.join("set.toml"), "name = \"Test\"\ncode = \"TST\"\n").unwrap();
        std::fs::write(root.join("card/bear.toml"), "name = \"Bear\"\n").unwrap();
        std::fs::write(outside.join("keep.txt"), "mine").unwrap();
        std::fs::write(outside.join("old.png"), "png").unwrap();
        symlink(&outside, root.join("card art")).unwrap();
        Fixture { _dir: dir, root, outside }
    }

    fn outside_names(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&self.outside)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    fn art(&self, name: &str) -> PathBuf {
        self.root.join("card art").join(name)
    }

    /// Saving art, a new art version, a rename, a delete and a new folder
    /// through `card art`: each `Ok` or why not.
    fn write_through(&self) -> Vec<Result<(), String>> {
        let said = |result: anyhow::Result<()>| result.map_err(|err| format!("{err:#}"));
        vec![
            said(crate::project::atomic_write_bytes(&self.art("bear.png"), b"png").map_err(Into::into)),
            said(crate::art::write_placeholder_version(&self.art("bear-2.png"), "Bear", crate::Frame::Green, 2)),
            said(crate::moves::move_path(&self.art("old.png"), &self.art("older.png")).map_err(Into::into)),
            said(crate::archive::Archive::new(&self.root).archive("card art/keep.txt", None, Vec::new()).map(drop)),
            said(
                crate::project::create_card_in(&self.root, "", &crate::Card::named("Wolf"))
                    .map(drop)
                    .map_err(Into::into),
            ),
            said(create_dir_all(&self.art("sketches")).map_err(Into::into)),
        ]
    }
}

#[test]
fn a_set_writes_nothing_through_a_link_out_of_it_nobody_allowed() {
    let fixture = Fixture::new();
    let results = fixture.write_through();
    // The card goes to `card/`, inside the set: written.
    assert!(results[4].is_ok(), "{:?}", results[4]);
    for (ix, result) in results.iter().enumerate().filter(|(ix, _)| *ix != 4) {
        let err = result.as_ref().expect_err(&format!("write {ix} went through the link"));
        assert!(err.contains("“card art”") && err.contains("outside the set"), "{ix}: {err}");
    }
    assert_eq!(fixture.outside_names(), ["keep.txt", "old.png"], "the folder outside is untouched");
}

#[test]
fn an_allowed_link_is_written_through_and_one_pointed_elsewhere_asks_again() {
    let fixture = Fixture::new();
    let found = outside_links(&fixture.root);
    assert_eq!(found.len(), 1);
    let link = &found[0];
    assert_eq!(link.key.link, "card art");
    assert_eq!(link.key.target, crate::platform::canonical(&fixture.outside).unwrap());
    assert!(!link.is_allowed());
    allow(link.key.clone());
    assert!(fixture.write_through().iter().all(Result::is_ok), "{:?}", fixture.write_through());
    assert!(fixture.outside.join("bear.png").is_file() && fixture.outside.join("older.png").is_file());

    // The link now leads somewhere else: not allowed there.
    let elsewhere = fixture.outside.with_file_name("other");
    std::fs::create_dir_all(&elsewhere).unwrap();
    std::fs::remove_file(fixture.root.join("card art")).unwrap();
    symlink(&elsewhere, fixture.root.join("card art")).unwrap();
    forget(&fixture.root.join("card art"));
    let err = crate::project::atomic_write_bytes(&fixture.art("bear.png"), b"png").unwrap_err();
    assert!(err.to_string().contains("outside the set"), "{err}");
    assert_eq!(std::fs::read_dir(&elsewhere).unwrap().count(), 0);
    assert!(!outside_links(&fixture.root)[0].is_allowed());
}

#[test]
fn a_link_to_a_place_inside_the_set_needs_no_allowance() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("set");
    std::fs::create_dir_all(root.join("art store/deep")).unwrap();
    std::fs::write(root.join("set.toml"), "name = \"Test\"\n").unwrap();
    symlink(root.join("art store"), root.join("card art")).unwrap();
    symlink("../art store/deep", root.join("art store/up")).unwrap();
    crate::project::atomic_write_bytes(&root.join("card art/bear.png"), b"png").unwrap();
    crate::project::atomic_write_bytes(&root.join("art store/up/wolf.png"), b"png").unwrap();
    assert!(root.join("art store/bear.png").is_file() && root.join("art store/deep/wolf.png").is_file());
    assert_eq!(outside_links(&root), []);
}

#[test]
fn a_set_opened_through_a_link_is_the_set_itself() {
    let fixture = Fixture::new();
    let sets = fixture.root.with_file_name("sets");
    symlink(fixture.root.parent().unwrap(), &sets).unwrap();
    let via = sets.join("set");
    crate::project::atomic_write(&via.join("card/wolf.toml"), "name = \"Wolf\"\n").unwrap();
    assert!(fixture.root.join("card/wolf.toml").is_file());
    // Its own link out still counts, and is the same link from either side.
    let err = crate::project::atomic_write_bytes(&via.join("card art/x.png"), b"png").unwrap_err();
    assert!(err.to_string().contains("“card art”"), "{err}");
    assert_eq!(outside_links(&via)[0].key, outside_links(&fixture.root)[0].key);
}

#[test]
fn a_link_that_leads_nowhere_yet_counts_where_it_would_lead() {
    let fixture = Fixture::new();
    let missing = fixture.outside.with_file_name("not yet");
    symlink(&missing, fixture.root.join("export")).unwrap();
    assert!(create_dir_all(&fixture.root.join("export/images")).is_err());
    assert!(!missing.exists());
    let links: Vec<String> = outside_links(&fixture.root).into_iter().map(|link| link.key.link).collect();
    assert_eq!(links, ["card art", "export"]);
}

#[test]
fn another_set_behind_a_link_is_still_outside_this_one() {
    let fixture = Fixture::new();
    std::fs::write(fixture.outside.join("set.toml"), "name = \"Other\"\n").unwrap();
    let err = crate::project::atomic_write_bytes(&fixture.art("bear.png"), b"png").unwrap_err();
    assert!(err.to_string().contains("“card art”"), "{err}");
}

#[test]
fn nothing_a_set_holds_can_allow_a_link() {
    let fixture = Fixture::new();
    let target = crate::platform::canonical(&fixture.outside).unwrap();
    let real = crate::platform::canonical(&fixture.root).unwrap();
    let entry = format!(
        "[[allowed_link]]\nset = {:?}\nlink = \"card art\"\ntarget = {:?}\n",
        real.to_string_lossy(),
        target.to_string_lossy()
    );
    std::fs::write(fixture.root.join("set.toml"), format!("name = \"Test\"\n{entry}")).unwrap();
    std::fs::create_dir_all(fixture.root.join(".mtg")).unwrap();
    std::fs::write(fixture.root.join(".mtg/settings.toml"), &entry).unwrap();
    std::fs::write(fixture.root.join("settings.toml"), &entry).unwrap();
    assert!(crate::project::atomic_write_bytes(&fixture.art("bear.png"), b"png").is_err());
    assert!(!outside_links(&fixture.root)[0].is_allowed());
}

#[test]
fn a_folder_that_turns_into_a_link_counts_once_forgotten() {
    let fixture = Fixture::new();
    std::fs::create_dir_all(fixture.root.join("lore")).unwrap();
    crate::project::atomic_write(&fixture.root.join("lore/world.md"), "# World\n").unwrap();
    std::fs::remove_dir_all(fixture.root.join("lore")).unwrap();
    symlink(&fixture.outside, fixture.root.join("lore")).unwrap();
    forget(&fixture.root.join("lore"));
    assert!(crate::project::atomic_write(&fixture.root.join("lore/world.md"), "# World\n").is_err());
    assert!(!fixture.outside.join("world.md").exists());
}

#[test]
fn outside_no_set_nothing_is_asked() {
    let dir = tempfile::tempdir().unwrap();
    let outside = dir.path().join("elsewhere");
    std::fs::create_dir_all(&outside).unwrap();
    symlink(&outside, dir.path().join("linked")).unwrap();
    crate::project::atomic_write(&dir.path().join("linked/notes.toml"), "x = 1\n").unwrap();
    assert!(outside.join("notes.toml").is_file());
}

/// A real PNG at `path`.
fn png(path: &Path) {
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::RgbImage::new(2, 2).write_to(&mut bytes, image::ImageFormat::Png).unwrap();
    std::fs::write(path, bytes.into_inner()).unwrap();
}

#[test]
fn nothing_behind_a_link_nobody_allowed_is_copied_or_sent() {
    let fixture = Fixture::new();
    png(&fixture.outside.join("old.png"));
    let card = crate::Card { art: Some("card art/old.png".into()), ..crate::Card::named("Bear") };
    // A style whose reference images are behind a link too.
    let styles = crate::folders::art_styles_dir(&fixture.root);
    std::fs::create_dir_all(&styles).unwrap();
    symlink(&fixture.outside, styles.join("refs")).unwrap();
    std::fs::write(styles.join("mine.toml"), "name = \"Mine\"\nprompt = \"p\"\nreferences = [\"refs/old.png\"]\n")
        .unwrap();
    let style = crate::art_styles::find(&fixture.root, "mine").unwrap();
    // A file that is itself a link out.
    std::fs::create_dir_all(fixture.root.join("lore")).unwrap();
    symlink(fixture.outside.join("keep.txt"), fixture.root.join("lore/notes.md")).unwrap();

    assert_eq!(crate::art_versions::copyable_art(&fixture.root, &card), None, "New Art Version, the MSE export");
    assert_eq!(style.reference_paths(&fixture.root), Vec::<PathBuf>::new(), "an art request's references");
    assert!(!may_take(&fixture.root.join("lore/notes.md")) && may_take(&fixture.root.join("card/bear.toml")));
    let link = taking_through(&fixture.root.join("lore/notes.md")).unwrap();
    assert_eq!(link.key.link, "lore/notes.md");

    // Allowed, each link on its own.
    for link in outside_links(&fixture.root) {
        allow(link.key);
    }
    assert_eq!(crate::art_versions::copyable_art(&fixture.root, &card).as_deref(), Some("card art/old.png"));
    assert_eq!(style.reference_paths(&fixture.root).len(), 1);
    assert!(may_take(&fixture.root.join("lore/notes.md")));
}

/// A listing's files checked a folder at a time ([`Takes`]) are taken as
/// [`may_take`] takes each: a file that is a link out itself, or one in a
/// folder linked in from outside, not; the set's own files, and a link to
/// one of them, yes.
#[test]
fn a_listings_files_are_taken_as_each_would_be() {
    let fixture = Fixture::new();
    let cards = fixture.root.join("card");
    symlink(fixture.outside.join("keep.txt"), cards.join("wolf.toml")).unwrap();
    symlink(cards.join("bear.toml"), cards.join("bruin.toml")).unwrap();
    std::fs::create_dir_all(fixture.outside.join("more")).unwrap();
    std::fs::write(fixture.outside.join("more/elk.toml"), "name = \"Elk\"\n").unwrap();
    symlink(fixture.outside.join("more"), cards.join("more")).unwrap();
    let mut takes = Takes::default();
    let listed = [("bear.toml", false), ("bruin.toml", true), ("wolf.toml", true), ("more/elk.toml", false)];
    let taken: Vec<bool> = listed.iter().map(|(file, link)| takes.may_take(&cards.join(file), *link)).collect();
    assert_eq!(taken, [true, true, false, false]);
    assert_eq!(taken, listed.map(|(file, _)| may_take(&cards.join(file))));
}

/// A shared set whose repository holds `card art` as a link: the app's
/// clones and syncs check it out as a small text file holding where it
/// points (`core.symlinks=false`). A save into it says what that file is
/// and what to do, not "Not a directory".
#[test]
fn a_save_into_a_link_placeholder_says_what_it_is() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("set");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("set.toml"), "name = \"Test\"\n").unwrap();
    let git = |args: &[&str]| {
        let out = crate::git::command().current_dir(&root).args(args).output().unwrap();
        assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    };
    git(&["init", "-q", "--initial-branch=main"]);
    symlink("/Volumes/Art", root.join("card art")).unwrap();
    git(&["add", "-A"]);
    git(&["-c", "user.name=T", "-c", "user.email=t@t.invalid", "commit", "-q", "-m", "x"]);
    std::fs::remove_file(root.join("card art")).unwrap();
    git(&["-c", "core.symlinks=false", "checkout", "--", "card art"]);
    assert!(std::fs::symlink_metadata(root.join("card art")).unwrap().is_file(), "a placeholder");

    let err = crate::project::atomic_write_bytes(&root.join("card art/bear.png"), b"png").unwrap_err().to_string();
    assert!(err.contains("“card art”") && err.contains("small text file") && err.contains("/Volumes/Art"), "{err}");
    assert!(err.contains("link of your own") && err.contains("a folder put there stays on this computer"), "{err}");
    let err = create_dir_all(&root.join("card art/old")).unwrap_err().to_string();
    assert!(err.contains("small text file"), "{err}");

    // A plain file in the way, which the repository doesn't hold as a link.
    std::fs::write(root.join("lore"), "notes").unwrap();
    let err = crate::project::atomic_write(&root.join("lore/world.md"), "# World\n").unwrap_err().to_string();
    assert!(err.contains("“lore” is a file where a folder is needed"), "{err}");
}

/// A set the app opened is protected whatever its `set.toml` is: missing,
/// a folder, a link to nothing or to a device (a ZIP brings `card art`
/// as a link and no `set.toml` at all).
#[test]
fn a_set_the_app_opened_is_protected_whatever_its_set_toml_is() {
    for kind in ["missing", "folder", "dangling", "device"] {
        let fixture = Fixture::new();
        let set_toml = fixture.root.join("set.toml");
        std::fs::remove_file(&set_toml).unwrap();
        match kind {
            "folder" => std::fs::create_dir(&set_toml).unwrap(),
            "dangling" => symlink(fixture.root.join("nowhere.toml"), &set_toml).unwrap(),
            "device" => symlink("/dev/null", &set_toml).unwrap(),
            _ => {}
        }
        opened(&fixture.root);
        let err = crate::project::atomic_write_bytes(&fixture.art("bear.png"), b"png").unwrap_err();
        assert!(err.to_string().contains("“card art”"), "{kind}: {err}");
        assert!(!may_take(&fixture.art("old.png")), "{kind}: taken from behind the link");
        assert_eq!(fixture.outside_names(), ["keep.txt", "old.png"], "{kind}");
    }
}

/// In no opened folder, a `set.toml` that is there at all makes a set,
/// a folder or a link to nothing too.
#[test]
fn a_set_toml_that_isnt_a_file_still_makes_a_set() {
    for kind in ["folder", "dangling"] {
        let fixture = Fixture::new();
        let set_toml = fixture.root.join("set.toml");
        std::fs::remove_file(&set_toml).unwrap();
        match kind {
            "folder" => std::fs::create_dir(&set_toml).unwrap(),
            _ => symlink(fixture.root.join("nowhere.toml"), &set_toml).unwrap(),
        }
        assert!(crate::project::atomic_write_bytes(&fixture.art("bear.png"), b"png").is_err(), "{kind}");
    }
}

/// A folder looked at before its `set.toml` was made, or before a folder
/// on the way was there, is looked at again once they are.
#[test]
fn nothing_is_kept_about_a_folder_in_no_set_or_not_there_yet() {
    let fixture = Fixture::new();
    std::fs::remove_file(fixture.root.join("set.toml")).unwrap();
    let elsewhere = fixture.outside.with_file_name("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    // No set: written, and nothing remembered.
    crate::project::atomic_write(&fixture.root.join("lore/world.md"), "# World\n").unwrap();
    std::fs::write(fixture.root.join("set.toml"), "name = \"Test\"\n").unwrap();
    std::fs::remove_dir_all(fixture.root.join("lore")).unwrap();
    symlink(&elsewhere, fixture.root.join("lore")).unwrap();
    assert!(crate::project::atomic_write(&fixture.root.join("lore/world.md"), "# World\n").is_err());
    // A folder not there yet when first looked at.
    let missing = fixture.root.join("print runs");
    assert!(check(&missing.join("x.toml")).is_ok());
    symlink(&elsewhere, &missing).unwrap();
    assert!(check(&missing.join("x.toml")).is_err());
    assert_eq!(std::fs::read_dir(&elsewhere).unwrap().count(), 0);
}

/// A set kept inside another (real folders, no folder opened): the set is
/// the inner one, so the allowance the bar keeps for it (scanning the
/// inner set) is the one a write is checked against, and a link from the
/// inner set into the outer one leads out of it.
#[test]
fn a_set_inside_another_is_its_own_set() {
    let fixture = Fixture::new();
    let inner = fixture.root.join("inspiration/their-set");
    std::fs::create_dir_all(inner.join("card")).unwrap();
    std::fs::write(inner.join("set.toml"), "name = \"Theirs\"\n").unwrap();
    let theirs = fixture.outside.with_file_name("their art");
    std::fs::create_dir_all(&theirs).unwrap();
    symlink(&theirs, inner.join("card art")).unwrap();
    symlink(fixture.root.join("card"), inner.join("outer cards")).unwrap();

    let links: Vec<String> = outside_links(&inner).into_iter().map(|link| link.key.link).collect();
    assert_eq!(links, ["card art", "outer cards"], "the bar's look over the inner set");
    assert!(
        crate::project::atomic_write(&inner.join("outer cards/x.toml"), "name = \"X\"\n").is_err(),
        "into the outer set"
    );
    for link in outside_links(&inner) {
        allow(link.key);
    }
    crate::project::atomic_write_bytes(&inner.join("card art/a.png"), b"png").unwrap();
    crate::project::atomic_write(&inner.join("outer cards/x.toml"), "name = \"X\"\n").unwrap();
    assert!(theirs.join("a.png").is_file() && fixture.root.join("card/x.toml").is_file());
}

/// A stray `set.toml` higher up (a folder of sets opened by mistake once)
/// doesn't make every link of a set below it into that folder fine.
#[test]
fn a_stray_set_toml_higher_up_allows_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let sets = dir.path().join("MTG Sets");
    let (set, private) = (sets.join("Theirs"), sets.join("Mine/private"));
    std::fs::create_dir_all(set.join("card")).unwrap();
    std::fs::create_dir_all(&private).unwrap();
    std::fs::write(sets.join("set.toml"), "").unwrap();
    std::fs::write(set.join("set.toml"), "name = \"Theirs\"\n").unwrap();
    symlink(&private, set.join("card art")).unwrap();
    let err = crate::project::atomic_write_bytes(&set.join("card art/x.png"), b"png").unwrap_err();
    assert!(err.to_string().contains("“card art”"), "{err}");
    assert_eq!(std::fs::read_dir(&private).unwrap().count(), 0);
}

/// What was found about a folder is kept only a moment: a folder that
/// becomes a link with nobody telling (the watcher lost track, a `git
/// pull` while the set was closed) is a link again by the next save.
#[test]
fn a_folder_that_turns_into_a_link_unseen_is_a_link_again_soon() {
    let fixture = Fixture::new();
    opened(&fixture.root);
    std::fs::create_dir_all(fixture.root.join("lore")).unwrap();
    crate::project::atomic_write(&fixture.root.join("lore/world.md"), "# World\n").unwrap();
    std::fs::remove_dir_all(fixture.root.join("lore")).unwrap();
    symlink(&fixture.outside, fixture.root.join("lore")).unwrap();
    std::thread::sleep(CACHE_LIFE + std::time::Duration::from_millis(50));
    assert!(crate::project::atomic_write(&fixture.root.join("lore/world.md"), "# World\n").is_err());
    assert!(!fixture.outside.join("world.md").exists());
    // Opening the set again forgets at once.
    std::fs::create_dir_all(fixture.root.join("print runs")).unwrap();
    crate::project::atomic_write(&fixture.root.join("print runs/a.toml"), "x = 1\n").unwrap();
    std::fs::remove_dir_all(fixture.root.join("print runs")).unwrap();
    symlink(&fixture.outside, fixture.root.join("print runs")).unwrap();
    opened(&fixture.root);
    assert!(crate::project::atomic_write(&fixture.root.join("print runs/a.toml"), "x = 1\n").is_err());
}

/// The agent's copy of another card's art (`art_versions::own_copy`,
/// which `agent::apply_files::own_art` writes into `card art/`) never
/// starts from a file that is itself a link out of the set, `card art`
/// a real folder: a private image behind `card art/goblin.png` never
/// lands in the set, from where a sync would push it.
#[test]
fn the_agents_art_copy_never_takes_a_file_linked_from_outside() {
    let fixture = Fixture::new();
    std::fs::remove_file(fixture.root.join("card art")).unwrap();
    std::fs::create_dir_all(fixture.root.join("card art")).unwrap();
    let private = fixture.outside.join("private.png");
    png(&private);
    symlink(&private, fixture.root.join("card art/goblin.png")).unwrap();
    png(&fixture.root.join("card art/wolf.png"));
    let card = |art: &str| crate::Card { art: Some(art.into()), ..crate::Card::named("Goblin Variant") };
    assert_eq!(crate::art_versions::own_copy(&fixture.root, &card("card art/goblin.png"), None), None);
    assert!(crate::art_versions::own_copy(&fixture.root, &card("card art/wolf.png"), None).is_some());
    // Allowed, the link's image is copied as any other.
    allow(taking_through(&fixture.root.join("card art/goblin.png")).unwrap().key);
    assert!(crate::art_versions::own_copy(&fixture.root, &card("card art/goblin.png"), None).is_some());
}

/// A path with `..` in it: back out of a real folder of the set it is
/// looked at as the folder it reaches (so `card/../card art` is `card
/// art`, a link out); out of the set, or back past a link, it is refused.
#[test]
fn a_path_with_dot_dot_is_looked_at_where_it_goes_or_refused() {
    let fixture = Fixture::new();
    opened(&fixture.root);
    let up = fixture.root.join("card/../card art/x.png");
    assert!(crate::project::atomic_write_bytes(&up, b"png").is_err());
    assert!(!may_take(&fixture.root.join("card/../card art/old.png")));
    assert!(crate::project::atomic_write(&fixture.root.join("card/../card/wolf.toml"), "name = \"Wolf\"\n").is_ok());
    let out = fixture.root.join("../escaped.txt");
    let err = crate::project::atomic_write(&out, "x").unwrap_err();
    assert!(err.to_string().contains(".."), "{err}");
    assert!(!fixture.root.parent().unwrap().join("escaped.txt").exists());
    assert_eq!(fixture.outside_names(), ["keep.txt", "old.png"]);
}

/// An allowance is kept as the bar lists the link, by its name on disk;
/// a write reaching it spelled otherwise (another case, the other Unicode
/// form, through a link inside the set to its folder) is the same link.
#[cfg(target_os = "macos")]
#[test]
fn an_allowed_link_is_the_same_however_a_path_spells_it() {
    let fixture = Fixture::new();
    let (nfd, nfc) = ("Ba\u{308}r", "B\u{e4}r");
    std::fs::create_dir_all(fixture.root.join("b")).unwrap();
    let elsewhere = fixture.outside.with_file_name("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    symlink(&elsewhere, fixture.root.join("b").join(nfd)).unwrap();
    symlink(fixture.root.join("b"), fixture.root.join("a")).unwrap();
    let links: Vec<String> = outside_links(&fixture.root).into_iter().map(|link| link.key.link).collect();
    assert_eq!(links, [format!("b/{nfd}"), "card art".to_string()]);
    for link in outside_links(&fixture.root) {
        allow(link.key);
    }
    crate::project::atomic_write_bytes(&fixture.root.join("Card Art/x.png"), b"png").unwrap();
    crate::project::atomic_write_bytes(&fixture.root.join("a").join(nfc).join("y.png"), b"png").unwrap();
    assert!(fixture.outside.join("x.png").is_file() && elsewhere.join("y.png").is_file());
}

/// An allowance is for that set's folder and that target, not their
/// paths: another set unpacked at the same path with a link of the same
/// name to the same path, or another folder put at the target's path (a
/// disk mounted under the same name), asks again.
#[test]
fn an_allowance_is_for_the_folders_themselves_not_their_paths() {
    let fixture = Fixture::new();
    allow(outside_links(&fixture.root).remove(0).key);
    crate::project::atomic_write_bytes(&fixture.art("a.png"), b"png").unwrap();

    // Another folder where the target was.
    std::fs::rename(&fixture.outside, fixture.outside.with_file_name("moved away")).unwrap();
    std::fs::create_dir_all(&fixture.outside).unwrap();
    forget(&fixture.root);
    assert!(crate::project::atomic_write_bytes(&fixture.art("b.png"), b"png").is_err(), "another target folder");
    allow(outside_links(&fixture.root).remove(0).key);

    // Another set at the same path, the same link.
    std::fs::rename(&fixture.root, fixture.root.with_file_name("old set")).unwrap();
    std::fs::create_dir_all(&fixture.root).unwrap();
    std::fs::write(fixture.root.join("set.toml"), "name = \"Other\"\n").unwrap();
    symlink(&fixture.outside, fixture.root.join("card art")).unwrap();
    forget(&fixture.root);
    assert!(crate::project::atomic_write_bytes(&fixture.art("c.png"), b"png").is_err(), "another set folder");
    assert_eq!(std::fs::read_dir(&fixture.outside).unwrap().count(), 0);
}

/// A link's name is the set author's: one with a right-to-left override,
/// or a line break and words that pose as a harmless target, is shown
/// written out, its real target first.
#[test]
fn a_links_name_cant_pose_as_another_target() {
    let fixture = Fixture::new();
    // `∕` (U+2215) looks like `/`, which a name can't hold.
    let name = "x\u{202e}gnp.txt” leads to \u{2215}Volumes\u{2215}Art\nand";
    symlink(&fixture.outside, fixture.root.join(name)).unwrap();
    let link = outside_links(&fixture.root).into_iter().find(|link| link.key.link.starts_with('x')).unwrap();
    let real = crate::platform::canonical(&fixture.outside).unwrap().to_string_lossy().into_owned();
    for text in [link.row(), link.refusal()] {
        assert!(!text.contains('\u{202e}') && !text.contains('\n'), "{text:?}");
        assert!(text.contains("\\u{202e}") && text.contains("\\u{000a}"), "{text:?}");
        assert!(text.contains(&real), "{text:?}");
    }
    assert!(link.row().starts_with(&real), "the real target first");
    assert!(shown(&"a".repeat(500)).chars().count() <= 201);
}

/// The set-symbol migration with the template behind a link nobody
/// allowed: refused before anything moves, the template's own symbol
/// and the old one both where they were.
#[test]
fn the_set_symbol_migration_moves_nothing_through_a_link_nobody_allowed() {
    let fixture = Fixture::new();
    let template = fixture.outside.with_file_name("their template");
    std::fs::create_dir_all(template.join("set-symbol")).unwrap();
    std::fs::write(template.join("set-symbol/symbol.svg"), "<svg id=\"theirs\"/>").unwrap();
    symlink(&template, fixture.root.join("template")).unwrap();
    std::fs::write(fixture.root.join("mine.svg"), "<svg id=\"mine\"/>").unwrap();
    std::fs::write(fixture.root.join("set.toml"), "name = \"Test\"\nsymbol = \"mine.svg\"\n").unwrap();
    assert!(crate::set_symbol::migrate(&fixture.root).is_err());
    assert_eq!(std::fs::read_to_string(template.join("set-symbol/symbol.svg")).unwrap(), "<svg id=\"theirs\"/>");
    assert!(fixture.root.join("mine.svg").is_file());
    assert!(std::fs::read_to_string(fixture.root.join("set.toml")).unwrap().contains("symbol = \"mine.svg\""));
}

/// A request names what it left out from the set's last look, kept until
/// the watcher (or the set opening again) says a link came or went.
#[test]
fn the_last_look_over_a_set_is_reused_until_forgotten() {
    let fixture = Fixture::new();
    assert_eq!(outside_links(&fixture.root).len(), 1);
    symlink(&fixture.outside, fixture.root.join("lore")).unwrap();
    assert_eq!(known_outside_links(&fixture.root).len(), 1, "the last look, not a new one");
    forget(&fixture.root.join("lore"));
    assert_eq!(known_outside_links(&fixture.root).len(), 2);
}

/// A file that is itself a link out of the set nobody allowed (`notes.md`
/// to a private file): a save of it, holding what was read through it
/// (the editor's text, the agent's edit), is refused, and the link and
/// the private file are left as they were. Once allowed, a save writes
/// through to where it leads and the link stays a link.
#[test]
fn a_save_never_replaces_a_link_out_nobody_allowed_with_what_it_read() {
    let fixture = Fixture::new();
    opened(&fixture.root);
    let private = fixture.outside.join("private.txt");
    std::fs::write(&private, "token = SECRET\n").unwrap();
    let notes = fixture.root.join("notes.md");
    symlink(&private, &notes).unwrap();
    let edited = format!("{}- Keep it short.\n", std::fs::read_to_string(&notes).unwrap());
    let err = crate::project::atomic_write(&notes, &edited).unwrap_err().to_string();
    assert!(err.contains("“notes.md”") && err.contains("outside the set"), "{err}");
    assert!(std::fs::symlink_metadata(&notes).unwrap().is_symlink(), "still a link: nothing put into the set");
    assert_eq!(std::fs::read_to_string(&private).unwrap(), "token = SECRET\n");
    let real = crate::platform::canonical(&fixture.root).unwrap();
    assert!(refused_in(&real).1.iter().any(|link| link.key.link == "notes.md"), "the bar shows it again");
    assert!(check_take(&notes).is_err(), "nor is it copied elsewhere in the set");

    allow(taking_through(&notes).unwrap().key);
    crate::project::atomic_write(&notes, &edited).unwrap();
    assert!(std::fs::symlink_metadata(&notes).unwrap().is_symlink(), "allowed: the link stays");
    assert_eq!(std::fs::read_to_string(&private).unwrap(), edited, "written through to where it leads");
    assert_eq!(std::fs::read_dir(&fixture.outside).unwrap().count(), 3, "no temporary file left there");
}

/// A migration that moves part of `set.toml` into a file of its own
/// (the goals) moves nothing out of a `set.toml` that is a link nobody
/// allowed.
#[test]
fn a_migration_moves_nothing_from_behind_a_link_nobody_allowed() {
    let fixture = Fixture::new();
    let theirs = fixture.outside.join("their-set.toml");
    std::fs::write(&theirs, "name = \"Theirs\"\n[targets]\nsize = 101\n").unwrap();
    std::fs::remove_file(fixture.root.join("set.toml")).unwrap();
    symlink(&theirs, fixture.root.join("set.toml")).unwrap();
    opened(&fixture.root);
    assert!(crate::goals::migrate(&fixture.root).is_err());
    assert!(!fixture.root.join(crate::goals::GOALS_FILE).exists());
    assert!(std::fs::read_to_string(&theirs).unwrap().contains("size = 101"));
}

/// `id` with its device number changed, as when its disk is mounted
/// again (16777245 one day, 16777247 the next).
fn remounted(id: &Option<String>) -> Option<String> {
    let id = id.as_deref().expect("an identity");
    let (device, rest) = id.split_once(':').unwrap();
    Some(format!("{}:{rest}", device.parse::<u64>().unwrap() + 2))
}

/// An allowance survives the disk being mounted again: the device number
/// changes, the volume's UUID and the inodes don't. One for another volume
/// by the same name (another UUID), its inodes the same, isn't taken for
/// it; one kept before UUIDs were matches while the device is the same.
#[cfg(target_os = "macos")]
#[test]
fn an_allowance_survives_its_disk_being_mounted_again() {
    let fixture = Fixture::new();
    let now = outside_links(&fixture.root).remove(0).key;
    assert_eq!(now.set_id.as_deref().unwrap().split(':').count(), 3, "with the volume's UUID: {:?}", now.set_id);
    let mounted_again = Allowed {
        set_id: remounted(&now.set_id),
        target_id: remounted(&now.target_id),
        holder_id: remounted(&now.holder_id),
        ..now.clone()
    };
    assert!(mounted_again.matches(&now), "the same folders, mounted again");
    let other_volume = |id: &Option<String>| id.as_deref().map(|id| format!("{}FF", &id[..id.len() - 2]));
    let another = Allowed { target_id: other_volume(&now.target_id), ..now.clone() };
    assert!(!another.matches(&now), "another volume by the same name");
    let before_uuids = |id: &Option<String>| id.as_deref().map(|id| id.rsplit_once(':').unwrap().0.to_string());
    let kept_before =
        Allowed { set_id: before_uuids(&now.set_id), target_id: before_uuids(&now.target_id), ..now.clone() };
    assert!(kept_before.matches(&now), "kept before UUIDs, the device the same");
    assert!(!Allowed { target_id: remounted(&kept_before.target_id), ..kept_before }.matches(&now));

    allow(mounted_again);
    forget(&fixture.root);
    crate::project::atomic_write_bytes(&fixture.art("bear.png"), b"png").expect("still allowed");
}

/// Allowing a link again (after its disk was mounted again, the bar asked
/// again) replaces what was allowed for the same set, link and target,
/// rather than keeping one more allowance each time.
#[test]
fn allowing_again_replaces_what_was_allowed() {
    let fixture = Fixture::new();
    let now = outside_links(&fixture.root).remove(0).key;
    let old = Allowed { set_id: Some("1:2".into()), target_id: Some("1:3".into()), ..now.clone() };
    allow(old);
    allow(now.clone());
    allow(now.clone());
    let kept: Vec<Allowed> = allowed().into_iter().filter(|kept| kept.set == now.set).collect();
    assert_eq!(kept, [now]);
}

/// A link allowed before that doesn't match now says so in the bar: where
/// it led when allowed, or that a folder isn't the one allowed then.
#[test]
fn the_bar_says_when_an_allowance_stopped_matching() {
    let fixture = Fixture::new();
    let link = outside_links(&fixture.root).remove(0);
    assert!(!link.row().contains("allowed before"), "{}", link.row());
    allow(Allowed { target: PathBuf::from("/Volumes/Art/Old library"), ..link.key.clone() });
    let row = link.row();
    assert!(row.contains("allowed before, when it led to /Volumes/Art/Old library"), "{row}");
    allow(Allowed { target_id: Some("1:2".into()), ..link.key.clone() });
    let row = link.row();
    assert!(
        row.contains("(allowed before, but the folder it leads to isn't the one allowed then: another folder"),
        "{row}"
    );
    allow(link.key.clone());
    assert!(link.is_allowed() && !link.row().contains("allowed before"));
}

/// A disk image mounted, put away and mounted again with another image
/// mounted in between, so its device number changes: the identity of a
/// folder on it is the same. Run by hand (`--ignored`): it mounts disk
/// images, with `hdiutil`, and puts them away after.
#[cfg(target_os = "macos")]
#[test]
#[ignore]
fn an_identity_survives_a_real_remount() {
    struct Mounted(PathBuf);
    impl Drop for Mounted {
        fn drop(&mut self) {
            let _ = std::process::Command::new("hdiutil").args(["detach", "-quiet", "-force"]).arg(&self.0).status();
        }
    }
    let hdiutil = |args: &[&std::ffi::OsStr]| {
        assert!(std::process::Command::new("hdiutil").args(args).status().unwrap().success(), "hdiutil {args:?}");
    };
    let dir = tempfile::tempdir().unwrap();
    let image = |name: &str| {
        let path = dir.path().join(format!("{name}.dmg"));
        hdiutil(&[
            "create".as_ref(),
            "-quiet".as_ref(),
            "-size".as_ref(),
            "4m".as_ref(),
            "-fs".as_ref(),
            "APFS".as_ref(),
            "-volname".as_ref(),
            name.as_ref(),
            path.as_os_str(),
        ]);
        path
    };
    let mount = |image: &Path, at: &str| {
        let point = dir.path().join(at);
        std::fs::create_dir_all(&point).unwrap();
        hdiutil(&[
            "attach".as_ref(),
            "-quiet".as_ref(),
            "-nobrowse".as_ref(),
            "-mountpoint".as_ref(),
            point.as_os_str(),
            image.as_os_str(),
        ]);
        Mounted(point)
    };
    let (art, other) = (image("Art"), image("Other"));
    let first = mount(&art, "art");
    std::fs::create_dir(first.0.join("library")).unwrap();
    let before = identity(&first.0.join("library")).unwrap();
    drop(first);
    let _between = mount(&other, "other");
    let again = mount(&art, "art");
    let after = identity(&again.0.join("library")).unwrap();
    let device = |id: &str| id.split(':').next().unwrap().to_string();
    eprintln!("before {before}, after {after}");
    assert_ne!(device(&before), device(&after), "the device number changed");
    assert!(same_thing(&before, &after), "{before} and {after} are the same folder");
}

/// A set the app opened is the set however a path spells it: through a
/// link to its folder (as a relative path or another case would differ
/// from how it was opened too). Without a `set.toml` nothing else makes it
/// a set, so a path spelled otherwise was in no set: written through its
/// link out. A link from it into another set the app opened stays a link
/// out of it.
#[test]
fn a_set_the_app_opened_is_known_however_a_path_spells_it() {
    let fixture = Fixture::new();
    std::fs::remove_file(fixture.root.join("set.toml")).unwrap();
    opened(&fixture.root);
    let alias = fixture.root.with_file_name("alias");
    symlink(&fixture.root, &alias).unwrap();
    let through_alias = alias.join("card art/bear.png");
    assert!(crate::project::atomic_write_bytes(&through_alias, b"png").is_err(), "written through the link");
    assert!(crate::project::atomic_write_bytes(&alias.join("card/wolf.toml"), b"name = \"Wolf\"\n").is_ok());

    // The folder `card art` leads to, opened too: still a link out of this set.
    opened(&fixture.outside);
    forget(&alias);
    assert!(crate::project::atomic_write_bytes(&through_alias, b"png").is_err(), "through a link into another set");
    assert_eq!(fixture.outside_names(), ["keep.txt", "old.png"]);
}

/// A `..` after a folder not there yet climbs: `new/../../library` made
/// with `create_dir_all` makes `new` and then follows the `..`s out of the
/// set, into someone's folder beside it. The walk said "inside" at the
/// first folder not there, and looked no further.
#[test]
fn a_dot_dot_after_a_folder_not_there_yet_climbs() {
    let fixture = Fixture::new();
    opened(&fixture.root);
    let out = fixture.root.join("card/new/../../../library/planted");
    let err = create_dir_all(&out).expect_err("made through the ..s");
    assert!(err.to_string().contains(".."), "{err}");
    assert_eq!(fixture.outside_names(), ["keep.txt", "old.png"]);
    assert!(!fixture.root.join("card/new").exists(), "nothing made on the way");
    create_dir_all(&fixture.root.join("card/new/deeper")).expect("a new folder in the set");
    crate::project::atomic_write(&fixture.root.join("card/newer/../wolf.toml"), "x").expect_err("after a new folder");
}

/// A set whose `notes.md` links to `notes.md` in a folder of someone's
/// beside it, allowed; (the link, the file).
fn allowed_file_link(fixture: &Fixture) -> (PathBuf, PathBuf) {
    opened(&fixture.root);
    let file = fixture.outside.join("notes.md");
    std::fs::write(&file, "# Notes\n").unwrap();
    let notes = fixture.root.join("notes.md");
    symlink(&file, &notes).unwrap();
    allow(taking_through(&notes).unwrap().key);
    (notes, file)
}

/// The app's save writes a new file and renames it over the old (a new
/// inode): an allowance for a link to a file stays after it, however many
/// saves later, once what was found about the link is forgotten (after
/// [`CACHE_LIFE`], or when the watcher sees the change). It was kept by the
/// file's own inode, so the second save after the cache was refused.
#[test]
fn an_allowed_link_to_a_file_stays_allowed_after_it_is_saved() {
    let fixture = Fixture::new();
    let (notes, file) = allowed_file_link(&fixture);
    for n in 1..=3 {
        forget(&fixture.root);
        let text = format!("# Notes\n- Save {n}\n");
        crate::project::atomic_write(&notes, &text).unwrap_or_else(|err| panic!("save {n}: {err}"));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
        assert!(std::fs::symlink_metadata(&notes).unwrap().is_symlink(), "still a link");
    }
    forget(&fixture.root);
    assert!(may_take(&notes) && check_take(&notes).is_ok(), "still taken");
    let link = outside_links(&fixture.root).into_iter().find(|link| link.key.link == "notes.md").unwrap();
    assert!(link.is_allowed(), "still allowed");
    assert!(!link.row().contains("allowed before"), "{}", link.row());
}

/// Another program's save does the same (vim, VS Code: a new file renamed
/// over the old): still allowed.
#[test]
fn an_allowed_link_to_a_file_stays_allowed_when_another_program_saves_it() {
    let fixture = Fixture::new();
    let (notes, file) = allowed_file_link(&fixture);
    let swap = fixture.outside.join(".notes.md.swp");
    std::fs::write(&swap, "# Notes\n- From another editor\n").unwrap();
    std::fs::rename(&swap, &file).unwrap();
    forget(&fixture.root);
    assert!(may_take(&notes));
    crate::project::atomic_write(&notes, "# Notes\n- And the app\n").unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "# Notes\n- And the app\n");
}

/// What an allowance for a link to a file still holds to: the folder the
/// file is in (another folder put at its path asks again, saying so), and
/// a file (a folder put in its place asks again, saying so). A link to a
/// folder still asks again when the folder is replaced by another
/// ([`an_allowance_is_for_the_folders_themselves_not_their_paths`]).
#[test]
fn an_allowance_for_a_file_link_holds_to_the_folder_it_is_in() {
    let fixture = Fixture::new();
    let (notes, file) = allowed_file_link(&fixture);
    // A folder where the file was.
    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir(&file).unwrap();
    forget(&fixture.root);
    assert!(!may_take(&notes), "a folder in the file's place");
    let row = outside_links(&fixture.root).into_iter().find(|link| link.key.link == "notes.md").unwrap().row();
    assert!(
        row.contains("“notes.md”") && row.contains("(allowed before, when a file was there; a folder is there now)"),
        "{row}"
    );
    std::fs::remove_dir(&file).unwrap();

    // Another folder where the file's folder was, with a file of that name.
    std::fs::rename(&fixture.outside, fixture.outside.with_file_name("moved away")).unwrap();
    std::fs::create_dir(&fixture.outside).unwrap();
    std::fs::write(&file, "# Someone else's\n").unwrap();
    forget(&fixture.root);
    assert!(crate::project::atomic_write(&notes, "# Notes\n").is_err(), "another folder");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "# Someone else's\n");
    let row = outside_links(&fixture.root).into_iter().find(|link| link.key.link == "notes.md").unwrap().row();
    assert!(row.contains("(allowed before, but the folder holding it isn't the one allowed then"), "{row}");
}

/// An allowance kept by a file's own inode (as they were kept until this
/// change) still holds after the file is saved, while the file is on the
/// same disk: nobody has to allow it again.
#[test]
fn an_allowance_kept_by_the_files_own_inode_still_holds() {
    let fixture = Fixture::new();
    let (notes, file) = allowed_file_link(&fixture);
    let now = folder_leaving(&notes).unwrap().key;
    let kept = Allowed { target_id: identity(&file), holder_id: None, ..now.clone() };
    allow(kept.clone());
    crate::project::atomic_write(&notes, "# Notes\n- Saved\n").unwrap();
    forget(&fixture.root);
    crate::project::atomic_write(&notes, "# Notes\n- Saved again\n").expect("still allowed");
    assert!(may_take(&notes));
    let elsewhere = Allowed { target_id: Some("1:2:AAAA".into()), ..kept };
    assert!(!elsewhere.matches(&folder_leaving(&notes).unwrap().key), "another disk");
}
