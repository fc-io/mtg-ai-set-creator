//! Exporting the sample set (`examples/sample-set`, every layout) as a
//! `.mse-set`: the golden file that pins the format, the fields MSE reads,
//! and the round trip back to card files.

use std::path::{Path, PathBuf};

use card::{Card, CardLayout};
use mse::{ExportOptions, ImportOptions, Package};

fn sample() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sample-set")
}

/// The sample set's `set.toml` and card files as they were when the golden
/// file was written (no art), so changes to the sample don't move it.
fn frozen_sample() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sample-set")
}

fn golden() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sample-set-export.mse-set")
}

fn no_art() -> ExportOptions {
    ExportOptions { art: false, ..Default::default() }
}

fn set_text(path: &Path) -> String {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
    let mut text = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("set").unwrap(), &mut text).unwrap();
    text
}

/// The card block named `name`.
fn card<'a>(package: &'a Package, name: &str) -> &'a mse::tree::Entry {
    package.cards().find(|card| card.str("name") == name).unwrap_or_else(|| panic!("no card {name}"))
}

#[test]
fn the_sample_set_export_matches_the_golden_file() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("sample.mse-set");
    let report = mse::export(&frozen_sample(), &out, &no_art()).unwrap();
    assert_eq!(report.images, 0);
    if std::env::var_os("MSE_BLESS").is_some() {
        std::fs::copy(&out, golden()).unwrap();
    }
    assert_eq!(set_text(&out), set_text(&golden()), "MSE_BLESS=1 writes the golden file again");
}

/// Each card image in the zip is the face's art file, byte for byte, and
/// the `set` file reads back as written.
#[test]
fn the_zip_holds_each_art_file_as_it_is() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("sample.mse-set");
    mse::export(&sample(), &out, &ExportOptions::default()).unwrap();
    let package = Package::read(&out).unwrap();
    let cards = card::cockatrice::load_cards(&sample()).0;
    let mut art: Vec<Vec<u8>> = cards
        .iter()
        .flat_map(|card| (0..card.face_count()).filter(|ix| card.face_wants_art(*ix)).filter_map(|ix| card.face(ix)))
        .filter_map(|face| card::art_versions::primary_art(&sample(), &face))
        .map(|art| std::fs::read(sample().join(art)).unwrap())
        .collect();
    let mut images: Vec<Vec<u8>> =
        package.files.iter().filter(|(name, _)| name.starts_with("image")).map(|(_, bytes)| bytes.clone()).collect();
    assert!(!art.is_empty());
    art.sort();
    images.sort();
    assert!(art == images, "{} art files, {} images in the zip", art.len(), images.len());
    assert!(set_text(&out).contains("set_info:"));
}

#[test]
fn exports_the_fields_mse_reads() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("sample.mse-set");
    let report = mse::export(&sample(), &out, &ExportOptions::default()).unwrap();
    let cards = card::cockatrice::load_cards(&sample()).0;
    assert_eq!(report.cards, cards.len());
    let package = Package::read(&out).unwrap();
    assert_eq!(package.game(), "magic");
    assert_eq!(package.cards().count(), cards.len());
    assert_eq!(package.set[0].value, "2.0.2");
    let info = package.set.iter().find(|entry| entry.key == "set_info").unwrap();
    assert_eq!((info.str("title"), info.str("set_code")), ("Sample Set", "SMP"));

    // Every image named is in the zip, one per face with art of its own.
    assert_eq!(report.images, package.files.len());
    let faces: usize =
        cards.iter().map(|card| (0..card.face_count()).filter(|ix| card.face_wants_art(*ix)).count()).sum();
    assert_eq!(package.files.len(), faces);
    for card in package.cards() {
        for key in ["image", "image_2"] {
            let file = card.str(key);
            assert!(file.is_empty() || package.files.contains_key(file), "{file}");
        }
    }

    let serra = card(&package, "Serra Angel");
    assert_eq!(serra.str("casting_cost"), "3WW");
    assert_eq!(serra.str("super_type"), "<word-list-type>Creature</word-list-type>");
    assert_eq!(serra.str("sub_type"), "Angel");
    assert_eq!(serra.str("rarity"), "uncommon");
    assert_eq!(serra.str("rule_text"), "Flying\nVigilance");
    assert_eq!((serra.str("power"), serra.str("toughness")), ("4", "4"));

    let delver = card(&package, "Delver of Secrets");
    assert_eq!(delver.str("stylesheet"), "m15-mainframe-dfc");
    assert_eq!(delver.str("has_styling"), "true");
    assert_eq!(delver.get("styling_data").unwrap().str("dfc_type"), "transforming");
    assert_eq!(delver.str("name_2"), "Insectile Aberration");
    assert_eq!(delver.str("casting_cost"), "U");
    assert_eq!((delver.str("power_2"), delver.str("toughness_2")), ("3", "2"));
    assert!(delver.str("rule_text").starts_with("At the beginning of your upkeep, look at the top card"));

    let jace = card(&package, "Jace, the Mind Sculptor");
    assert_eq!(jace.str("stylesheet"), "m15-planeswalker");
    assert_eq!(jace.str("loyalty"), "3");
    assert_eq!(jace.str("loyalty_cost_1"), "+2");
    assert_eq!(jace.str("loyalty_cost_4"), "−12");
    assert!(jace.str("rule_text").starts_with("Look at the top card of target player's library."));

    let fire = card(&package, "Fire");
    assert_eq!(fire.str("stylesheet"), "m15-split-fusable");
    assert_eq!((fire.str("name_2"), fire.str("casting_cost_2")), ("Ice", "1U"));

    let tarkir = card(&package, "Invasion of Tarkir");
    assert_eq!(tarkir.str("stylesheet"), "m15-mainframe-battles");
    assert_eq!(tarkir.str("loyalty"), "5", "a battle's defense is MSE's loyalty");

    let benalia = card(&package, "History of Benalia");
    assert_eq!(benalia.str("stylesheet"), "m15-saga");
    assert_eq!(benalia.str("level_2_text"), "Knights you control get +2/+1 until end of turn.");
    assert!(benalia.str("special_text").contains("\nI, II — Create a 2/2 white Knight"));
}

#[test]
fn round_trips_the_sample_set_through_mse() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("sample.mse-set");
    mse::export(&sample(), &out, &ExportOptions::default()).unwrap();
    let root = dir.path().join("again");
    let report = mse::import(&out, &root, ImportOptions::default()).unwrap();
    let before = card::cockatrice::load_cards(&sample()).0;
    let after = card::cockatrice::load_cards(&root).0;
    assert_eq!(report.imported.len(), before.len());
    assert_eq!(report.images.len(), Package::read(&out).unwrap().files.len());
    assert_eq!(card::project::load_set(&root).unwrap().name, "Sample Set");

    let find = |name: &str| after.iter().find(|card| card.name == name).unwrap_or_else(|| panic!("{name}"));
    for card in &before {
        let again = find(&card.name);
        let key = |card: &Card| {
            (
                card.mana_cost.clone(),
                card.frame(),
                card.type_line.clone(),
                card.rarity(),
                card.rules_text.clone(),
                card.flavor_text.clone(),
                (card.power.clone(), card.toughness.clone(), card.loyalty.clone(), card.defense.clone()),
                card.artist.clone(),
                card.collector_number.clone(),
            )
        };
        assert_eq!(key(again), key(card), "{}", card.name);
        // Meld cards go out as transform cards: MSE has no meld frame.
        if card.card_layout() != CardLayout::Meld {
            assert_eq!(again.card_layout(), card.card_layout(), "{}", card.name);
            assert_eq!(again.split_kind(), card.split_kind(), "{}", card.name);
        }
        assert_eq!(again.face_count(), card.face_count(), "{}", card.name);
        for (a, b) in again.faces.iter().zip(&card.faces) {
            assert_eq!(
                (&a.name, &a.mana_cost, &a.type_line, &a.rules_text, &a.flavor_text, &a.power, &a.toughness),
                (&b.name, &b.mana_cost, &b.type_line, &b.rules_text, &b.flavor_text, &b.power, &b.toughness),
                "{}",
                card.name
            );
        }
        // Its art came back, matched by name.
        for ix in 0..card.face_count() {
            if card.face_wants_art(ix) && card::art_versions::primary_art(&sample(), &card.face(ix).unwrap()).is_some()
            {
                assert!(
                    card::art_versions::primary_art(&root, &again.face(ix).unwrap()).is_some(),
                    "{} {ix}",
                    card.name
                );
            }
        }
    }
}

#[test]
fn exports_the_set_symbol_as_an_mse_symbol() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("set");
    std::fs::create_dir_all(root.join("card")).unwrap();
    std::fs::write(root.join("set.toml"), "name = \"Ring\"\n").unwrap();
    // The template's symbol, with nothing in set.toml.
    std::fs::create_dir_all(root.join("template/set-symbol")).unwrap();
    std::fs::write(root.join("card/bolt.toml"), "name = \"Bolt\"\n").unwrap();
    std::fs::write(
        root.join("template/set-symbol/symbol.svg"),
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100"><path fill="#000" fill-rule="evenodd" d="M10 50 A40 40 0 1 0 90 50 A40 40 0 1 0 10 50 Z M30 50 A20 20 0 1 0 70 50 A20 20 0 1 0 30 50 Z"/></svg>"##,
    )
    .unwrap();
    let out = dir.path().join("ring.mse-set");
    let report = mse::export(&root, &out, &no_art()).unwrap();
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    assert_eq!(report.images, 0);
    let package = Package::read(&out).unwrap();
    assert_eq!(mse::symbol::package_symbol(&package), Some("symbol1.mse-symbol"));
    let symbol = mse::symbol::parse(&String::from_utf8_lossy(&package.files["symbol1.mse-symbol"])).unwrap();
    // The ring: the disc, and the hole cut from it.
    assert_eq!(symbol.shape_count(), 2);

    // A symbol of strokes only: nothing MSE can draw, and the export says so.
    std::fs::write(
        root.join("template/set-symbol/symbol.svg"),
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><path d="M0 0 L10 10" stroke="black" fill="none"/></svg>"#,
    )
    .unwrap();
    let report = mse::export(&root, &out, &no_art()).unwrap();
    assert!(report.warnings.iter().any(|w| w.message.contains("not exported")), "{:?}", report.warnings);
    assert_eq!(mse::symbol::package_symbol(&Package::read(&out).unwrap()), None);
}

#[test]
fn round_trips_keyword_files_through_mse() {
    // Pirate Set's keywords become files; exported and imported again,
    // they come back as the same files, a subfolder's keyword too.
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Pirates");
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/pirate-set.mse-set");
    let report = mse::import(&fixture, &root, ImportOptions::default()).unwrap();
    assert_eq!(report.keywords, ["Letter of Marque", "Flood"]);
    assert!(root.join("keywords/letter-of-marque.toml").is_file() && root.join("keywords/flood.toml").is_file());
    assert!(!std::fs::read_to_string(root.join("set.toml")).unwrap().contains("[[keywords]]"));
    std::fs::create_dir_all(root.join("keywords/mechanics")).unwrap();
    std::fs::write(
        root.join("keywords/mechanics/swarm.toml"),
        "name = \"Swarm\"\npattern = \"Swarm {N}\"\nreminder = \"Create {N:a} Insect{N:s}. {This:creature} can't block.\"\n",
    )
    .unwrap();
    let out = dir.path().join("pirates.mse-set");
    mse::export(&root, &out, &no_art()).unwrap();
    let text = set_text(&out);
    assert!(text.contains("\tkeyword: Swarm\n"), "{text}");
    assert!(
        text.contains("Create {english_number_a(param1)} Insect{if param1.value == \"1\" then \"\" else \"s\"}. {if is_creaturish(card.type) or is_spell(card.type) or contains(card.type, match:\"Aura\") or contains(card.type, match:\"Equipment\") then this_or_that(\"creature\", upper:true) else this_or_that(\"type\", upper:true)} can't block."),
        "{text}"
    );
    let again = dir.path().join("Again");
    mse::import(&out, &again, ImportOptions::default()).unwrap();
    let names = |root: &Path| -> Vec<(String, String, String)> {
        let mut keywords: Vec<_> = card::project::load_set(root)
            .unwrap()
            .keywords
            .into_iter()
            .map(|k| (k.name, k.pattern, k.reminder))
            .collect();
        keywords.sort();
        keywords
    };
    assert_eq!(names(&again), names(&root));
    assert!(again.join("keywords/swarm.toml").is_file());
}

#[test]
fn round_trips_a_three_level_leveler_through_mse() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Levels");
    std::fs::create_dir_all(root.join("card")).unwrap();
    std::fs::write(root.join("set.toml"), "name = \"Levels\"\ncode = \"LVL\"\n").unwrap();
    let rules = "Level up {1}{U}\nLEVEL 1-2\n1/3\nFlying\nLEVEL 3-5\n2/4\nFlying\nLEVEL 6+\n4/5\nFlying, hexproof";
    let apprentice = Card {
        name: "Tideline Apprentice".into(),
        type_line: Some("Creature — Merfolk Wizard".into()),
        rules_text: Some(rules.into()),
        power: Some("0".into()),
        toughness: Some("2".into()),
        ..Card::named("Tideline Apprentice")
    };
    std::fs::write(root.join("card/tideline_apprentice.toml"), apprentice.to_toml()).unwrap();
    let out = dir.path().join("levels.mse-set");
    let report = mse::export(&root, &out, &no_art()).unwrap();
    assert!(report.warnings.iter().any(|w| w.message.contains("two level bands")), "{:?}", report.warnings);
    let package = Package::read(&out).unwrap();
    let entry = card(&package, "Tideline Apprentice");
    assert_eq!(entry.str("stylesheet"), "m15-leveler");
    assert_eq!((entry.str("level_1"), entry.str("power_2"), entry.str("toughness_3")), ("1-2", "1", "4"));
    assert!(entry.str("rule_text").starts_with("Level up "), "{}", entry.str("rule_text"));
    assert!(entry.str("level_3_text").contains("LEVEL 6+"), "{}", entry.str("level_3_text"));
    let again = dir.path().join("Again");
    mse::import(&out, &again, ImportOptions::default()).unwrap();
    let back = card::cockatrice::load_cards(&again).0;
    assert_eq!(back[0].card_layout(), CardLayout::Leveler);
    assert_eq!(back[0].rules_text.as_deref(), Some(rules));
    assert_eq!((back[0].power.as_deref(), back[0].toughness.as_deref()), (Some("0"), Some("2")));
}

/// A card whose `art` names a file outside the set (`..` or a full path)
/// never puts that file in the export, whatever it holds.
#[test]
fn art_outside_the_set_never_goes_into_the_export() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("set");
    std::fs::create_dir_all(root.join("card")).unwrap();
    std::fs::write(root.join("set.toml"), "name = \"Test\"\ncode = \"TST\"\n").unwrap();
    let secret = dir.path().join("secret.png");
    std::fs::write(&secret, "token = \"SECRET\"\n").unwrap();
    let full = secret.to_string_lossy().replace('\\', "/");
    for (file, art) in [("a", "../secret.png".to_string()), ("b", full)] {
        let text = format!("name = \"Card {file}\"\ntype_line = \"Instant\"\nart = \"{art}\"\n");
        std::fs::write(root.join(format!("card/{file}.toml")), text).unwrap();
    }
    let out = dir.path().join("out.mse-set");
    let report = mse::export(&root, &out, &ExportOptions::default()).unwrap();
    assert_eq!(report.images, 0, "{report:?}");
    let bytes = std::fs::read(&out).unwrap();
    let mut zip = zip::ZipArchive::new(std::fs::File::open(&out).unwrap()).unwrap();
    for ix in 0..zip.len() {
        let mut entry = zip.by_index(ix).unwrap();
        let name = entry.name().map(|name| name.to_string()).unwrap_or_default();
        let mut content = Vec::new();
        std::io::Read::read_to_end(&mut entry, &mut content).unwrap();
        assert!(!content.windows(6).any(|w| w == b"SECRET"), "{name} holds the file outside the set");
    }
    assert!(!bytes.is_empty());
}

/// Art behind a link out of the set nobody allowed on this computer
/// never goes into the export; the report says why.
#[cfg(unix)]
#[test]
fn art_behind_a_link_nobody_allowed_never_goes_into_the_export() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("set");
    let library = dir.path().join("library");
    std::fs::create_dir_all(root.join("card")).unwrap();
    std::fs::create_dir_all(&library).unwrap();
    std::fs::write(root.join("set.toml"), "name = \"Test\"\ncode = \"TST\"\n").unwrap();
    std::fs::write(library.join("bear.png"), [&b"\x89PNG\r\n\x1a\n"[..], &[0; 56]].concat()).unwrap();
    std::os::unix::fs::symlink(&library, root.join("card art")).unwrap();
    std::fs::write(root.join("card/bear.toml"), "name = \"Bear\"\ntype_line = \"Creature\"\n").unwrap();
    let out = dir.path().join("out.mse-set");
    let report = mse::export(&root, &out, &ExportOptions::default()).unwrap();
    assert_eq!(report.images, 0, "{report:?}");
    assert!(report.warnings.iter().any(|w| w.message.contains("“card art”")), "{:?}", report.warnings);
}

/// Art and a set symbol outside the set aren't exported, and the report
/// says which and why, so a set that shares files on purpose learns it.
#[test]
fn what_is_outside_the_set_is_left_out_and_said() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("set");
    std::fs::create_dir_all(root.join("card")).unwrap();
    std::fs::write(dir.path().join("photo.png"), [&b"\x89PNG\r\n\x1a\n"[..], &[0; 56]].concat()).unwrap();
    std::fs::write(dir.path().join("symbol.svg"), "<svg xmlns=\"http://www.w3.org/2000/svg\"/>").unwrap();
    std::fs::write(root.join("set.toml"), "name = \"Test\"\ncode = \"TST\"\nsymbol = \"../symbol.svg\"\n").unwrap();
    std::fs::write(root.join("card/bear.toml"), "name = \"Bear\"\ntype_line = \"Creature\"\nart = \"../photo.png\"\n")
        .unwrap();
    let report = mse::export(&root, &dir.path().join("out.mse-set"), &ExportOptions::default()).unwrap();
    let said: Vec<String> = report.warnings.iter().map(|w| format!("{:?}: {}", w.card, w.message)).collect();
    assert!(said.iter().any(|w| w.contains("Bear") && w.contains("../photo.png is outside the set")), "{said:?}");
    assert!(said.iter().any(|w| w.contains("symbol ../symbol.svg is outside the set")), "{said:?}");
}

/// Art and a set symbol named like a Windows device (`aux.png`) are in the
/// set, but can't be files on Windows: left out, and said so, not called
/// outside the set.
#[test]
fn art_named_like_a_windows_device_is_said_so() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("set");
    std::fs::create_dir_all(root.join("card")).unwrap();
    std::fs::create_dir_all(root.join("card art")).unwrap();
    std::fs::write(root.join("card art/aux.png"), [&b"\x89PNG\r\n\x1a\n"[..], &[0; 56]].concat()).unwrap();
    std::fs::write(root.join("con.svg"), "<svg xmlns=\"http://www.w3.org/2000/svg\"/>").unwrap();
    std::fs::write(root.join("set.toml"), "name = \"Test\"\ncode = \"TST\"\nsymbol = \"con.svg\"\n").unwrap();
    std::fs::write(
        root.join("card/bear.toml"),
        "name = \"Bear\"\ntype_line = \"Creature\"\nart = \"card art/aux.png\"\n",
    )
    .unwrap();
    let report = mse::export(&root, &dir.path().join("out.mse-set"), &ExportOptions::default()).unwrap();
    let said: Vec<String> = report.warnings.iter().map(|w| format!("{:?}: {}", w.card, w.message)).collect();
    assert!(!said.iter().any(|w| w.contains("outside")), "{said:?}");
    let device = "a name Windows keeps for a device";
    assert!(said.iter().any(|w| w.contains("Bear") && w.contains("aux.png") && w.contains(device)), "{said:?}");
    assert!(said.iter().any(|w| w.contains("symbol con.svg") && w.contains(device)), "{said:?}");
}

/// An import into a set whose card folder is a link out of it nobody
/// allowed on this computer writes nothing there and says why.
#[cfg(unix)]
#[test]
fn an_import_never_writes_through_a_link_nobody_allowed() {
    let dir = tempfile::tempdir().unwrap();
    let (root, outside) = (dir.path().join("set"), dir.path().join("their cards"));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(root.join("set.toml"), "name = \"Test\"\ncode = \"TST\"\n").unwrap();
    std::os::unix::fs::symlink(&outside, root.join("card")).unwrap();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/pirate-set.mse-set");
    let err = mse::import(&fixture, &root, ImportOptions::default()).unwrap_err();
    assert!(format!("{err:#}").contains("“card”"), "{err:#}");
    assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 0, "nothing written in the folder outside");
}
