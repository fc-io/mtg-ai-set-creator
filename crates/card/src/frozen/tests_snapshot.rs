//! What a snapshot holds as the set changes around it.
use super::tests::{deal, new_set, read, write};
use super::*;
use std::fs;

#[test]
fn a_held_file_in_a_snapshot_follows_the_set_until_it_is_no_longer_held() {
    let (dir, history) = new_set();
    let root = dir.path();
    let d = deal(root, &["bear"]);
    write(root, "template/template.toml", "# new\n");
    history.commit_files("Edit template/template.toml", &["template/template.toml".into()]).unwrap().unwrap();
    // A sync conflict holds the bear's art back.
    write(root, history::HELD, "card art/Bear.png\n");
    write(root, "card art/Bear.png", "theirs");
    let mut frozen = Frozen::for_draft(root, &d);
    assert_ne!(frozen.root(), root);
    assert_eq!(read(frozen.root(), "template/template.toml"), "# old\n");
    assert_eq!(read(frozen.root(), "card art/Bear.png"), "theirs");
    write(root, "card art/Bear.png", "mine");
    frozen.refresh([root.join("card art/Bear.png").as_path()]);
    assert_eq!(read(frozen.root(), "card art/Bear.png"), "mine", "a held file follows the set");
    // Settled.
    fs::remove_file(root.join(history::HELD)).unwrap();
    frozen.refresh([root.join(history::HELD).as_path()]);
    assert_eq!(read(frozen.root(), "card art/Bear.png"), "old bear", "as dealt once no longer held");
}
