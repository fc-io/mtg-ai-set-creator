//! Writes PDFs for a three-card set and checks their pages.

use std::path::Path;

use card::pickorder::{Paper, PrintSettings};

/// `/Type /Page` objects (not `/Pages`) in the PDF.
fn page_count(pdf: &[u8]) -> usize {
    let needle = b"/Type /Page";
    pdf.windows(needle.len() + 1).filter(|w| &w[..needle.len()] == needle && w[needle.len()] != b's').count()
}

/// A set made before the folder rename: `cards/` (and `art/`), which
/// prints as a new set does.
fn fixture(root: &Path) {
    fixture_in(root, "cards");
}

/// The three cards in `root/<cards>/`.
fn fixture_in(root: &Path, cards: &str) {
    std::fs::write(root.join("set.toml"), "name = \"Fixture\"\ncode = \"FIX\"\n").unwrap();
    std::fs::create_dir(root.join(cards)).unwrap();
    for (file, name, cost) in [("bolt", "Bolt", "{R}"), ("growth", "Growth", "{G}"), ("think", "Think", "{U}")] {
        std::fs::write(
            root.join(format!("{cards}/{file}.toml")),
            format!("name = \"{name}\"\nmana_cost = \"{cost}\"\ntype_line = \"Instant\"\nrules_text = \"Do it.\"\n"),
        )
        .unwrap();
    }
}

#[test]
fn prints_the_default_order_and_the_file_order() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fixture(root);

    // No pickorder.toml: 3 cards × 4 = 12, two A4 pages.
    let plan = print::plan(root, None).unwrap();
    assert!(!plan.from_file);
    assert_eq!((plan.total(), plan.pages()), (12, 2));
    let out = print::default_out(root, &plan.set, &plan.settings);
    assert!(out.ends_with("export/print/FIX-a4.pdf"));
    let written = print::write_pdf(&plan, &out).unwrap();
    let bytes = std::fs::read(&out).unwrap();
    assert!(bytes.starts_with(b"%PDF-"));
    assert_eq!(written.bytes, bytes.len() as u64);
    assert_eq!(page_count(&bytes), 2);
    // One image per card, however many copies.
    assert_eq!(bytes.windows(9).filter(|w| w == b"/DCTDecod").count(), 3);

    // The file's order and counts, with a missing card skipped and backs.
    std::fs::write(
        root.join("pickorder.toml"),
        "cards = [\"9 think\", \"1 gone\", \"0 growth\", \"1 bolt\"]\n\n[print]\npaper = \"letter\"\nbleed_mm = 3\nbacks = true\n",
    )
    .unwrap();
    image::RgbImage::from_pixel(60, 84, image::Rgb([90, 60, 30])).save(root.join("back.png")).unwrap();
    let plan = print::plan(root, None).unwrap();
    assert_eq!(plan.slots(), [0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);
    assert_eq!(plan.skipped.len(), 1, "{:?}", plan.skipped);
    assert!(plan.summary().contains("10 cards (2 different) on 4 US Letter pages"), "{}", plan.summary());
    let out = dir.path().join("letter.pdf");
    print::write_pdf(&plan, &out).unwrap();
    assert_eq!(page_count(&std::fs::read(&out).unwrap()), 4, "two fronts, two backs");

    // Settings passed in win over the file's.
    let settings = PrintSettings { paper: Paper::A4, backs: false, ..Default::default() };
    let plan = print::plan(root, Some(settings)).unwrap();
    assert_eq!((plan.pages(), plan.back.is_none()), (2, true));
}

#[test]
fn copies_cycle_through_the_printed_art_versions() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    // The new folder names, with a space in `card art/`.
    fixture_in(root, "card");
    std::fs::create_dir(root.join("card art")).unwrap();
    for (file, rgb) in [("bolt.png", [200, 30, 30]), ("Bolt – 2.png", [30, 200, 30]), ("Bolt—3.png", [30, 30, 200])]
    {
        image::RgbImage::from_pixel(40, 30, image::Rgb(rgb)).save(root.join("card art").join(file)).unwrap();
    }
    let bolt = root.join("card/bolt.toml");
    let text = std::fs::read_to_string(&bolt).unwrap();
    std::fs::write(&bolt, format!("{text}printed_art = [1, 3]\n")).unwrap();
    std::fs::write(root.join("pickorder.toml"), "cards = [\"4 bolt\", \"1 think\"]\n").unwrap();

    let plan = print::plan(root, None).unwrap();
    assert_eq!(plan.cards[0].arts, [["card art/bolt.png", "card art/Bolt—3.png"]]);
    let arts: Vec<_> = plan.slot_arts().into_iter().map(|(card, art)| (card, art.map(str::to_string))).collect();
    let (v1, v3) = (Some("card art/bolt.png".to_string()), Some("card art/Bolt—3.png".to_string()));
    assert_eq!(arts, [(0, v1.clone()), (0, v3.clone()), (0, v1), (0, v3), (1, None)]);
    let (images, slots) = plan.images();
    assert_eq!((images.len(), slots), (3, vec![0, 1, 0, 1, 2]));
    let out = root.join("bolts.pdf");
    print::write_pdf(&plan, &out).unwrap();
    let bytes = std::fs::read(&out).unwrap();
    assert_eq!(bytes.windows(9).filter(|w| w == b"/DCTDecod").count(), 3, "one image per card and art");
}

#[test]
fn print_sheets_shuffle_by_the_seed_and_keep_the_art_cycling() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fixture(root);
    std::fs::create_dir(root.join("art")).unwrap();
    for (file, rgb) in [("bolt.png", [200, 30, 30]), ("Bolt – 2.png", [30, 200, 30])] {
        image::RgbImage::from_pixel(40, 30, image::Rgb(rgb)).save(root.join("art").join(file)).unwrap();
    }
    let bolt = root.join("cards/bolt.toml");
    let text = std::fs::read_to_string(&bolt).unwrap();
    std::fs::write(&bolt, format!("{text}printed_art = [1, 2]\n")).unwrap();
    let order = |seed: u64| {
        format!("cards = [\"4 bolt\", \"3 think\", \"2 growth\"]\n\n[print]\norder = \"sheets\"\nseed = {seed}\n")
    };
    std::fs::write(root.join("pickorder.toml"), order(11)).unwrap();
    let plan = print::plan(root, None).unwrap();
    let slots = plan.slots();
    assert_eq!(slots, print::plan(root, None).unwrap().slots(), "same seed, same order");
    for (card, count) in [(0, 4), (1, 3), (2, 2)] {
        assert_eq!(slots.iter().filter(|&&s| s == card).count(), count);
    }
    assert!(slots.windows(2).all(|w| w[0] != w[1]), "{slots:?}");
    assert!(plan.summary().contains("print-sheet order (seed 11)"), "{}", plan.summary());
    // Bolt's copies still go v1, v2, v1, v2 wherever they land.
    let bolts: Vec<_> =
        plan.slot_arts().into_iter().filter(|(card, _)| *card == 0).map(|(_, art)| art.unwrap().to_string()).collect();
    assert_eq!(bolts, ["art/bolt.png", "art/Bolt – 2.png", "art/bolt.png", "art/Bolt – 2.png"]);
    let seeds: std::collections::HashSet<Vec<usize>> = (0..20)
        .map(|seed| {
            std::fs::write(root.join("pickorder.toml"), order(seed)).unwrap();
            print::plan(root, None).unwrap().slots()
        })
        .collect();
    assert!(seeds.len() > 1, "other seeds, other orders");
}

#[test]
fn prints_a_double_faced_cards_back_after_it_or_behind_it() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fixture(root);
    std::fs::write(
        root.join("cards/delver.toml"),
        "name = \"Delver\"\nlayout = \"transform\"\nmana_cost = \"{U}\"\ntype_line = \"Creature\"\npower = 1\ntoughness = 1\n\n[[faces]]\nname = \"Aberration\"\ntype_line = \"Creature\"\npower = 3\ntoughness = 2\n",
    )
    .unwrap();
    std::fs::write(root.join("pickorder.toml"), "cards = [\"2 delver\", \"1 bolt\"]\n").unwrap();

    // No backs: each copy's back is a card of its own, right after it.
    let plan = print::plan(root, None).unwrap();
    assert_eq!(plan.total(), 5);
    let sides: Vec<_> = plan.printed().into_iter().map(|(card, _, side)| (card, side)).collect();
    assert_eq!(sides, [(0, 0), (0, 1), (0, 0), (0, 1), (1, 0)]);
    let (images, slots) = plan.images();
    assert_eq!((images.len(), slots), (3, vec![0, 1, 0, 1, 2]));
    print::write_pdf(&plan, &root.join("separate.pdf")).unwrap();

    // Duplex backs: the back goes behind its front.
    image::RgbaImage::from_pixel(63, 88, image::Rgba([20, 20, 120, 255])).save(root.join("back.png")).unwrap();
    std::fs::write(root.join("pickorder.toml"), "cards = [\"2 delver\", \"1 bolt\"]\n\n[print]\nbacks = true\n")
        .unwrap();
    let plan = print::plan(root, None).unwrap();
    assert!(plan.duplex(), "{:?}", plan.warnings);
    assert_eq!((plan.total(), plan.pages()), (3, 2));
    let (images, slots) = plan.images();
    assert_eq!((images.len(), slots), (3, vec![0, 0, 1]));
    assert_eq!(plan.back_images(&images), [Some(2), Some(2), None]);
    let out = root.join("duplex.pdf");
    print::write_pdf(&plan, &out).unwrap();
    let bytes = std::fs::read(&out).unwrap();
    assert_eq!(page_count(&bytes), 2);
    // Front, back side and bolt, and the card back.
    assert_eq!(bytes.windows(9).filter(|w| w == b"/DCTDecod").count(), 4);
}

#[test]
fn a_back_faces_copies_cycle_through_its_own_printed_art() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fixture(root);
    std::fs::create_dir(root.join("art")).unwrap();
    for (file, rgb) in [("aberration.png", [200, 30, 30]), ("aberration-2.png", [30, 200, 30])] {
        image::RgbImage::from_pixel(40, 30, image::Rgb(rgb)).save(root.join("art").join(file)).unwrap();
    }
    std::fs::write(
        root.join("cards/delver.toml"),
        "name = \"Delver\"\nlayout = \"transform\"\n\n[[faces]]\nname = \"Aberration\"\nprinted_art = [1, 2]\n",
    )
    .unwrap();
    std::fs::write(root.join("pickorder.toml"), "cards = [\"2 delver\"]\n").unwrap();
    let plan = print::plan(root, None).unwrap();
    let backs: Vec<_> = plan.printed().into_iter().filter(|image| image.2 == 1).map(|image| image.1).collect();
    assert_eq!(backs, [Some("art/aberration.png"), Some("art/aberration-2.png")]);

    // Behind their fronts with duplex backs, still cycling.
    image::RgbaImage::from_pixel(63, 88, image::Rgba([20, 20, 120, 255])).save(root.join("back.png")).unwrap();
    std::fs::write(root.join("pickorder.toml"), "cards = [\"2 delver\"]\n\n[print]\nbacks = true\n").unwrap();
    let plan = print::plan(root, None).unwrap();
    let (images, _) = plan.images();
    let behind: Vec<_> = plan.back_images(&images).into_iter().map(|ix| images[ix.unwrap()].1).collect();
    assert_eq!(behind, [Some("art/aberration.png"), Some("art/aberration-2.png")]);
}
