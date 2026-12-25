use super::*;

fn project(files: &[&str]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for file in files {
        let path = dir.path().join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"").unwrap();
    }
    dir
}

fn numbers(versions: &[ArtVersion]) -> Vec<(u32, &str)> {
    versions.iter().map(|v| (v.number, v.path.as_str())).collect()
}

#[test]
fn splits_the_version_suffix() {
    assert_eq!(split_version("serra_angel"), ("serra_angel", 1));
    assert_eq!(split_version("serra_angel-2"), ("serra_angel", 2));
    assert_eq!(split_version("serra_angel-12"), ("serra_angel", 12));
    assert_eq!(split_version("Serra Angel – 3"), ("Serra Angel", 3));
    assert_eq!(split_version("serra_angel-1"), ("serra_angel", 1));
    assert_eq!(split_version("serra-angel"), ("serra-angel", 1));
    assert_eq!(split_version("-3"), ("-3", 1));
    assert_eq!(split_version("bolt-2b"), ("bolt-2b", 1));
}

#[test]
fn finds_every_version_of_a_file_by_number() {
    let dir = project(&[
        "art/serra_angel.png",
        "art/serra_angel-10.png",
        "art/serra_angel-2.jpg",
        "art/serra_angel-3.WEBP",
        "art/serra_angel-notes.txt",
        "art/serra_angel-2.txt",
        "art/serra_angels.png",
        "art/shivan_dragon.png",
    ]);
    let versions = art_versions(dir.path(), "art/serra_angel-2.jpg");
    assert_eq!(
        numbers(&versions),
        [
            (1, "art/serra_angel.png"),
            (2, "art/serra_angel-2.jpg"),
            (3, "art/serra_angel-3.WEBP"),
            (10, "art/serra_angel-10.png"),
        ]
    );
    assert_eq!(art_versions(dir.path(), "art/serra_angel.png"), versions);
    assert_eq!(next_version_path(dir.path(), "art/serra_angel.png"), "art/serra_angel-11.png");
    assert_eq!(next_version_path(dir.path(), "art/shivan_dragon.png"), "art/shivan_dragon-2.png");
    assert_eq!(next_version_path(dir.path(), "art/missing.jpg"), "art/missing-2.jpg");
    assert!(art_versions(dir.path(), "nowhere/x.png").is_empty());
    assert_eq!(highest_version(dir.path(), "art/serra_angel.png"), 10);
    assert_eq!(highest_version(dir.path(), "art/missing.png"), 1);
    assert_eq!(numbered_path("art/serra_angel-2.jpg", 12, "png"), "art/serra_angel-12.png");
    assert_eq!(numbered_path("art/Serra Angel – 2.jpg", 1, "png"), "art/Serra Angel.png");
    assert_eq!(numbered_path("x.png", 1, "png"), "x.png");
}

#[test]
fn a_card_without_art_uses_its_name() {
    let dir = tempfile::tempdir().unwrap();
    let mut card = Card::named("Serra Angel");
    assert_eq!(card_art_path(dir.path(), &card), "card art/serra_angel.png");
    card.art = Some("art/angel-2.png".into());
    assert_eq!(card_art_path(dir.path(), &card), "art/angel-2.png");
}

#[test]
fn matches_versions_by_name() {
    let dir = project(&[
        "art/jace_the_mind_sculptor.png",
        "art/Jace, the Mind Sculptor – 2.png",
        "art/JACE THE MIND SCULPTOR—4.jpg",
        "art/jace.png",
        "art/sub/jace_the_mind_sculptor-3.png",
    ]);
    let root = dir.path();
    let mut card = Card::named("Jace, the Mind Sculptor");
    let versions = card_versions(root, &card);
    assert_eq!(
        numbers(&versions),
        [
            (1, "art/jace_the_mind_sculptor.png"),
            (2, "art/Jace, the Mind Sculptor – 2.png"),
            (3, "art/sub/jace_the_mind_sculptor-3.png"),
            (4, "art/JACE THE MIND SCULPTOR—4.jpg"),
        ]
    );
    assert_eq!(primary_art(root, &card).as_deref(), Some("art/jace_the_mind_sculptor.png"));
    assert_eq!(primary_number(&card, &versions), Some(1));
    assert_eq!(highest_card_version(root, &card), 4);
    assert_eq!(card_version_path(root, &card, 5), "art/jace_the_mind_sculptor-5.png");
    assert_eq!(next_card_version(root, &card), 5);
    assert_eq!(next_card_version(root, &Card::named("Shivan Dragon")), 1);

    // An explicit `art` wins and, matching the name, keeps the list.
    card.art = Some("art/Jace, the Mind Sculptor – 2.png".into());
    assert_eq!(primary_art(root, &card).as_deref(), card.art.as_deref());
    assert_eq!(card_versions(root, &card), versions);
    assert_eq!(primary_number(&card, &versions), Some(2));

    // One that doesn't match the name lists its own versions.
    card.art = Some("art/jace.png".into());
    assert_eq!(numbers(&card_versions(root, &card)), [(1, "art/jace.png")]);
    assert_eq!(card_version_path(root, &card, 2), "art/jace-2.png");

    // Renaming the card matches other files.
    let renamed = Card::named("Jace");
    assert_eq!(numbers(&card_versions(root, &renamed)), [(1, "art/jace.png")]);
    let nothing = Card::named("Shivan Dragon");
    assert!(card_versions(root, &nothing).is_empty());
    assert_eq!(primary_art(root, &nothing), None);
}

#[test]
fn new_versions_are_named_after_the_card() {
    let dir = project(&["art/other.png", "art/Serra Angel – 2.png"]);
    let root = dir.path();
    // The lowest match's base.
    assert_eq!(version_base(root, &Card::named("Serra Angel")), "art/Serra Angel.png");
    // No match: the slug if it matches the name, else the clean name.
    assert_eq!(version_base(root, &Card::named("Shivan Dragon")), "art/shivan_dragon.png");
    assert_eq!(version_base(root, &Card::named("Jace, the Mind Sculptor")), "art/jace_the_mind_sculptor.png");
    assert_eq!(version_base(root, &Card::named("Niv-Mizzet, Parun")), "art/NivMizzet Parun.png");
    assert_eq!(version_base(root, &Card::named("Lim-Dûl's Vault")), "art/LimDuls Vault.png");
    // An `art` elsewhere in card art/ keeps its base.
    let mut card = Card::named("Shivan Dragon");
    card.art = Some("art/other.png".into());
    assert_eq!(version_base(root, &card), "art/other.png");
    card.art = Some("../elsewhere/other.png".into());
    assert_eq!(version_base(root, &card), "art/shivan_dragon.png");
}

#[test]
fn a_copy_keeps_its_sources_real_format() {
    let dir = project(&[]);
    let root = dir.path();
    std::fs::create_dir_all(root.join("art")).unwrap();
    std::fs::write(root.join("art/divination.jpg"), b"\xFF\xD8\xFF\xE0\0\x10JFIF\0").unwrap();
    let mut card = Card::named("Divination");
    card.art = Some("art/divination.jpg".into());
    let number = next_card_version(root, &card);
    assert_eq!(number, 2);
    let source = root.join("art/divination.jpg");
    assert_eq!(copy_version_path(root, &card, number, Some(&source)), "art/divination-2.jpg");
    // A JPEG named .png copies as a .jpg too; nothing to copy is a PNG.
    std::fs::rename(&source, root.join("art/divination.png")).unwrap();
    assert_eq!(copy_version_path(root, &card, 2, Some(&root.join("art/divination.png"))), "art/divination-2.jpg");
    assert_eq!(copy_version_path(root, &card, 2, None), "art/divination-2.png");
}

#[test]
fn printed_versions_cycle_over_the_copies() {
    let dir = project(&["art/lightning_bolt.png", "art/lightning_bolt-2.png", "art/Lightning Bolt – 3.png"]);
    let root = dir.path();
    let mut card = Card::named("Lightning Bolt");
    assert_eq!(printed_art(root, &card), ["art/lightning_bolt.png"]);
    card.printed_art = vec![1, 3, 9];
    let printed = printed_art(root, &card);
    assert_eq!(printed, ["art/lightning_bolt.png", "art/Lightning Bolt – 3.png"]);
    let copies: Vec<_> = (0..4).map(|copy| art_for_copy(&printed, copy).unwrap()).collect();
    assert_eq!(copies, [&printed[0], &printed[1], &printed[0], &printed[1]]);
    // Unknown numbers only: the art shown.
    card.printed_art = vec![7];
    card.art = Some("art/lightning_bolt-2.png".into());
    assert_eq!(printed_art(root, &card), ["art/lightning_bolt-2.png"]);
    assert_eq!(art_for_copy(&[], 3), None);
    assert!(printed_art(root, &Card::named("Nothing")).is_empty());
}

#[test]
fn edits_only_the_art_lines() {
    let dir = project(&["art/lightning_bolt.png", "art/Lightning Bolt – 2.png", "art/lightning_bolt-3.png"]);
    let root = dir.path();
    let text = "# Bolt\nname = \"Lightning Bolt\" # the classic\nart = \"art/lightning_bolt.png\"\nrules_text = \"Deal 3.\"\n\n[ai]\nnote = \"x\"\n";

    // Showing v2 sets `art`; v1, the default by name, removes it.
    let v2 = use_art_text(root, text, 0, "art/Lightning Bolt – 2.png").unwrap();
    assert!(v2.contains("art = \"art/Lightning Bolt – 2.png\"\n"), "{v2}");
    let v1 = use_art_text(root, &v2, 0, "art/lightning_bolt.png").unwrap();
    assert!(!v1.contains("art ="), "{v1}");
    assert!(v1.contains("name = \"Lightning Bolt\" # the classic\n"));

    // Printing v3 too, then v1 off, then v3 off (nothing left: refused).
    let both = toggle_printed_text(root, text, 0, 3).unwrap().unwrap();
    assert!(both.contains("printed_art = [1, 3]\n"), "{both}");
    assert!(both.ends_with("[ai]\nnote = \"x\"\n"), "{both}");
    let three = toggle_printed_text(root, &both, 0, 1).unwrap().unwrap();
    assert!(three.contains("printed_art = [3]\n"), "{three}");
    assert_eq!(toggle_printed_text(root, &three, 0, 3).unwrap(), None);
    // Back to just the version shown: the default, so no line.
    let back =
        toggle_printed_text(root, &toggle_printed_text(root, &three, 0, 1).unwrap().unwrap(), 0, 3).unwrap().unwrap();
    assert!(!back.contains("printed_art"), "{back}");
    let card = Card::from_toml(&both).unwrap();
    assert_eq!(printed_numbers(&card, &card_versions(root, &card)), [1, 3]);
}

#[test]
fn adopted_art_is_shown_and_printed() {
    let dir = project(&["art/lightning_bolt.png", "art/lightning_bolt-2.png"]);
    let root = dir.path();
    let text = "name = \"Lightning Bolt\"\nprinted_art = [1]\nrules_text = \"Deal 3.\"\n";
    let adopted = adopt_art_text(root, text, 0, "art/lightning_bolt-2.png").unwrap();
    assert_eq!(adopted, "name = \"Lightning Bolt\"\nrules_text = \"Deal 3.\"\nart = \"art/lightning_bolt-2.png\"\n");
    // Version 1 by name needs no line at all.
    let first = adopt_art_text(root, "name = \"Lightning Bolt\"\n", 0, "art/lightning_bolt.png").unwrap();
    assert_eq!(first, "name = \"Lightning Bolt\"\n");
}

#[test]
fn adopted_face_art_goes_in_the_face_table() {
    let dir = project(&["art/insectile_aberration.png", "art/insectile_aberration-2.png"]);
    let root = dir.path();
    let text = "name = \"Delver of Secrets\"\nlayout = \"transform\"\n\n[[faces]]\nname = \"Insectile Aberration\"\nart = \"art/gone.png\"\n";
    let second = adopt_art_text(root, text, 1, "art/insectile_aberration-2.png").unwrap();
    assert!(
        second.ends_with("name = \"Insectile Aberration\"\nart = \"art/insectile_aberration-2.png\"\n"),
        "{second}"
    );
    assert!(second.starts_with("name = \"Delver of Secrets\"\nlayout = \"transform\"\n"), "{second}");
    let first = adopt_art_text(root, text, 1, "art/insectile_aberration.png").unwrap();
    assert!(!first.contains("art ="), "{first}");
    assert!(adopt_art_text(root, text, 2, "art/x.png").is_err());
}

#[test]
fn face_edits_touch_only_the_face_table() {
    let dir = project(&["art/insectile_aberration.png", "art/insectile_aberration-2.png", "art/delver_of_secrets.png"]);
    let root = dir.path();
    let text = "name = \"Delver of Secrets\" # front\nlayout = \"transform\"\n\n[[faces]]\nname = \"Insectile Aberration\"\nrules_text = \"Flying\"\n\n[[faces]]\nname = \"Third\"\n";
    let v2 = use_art_text(root, text, 1, "art/insectile_aberration-2.png").unwrap();
    assert!(
        v2.contains("rules_text = \"Flying\"\nart = \"art/insectile_aberration-2.png\"\n\n[[faces]]\nname = \"Third\""),
        "{v2}"
    );
    assert_eq!(use_art_text(root, &v2, 1, "art/insectile_aberration.png").unwrap(), text);
    let both = toggle_printed_text(root, text, 1, 2).unwrap().unwrap();
    assert!(both.contains("rules_text = \"Flying\"\nprinted_art = [1, 2]\n\n[[faces]]"), "{both}");
    let card = Card::from_toml(&both).unwrap();
    assert!(card.printed_art.is_empty());
    assert_eq!(card.faces[0].printed_art, [1, 2]);
    assert_eq!(printed_art(root, &card.face(1).unwrap()).len(), 2);
    assert_eq!(
        toggle_printed_text(root, &toggle_printed_text(root, &both, 1, 2).unwrap().unwrap(), 1, 1).unwrap(),
        None
    );
    assert!(toggle_printed_text(root, text, 3, 1).is_err());
}

#[test]
fn another_cards_art_is_copied_to_the_cards_own() {
    let dir = project(&["card art/giant_of_uvberget.png", "card art/giant_of_uvberget-2.png"]);
    let root = dir.path();
    // Only an image is copied.
    for art in ["card art/giant_of_uvberget.png", "card art/giant_of_uvberget-2.png"] {
        image::RgbImage::new(2, 2).save(root.join(art)).unwrap();
    }
    let mut tower = Card::named("The Leaning Tower of Norrbärke");
    tower.art = Some("card art/giant_of_uvberget-2.png".into());
    // Named as the app names a card's new versions, so it matches the card's
    // name: its slug, accents folded as in its card file ("Norrbarke").
    let copy =
        ("card art/giant_of_uvberget-2.png".to_string(), "card art/the_leaning_tower_of_norrbarke.png".to_string());
    assert_eq!(own_copy(root, &tower, None), Some(copy));
    // A version of its own already there: the copy is its next version.
    std::fs::write(root.join("card art/the_leaning_tower_of_norrbarke.png"), b"").unwrap();
    let (_, to) = own_copy(root, &tower, None).unwrap();
    assert_eq!(to, "card art/the_leaning_tower_of_norrbarke-2.png");
    // Its own version, no image, or an image outside the art folder: nothing to copy.
    tower.art = Some("card art/the_leaning_tower_of_norrbarke.png".into());
    assert_eq!(own_copy(root, &tower, None), None);
    tower.art = Some("card art/gone.png".into());
    assert_eq!(own_copy(root, &tower, None), None);
    tower.art = Some("../card art/giant_of_uvberget.png".into());
    assert_eq!(own_copy(root, &tower, None), None);
    let giant = Card { art: Some("card art/giant_of_uvberget-2.png".into()), ..Card::named("Giant of Uvberget") };
    assert_eq!(own_copy(root, &giant, None), None);
}

#[test]
fn art_named_with_accents_dropped_still_matches() {
    // Art an older version named "Norrbrke" (accents dropped), not renamed.
    let dir = project(&["card art/The Leaning Tower of Norrbrke.png", "card art/giant_of_uvberget.png"]);
    let root = dir.path();
    image::RgbImage::new(2, 2).save(root.join("card art/giant_of_uvberget.png")).unwrap();
    let tower = Card::named("The Leaning Tower of Norrbärke");
    let old = "card art/The Leaning Tower of Norrbrke.png";
    image::RgbImage::new(2, 2).save(root.join(old)).unwrap();
    assert_eq!(numbers(&card_versions(root, &tower)), [(1, old)]);
    assert_eq!(primary_art(root, &tower).as_deref(), Some(old));
    // A new version gets the folded name, beside it, and both are versions.
    assert_eq!(next_card_version(root, &tower), 2);
    let new = card_version_path(root, &tower, 2);
    assert_eq!(new, "card art/the_leaning_tower_of_norrbarke-2.png");
    std::fs::write(root.join(&new), b"").unwrap();
    assert_eq!(numbers(&card_versions(root, &tower)), [(1, old), (2, new.as_str())]);
    assert_eq!(card_version_path(root, &tower, 3), "card art/the_leaning_tower_of_norrbarke-3.png");
    // Neither file is unmatched, and the card isn't without art.
    let giant = Card::named("Giant of Uvberget");
    assert!(crate::lint::art::unmatched_art(root, &[&tower, &giant]).is_empty());
    assert!(!crate::art_missing::needs_art(root, &tower));
    let ids: Vec<&str> = crate::lint::art::card_art_lints(root, &tower).iter().map(|lint| lint.id).collect();
    assert!(ids.is_empty(), "{ids:?}");
    // The other way round: the copy of another card's art takes the next
    // folded name too.
    let copying = Card { art: Some("card art/giant_of_uvberget.png".into()), ..tower.clone() };
    let (_, to) = own_copy(root, &copying, None).unwrap();
    assert_eq!(to, "card art/the_leaning_tower_of_norrbarke-3.png");
    // Names that differ only in accents share art, and are linted.
    let other = Card::named("The Leaning Tower of Norrbarke");
    assert!(crate::lint::art::shared_key_lints(&[&tower, &other]).iter().all(Option::is_some));
    let plain = Card::named("The Leaning Tower of Norrbrke");
    assert!(crate::lint::art::shared_key_lints(&[&tower, &plain]).iter().all(Option::is_none));
}

#[test]
fn new_art_names_fold_accents() {
    let dir = project(&[]);
    let root = dir.path();
    let base = |name: &str| version_base(root, &Card::named(name));
    assert_eq!(base("Bjära"), "card art/bjara.png");
    assert_eq!(base("Ödegården"), "card art/odegarden.png");
    assert_eq!(base("Straße der Æsir"), "card art/strasse_der_aesir.png");
    // A name its slug doesn't key as keeps its words, folded.
    assert_eq!(base("Ödets-Äng"), "card art/OdetsAng.png");
    assert_eq!(base("Lim-Dûl's Vault"), "card art/LimDuls Vault.png");
}

/// A card's `art` naming a file outside the set (`..`, a full path) or a
/// file that isn't an image is shown as the card's art, but a copy (New
/// Art Version, an export) never starts from it.
#[test]
fn a_copy_starts_only_from_an_image_inside_the_set() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("set");
    std::fs::create_dir_all(root.join("card art")).unwrap();
    let secret = dir.path().join("secret.png");
    std::fs::write(&secret, "token = \"SECRET\"\n").unwrap();
    image::RgbImage::new(2, 2).save(dir.path().join("photo.png")).unwrap();
    std::fs::write(root.join("card art/fake.png"), "token = \"SECRET\"\n").unwrap();
    image::RgbImage::new(2, 2).save(root.join("card art/bear.png")).unwrap();
    let full = dir.path().join("photo.png").to_string_lossy().replace('\\', "/");
    let card = |art: &str| Card { art: Some(art.into()), ..Card::named("Bear") };
    for art in ["../secret.png", "../photo.png", full.as_str(), "card art/fake.png"] {
        assert_eq!(primary_art(&root, &card(art)).as_deref(), Some(art), "shown as the card's art");
        assert_eq!(copyable_art(&root, &card(art)), None, "{art}");
    }
    assert_eq!(copyable_art(&root, &card("card art/bear.png")).as_deref(), Some("card art/bear.png"));
    assert_eq!(copyable_art(&root, &Card::named("Bear")).as_deref(), Some("card art/bear.png"));
}

/// The agent reuses another card's art by giving a new card its `art`:
/// the copy starts only from an image inside the art folder, never from a
/// path that leaves the set on Windows (`..\`), nor from a file that
/// isn't an image. On a Mac `card art/..\..\secret.png` is a file named
/// so inside `card art`, made here, so the macOS run covers the Windows
/// form too.
#[test]
fn a_card_owns_a_copy_only_of_an_image_in_the_art_folder() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("card art")).unwrap();
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbImage::new(2, 2).write_to(&mut png, image::ImageFormat::Png).unwrap();
    std::fs::write(root.join("card art/wolf.png"), png.get_ref()).unwrap();
    std::fs::write(root.join("card art/notes.png"), "token = \"SECRET\"\n").unwrap();
    #[cfg(unix)]
    std::fs::write(root.join("card art").join(r"..\..\secret.png"), png.get_ref()).unwrap();
    let card = |art: &str| Card { art: Some(art.into()), ..Card::named("Bear") };
    assert_eq!(
        own_copy(root, &card("card art/wolf.png"), None).map(|(from, _)| from).as_deref(),
        Some("card art/wolf.png")
    );
    for art in [r"card art/..\..\secret.png", "card art/notes.png", "card art/../card art/wolf.png"] {
        assert_eq!(own_copy(root, &card(art), None), None, "{art}");
    }
}
