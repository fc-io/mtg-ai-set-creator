//! Archiving in a headless window: the files, the archive entry and the
//! history commits a card's or an art file's archiving leaves.

use std::path::Path;

use gpui_kit::{Entity, TestAppContext, VisualTestContext};

use super::Workspace;
use super::tests::{card, workspace};

const RUN: &str = "kind = \"print-run\"\n[sheet]\ncards = [\"alpha\", \"beta\"]\n";

/// The newest `n` commits: each message and its files, sorted.
fn commits(workspace: &Entity<Workspace>, n: usize, cx: &mut VisualTestContext) -> Vec<(String, Vec<String>)> {
    cx.run_until_parked();
    workspace.read_with(cx, |this, _| {
        let history = this.history.clone().unwrap();
        let history = history.lock().unwrap();
        history
            .log(0, n)
            .unwrap()
            .into_iter()
            .map(|commit| {
                let mut files: Vec<String> = commit.files.into_iter().map(|(_, file)| file).collect();
                files.sort();
                (commit.entry.message, files)
            })
            .collect()
    })
}

fn tab_text(workspace: &Entity<Workspace>, path: &Path, cx: &mut VisualTestContext) -> String {
    workspace.read_with(cx, |this, cx| this.card_tab_for(path, cx).expect("its tab").read(cx).shown_text(cx))
}

fn notice(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> String {
    workspace.read_with(cx, |this, _| this.notice.clone().unwrap_or_default().to_string())
}

#[gpui_kit::test]
fn archiving_a_card_takes_it_out_of_the_runs_and_its_art_out_of_the_cards(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["alpha", "beta", "gamma"], cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    std::fs::create_dir_all(root.join("print runs")).unwrap();
    let (main, extra) = (root.join("print runs/main.toml"), root.join("print runs/extra.toml"));
    std::fs::write(&main, RUN).unwrap();
    std::fs::write(&extra, RUN).unwrap();
    std::fs::create_dir_all(root.join("card art")).unwrap();
    std::fs::write(root.join("card art/beta.png"), b"png").unwrap();
    std::fs::write(root.join("card art/beta-2.png"), b"png").unwrap();
    let beta = card(&workspace, "beta", cx);
    std::fs::write(&beta, "name = \"beta\"\ntype_line = \"Creature\"\nart = \"card art/beta-2.png\"\n").unwrap();
    workspace.update_in(cx, |this, window, cx| {
        this.open_path(main.clone(), window, cx);
        this.open_path(beta.clone(), window, cx);
    });
    cx.run_until_parked();
    workspace.update(cx, |this, _| this.commit_history_now(Some("Set up")));
    // An edit not yet in the history: the snapshot before the archiving
    // takes it.
    let gamma = card(&workspace, "gamma", cx);
    std::fs::write(&gamma, "name = \"gamma\"\ntype_line = \"Instant\"\n").unwrap();

    let alpha = card(&workspace, "alpha", cx);
    workspace.update_in(cx, |this, window, cx| this.delete_card(alpha.clone(), window, cx));
    cx.run_until_parked();
    assert!(!alpha.exists());
    assert_eq!(notice(&workspace, cx), "Moved alpha.toml to the archive (Set ▸ Archive…)");
    let without = card::print_run::edit::remove_card(RUN, "alpha").unwrap();
    assert_eq!(std::fs::read_to_string(&extra).unwrap(), without);
    assert_eq!(tab_text(&workspace, &main, cx), without);
    let entries = card::archive::Archive::new(&root).list();
    assert_eq!(entries.len(), 1);
    let mut fixed: Vec<&str> = entries[0].fixups.iter().map(|fixup| fixup.file.as_str()).collect();
    fixed.sort();
    assert_eq!(fixed, ["print runs/extra.toml", "print runs/main.toml"]);
    assert_eq!(entries[0].card.as_deref(), Some("alpha"));
    assert_eq!(workspace.read_with(cx, |this, _| this.archive_count), 1);
    // The open run's fix-up is in the commit too (it was in the next
    // edit's when the tab wrote it after the commit).
    assert_eq!(
        commits(&workspace, 2, cx),
        [
            (
                "Archive card/alpha.toml".to_string(),
                strings(&["card/alpha.toml", "print runs/extra.toml", "print runs/main.toml"])
            ),
            ("Edit card/gamma.toml".to_string(), strings(&["card/gamma.toml"])),
        ]
    );

    // An art version beta shows: beta's open tab shows the one left.
    let art = root.join("card art/beta-2.png");
    workspace.update_in(cx, |this, window, cx| this.delete_file(art.clone(), window, cx));
    cx.run_until_parked();
    assert!(!art.exists());
    assert_eq!(notice(&workspace, cx), "Moved beta-2.png to the archive and updated 1 card");
    let text = std::fs::read_to_string(&beta).unwrap();
    assert!(!text.contains("beta-2"), "{text}");
    assert_eq!(tab_text(&workspace, &beta, cx), text);
    assert_eq!(
        commits(&workspace, 2, cx)[0],
        (
            "Archive card art/beta-2.png, update card/beta.toml".to_string(),
            strings(&["card art/beta-2.png", "card/beta.toml"])
        )
    );
    assert_eq!(card::archive::Archive::new(&root).list().len(), 2);
}

#[gpui_kit::test]
fn archiving_waits_its_turn_keeps_edits_typed_meanwhile_and_restores(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["alpha", "beta"], cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    std::fs::create_dir_all(root.join("print runs")).unwrap();
    let main = root.join("print runs/main.toml");
    std::fs::write(&main, RUN).unwrap();
    std::fs::create_dir_all(root.join("card art")).unwrap();
    for file in ["beta.png", "beta-2.png", "beta-3.png"] {
        std::fs::write(root.join("card art").join(file), b"png").unwrap();
    }
    let beta = card(&workspace, "beta", cx);
    std::fs::write(&beta, "name = \"beta\"\ntype_line = \"Creature\"\nart = \"card art/beta-3.png\"\n").unwrap();
    workspace.update_in(cx, |this, window, cx| {
        this.open_path(main.clone(), window, cx);
        this.open_path(beta.clone(), window, cx);
    });
    cx.run_until_parked();
    workspace.update(cx, |this, _| this.commit_history_now(Some("Set up")));

    // Two deletions at once: the second waits for the first. An edit typed
    // in beta's tab while they run stays, with the fix-up applied to it.
    let (second, third) = (root.join("card art/beta-2.png"), root.join("card art/beta-3.png"));
    workspace.update_in(cx, |this, window, cx| {
        this.delete_file(third.clone(), window, cx);
        this.delete_file(second.clone(), window, cx);
        assert!(this.archive_busy());
        assert_eq!(this.notice.as_deref(), Some("Moving beta-3.png to the archive…"));
    });
    let tab = workspace.read_with(cx, |this, cx| this.card_tab_for(&beta, cx).unwrap());
    let typed = "name = \"beta\"\ntype_line = \"Creature\"\nflavor_text = \"Typed\"\nart = \"card art/beta-3.png\"\n";
    tab.update_in(cx, |tab, window, cx| tab.set_text(typed, window, cx));
    cx.run_until_parked();
    assert!(!second.exists() && !third.exists());
    let text = tab_text(&workspace, &beta, cx);
    assert!(text.contains("flavor_text = \"Typed\"") && !text.contains("beta-3") && !text.contains("beta-2"), "{text}");
    assert_eq!(std::fs::read_to_string(&beta).unwrap(), text);
    // Each job commits what changed first: the second, the typed edit.
    // After the first, beta showed beta-2, so the second updates it too.
    let messages: Vec<String> = commits(&workspace, 4, cx).into_iter().map(|(message, _)| message).collect();
    assert_eq!(
        messages,
        [
            "Archive card art/beta-2.png, update card/beta.toml",
            "Edit card/beta.toml",
            "Archive card art/beta-3.png, update card/beta.toml",
            "Set up"
        ]
    );
    assert_eq!(workspace.read_with(cx, |this, _| this.archive_count), 2);

    // A card archived and restored: back in the open run.
    let alpha = card(&workspace, "alpha", cx);
    workspace.update_in(cx, |this, window, cx| this.delete_card(alpha.clone(), window, cx));
    cx.run_until_parked();
    assert_eq!(tab_text(&workspace, &main, cx), card::print_run::edit::remove_card(RUN, "alpha").unwrap());
    let id = card::archive::Archive::new(&root).list()[0].id.clone();
    workspace.update_in(cx, |this, window, cx| this.restore_archived(&id, false, window, cx));
    cx.run_until_parked();
    assert!(alpha.is_file());
    assert_eq!(tab_text(&workspace, &main, cx), RUN);
    assert_eq!(std::fs::read_to_string(&main).unwrap(), RUN);
    assert_eq!(notice(&workspace, cx), "Restored card/alpha.toml and updated 1 file(s)");
    assert_eq!(
        commits(&workspace, 1, cx)[0],
        ("Restore card/alpha.toml from the archive".to_string(), strings(&["card/alpha.toml", "print runs/main.toml"]))
    );
    assert_eq!(workspace.read_with(cx, |this, _| this.archive_count), 2);
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| item.to_string()).collect()
}

#[gpui_kit::test]
fn the_archive_tab_lists_what_was_archived_with_its_thumbnails(cx: &mut TestAppContext) {
    use gpui_kit::test::TestWindowExt as _;
    let (workspace, cx, _dir) = workspace(&["alpha", "beta", "gamma"], cx);
    for name in ["alpha", "beta"] {
        let path = card(&workspace, name, cx);
        workspace.update_in(cx, |this, window, cx| this.delete_card(path, window, cx));
        cx.run_until_parked();
    }
    workspace.update_in(cx, |this, window, cx| this.open_archive(window, cx));
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    let view = workspace
        .read_with(cx, |this, _| {
            this.all_items().find_map(|tab| match tab {
                super::TabItem::Archive(view) => Some(view.clone()),
                _ => None,
            })
        })
        .expect("the Archive tab");
    let mut names: Vec<Option<String>> =
        view.read_with(cx, |view, _| view.entries().iter().map(|entry| entry.card.clone()).collect());
    names.sort();
    assert_eq!(names, [Some("alpha".to_string()), Some("beta".to_string())]);
    // Drawn again, thumbnails and all, without trouble.
    cx.update(|window, cx| window.render_frame(cx));
}

/// A file a tab couldn't read (here saved as Latin-1) is never rewritten
/// by an archive fix-up worked out from what the tab shows (its text with
/// what isn't UTF-8 replaced): archiving the art a card shows, deleting a
/// card a print run names, and restoring art a card showed each left that
/// file as it was. Archiving the art wrote the card back as UTF-8 holding
/// "Bj\u{fffd}ra", and the archive entry's "before" was that too.
#[gpui_kit::test]
fn archiving_never_rewrites_a_file_a_tab_couldnt_read(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["alpha", "beta", "gamma"], cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    std::fs::create_dir_all(root.join("card art")).unwrap();
    std::fs::create_dir_all(root.join("print runs")).unwrap();
    let open = |path: &Path, cx: &mut VisualTestContext| {
        workspace.update_in(cx, |this, window, cx| this.open_path(path.to_path_buf(), window, cx));
        cx.run_until_parked();
        let tab = workspace.read_with(cx, |this, cx| this.card_tab_for(path, cx).expect("its tab"));
        assert!(tab.read_with(cx, |tab, _| tab.unreadable().is_some()), "{} opens as unreadable", path.display());
    };
    let fixed_files = |root: &Path| -> Vec<String> {
        let entries = card::archive::Archive::new(root).list();
        entries.iter().flat_map(|entry| entry.fixups.iter().map(|fixup| fixup.file.clone())).collect()
    };

    // The art a card open as unreadable shows, archived.
    let beta = card(&workspace, "beta", cx);
    let latin1 = b"name = \"Bj\xf6ra\"\ntype_line = \"Creature\"\nart = \"card art/bjara.png\"\n".to_vec();
    std::fs::write(&beta, &latin1).unwrap();
    std::fs::write(root.join("card art/bjara.png"), b"png").unwrap();
    open(&beta, cx);
    workspace.update_in(cx, |this, window, cx| this.delete_file(root.join("card art/bjara.png"), window, cx));
    cx.run_until_parked();
    assert!(!root.join("card art/bjara.png").exists(), "archived");
    assert_eq!(std::fs::read(&beta).unwrap(), latin1, "the card as it was");
    assert!(!fixed_files(&root).contains(&"card/beta.toml".to_string()), "no fix-up of it in the archive");

    // A card a print run open as unreadable names, deleted.
    let run = root.join("print runs/main.toml");
    let run_latin1 = b"# R\xe9sum\xe9\nkind = \"print-run\"\n[sheet]\ncards = [\"alpha\", \"gamma\"]\n".to_vec();
    std::fs::write(&run, &run_latin1).unwrap();
    open(&run, cx);
    let alpha = card(&workspace, "alpha", cx);
    workspace.update_in(cx, |this, window, cx| this.delete_card(alpha.clone(), window, cx));
    cx.run_until_parked();
    assert!(!alpha.exists(), "archived");
    assert_eq!(std::fs::read(&run).unwrap(), run_latin1, "the print run as it was");
    assert!(!fixed_files(&root).contains(&"print runs/main.toml".to_string()));

    // Art archived while its card read, restored after the card was saved
    // as Latin-1 and opened as unreadable.
    let gamma = card(&workspace, "gamma", cx);
    std::fs::write(&gamma, "name = \"gamma\"\ntype_line = \"Creature\"\nart = \"card art/gamma.png\"\n").unwrap();
    std::fs::write(root.join("card art/gamma.png"), b"png").unwrap();
    workspace.update_in(cx, |this, window, cx| this.delete_file(root.join("card art/gamma.png"), window, cx));
    cx.run_until_parked();
    assert!(!std::fs::read_to_string(&gamma).unwrap().contains("gamma.png"), "the art line taken out");
    let gamma_latin1 = b"name = \"G\xe4mma\"\ntype_line = \"Creature\"\n".to_vec();
    std::fs::write(&gamma, &gamma_latin1).unwrap();
    open(&gamma, cx);
    let entry = card::archive::Archive::new(&root).list().into_iter().find(|e| e.original == "card art/gamma.png");
    let id = entry.expect("the art's entry").id;
    workspace.update_in(cx, |this, window, cx| this.restore_archived(&id, false, window, cx));
    cx.run_until_parked();
    assert!(root.join("card art/gamma.png").exists(), "restored");
    assert_eq!(std::fs::read(&gamma).unwrap(), gamma_latin1, "the card as it was");
}

/// The fix-up writer itself never writes over a file there that can't be
/// read as text, whoever worked the fix-up out.
#[test]
fn a_fixup_is_never_written_over_a_file_that_cant_be_read() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("card")).unwrap();
    let latin1 = b"name = \"Bj\xf6ra\"\n".to_vec();
    std::fs::write(dir.path().join("card/bjara.toml"), &latin1).unwrap();
    let fixup = card::archive::Fixup {
        file: "card/bjara.toml".into(),
        before: "name = \"Bj\u{fffd}ra\"\n".into(),
        after: "name = \"Bj\u{fffd}ra\"\nart = \"x.png\"\n".into(),
    };
    let err = card::archive_fixups::write(dir.path(), &[fixup]).unwrap_err();
    assert!(err.to_string().contains("can't be read"), "{err}");
    assert_eq!(std::fs::read(dir.path().join("card/bjara.toml")).unwrap(), latin1);
}
