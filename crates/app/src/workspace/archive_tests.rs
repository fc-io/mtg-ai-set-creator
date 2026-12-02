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
    workspace.read_with(cx, |this, cx| this.card_tab_for(path, cx).expect("its tab").read(cx).text(cx))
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
    assert_eq!(
        commits(&workspace, 2, cx),
        [
            ("Archive card/alpha.toml".to_string(), strings(&["card/alpha.toml", "print runs/extra.toml"])),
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

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| item.to_string()).collect()
}
