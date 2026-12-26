use super::*;
use crate::Frame;

/// A set with `cards` (file name, TOML) and images in `art/`: `real` ones
/// at 64 × 48, placeholders at the placeholder's size.
fn set(cards: &[(&str, &str)], real: &[&str], placeholders: &[&str]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("cards")).unwrap();
    std::fs::create_dir_all(dir.path().join("art")).unwrap();
    for (file, text) in cards {
        std::fs::write(dir.path().join("cards").join(file), text).unwrap();
    }
    for file in real {
        image::RgbImage::new(64, 48).save(dir.path().join(file)).unwrap();
    }
    for file in placeholders {
        art::write_placeholder(&dir.path().join(file), file, Frame::Red).unwrap();
    }
    dir
}

fn names(missing: &[MissingArt]) -> Vec<&str> {
    missing.iter().map(|item| item.name.as_str()).collect()
}

#[test]
fn a_card_with_no_versions_or_only_placeholders_needs_art() {
    let dir = set(
        &[
            ("bolt.toml", "name = \"Lightning Bolt\"\n"),
            ("shock.toml", "name = \"Shock\"\nart_prompt = \"A spark\"\n"),
            ("angel.toml", "name = \"Serra Angel\"\n"),
            ("dragon.toml", "name = \"Shivan Dragon\"\n"),
        ],
        &["art/Serra Angel.png", "art/shivan_dragon-2.png"],
        &["art/shock.png", "art/shock-2.png", "art/shivan_dragon.png"],
    );
    let missing = cards_without_art(dir.path());
    // Shivan Dragon shows a placeholder, but has real art as version 2.
    assert_eq!(names(&missing), ["Lightning Bolt", "Shock"]);
    assert!(!missing[0].has_prompt);
    assert!(missing[1].has_prompt);
    assert_eq!(missing[0].path, dir.path().join("cards/bolt.toml"));
    assert_eq!(missing[0].face, 0);
}

#[test]
fn a_missing_file_is_no_art_but_another_real_file_is() {
    let dir = set(
        &[
            ("bolt.toml", "name = \"Lightning Bolt\"\nart = \"art/gone.png\"\n"),
            ("angel.toml", "name = \"Serra Angel\"\nart = \"scans/angel.png\"\n"),
        ],
        &[],
        &[],
    );
    std::fs::create_dir_all(dir.path().join("scans")).unwrap();
    image::RgbImage::new(64, 48).save(dir.path().join("scans/angel.png")).unwrap();
    assert_eq!(names(&cards_without_art(dir.path())), ["Lightning Bolt"]);
}

#[test]
fn card_images_and_broken_cards_are_skipped() {
    let dir = set(
        &[
            ("saga.toml", "name = \"History\"\ncard_image = \"scans/history.png\"\n"),
            ("broken.toml", "name = \n"),
            ("blank.toml", "name = \"Blank\"\ncard_image = \"  \"\n"),
        ],
        &[],
        &[],
    );
    assert_eq!(names(&cards_without_art(dir.path())), ["Blank"]);
}

#[test]
fn needs_art_follows_new_files() {
    let dir = set(&[("bolt.toml", "name = \"Lightning Bolt\"\n")], &[], &["art/lightning_bolt.png"]);
    let card = Card::from_toml("name = \"Lightning Bolt\"\n").unwrap();
    assert!(needs_art(dir.path(), &card));
    image::RgbImage::new(64, 48).save(dir.path().join("art/lightning_bolt-2.png")).unwrap();
    assert!(!needs_art(dir.path(), &card));
}

/// An art file saved in the same tick as the art folder was last read (on
/// Windows, within a few milliseconds; on a FAT or HFS+ disk, in the same
/// second), which leaves the folder's time as it was: the card no longer
/// needs art.
#[cfg(unix)]
#[test]
fn needs_art_follows_a_file_saved_in_the_same_tick() {
    use crate::folders::test_clock::{pin, set_folder_times};
    let dir = set(&[("bolt.toml", "name = \"Lightning Bolt\"\n")], &[], &["art/lightning_bolt.png"]);
    let card = Card::from_toml("name = \"Lightning Bolt\"\n").unwrap();
    let tick =
        std::time::SystemTime::now() - std::time::Duration::from_secs(3600) + std::time::Duration::from_millis(7);
    pin(tick);
    let art = dir.path().join("art");
    set_folder_times(&art, tick);
    assert!(needs_art(dir.path(), &card));
    image::RgbImage::new(64, 48).save(art.join("lightning_bolt-2.png")).unwrap();
    set_folder_times(&art, tick);
    assert!(!needs_art(dir.path(), &card));
}

#[test]
fn each_face_that_wants_art_is_checked_by_its_own_name() {
    let dfc = "name = \"Delver of Secrets\"\nlayout = \"transform\"\n\n[[faces]]\nname = \"Insectile Aberration\"\nart_prompt = \"A bug\"\n";
    let adventure = "name = \"Bonecrusher Giant\"\nlayout = \"adventure\"\n\n[[faces]]\nname = \"Stomp\"\n";
    let split = "name = \"Fire\"\nlayout = \"split\"\n\n[[faces]]\nname = \"Ice\"\n";
    let dir = set(
        &[("delver.toml", dfc), ("giant.toml", adventure), ("fire.toml", split)],
        &["art/delver_of_secrets.png", "art/bonecrusher_giant.png", "art/ice.png"],
        &[],
    );
    let missing = cards_without_art(dir.path());
    let found: Vec<(&str, usize, bool)> =
        missing.iter().map(|item| (item.name.as_str(), item.face, item.has_prompt)).collect();
    // The adventure shares its creature's art; Fire has none yet.
    assert_eq!(found, [("Insectile Aberration", 1, true), ("Fire", 0, false)]);
    assert_eq!(missing[0].path, dir.path().join("cards/delver.toml"));
}

#[test]
fn every_face_that_wants_art_with_art_or_without() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("card")).unwrap();
    std::fs::create_dir_all(root.join("card art")).unwrap();
    std::fs::write(root.join("card/bolt.toml"), "name = \"Bolt\"\nart_prompt = \"Lightning.\"\n").unwrap();
    std::fs::write(root.join("card art/bolt.png"), "x").unwrap();
    std::fs::write(
        root.join("card/delver.toml"),
        "name = \"Delver\"\nlayout = \"transform\"\n\n[[faces]]\nname = \"Aberration\"\n",
    )
    .unwrap();
    std::fs::write(root.join("card/scan.toml"), "name = \"Scan\"\ncard_image = \"scan.png\"\n").unwrap();
    let all = all_art_faces(root);
    let names: Vec<(&str, usize, bool)> =
        all.iter().map(|item| (item.name.as_str(), item.face, item.has_prompt)).collect();
    assert_eq!(names, [("Bolt", 0, true), ("Delver", 0, false), ("Aberration", 1, false)]);
}
