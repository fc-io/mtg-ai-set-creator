//! The status bar's count of cards follows the card files: added, moved
//! into a subfolder, not parsing or deleted outside the app.

use gpui_kit::TestAppContext;

use super::tests::workspace;

#[gpui_kit::test]
fn the_card_count_follows_the_card_files(cx: &mut TestAppContext) {
    let (workspace, cx, _dir) = workspace(&["alpha", "beta", "gamma"], cx);
    let count = |cx: &mut gpui_kit::VisualTestContext| workspace.read_with(cx, |this, cx| this.card_count(cx));
    let changed = |paths: Vec<std::path::PathBuf>, cx: &mut gpui_kit::VisualTestContext| {
        workspace.update_in(cx, |this, window, cx| this.files_changed(paths.into_iter().collect(), window, cx));
        cx.run_until_parked();
    };
    assert_eq!(count(cx), 3);
    let card = workspace.read_with(cx, |this, cx| this.root(cx).join("card"));

    let added = card.join("delta.toml");
    std::fs::write(&added, "name = \"Delta\"\n").unwrap();
    changed(vec![added.clone()], cx);
    assert_eq!(count(cx), 4, "a card added outside the app");

    // A file that doesn't parse is still a card file; a hidden one and
    // other files in the folder aren't.
    let broken = card.join("sub/broken.toml");
    std::fs::create_dir_all(broken.parent().unwrap()).unwrap();
    std::fs::write(&broken, "name = [").unwrap();
    std::fs::write(card.join(".hidden.toml"), "name = \"Hidden\"\n").unwrap();
    std::fs::write(card.join("notes.txt"), "not a card").unwrap();
    changed(vec![broken.clone(), card.join(".hidden.toml"), card.join("notes.txt")], cx);
    assert_eq!(count(cx), 5, "in a subfolder, not parsing");

    std::fs::remove_file(&added).unwrap();
    std::fs::remove_file(card.join("alpha.toml")).unwrap();
    changed(vec![added, card.join("alpha.toml")], cx);
    assert_eq!(count(cx), 3, "deleted outside the app");
}
