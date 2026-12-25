//! Art a card shows from outside the set: New Art Version copies nothing
//! and says why, rather than switching the card to a placeholder.

use gpui_kit::TestAppContext;

use super::tests::{card, workspace};

#[gpui_kit::test]
fn new_art_version_of_art_outside_the_set_says_why_and_switches_nothing(cx: &mut TestAppContext) {
    let (workspace, cx, dir) = workspace(&["alpha"], cx);
    let alpha = card(&workspace, "alpha", cx);
    let text = "name = \"alpha\"\ntype_line = \"Creature\"\nart = \"../outside.png\"\n";
    let outside = dir.path().parent().unwrap().join("outside.png");
    image::RgbImage::new(2, 2).save(&outside).unwrap();
    std::fs::write(&alpha, text).unwrap();
    workspace.update_in(cx, |this, window, cx| this.open_path(alpha.clone(), window, cx));
    cx.run_until_parked();
    let tab = workspace.read_with(cx, |this, _| this.active_card_tab().cloned()).expect("alpha's tab");
    workspace.update_in(cx, |this, window, cx| {
        this.run_card_command(tab.clone(), &crate::card_tab::CardCommand::AddArtVersion, window, cx)
    });
    cx.run_until_parked();
    let notice = workspace.read_with(cx, |this, _| this.notice.clone().unwrap_or_default());
    assert!(notice.contains("No version added") && notice.contains("outside this set"), "{notice}");
    assert_eq!(tab.read_with(cx, |tab, cx| tab.shown_text(cx)), text, "the card still shows its art");
    let art = dir.path().join(card::folders::art_dir_name(dir.path()));
    assert!(!art.exists(), "no placeholder drawn");
    std::fs::remove_file(outside).unwrap();
}
