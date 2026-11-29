//! Real `.mse-set` files saved by Magic Set Editor (`fixtures/README.md`):
//! read, imported into a set folder, and round-tripped back out.

use std::path::{Path, PathBuf};

use card::{Card, CardLayout};
use mse::{Conflict, ExportOptions, ImportOptions, Package, import::convert_card, tags};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
}

fn package(name: &str) -> Package {
    Package::read(&fixture(name)).unwrap()
}

/// The card named `name` in the package, converted.
fn card(package: &Package, name: &str) -> mse::import::Converted {
    package
        .cards()
        .filter_map(|entry| convert_card(entry, package))
        .find(|converted| converted.card.name == name)
        .unwrap_or_else(|| panic!("no card {name}"))
}

fn read_card(path: &Path) -> Card {
    Card::from_toml(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn reads_every_fixture() {
    // Files: the images, and Monster Hunter's set symbol.
    for (file, cards, files) in [
        ("pirate-set.mse-set", 249, 0),
        ("hunter-x-hunter.mse-set", 41, 0),
        ("monster-hunter.mse-set", 90, 89),
        ("will-wurzel.mse-set", 1, 1),
    ] {
        let package = package(file);
        assert_eq!(package.game(), "magic", "{file}");
        assert_eq!(package.cards().count(), cards, "{file}");
        assert_eq!(package.files.len(), files, "{file}");
    }
}

#[test]
fn reads_mse_0_3_keys_with_spaces() {
    let package = package("pirate-set.mse-set");
    assert_eq!(package.set[0].key, "mse_version");
    assert_eq!(package.set[0].value, "0.3.8");
    let cg01 = card(&package, "cg01");
    let card = &cg01.card;
    assert_eq!(card.mana_cost.as_deref(), Some("{1}{G}"));
    assert_eq!(card.type_line.as_deref(), Some("Creature"));
    assert_eq!(card.rarity.as_deref(), Some("common"));
    assert_eq!(card.artist.as_deref(), Some("Designed by James"));
    assert_eq!((card.power.as_deref(), card.toughness.as_deref()), (Some("1"), Some("1")));
    assert_eq!(card.color, None, "green follows from {{G}}");
    let rules = card.rules_text.as_deref().unwrap();
    assert!(rules.starts_with("Letter of marque {G}{G} (Whenever you cast"), "{rules}");
    assert!(rules.contains("\n{T}: Add {G} to your mana pool equal to cg01’s power.\n"), "{rules}");
    assert_eq!(cg01.kept, ["notes", "card_code_text", "copyright"]);
    let stash = card.extra["mse"].as_table().unwrap();
    assert_eq!(stash["notes"].as_str(), Some("power 0 or 1?\nTaking up a SMALL Slot"));

    let cannoneer = card_named(&package, "Goblin Cannoneer");
    assert_eq!(cannoneer.type_line.as_deref(), Some("Creature — Goblin Pirate"));
    assert_eq!(
        cannoneer.rules_text.as_deref(),
        Some(
            "Trample, haste\nAt the beginning of every end step, sacrifice Goblin Cannoneer unless you control an island."
        )
    );
    let kiora = card_named(&package, "Kiora mcWhatever");
    assert_eq!(kiora.type_line.as_deref(), Some("Planeswalker"));
    assert_eq!(kiora.rarity.as_deref(), Some("mythic"));
    assert_eq!(kiora.extra["mse"]["stylesheet"].as_str(), Some("m15-planeswalker"));
}

fn card_named(package: &Package, name: &str) -> Card {
    card(package, name).card
}

#[test]
fn reads_tagged_land_text() {
    let package = package("hunter-x-hunter.mse-set");
    let york = card_named(&package, "Yorknew City");
    assert_eq!(york.type_line.as_deref(), Some("Land"));
    assert_eq!(york.rarity.as_deref(), Some("uncommon"));
    assert_eq!(york.rules_text.as_deref(), Some("{T}: Add {R}\n{2}{R}: Create a Treasure token."));
    assert_eq!(york.flavor_text, None, "an empty <i-flavor> is no flavor text");
}

#[test]
fn reads_modal_double_faced_cards_and_sagas() {
    let package = package("monster-hunter.mse-set");
    let rajang = card(&package, "Rajang");
    let card = &rajang.card;
    assert_eq!(card.card_layout(), CardLayout::ModalDfc);
    assert_eq!(card.mana_cost.as_deref(), Some("{2}{U}{R}"));
    assert_eq!(card.type_line.as_deref(), Some("Legendary Creature — Ape"));
    assert_eq!(card.rarity.as_deref(), Some("rare"));
    assert_eq!(card.artist.as_deref(), Some("EV-Artwork"));
    assert_eq!(
        card.rules_text.as_deref(),
        Some("Prowess\nInstant and Sorcery spells you cast cost {1} less to cast.\n{4}{U}{R}: Transform Rajang.")
    );
    let back = &card.faces[0];
    assert_eq!(back.name, "Furious Rajang");
    assert_eq!(back.type_line.as_deref(), Some("Legendary Creature — Ape Wizard"));
    assert_eq!((back.power.as_deref(), back.toughness.as_deref()), (Some("7"), Some("5")));
    assert_eq!(back.artist.as_deref(), Some("Ryutei"));
    assert_eq!(rajang.images, [(0, "image43".to_string()), (1, "image_22".to_string())]);
    // The back's frame: gold with blue-to-red pinlines, as MSE draws it;
    // MSE's words are kept for export.
    assert_eq!(back.color.as_deref(), Some("blue, red, multicolor"));
    assert_eq!(card.face(1).unwrap().frame_color(), card.frame_color());
    assert_eq!(card.extra["mse"]["card_color_2"].as_str(), Some("blue, red, multicolor, horizontal"));
    assert!(rajang.warnings.iter().all(|warning| !warning.contains("frame colour")), "{:?}", rajang.warnings);

    let expedition = card_named(&package, "Expedition");
    assert_eq!(expedition.card_layout(), CardLayout::Saga);
    assert_eq!(expedition.type_line.as_deref(), Some("Enchantment — Story"));
    let rules = expedition.rules_text.as_deref().unwrap();
    let lines: Vec<&str> = rules.lines().collect();
    assert_eq!(lines.len(), 4, "{rules}");
    assert_eq!(
        lines[0],
        "(This Story enters the battlefield with a lore counter. Pay {G}{W} to add a lore counter. Sacrifice after III)"
    );
    assert_eq!(lines[1], "I — Search your library for a forest card, put it onto the battlefield, then shuffle.");
    assert!(lines[3].starts_with("III — For each creature you control"), "{rules}");
}

#[test]
fn reads_a_masterpiece_with_its_image() {
    let package = package("will-wurzel.mse-set");
    let will = card(&package, "Will Wurzel, Mastermind");
    assert_eq!(will.card.mana_cost.as_deref(), Some("{1}{U}{R}{W}"));
    assert_eq!(will.card.type_line.as_deref(), Some("Legendary Creature — Human Spellshaper"));
    assert_eq!(will.card.rarity.as_deref(), Some("special"));
    assert_eq!(will.card.extra["mse"]["rarity"].as_str(), Some("masterpiece"));
    assert!(will.card.rules_text.as_deref().unwrap().starts_with("Creatures you control have prowess.\n"));
    assert_eq!(will.images, [(0, "image1".to_string())]);
    assert_eq!(will.warnings, ["rarity “masterpiece” is special here"]);
}

#[test]
fn reads_the_pirate_sets_keywords() {
    let (set, warnings) = mse::import::convert_set(&package("pirate-set.mse-set"), "Pirate Set");
    assert!(warnings.iter().all(|warning| !warning.contains("keyword")), "{warnings:?}");
    let names: Vec<&str> = set.keywords.iter().map(|k| k.name.as_str()).collect();
    assert_eq!(names, ["Letter of Marque", "Flood"]);
    let marque = &set.keywords[0];
    assert_eq!(marque.pattern, "Letter of Marque {cost}");
    assert!(marque.reminder.is_empty());
    assert!(
        marque.rules.starts_with("Whenever you cast a creature that shares a color with CARDNAME"),
        "{}",
        marque.rules
    );
    assert_eq!(marque.matches("Letter of Marque {R}"), Some(vec![("cost".into(), "{R}".into())]));
    let flood = &set.keywords[1];
    assert_eq!((flood.pattern.as_str(), flood.written()), ("", "Flood"));
    // The keywords aren't kept raw any more.
    assert!(set.extra.get("mse").and_then(|mse| mse.get("keywords")).is_none());

    // A card with Letter of Marque keeps the reminder MSE wrote (the
    // keyword has no reminder text to draw), and lints clean.
    let package = package("pirate-set.mse-set");
    let rr02 = card_named(&package, "rr02");
    let rules = rr02.rules_text.as_deref().unwrap();
    assert!(rules.starts_with("Letter of Marque {R} (Whenever you cast"), "{rules}");
    let lints = card::keywords::lint(&rr02, &set.keywords);
    assert!(lints.is_empty(), "{lints:?}");
    let mut wrong = rr02.clone();
    wrong.rules_text = Some("Letter of Marque\nFlood 2".into());
    assert_eq!(card::keywords::lint(&wrong, &set.keywords).len(), 2);
}

#[test]
fn draws_the_reminder_mse_wrote_for_itself() {
    // Monster Hunter's Pack: MSE wrote its reminder on each card; the
    // card file has the keyword alone and the reminder is drawn.
    let package = package("monster-hunter.mse-set");
    let (set, _) = mse::import::convert_set(&package, "MH");
    let pack = set.keywords.iter().find(|k| k.name == "Pack").unwrap();
    assert_eq!(pack.pattern, "Pack {N}");
    assert!(pack.reminder.contains("search your library for {N} of this creature"), "{}", pack.reminder);
    let anteka = card_named(&package, "Anteka");
    assert_eq!(anteka.rules_text.as_deref(), Some("Pack 1"));
    let drawn = card::keywords::with_reminders(&anteka, &set.keywords);
    assert_eq!(
        drawn.rules_text.as_deref(),
        Some(
            "Pack 1 (When you cast this creature, you may search your library for 1 of this creature, and put it onto the battlefield tapped, then shuffle. There may be 4 of this creature in a deck.)"
        )
    );
}

#[test]
fn imports_into_a_new_set() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Monster Hunter");
    let report = mse::import(&fixture("monster-hunter.mse-set"), &root, ImportOptions::default()).unwrap();
    assert!(report.new_set);
    assert_eq!(report.set_name, "Monster Hunter: Entering New Age");
    assert_eq!(report.imported.len(), 90);
    assert_eq!(report.unnamed, 0);
    assert_eq!(report.images.len(), 88);
    assert!(report.summary().starts_with("Imported 90 cards and 88 images"), "{}", report.summary());

    let set = card::project::load_set(&root).unwrap();
    assert_eq!(set.name, "Monster Hunter: Entering New Age");
    // MSE's set symbol is the new set's template/set-symbol/symbol.svg,
    // and nothing of it is in the set's folder or set.toml.
    assert_eq!(report.symbol, Some(("template/set-symbol/symbol.svg".to_string(), true)));
    assert!(set.extra.get("symbol").is_none());
    assert!(!root.join("symbol.svg").exists());
    let svg = std::fs::read_to_string(root.join("template/set-symbol/symbol.svg")).unwrap();
    assert!(svg.starts_with("<svg") && svg.contains("<mask"), "{}", &svg[..200]);
    let info = set.extra["mse"].get("set_info");
    assert!(info.and_then(|info| info.get("symbol")).is_none());
    assert_eq!(set.extra["mse"]["stylesheet"].as_str(), Some("m15-altered"));
    assert_eq!(card::cockatrice::load_cards(&root).0.len(), 90);

    // The Rajang file, and its art matched to both faces by name.
    let rajang = root.join("card/rajang.toml");
    let text = std::fs::read_to_string(&rajang).unwrap();
    assert!(text.starts_with("name = \"Rajang\"\nlayout = \"modal_dfc\"\nmana_cost = \"{2}{U}{R}\"\n"), "{text}");
    assert!(text.contains("[[faces]]\nname = \"Furious Rajang\"\n"), "{text}");
    let card = read_card(&rajang);
    let front = card::art_versions::primary_art(&root, &card).unwrap();
    assert_eq!(front, "card art/rajang.png");
    let back = card::art_versions::primary_art(&root, &card.face(1).unwrap()).unwrap();
    assert_eq!(back, "card art/furious_rajang.png");
    assert_eq!(
        std::fs::read(root.join(&front)).unwrap(),
        Package::read(&fixture("monster-hunter.mse-set")).unwrap().files["image43"]
    );
}

#[test]
fn imports_into_an_existing_set_with_conflicts() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("set.toml"), "name = \"Mine\"\ncode = \"MIN\"\n").unwrap();
    std::fs::create_dir_all(root.join("template/set-symbol")).unwrap();
    std::fs::write(root.join("template/set-symbol/symbol.svg"), "<svg>mine</svg>").unwrap();
    card::project::create_card(root, &Card { rules_text: Some("Mine.".into()), ..Card::named("Rajang") }).unwrap();
    let file = fixture("monster-hunter.mse-set");

    let skip = mse::import(&file, root, ImportOptions { conflict: Conflict::Skip, art: false }).unwrap();
    assert!(!skip.new_set);
    assert_eq!(skip.set_name, "Mine");
    assert_eq!(skip.skipped, ["Rajang"]);
    assert_eq!(skip.imported.len(), 89);
    assert_eq!(read_card(&root.join("card/rajang.toml")).rules_text.as_deref(), Some("Mine."));
    assert!(skip.images.is_empty());
    // Its symbol is offered beside the set's, not used.
    assert_eq!(skip.symbol, Some(("template/set-symbol/symbol (imported).svg".to_string(), false)));
    assert!(skip.symbol_line().unwrap().contains("to use it"));
    assert!(root.join("template/set-symbol/symbol (imported).svg").exists());
    assert_eq!(std::fs::read_to_string(root.join("template/set-symbol/symbol.svg")).unwrap(), "<svg>mine</svg>");
    // The set's set.toml stays as it was; the keyword it lacks is a file.
    let text = std::fs::read_to_string(root.join("set.toml")).unwrap();
    assert!(text.starts_with("name = \"Mine\"\ncode = \"MIN\"\n") && !text.contains("Pack"), "{text}");
    assert_eq!(skip.keywords, ["Pack"]);
    assert!(root.join("keywords/pack.toml").is_file() && root.join("keywords/README.md").is_file());
    assert_eq!(card::project::load_set(root).unwrap().keywords[0].pattern, "Pack {N}");

    // Again: every card is there now.
    let rename = mse::import(&file, root, ImportOptions { conflict: Conflict::Rename, art: true }).unwrap();
    assert!(rename.keywords.is_empty(), "added once");
    assert_eq!(std::fs::read_to_string(root.join("set.toml")).unwrap(), text);
    assert_eq!(rename.renamed.len(), 90);
    assert_eq!(rename.renamed[0].1, format!("{} (imported)", rename.renamed[0].0));
    let renamed = root.join("card/rajang_imported.toml");
    assert_eq!(read_card(&renamed).name, "Rajang (imported)");
    assert_eq!(
        card::art_versions::primary_art(root, &read_card(&renamed)).as_deref(),
        Some("card art/rajang_imported.png")
    );

    let overwrite = mse::import(&file, root, ImportOptions { conflict: Conflict::Overwrite, art: true }).unwrap();
    assert_eq!(overwrite.overwritten.len(), 90);
    let rajang = read_card(&root.join("card/rajang.toml"));
    assert_eq!(rajang.faces[0].name, "Furious Rajang");
    assert_eq!(rajang.art, None);
    assert_eq!(card::art_versions::primary_art(root, &rajang).as_deref(), Some("card art/rajang.png"));
    // Again: its image is a new version, shown.
    mse::import(&file, root, ImportOptions { conflict: Conflict::Overwrite, art: true }).unwrap();
    let rajang = read_card(&root.join("card/rajang.toml"));
    assert_eq!(rajang.art.as_deref(), Some("card art/rajang-2.png"));
    assert_eq!(rajang.faces[0].art.as_deref(), Some("card art/furious_rajang-2.png"));
    assert!(root.join("card art/rajang-2.png").exists());
}

#[test]
fn round_trips_mse_to_cards_to_mse() {
    let dir = tempfile::tempdir().unwrap();
    for file in ["monster-hunter.mse-set", "pirate-set.mse-set", "hunter-x-hunter.mse-set", "will-wurzel.mse-set"] {
        let root = dir.path().join(file);
        mse::import(&fixture(file), &root, ImportOptions::default()).unwrap();
        let out = dir.path().join(format!("again-{file}"));
        let set = card::project::load_set(&root).unwrap();
        let options = ExportOptions { stylesheet: mse::default_stylesheet(&set), art: true };
        let report = mse::export(&root, &out, &options).unwrap();
        let before = package(file);
        let after = Package::read(&out).unwrap();
        assert_eq!(after.cards().count(), before.cards().count(), "{file}");
        let symbols = before.files.keys().filter(|name| name.ends_with(".mse-symbol")).count();
        assert_eq!(report.images, before.files.len() - symbols, "{file}");
        // The set symbol goes back as MSE wrote it.
        if let Some(name) = mse::symbol::package_symbol(&before) {
            assert_eq!(mse::symbol::package_symbol(&after), Some(mse::export::SYMBOL_FILE), "{file}");
            assert_eq!(after.files[mse::export::SYMBOL_FILE], before.files[name], "{file}");
        }
        assert_eq!(after.set.iter().find(|e| e.key == "stylesheet").unwrap().value, options.stylesheet);

        // Cards are exported in file order (by name); compare by name.
        let fields = |package: &Package| {
            // The reminder text MSE adds after the set's keywords itself.
            let keywords = mse::keywords::of_package(package);
            let mut cards: Vec<Vec<(String, String)>> = package
                .cards()
                .map(|card| {
                    let mut out = Vec::new();
                    for key in [
                        "name",
                        "name_2",
                        "casting_cost",
                        "casting_cost_2",
                        "rarity",
                        "power",
                        "toughness",
                        "power_2",
                        "toughness_2",
                        "loyalty",
                        "illustrator",
                        "notes",
                        "card_code_text",
                        "stylesheet",
                    ] {
                        let value = tags::plain(card.str(key));
                        let value = if key == "rarity" && value.is_empty() { "common".into() } else { value };
                        // A token's type line gives it MSE's token frame.
                        let value = if key == "stylesheet" && value == "m15-token" { String::new() } else { value };
                        // Cards of one name are renamed on import.
                        let value = match value.split_once(" (imported") {
                            Some((name, _)) if key == "name" => name.to_string(),
                            _ => value,
                        };
                        out.push((key.to_string(), value));
                    }
                    for key in ["super_type", "sub_type", "rule_text", "rule_text_2", "flavor_text"] {
                        let text = mse::keywords::strip_auto_reminders(card.str(key), &keywords);
                        out.push((key.to_string(), tags::plain(&text)));
                    }
                    out
                })
                .collect();
            cards.sort();
            cards
        };
        let (before, after) = (fields(&before), fields(&after));
        for (a, b) in before.iter().zip(&after) {
            assert_eq!(a, b, "{file}");
        }
        if file == "monster-hunter.mse-set" {
            // Rajang's back goes out in MSE's words, as it came in.
            let again = Package::read(&out).unwrap();
            let rajang = again.cards().find(|card| card.str("name") == "Rajang").unwrap();
            assert_eq!(rajang.str("card_color_2"), "blue, red, multicolor, horizontal");
            assert_eq!(rajang.str("card_color"), "");
        }
    }
}

#[test]
fn splits_reminders_mse_merged() {
    // MSE merged Toxic's and Pack's reminders into one parenthesis on
    // Altaroth and Vespoid; Pack's is the app's to draw, Toxic's stays.
    let package = package("monster-hunter.mse-set");
    let (set, _) = mse::import::convert_set(&package, "MH");
    let pack = "(When you cast this creature, you may search your library for 1 of this creature, and put it onto the battlefield tapped, then shuffle. There may be 4 of this creature in a deck.)";
    for (name, rules) in [
        ("Altaroth", "Toxic 2, Pack 1 (Players dealt combat damage by this creature also get two poison counters.)"),
        (
            "Vespoid",
            "Flying, toxic 1, pack 1 (Players dealt combat damage by this creature also get a poison counter.)",
        ),
    ] {
        let card = card_named(&package, name);
        assert_eq!(card.rules_text.as_deref(), Some(rules), "{name}");
        let drawn = card::keywords::with_reminders(&card, &set.keywords).rules_text.clone().unwrap();
        assert_eq!(drawn, format!("{rules} {pack}"), "{name}");
        assert_eq!(drawn.matches("poison counter").count(), 1, "{name}");
        assert_eq!(drawn.matches("When you cast this creature").count(), 1, "{name}");
    }
    // Every Pack card's reminder shows once: drawn, or kept in the file
    // where the app doesn't draw it (Ioprey's `Haste, Pack 2.`).
    for entry in package.cards() {
        let Some(converted) = convert_card(entry, &package) else { continue };
        let drawn = card::keywords::with_reminders(&converted.card, &set.keywords);
        let rules = drawn.rules_text.as_deref().unwrap_or("");
        assert!(rules.matches("When you cast this creature").count() <= 1, "{}: {rules}", converted.card.name);
        let file = converted.card.rules_text.as_deref().unwrap_or("");
        assert!(
            !file.contains("When you cast this creature, you may search") || file == rules,
            "{}: {file}",
            converted.card.name
        );
    }
}

#[test]
fn reads_sym_tags_mse_saved_the_wrong_way_round() {
    // MSE saved `Toxic </sym>2…<sym>, Pack 1…` with the `<sym>` never
    // closed; the text after it isn't symbols.
    assert_eq!(
        card_named(&package("monster-hunter.mse-set"), "Altaroth").rules_text.as_deref(),
        Some("Toxic 2, Pack 1 (Players dealt combat damage by this creature also get two poison counters.)")
    );
    let parrot = card_named(&package("pirate-set.mse-set"), "Parrot");
    assert!(
        parrot.rules_text.as_deref().unwrap().contains("converted mana cost 0. Then mint X, where X is"),
        "{:?}",
        parrot.rules_text
    );
}

#[test]
fn imports_no_unknown_symbols() {
    use card::mana::{Piece, SymbolKind, pieces};
    for file in ["pirate-set.mse-set", "hunter-x-hunter.mse-set", "monster-hunter.mse-set", "will-wurzel.mse-set"] {
        let package = package(file);
        for converted in package.cards().filter_map(|entry| convert_card(entry, &package)) {
            let card = &converted.card;
            let texts = std::iter::once(&card.rules_text).chain(card.faces.iter().map(|face| &face.rules_text));
            for text in texts.flatten() {
                let unknown: Vec<_> = pieces(text)
                    .into_iter()
                    .filter(|piece| matches!(piece, Piece::Symbol(symbol) if symbol.kind() == SymbolKind::Other))
                    .collect();
                assert!(unknown.is_empty(), "{file} {}: {unknown:?} in {text:?}", card.name);
            }
        }
    }
}

#[test]
fn a_set_without_a_symbol_takes_mse_s_into_its_template() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("set.toml"), "name = \"Mine\"\n").unwrap();
    let options = ImportOptions { conflict: Conflict::Skip, art: false };
    let report = mse::import(&fixture("monster-hunter.mse-set"), root, options).unwrap();
    assert_eq!(report.symbol, Some(("template/set-symbol/symbol.svg".to_string(), true)));
    assert!(root.join("template/set-symbol/symbol.svg").is_file());
    assert_eq!(std::fs::read_to_string(root.join("set.toml")).unwrap(), "name = \"Mine\"\n");
}
