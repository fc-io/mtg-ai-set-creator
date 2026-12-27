//! Force Sync's menu item and confirmation (`force_sync.rs`).

use gpui_kit::TestAppContext;
use sync::force::{Changes, Plan};
use sync::merge::Side;

use super::confirm_text;
use crate::commands::COMMANDS;
use crate::workspace::tests::workspace;

fn plan(mine: (usize, usize), theirs: (usize, usize), suggested: Side, files: &[&str]) -> Plan {
    Plan {
        mine: Changes { files: mine.0, edits: mine.1 },
        theirs: Changes { files: theirs.0, edits: theirs.1 },
        suggested,
        their_name: "Anna".into(),
        my_name: "Fredrik".into(),
        files: files.iter().map(|file| file.to_string()).collect(),
    }
}

#[test]
fn the_confirmation_states_the_counts_and_the_files() {
    let files = ["card/serra_angel.toml", "card art/x.png"];
    assert_eq!(
        confirm_text(&plan((1, 2), (3, 11), Side::Theirs, &files)),
        "Force Sync: Anna's changes win (14 changes vs your 3). In the 2 files you both changed, your versions are \
         replaced by Anna's: card/serra_angel.toml, card art/x.png. Everything else from both of you is kept."
    );
    assert_eq!(
        confirm_text(&plan((4, 6), (1, 1), Side::Mine, &files[..1])),
        "Force Sync: your changes win (10 changes vs Anna's 2). In the file you both changed, \
         card/serra_angel.toml, Anna's version is replaced by yours. Everything else from both of you is kept."
    );
    assert!(
        confirm_text(&plan((1, 1), (1, 1), Side::Theirs, &files))
            .starts_with("Force Sync: Anna's changes win (2 changes each: a tie goes to the shared copy).")
    );
    let many: Vec<String> = (0..10).map(|ix| format!("card/{ix}.toml")).collect();
    let many: Vec<&str> = many.iter().map(String::as_str).collect();
    assert!(confirm_text(&plan((1, 1), (9, 9), Side::Theirs, &many)).contains("card/7.toml and 2 more."));
}

#[gpui_kit::test]
fn the_menu_item_is_enabled_only_while_a_conflict_waits(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["Bitterblossom"], cx);
    let force = COMMANDS.iter().find(|command| command.name == "GitHub: Force Sync…").unwrap();
    let item = |cx: &mut gpui_kit::VisualTestContext| {
        let state = workspace.read_with(cx, |this, cx| this.menu_state(cx));
        (force.menu_item_state(&state), force.applies(&state))
    };
    assert_eq!(item(cx), (None, false), "hidden for a set that isn't shared");

    workspace.update(cx, |this, _| this.sync.remote = Some("https://github.com/fc-io/my-set.git".into()));
    assert_eq!(item(cx), (Some(false), false), "grayed out, and out of the palette, with nothing waiting");

    workspace.update(cx, |this, _| this.sync.status.conflicts = 2);
    assert_eq!(item(cx), (Some(true), true));

    // Run anyway (the banner, the Resolve page): no merge state, so it
    // says why instead of opening the confirmation.
    workspace.update(cx, |this, cx| this.open_force_sync(&this.root(cx), cx));
    workspace.read_with(cx, |this, _| {
        assert!(this.sync.force.is_none());
        assert!(this.notice.as_ref().is_some_and(|notice| notice.contains("none is waiting")));
    });
}

/// The status bar's sync item says when folders are kept on this computer,
/// in its words and its tooltip, through the function that draws it.
#[gpui_kit::test]
fn the_sync_status_says_a_folder_is_kept_here(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["Bitterblossom"], cx);
    workspace.update(cx, |this, _| {
        this.sync.remote = Some("https://github.com/fc-io/my-set.git".into());
        this.sync.status.shared = true;
    });
    let words = |cx: &mut gpui_kit::VisualTestContext| {
        workspace.read_with(cx, |this, cx| {
            let (label, _, tip) = this.sync_status_words(&this.root(cx), cx);
            (label, tip)
        })
    };
    let (label, _) = words(cx);
    assert!(!label.contains("kept here"), "{label}");
    workspace.update(cx, |this, _| this.sync.status.kept_folders = vec!["card art".into()]);
    let (label, tip) = words(cx);
    assert!(label.ends_with(" · 📁 1 folder kept here"), "{label}");
    assert!(tip.contains("“card art” is a folder here"), "{tip}");
}
