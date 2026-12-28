//! A set that brings a link out of its folder: named in a banner when it
//! opens, nothing written through it until the person allows it there.
#![cfg(unix)]

use std::os::unix::fs::symlink;

use std::path::{Path, PathBuf};

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{Entity, TestAppContext, VisualTestContext};

use super::super::Workspace;
use super::super::tests::workspace;
use crate::card_tab::SaveState;

/// A set in its own folder whose `card/shared` links to a folder of
/// someone's beside it, holding `bear.toml`; (the set, the folder).
fn set_with_a_link(dir: &Path) -> (PathBuf, PathBuf) {
    let root = dir.join("linked set");
    let outside = dir.join("someone's cards");
    std::fs::create_dir_all(root.join("card")).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(root.join("set.toml"), "name = \"Linked\"\ncode = \"LNK\"\n").unwrap();
    std::fs::write(outside.join("bear.toml"), "name = \"Bear\"\n").unwrap();
    symlink(&outside, root.join("card/shared")).unwrap();
    (card::platform::canonical(&root).unwrap(), card::platform::canonical(&outside).unwrap())
}

fn shown(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Vec<(String, PathBuf)> {
    workspace.read_with(cx, |this, cx| {
        this.outside_links_shown(cx).into_iter().map(|link| (link.key.link, link.key.target)).collect()
    })
}

/// Opens the set at `root` in `workspace`'s window, without a watcher (its
/// thread would wake the test's scheduler).
fn open(workspace: &Entity<Workspace>, root: &Path, cx: &mut VisualTestContext) {
    workspace.update_in(cx, |this, window, cx| this.switch_to(root.to_path_buf(), window, cx));
    workspace.update(cx, |this, _| {
        this._watcher = None;
        this._watch_task = None;
    });
    cx.run_until_parked();
}

#[gpui_kit::test]
fn a_link_out_of_the_set_is_named_when_it_opens_and_allow_lets_the_next_save_through(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["alpha"], cx);
    assert_eq!(shown(&workspace, cx), [], "a set without links asks nothing");
    let elsewhere = tempfile::tempdir().unwrap();
    let (root, outside) = set_with_a_link(elsewhere.path());
    open(&workspace, &root, cx);
    assert_eq!(workspace.read_with(cx, |this, cx| this.root(cx)), root);
    assert_eq!(shown(&workspace, cx), [("card/shared".to_string(), outside.clone())]);

    // Editing the card behind the link: the save fails, saying why.
    let bear = root.join("card/shared/bear.toml");
    workspace.update_in(cx, |this, window, cx| this.open_path(bear.clone(), window, cx));
    cx.run_until_parked();
    let tab = workspace.read_with(cx, |this, cx| this.card_tab_for(&bear, cx)).expect("the card's tab");
    let edited = "name = \"Bear\"\npower = \"2\"\n";
    tab.update_in(cx, |tab, window, cx| tab.set_text(edited, window, cx));
    workspace.update(cx, |this, cx| this.write_all(cx));
    cx.run_until_parked();
    let state = tab.read_with(cx, |tab, _| tab.save_state().clone());
    let SaveState::Failed(err) = state else { panic!("saved through the link: {state:?}") };
    assert!(err.contains("“card/shared”") && err.contains("outside the set"), "{err}");
    assert_eq!(std::fs::read_to_string(outside.join("bear.toml")).unwrap(), "name = \"Bear\"\n");
    // Nor is its text sent with an art request.
    let art = workspace
        .update_in(cx, |this, window, cx| this.generate_face_art_with(&bear, 0, 1, Default::default(), window, cx));
    let err = format!("{:#}", art.expect_err("an art request for the card behind the link"));
    assert!(err.contains("“card/shared”") && err.contains("sent"), "{err}");

    // Allow: kept in the settings, gone from the banner, and the next save
    // goes through.
    workspace.update(cx, |this, cx| this.allow_link(0, cx));
    assert_eq!(shown(&workspace, cx), []);
    let kept = crate::settings::settings_file().map(|file| std::fs::read_to_string(file).unwrap_or_default());
    if let Some(kept) = kept {
        let allowed = crate::settings::links::parse(&kept);
        assert!(allowed.iter().any(|link| link.set == root && link.link == "card/shared"), "{kept}");
    }
    tab.update_in(cx, |tab, window, cx| tab.set_text(edited, window, cx));
    workspace.update(cx, |this, cx| this.write_all(cx));
    cx.run_until_parked();
    assert_eq!(std::fs::read_to_string(outside.join("bear.toml")).unwrap(), edited);
}

#[gpui_kit::test]
fn a_link_that_appears_or_is_pointed_elsewhere_is_asked_about(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["alpha"], cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    let elsewhere = tempfile::tempdir().unwrap();
    let (first, second) = (elsewhere.path().join("first"), elsewhere.path().join("second"));
    std::fs::create_dir_all(&first).unwrap();
    std::fs::create_dir_all(&second).unwrap();
    let changed = |cx: &mut VisualTestContext| {
        workspace.update_in(cx, |this, window, cx| {
            this.files_changed([root.join("card art")].into_iter().collect(), window, cx)
        });
        cx.run_until_parked();
    };
    symlink(&first, root.join("card art")).unwrap();
    changed(cx);
    let first = card::platform::canonical(&first).unwrap();
    assert_eq!(shown(&workspace, cx), [("card art".to_string(), first)]);
    workspace.update(cx, |this, cx| this.allow_link(0, cx));
    card::project::atomic_write_bytes(&root.join("card art/a.png"), b"png").unwrap();

    std::fs::remove_file(root.join("card art")).unwrap();
    symlink(&second, root.join("card art")).unwrap();
    changed(cx);
    let second = card::platform::canonical(&second).unwrap();
    assert_eq!(shown(&workspace, cx), [("card art".to_string(), second.clone())], "pointed elsewhere: asked again");
    assert!(card::project::atomic_write_bytes(&root.join("card art/b.png"), b"png").is_err());
    assert!(!second.join("b.png").exists());
}

/// Not Now puts the bar away, but it comes back when a write through the
/// link is refused, and when the set is opened again; a refusal says
/// where to allow it.
#[gpui_kit::test]
fn the_bar_put_away_comes_back_when_a_write_is_refused_or_the_set_opens(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["alpha"], cx);
    let first = workspace.read_with(cx, |this, cx| this.root(cx));
    let elsewhere = tempfile::tempdir().unwrap();
    let (root, _) = set_with_a_link(elsewhere.path());
    open(&workspace, &root, cx);
    let bar = |cx: &mut VisualTestContext| workspace.update(cx, |this, cx| this.render_links_banner(cx).is_some());
    assert!(bar(cx));
    workspace.update(cx, |this, cx| this.put_links_away(cx));
    assert!(!bar(cx), "put away");

    let err = card::project::atomic_write(&root.join("card/shared/wolf.toml"), "name = \"Wolf\"\n").unwrap_err();
    assert!(err.to_string().contains("bar about the set's links at the bottom of the set's window"), "{err}");
    assert!(bar(cx), "back: a write through the link was refused");

    workspace.update(cx, |this, cx| this.put_links_away(cx));
    assert!(!bar(cx));
    open(&workspace, &first, cx);
    open(&workspace, &root, cx);
    assert!(bar(cx), "back: the set was opened again");
}

/// A folder without a `set.toml` (a ZIP that brings only cards and a link)
/// opens as a set and is protected as one: the bar names its link, and a
/// save through it is refused.
#[gpui_kit::test]
fn a_folder_opened_without_a_set_toml_is_protected_as_a_set(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["alpha"], cx);
    let elsewhere = tempfile::tempdir().unwrap();
    let (root, outside) = set_with_a_link(elsewhere.path());
    std::fs::remove_file(root.join("set.toml")).unwrap();
    open(&workspace, &root, cx);
    assert_eq!(shown(&workspace, cx), [("card/shared".to_string(), outside.clone())]);
    let err = card::project::atomic_write(&root.join("card/shared/bear.toml"), "name = \"Bear\"\npower = \"9\"\n");
    assert!(err.unwrap_err().to_string().contains("“card/shared”"));
    assert_eq!(std::fs::read_to_string(outside.join("bear.toml")).unwrap(), "name = \"Bear\"\n");
}

/// The watcher lost track (it reports the set's whole folder then): what
/// was found about its folders is forgotten at once, so a folder that
/// became a link meanwhile is refused at the next save.
#[gpui_kit::test]
fn a_watcher_that_lost_track_makes_the_set_look_again(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["alpha"], cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    let elsewhere = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(root.join("lore")).unwrap();
    card::project::atomic_write(&root.join("lore/world.md"), "# World\n").unwrap();
    std::fs::remove_dir_all(root.join("lore")).unwrap();
    symlink(elsewhere.path(), root.join("lore")).unwrap();
    workspace.update_in(cx, |this, window, cx| this.files_changed([root.clone()].into_iter().collect(), window, cx));
    cx.run_until_parked();
    assert!(card::project::atomic_write(&root.join("lore/world.md"), "# World\n").is_err());
    assert_eq!(std::fs::read_dir(elsewhere.path()).unwrap().count(), 0);
}

/// A card whose file is a link out of the set nobody allowed, opened in
/// the editor and edited: shown as it is, but the save is refused and the
/// link stays, so the outside file never lands in the set (from where the
/// history would record it and a sync push it).
#[gpui_kit::test]
fn the_editor_never_saves_a_linked_file_into_the_set(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["alpha"], cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    let elsewhere = tempfile::tempdir().unwrap();
    let private = elsewhere.path().join("bear.toml");
    std::fs::write(&private, "name = \"Bear\"\nrules_text = \"SECRET\"\n").unwrap();
    let bear = root.join("card/bear.toml");
    symlink(&private, &bear).unwrap();
    workspace.update_in(cx, |this, window, cx| this.open_path(bear.clone(), window, cx));
    cx.run_until_parked();
    let tab = workspace.read_with(cx, |this, cx| this.card_tab_for(&bear, cx)).expect("the card's tab");
    assert!(tab.read_with(cx, |tab, cx| tab.shown_text(cx)).contains("SECRET"), "shown as it is");
    tab.update_in(cx, |tab, window, cx| {
        tab.set_text("name = \"Bear\"\nrules_text = \"SECRET\"\npower = \"2\"\n", window, cx)
    });
    workspace.update(cx, |this, cx| this.write_all(cx));
    cx.run_until_parked();
    let state = tab.read_with(cx, |tab, _| tab.save_state().clone());
    let SaveState::Failed(err) = state else { panic!("saved into the set: {state:?}") };
    assert!(err.contains("“card/bear.toml”") && err.contains("outside the set"), "{err}");
    assert!(std::fs::symlink_metadata(&bear).unwrap().is_symlink());
    assert_eq!(std::fs::read_to_string(&private).unwrap(), "name = \"Bear\"\nrules_text = \"SECRET\"\n");
    assert!(shown(&workspace, cx).iter().any(|(link, _)| link == "card/bear.toml"), "the bar names it");
}

/// A named pipe at `path` and a thread that counts how often it is opened
/// to read: each open waits for a writer, which the thread is, so a reader
/// gets an empty file rather than waiting for ever (the window would).
struct Pipe {
    path: PathBuf,
    done: std::sync::Arc<std::sync::atomic::AtomicBool>,
    opens: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    writer: std::thread::JoinHandle<()>,
}

impl Pipe {
    fn new(path: PathBuf) -> Self {
        use std::sync::atomic::Ordering;
        assert!(std::process::Command::new("mkfifo").arg(&path).status().unwrap().success());
        let (done, opens): (
            std::sync::Arc<std::sync::atomic::AtomicBool>,
            std::sync::Arc<std::sync::atomic::AtomicUsize>,
        ) = Default::default();
        let writer = std::thread::spawn({
            let (path, done, opens) = (path.clone(), std::sync::Arc::clone(&done), std::sync::Arc::clone(&opens));
            move || {
                use std::os::unix::fs::FileTypeExt as _;
                loop {
                    let opened = std::fs::OpenOptions::new().write(true).open(&path);
                    let still_a_pipe =
                        opened.as_ref().is_ok_and(|file| file.metadata().is_ok_and(|meta| meta.file_type().is_fifo()));
                    if done.load(Ordering::SeqCst) || !still_a_pipe {
                        break;
                    }
                    opens.fetch_add(1, Ordering::SeqCst);
                }
            }
        });
        Pipe { path, done, opens, writer }
    }

    /// How often it was opened; the thread let go by a reader that doesn't
    /// wait.
    fn opens(self) -> usize {
        use std::os::unix::fs::OpenOptionsExt as _;
        self.done.store(true, std::sync::atomic::Ordering::SeqCst);
        let reader = std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK).open(&self.path);
        self.writer.join().unwrap();
        drop(reader);
        self.opens.load(std::sync::atomic::Ordering::SeqCst)
    }
}

/// A set may bring named pipes (a tar, rsync and network shares keep
/// them): reading one waits for a writer for ever, on the UI thread for
/// `set.toml` when the set opens, a card, `notes.md` or a lore page when
/// its tab opens or the lore is read. None is ever opened: the set opens,
/// its tabs open empty.
#[gpui_kit::test]
fn a_named_pipe_in_a_set_is_never_opened(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["alpha"], cx);
    let elsewhere = tempfile::tempdir().unwrap();
    let root = card::platform::canonical(elsewhere.path()).unwrap().join("Piped");
    for dir in ["card", "lore"] {
        std::fs::create_dir_all(root.join(dir)).unwrap();
    }
    let bear = root.join("card/bear.toml");
    std::fs::write(&bear, "name = \"Bear\"\n").unwrap();
    let pipes = ["set.toml", "card/pipe.toml", "notes.md", "lore/pipe.md"].map(|name| Pipe::new(root.join(name)));
    open(&workspace, &root, cx);
    for path in [&bear, &root.join("card/pipe.toml"), &root.join("notes.md"), &root.join("lore/pipe.md")] {
        workspace.update_in(cx, |this, window, cx| this.open_path(path.clone(), window, cx));
        cx.run_until_parked();
    }
    let lore = card::lore::pages(&root);
    assert_eq!(workspace.read_with(cx, |this, cx| this.root(cx)), root, "the set opened");
    let opened: Vec<(String, usize)> = pipes
        .into_iter()
        .map(|pipe| (pipe.path.strip_prefix(&root).unwrap().display().to_string(), pipe.opens()))
        .collect();
    assert!(opened.iter().all(|(_, opens)| *opens == 0), "opened: {opened:?}");
    assert!(lore.is_empty(), "the pipe isn't a page");
}

/// The opened folder is the set from the start of opening it, before the
/// migrations that run then: one without `set.toml` (any folder opens as
/// a set) whose `lore` links to someone's folder holding
/// `creature_types/` has nothing moved there; the folder was in no set
/// until the end of opening it, so the migration renamed through the link.
#[gpui_kit::test]
fn the_migrations_on_opening_move_nothing_through_a_link_nobody_allowed(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["alpha"], cx);
    let elsewhere = tempfile::tempdir().unwrap();
    let (root, outside) = (elsewhere.path().join("No set.toml"), elsewhere.path().join("someones"));
    std::fs::create_dir_all(root.join("card")).unwrap();
    std::fs::create_dir_all(outside.join("creature_types")).unwrap();
    std::fs::write(outside.join("creature_types/elf.md"), "# Elf\n").unwrap();
    symlink(&outside, root.join("lore")).unwrap();
    open(&workspace, &root, cx);
    let mut names: Vec<String> = std::fs::read_dir(&outside)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, ["creature_types"], "nothing moved in someone's folder");
    assert_eq!(shown(&workspace, cx), [("lore".to_string(), card::platform::canonical(&outside).unwrap())]);
}

/// The bar lists at most ten links, then how many more: a set with
/// hundreds of links out of it (each its own row) made the bar taller than
/// the window.
#[gpui_kit::test]
fn the_bar_lists_ten_links_and_how_many_more(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["alpha"], cx);
    let elsewhere = tempfile::tempdir().unwrap();
    let (root, outside) = (elsewhere.path().join("Many links"), elsewhere.path().join("someones"));
    std::fs::create_dir_all(root.join("card")).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(root.join("set.toml"), "name = \"Many\"\n").unwrap();
    let link = |n: usize| symlink(&outside, root.join(format!("card/link {n:02}"))).unwrap();
    (0..12).for_each(link);
    open(&workspace, &root, cx);
    let height = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.update(|window, cx| window.render_frame(cx));
        cx.debug_bounds("links-banner").expect("the bar is drawn").size.height
    };
    let twelve = height(cx);
    (12..40).for_each(link);
    workspace.update(cx, |this, cx| this.scan_links(cx));
    let forty = height(cx);
    assert_eq!(shown(&workspace, cx).len(), 40);
    assert_eq!(forty, twelve, "as tall with 40 links as with 12");
}

/// What opening a set says of the files its template names outside it is
/// the set author's text: written out safely and at most five names.
#[test]
fn the_template_notice_names_outside_files_safely_and_at_most_five() {
    let names: Vec<String> = std::iter::once("/etc/x.svg\u{202e}gnp.txt\nSaved.".to_string())
        .chain((1..8).map(|n| format!("/elsewhere/{n}.svg")))
        .collect();
    let notice = super::super::outside_template_notice(&names).unwrap();
    assert!(!notice.contains('\n') && !notice.contains('\u{202e}'), "{notice}");
    assert!(notice.contains(r"“/etc/x.svg\u{202e}gnp.txt\u{000a}Saved.”"), "{notice}");
    assert!(notice.contains("“/elsewhere/4.svg”, and 3 more") && !notice.contains("5.svg"), "{notice}");
    assert_eq!(super::super::outside_template_notice(&[]), None);
}

/// A set's `notes.md` linking to a file elsewhere, allowed: the editor's
/// saves keep going through, however many and however far apart. Each
/// save replaces the file (a new inode), and the allowance was kept by the
/// file's own: the first autosave went through, one more than two seconds
/// later failed, the text only in the editor, and the bar asked again.
#[gpui_kit::test]
fn an_allowed_link_to_a_file_takes_every_save(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["alpha"], cx);
    let elsewhere = tempfile::tempdir().unwrap();
    let (root, outside) = (elsewhere.path().join("Linked"), elsewhere.path().join("someones"));
    std::fs::create_dir_all(root.join("card")).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(root.join("set.toml"), "name = \"Linked\"\n").unwrap();
    std::fs::write(outside.join("notes.md"), "# Notes\n").unwrap();
    symlink(outside.join("notes.md"), root.join("notes.md")).unwrap();
    open(&workspace, &root, cx);
    assert_eq!(shown(&workspace, cx).len(), 1);
    workspace.update(cx, |this, cx| this.allow_link(0, cx));
    let notes = root.join("notes.md");
    workspace.update_in(cx, |this, window, cx| this.open_path(notes.clone(), window, cx));
    cx.run_until_parked();
    let tab = workspace.read_with(cx, |this, cx| this.card_tab_for(&notes, cx)).expect("the notes' tab");
    for n in 1..=3 {
        // What was found about the link is forgotten, as after two seconds.
        card::links::forget(&root);
        let text = format!("# Notes\n- Rule {n}\n");
        tab.update_in(cx, |tab, window, cx| tab.set_text(&text, window, cx));
        workspace.update(cx, |this, cx| this.write_all(cx));
        cx.run_until_parked();
        let state = tab.read_with(cx, |tab, _| tab.save_state().clone());
        assert!(matches!(state, SaveState::Saved), "save {n}: {state:?}");
        assert_eq!(std::fs::read_to_string(outside.join("notes.md")).unwrap(), text, "save {n}");
    }
    assert!(std::fs::symlink_metadata(&notes).unwrap().is_symlink());
    card::links::forget(&root);
    workspace.update(cx, |this, cx| this.scan_links(cx));
    cx.run_until_parked();
    assert_eq!(shown(&workspace, cx), [], "not asked again");
}

/// A file there that can't be read (a card saved as Latin-1, not UTF-8;
/// `notes.md` not readable; in the wild also one not downloaded from a
/// cloud folder) opens empty, says why, takes no edits and never saves
/// over the file. It opened as an empty tab, as a new file does, and the
/// first edit replaced the file. Once it reads, the tab takes it in and
/// saves as ever.
#[gpui_kit::test]
fn a_file_that_cant_be_read_is_never_saved_over(cx: &mut TestAppContext) {
    use std::os::unix::fs::PermissionsExt as _;
    let (workspace, cx, _dir) = workspace(&["alpha"], cx);
    let elsewhere = tempfile::tempdir().unwrap();
    let root = elsewhere.path().join("Unreadable");
    std::fs::create_dir_all(root.join("card")).unwrap();
    std::fs::write(root.join("set.toml"), "name = \"Unreadable\"\n").unwrap();
    let card = root.join("card/bjara.toml");
    let latin1 = b"name = \"Bj\xe4ra\"\nrules_text = \"Flying\"\n".to_vec();
    std::fs::write(&card, &latin1).unwrap();
    let notes = root.join("notes.md");
    std::fs::write(&notes, "# Notes\n").unwrap();
    std::fs::set_permissions(&notes, std::fs::Permissions::from_mode(0o000)).unwrap();
    open(&workspace, &root, cx);
    for path in [&card, &notes] {
        workspace.update_in(cx, |this, window, cx| this.open_path(path.clone(), window, cx));
        cx.run_until_parked();
        let tab = workspace.read_with(cx, |this, cx| this.card_tab_for(path, cx)).expect("its tab");
        let (why, text) = tab.read_with(cx, |tab, cx| (tab.unreadable(), tab.shown_text(cx)));
        assert!(why.is_some(), "{}: {why:?} {text:?}", path.display());
        tab.update_in(cx, |tab, window, cx| tab.set_text("name = \"Bear\"\n", window, cx));
        workspace.update(cx, |this, cx| this.write_all(cx));
        cx.run_until_parked();
        let state = tab.read_with(cx, |tab, _| tab.save_state().clone());
        let SaveState::Failed(err) = state else { panic!("{}: saved over: {state:?}", path.display()) };
        assert!(err.contains("nothing is saved over it"), "{err}");
    }
    std::fs::set_permissions(&notes, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(std::fs::read(&card).unwrap(), latin1, "the card as it was");
    assert_eq!(std::fs::read_to_string(&notes).unwrap(), "# Notes\n", "the notes as they were");

    // It reads now: taken in, and saved as ever.
    std::fs::write(&card, "name = \"Bjära\"\n").unwrap();
    let tab = workspace.read_with(cx, |this, cx| this.card_tab_for(&card, cx)).unwrap();
    tab.update_in(cx, |tab, window, cx| tab.reload_from_disk(window, cx));
    let (why, text) = tab.read_with(cx, |tab, cx| (tab.unreadable(), tab.shown_text(cx)));
    assert_eq!((why, text.as_str()), (None, "name = \"Bjära\"\n"));
    tab.update_in(cx, |tab, window, cx| tab.set_text("name = \"Bjära\"\npower = \"2\"\n", window, cx));
    workspace.update(cx, |this, cx| this.write_all(cx));
    cx.run_until_parked();
    assert_eq!(std::fs::read_to_string(&card).unwrap(), "name = \"Bjära\"\npower = \"2\"\n");
}

/// The agent panel's "Add to Agent Instructions" never writes the
/// instruction alone over a `notes.md` that is there but can't be read
/// (here saved as Latin-1, no tab open): it said "Added" and replaced the
/// file.
#[gpui_kit::test]
fn a_rule_is_never_added_over_notes_that_cant_be_read(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["alpha"], cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    let notes = root.join("notes.md");
    let latin1 = b"# Notes\n- Bj\xe4ra stays.\n".to_vec();
    std::fs::write(&notes, &latin1).unwrap();
    let added = workspace.update_in(cx, |this, window, cx| this.add_agent_instruction("Keep it short.", window, cx));
    let err = format!("{:#}", added.expect_err("added over the notes"));
    assert!(err.contains("notes.md") && err.contains("can't be read"), "{err}");
    assert_eq!(std::fs::read(&notes).unwrap(), latin1);
}

/// A tab that couldn't read its file, whose file is moved out to be fixed
/// (the tab says deleted), saved as UTF-8 and moved back: the tab takes
/// the text in and saves what is typed next. It took the text in but
/// stayed deleted, so nothing typed was written.
#[gpui_kit::test]
fn a_file_fixed_outside_and_moved_back_is_saved_as_ever(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["alpha"], cx);
    let elsewhere = tempfile::tempdir().unwrap();
    let root = elsewhere.path().join("Moved");
    std::fs::create_dir_all(root.join("card")).unwrap();
    std::fs::write(root.join("set.toml"), "name = \"Moved\"\n").unwrap();
    let card = root.join("card/bjara.toml");
    std::fs::write(&card, b"name = \"Bj\xe4ra\"\n").unwrap();
    open(&workspace, &root, cx);
    workspace.update_in(cx, |this, window, cx| this.open_path(card.clone(), window, cx));
    cx.run_until_parked();
    let tab = workspace.read_with(cx, |this, cx| this.card_tab_for(&card, cx)).expect("its tab");
    assert!(tab.read_with(cx, |tab, _| tab.unreadable().is_some()));

    // Moved out to be fixed: deleted.
    let out = elsewhere.path().join("bjara.toml");
    std::fs::rename(&card, &out).unwrap();
    tab.update_in(cx, |tab, window, cx| tab.reload_from_disk(window, cx));
    assert!(tab.read_with(cx, |tab, _| tab.is_deleted()));

    // Saved as UTF-8 and moved back: taken in, and no longer deleted.
    std::fs::write(&out, "name = \"Bjära\"\n").unwrap();
    std::fs::rename(&out, &card).unwrap();
    tab.update_in(cx, |tab, window, cx| tab.reload_from_disk(window, cx));
    let (deleted, text) = tab.read_with(cx, |tab, cx| (tab.is_deleted(), tab.shown_text(cx)));
    assert_eq!((deleted, text.as_str()), (false, "name = \"Bjära\"\n"));

    // What is typed next is written.
    tab.update_in(cx, |tab, window, cx| tab.set_text("name = \"Bjära\"\nX", window, cx));
    workspace.update(cx, |this, cx| this.write_all(cx));
    cx.run_until_parked();
    assert_eq!(std::fs::read_to_string(&card).unwrap(), "name = \"Bjära\"\nX");

    // Closing the tab right after typing writes it too (closing writes a
    // tab's edits; a tab still taken for deleted dropped them).
    tab.update_in(cx, |tab, window, cx| tab.set_text("name = \"Bjära\"\nXY", window, cx));
    workspace.update_in(cx, |this, window, cx| {
        let ix = this.pane().active;
        this.close_tab(ix, window, cx);
    });
    cx.run_until_parked();
    assert_eq!(std::fs::read_to_string(&card).unwrap(), "name = \"Bjära\"\nXY");
}

/// A card file another program holds when its tab opens (a cloud folder
/// updating it): the window waits a moment only, the tab says the file is
/// held, and once it reads off the UI thread the tab takes it in. The tab
/// waited up to a second on the UI thread, ten tabs ten seconds.
#[gpui_kit::test]
fn a_file_another_program_holds_opens_without_freezing_the_window(cx: &mut TestAppContext) {
    card::platform::mark_ui_thread();
    let (workspace, cx, _dir) = workspace(&["alpha"], cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    let card = root.join("card/alpha.toml");
    let text = std::fs::read_to_string(&card).unwrap();
    card::platform::hold_for_test(&card, 6);
    workspace.update_in(cx, |this, window, cx| this.open_path(card.clone(), window, cx));
    let tab = workspace.read_with(cx, |this, cx| this.card_tab_for(&card, cx)).expect("its tab");
    let why = tab.read_with(cx, |tab, _| tab.unreadable());
    assert!(why.as_deref().is_some_and(|why| why.contains("held by another program")), "{why:?}");
    cx.run_until_parked();
    let (why, now) = tab.read_with(cx, |tab, cx| (tab.unreadable(), tab.shown_text(cx)));
    assert_eq!((why, now), (None, text), "taken in once it reads");
}

/// A card saved as Latin-1 by an old editor is shown read-only, its text
/// with the bad bytes replaced, and says plainly what is wrong and what to
/// do; nothing typed or given to it is saved over it. It opened empty,
/// saying "invalid utf-8 sequence of 1 bytes from index 9".
#[gpui_kit::test]
fn a_file_that_isnt_utf8_is_shown_read_only_and_said_so(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["alpha"], cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    let card = root.join("card/bjara.toml");
    let latin1 = b"name = \"Bear\"\nflavor_text = \"Bj\xe4ra\"\n".to_vec();
    std::fs::write(&card, &latin1).unwrap();
    workspace.update_in(cx, |this, window, cx| this.open_path(card.clone(), window, cx));
    cx.run_until_parked();
    let tab = workspace.read_with(cx, |this, cx| this.card_tab_for(&card, cx)).expect("its tab");
    let (why, text) = tab.read_with(cx, |tab, cx| (tab.unreadable().unwrap_or_default(), tab.shown_text(cx)));
    assert_eq!(text, "name = \"Bear\"\nflavor_text = \"Bj\u{fffd}ra\"\n");
    assert!(
        why.starts_with("isn't UTF-8 text (line 2)") && why.contains("Save it as UTF-8 in another editor"),
        "{why}"
    );
    let (status, _) = workspace.read_with(cx, |this, cx| this.tab_status(cx));
    assert!(status.starts_with("bjara.toml isn't UTF-8 text (line 2)"), "{status}");
    tab.update_in(cx, |tab, window, cx| tab.set_text("name = \"Bear\"\n", window, cx));
    workspace.update(cx, |this, cx| this.write_all(cx));
    cx.run_until_parked();
    assert_eq!(std::fs::read(&card).unwrap(), latin1, "nothing saved over it");
}

/// What is typed in a tab whose file was deleted outside the app isn't
/// written (the file stays deleted but by Restore); closing the tab then
/// dropped it without a word. Now it is kept in the archive as the file,
/// and the notice says Restore there puts it back.
#[gpui_kit::test]
fn typing_in_a_deleted_files_tab_is_kept_when_it_closes(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["alpha"], cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    let alpha = root.join("card/alpha.toml");
    workspace.update_in(cx, |this, window, cx| this.open_path(alpha.clone(), window, cx));
    cx.run_until_parked();
    let tab = workspace.read_with(cx, |this, cx| this.card_tab_for(&alpha, cx)).expect("its tab");
    std::fs::remove_file(&alpha).unwrap();
    tab.update_in(cx, |tab, window, cx| tab.reload_from_disk(window, cx));
    let typed = "name = \"alpha\"\ntype_line = \"Creature\"\nrules_text = \"Typed after it was deleted\"\n";
    tab.update_in(cx, |tab, window, cx| tab.set_text(typed, window, cx));
    workspace.update_in(cx, |this, window, cx| {
        let ix = this.pane().active;
        this.close_tab(ix, window, cx);
    });
    cx.run_until_parked();
    assert!(!alpha.exists(), "the file stays deleted");
    let archive = card::archive::Archive::new(&root);
    let kept: Vec<String> = archive
        .list()
        .iter()
        .filter(|entry| entry.original == "card/alpha.toml")
        .filter_map(|entry| std::fs::read_to_string(archive.file_path(entry)).ok())
        .collect();
    assert_eq!(kept, [typed], "kept in the archive");
    let notice = workspace.read_with(cx, |this, _| this.notice.clone().map(|notice| notice.to_string()));
    assert!(notice.as_deref().is_some_and(|notice| notice.contains("kept in the Archive")), "{notice:?}");
}

/// A read off the UI thread (the file held by another program when the
/// watcher reloaded it) that finishes after the person's save is dropped:
/// it read the file as it was before the save, and took that in over the
/// saved text, so the next key wrote the older text back.
#[gpui_kit::test]
fn a_read_off_the_ui_thread_never_brings_back_older_text(cx: &mut TestAppContext) {
    card::platform::mark_ui_thread();
    let (workspace, cx, _dir) = workspace(&["alpha"], cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    let card = root.join("card/alpha.toml");
    workspace.update_in(cx, |this, window, cx| this.open_path(card.clone(), window, cx));
    cx.run_until_parked();
    let tab = workspace.read_with(cx, |this, cx| this.card_tab_for(&card, cx)).expect("its tab");
    // The save landing at every point of the read: before it, between the
    // read and its taking in (2 ticks), after.
    for ticks in 0..6 {
        std::fs::write(&card, format!("name = \"alpha\"\ntype_line = \"Older {ticks}\"\n")).unwrap();
        card::platform::hold_for_test(&card, 6);
        tab.update_in(cx, |tab, window, cx| tab.reload_from_disk(window, cx));
        // The read off the UI thread reads the file as it is…
        for _ in 0..ticks {
            cx.executor().tick();
        }
        // …then the person's save lands.
        let typed = format!("name = \"alpha\"\ntype_line = \"Typed {ticks}\"\n");
        tab.update_in(cx, |tab, window, cx| {
            tab.set_text(&typed, window, cx);
            tab.write_now(cx);
        });
        cx.run_until_parked();
        assert_eq!(tab.read_with(cx, |tab, cx| tab.shown_text(cx)), typed, "after {ticks} ticks");
        assert_eq!(std::fs::read_to_string(&card).unwrap(), typed, "after {ticks} ticks");
    }
}

/// Text the agent (or a command) set in a deleted file's tab is kept too,
/// and labelled as what it is, not as typing; closing the tab's pane keeps
/// it as closing the tab does (it was dropped without a word).
#[gpui_kit::test]
fn a_deleted_files_unsaved_text_is_kept_and_labelled_when_its_pane_closes(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["alpha"], cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    let alpha = root.join("card/alpha.toml");
    workspace.update_in(cx, |this, window, cx| this.open_path_in_split(alpha.clone(), window, cx));
    cx.run_until_parked();
    let tab = workspace.read_with(cx, |this, cx| this.card_tab_for(&alpha, cx)).expect("its tab");
    std::fs::remove_file(&alpha).unwrap();
    tab.update_in(cx, |tab, window, cx| tab.reload_from_disk(window, cx));
    let set = "name = \"alpha\"\ntype_line = \"Creature\"\nrules_text = \"Set by the agent\"\n";
    tab.update_in(cx, |tab, window, cx| tab.set_text(set, window, cx));
    workspace.update_in(cx, |this, window, cx| this.close_active_pane(window, cx));
    cx.run_until_parked();
    let archive = card::archive::Archive::new(&root);
    let kept: Vec<String> = archive
        .list()
        .iter()
        .filter(|entry| entry.original == "card/alpha.toml")
        .filter_map(|entry| std::fs::read_to_string(archive.file_path(entry)).ok())
        .collect();
    assert_eq!(kept, [set], "kept in the archive");
    let notice = workspace.read_with(cx, |this, _| this.notice.clone().map(|notice| notice.to_string()));
    let notice = notice.unwrap_or_default();
    assert!(!notice.contains("you typed") && notice.contains("not saved"), "{notice}");
}
