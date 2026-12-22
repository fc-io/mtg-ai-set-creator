//! Writes PDFs of print runs for a three-card set and checks their pages.

use std::path::Path;

use card::print_run::{self, Paper, PrintSettings};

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

/// Writes the print file `stem` (a print run, or boosters with their
/// runs sized for them) and generates it; its path.
fn run(root: &Path, stem: &str, text: &str) -> std::path::PathBuf {
    let (file, _) = print_run::Run::parse(text).unwrap();
    let folder = print_run::Folder::of(file.recipe.kind);
    std::fs::create_dir_all(print_run::dir(root, folder)).unwrap();
    let path = print_run::path(root, folder, stem);
    if folder == print_run::Folder::Boosters {
        let cards = print_run::generate::set_cards(root);
        let n = file.recipe.booster_count().unwrap();
        let sized = print_run::sizing::size(root, text, n, &cards).unwrap();
        std::fs::create_dir_all(print_run::dir(root, print_run::Folder::Runs)).unwrap();
        for (run, text) in &sized.runs {
            std::fs::write(run, text).unwrap();
        }
        std::fs::write(&path, &sized.boosters).unwrap();
    } else {
        std::fs::write(&path, text).unwrap();
        print_run::generate::generate_file(root, &path).unwrap();
    }
    path
}

/// The print file `stem`: a booster file, else a print run.
fn file(root: &Path, stem: &str) -> std::path::PathBuf {
    let boosters = print_run::path(root, print_run::Folder::Boosters, stem);
    if boosters.exists() { boosters } else { print_run::run_path(root, stem) }
}

/// Writes `print runs/<stem>.toml` with a generated print of `lines` as is.
fn run_as(root: &Path, stem: &str, recipe: &str, lines: &[&str]) -> std::path::PathBuf {
    std::fs::create_dir_all(print_run::dir(root, print_run::Folder::Runs)).unwrap();
    let hash = print_run::recipe_hash(recipe).unwrap();
    let cards: Vec<String> = lines.iter().map(|l| format!("  \"{l}\",\n")).collect();
    let text = format!(
        "{recipe}\n[generated]\nrecipe = \"{hash}\"\nedited = false\n\n[[generated.group]]\nlabel = \"All\"\ncards = [\n{}]\n",
        cards.concat()
    );
    let path = print_run::run_path(root, stem);
    std::fs::write(&path, text).unwrap();
    path
}

#[test]
fn prints_a_run_in_its_generated_order() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fixture(root);

    // A playset: 3 cards × 4 = 12, two A4 pages.
    run(
        root,
        "playset",
        "kind = \"print-run\"\n[sheet]\nmythic = 4\nrare = 4\nuncommon = 4\ncommon = 4\nspecial = 4\norder = \"name\"\n",
    );
    let plan = print::plan(root, &file(root, "playset"), None).unwrap();
    assert_eq!((plan.total(), plan.pages()), (12, 2));
    let out = plan.default_out();
    assert!(out.ends_with("export/print/FIX-run-playset-a4.pdf"), "{out:?}");
    let written = print::write_pdf(&plan, &out).unwrap();
    let bytes = std::fs::read(&out).unwrap();
    assert!(bytes.starts_with(b"%PDF-"));
    assert_eq!(written.bytes, bytes.len() as u64);
    assert_eq!(page_count(&bytes), 2);
    // One image per card, however many copies.
    assert_eq!(bytes.windows(9).filter(|w| w == b"/DCTDecod").count(), 3);

    // The generated lines as written, a missing card skipped, with backs.
    let recipe = "kind = \"print-run\"\n\n[print]\npaper = \"letter\"\nbleed_mm = 3\nbacks = true\n";
    run_as(root, "list", recipe, &["9 think", "gone", "bolt"]);
    image::RgbImage::from_pixel(60, 84, image::Rgb([90, 60, 30])).save(root.join("back.png")).unwrap();
    let plan = print::plan(root, &file(root, "list"), None).unwrap();
    let cards: Vec<usize> = plan.copies.iter().map(|c| c.card).collect();
    assert_eq!(cards, [0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);
    assert_eq!(plan.skipped.len(), 1, "{:?}", plan.skipped);
    assert!(plan.summary().contains("10 cards (2 different) on 4 US Letter pages"), "{}", plan.summary());
    let out = dir.path().join("letter.pdf");
    print::write_pdf(&plan, &out).unwrap();
    assert_eq!(page_count(&std::fs::read(&out).unwrap()), 4, "two fronts, two backs");

    // Settings passed in win over the file's.
    let settings = PrintSettings { paper: Paper::A4, backs: false, ..Default::default() };
    let plan = print::plan(root, &file(root, "list"), Some(settings)).unwrap();
    assert_eq!((plan.pages(), plan.back.is_none()), (2, true));
    // Not generated: nothing to print, and a warning saying so.
    std::fs::write(print_run::run_path(root, "new"), "kind = \"print-run\"\n[sheet]\nmythic = 4\nrare = 4\nuncommon = 4\ncommon = 4\nspecial = 4\norder = \"name\"\n").unwrap();
    let plan = print::plan(root, &file(root, "new"), None).unwrap();
    assert_eq!(plan.total(), 0);
    assert!(plan.warnings[0].contains("Not generated"));
}

#[test]
fn boosters_print_one_after_another_named_in_the_footer() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fixture_in(root, "card");
    for i in 0..20 {
        let rarity = ["common", "common", "uncommon", "rare"][i % 4];
        std::fs::write(
            root.join(format!("card/c{i:02}.toml")),
            format!("name = \"C{i}\"\ntype_line = \"Instant\"\nrarity = \"{rarity}\"\n"),
        )
        .unwrap();
    }
    run(root, "night", "name = \"Night\"\nkind = \"play-booster\"\nseed = 3\n[booster]\ncount = 3\n");
    let plan = print::plan(root, &file(root, "night"), None).unwrap();
    assert!(plan.boosters);
    assert_eq!(plan.groups, ["Booster 1", "Booster 2", "Booster 3"]);
    assert_eq!(plan.total(), 42);
    let places = plan.places();
    assert_eq!(print::places::group_starts(&places), vec![vec![(0, 0)], vec![(1, 5)], vec![], vec![(2, 1)], vec![]]);
    assert!(plan.default_out().ends_with("export/print/FIX-night-a4.pdf"));
    let out = root.join("night.pdf");
    print::write_pdf(&plan, &out).unwrap();
    let bytes = std::fs::read(&out).unwrap();
    assert_eq!(page_count(&bytes), 5);
    // The footers, as the hex strings Helvetica's text is written in.
    let hex: String = "Night \u{b7} page 2 of 5 \u{b7} boosters 1\u{2013}2 (2 from card 6)"
        .chars()
        .map(|ch| match ch {
            '\u{2013}' => 0x96,
            ch => ch as u32 as u8,
        })
        .map(|b| format!("{b:02X}"))
        .collect();
    let text = String::from_utf8_lossy(&bytes).to_uppercase();
    assert!(text.contains(&hex), "no footer");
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
    run(root, "bolts", "kind = \"print-run\"\n[sheet]\norder = \"list\"\ncards = [\"4 bolt\", \"think\"]\n");

    let plan = print::plan(root, &file(root, "bolts"), None).unwrap();
    assert_eq!(plan.cards[0].arts, [["card art/bolt.png", "card art/Bolt—3.png"]]);
    let arts: Vec<_> = plan.copies.iter().map(|c| (c.card, c.arts[0].clone())).collect();
    let (v1, v3) = (Some("card art/bolt.png".to_string()), Some("card art/Bolt—3.png".to_string()));
    assert_eq!(arts, [(0, v1.clone()), (0, v3.clone()), (0, v1.clone()), (0, v3.clone()), (1, None)]);
    let (images, slots) = plan.images();
    assert_eq!((images.len(), slots), (3, vec![0, 1, 0, 1, 2]));
    let out = root.join("bolts.pdf");
    print::write_pdf(&plan, &out).unwrap();
    let bytes = std::fs::read(&out).unwrap();
    assert_eq!(bytes.windows(9).filter(|w| w == b"/DCTDecod").count(), 3, "one image per card and art");

    // A version named per copy prints that version, any version on disk.
    run_as(root, "pick", "kind = \"print-run\"\n", &["bolt v2", "bolt v3", "bolt"]);
    let plan = print::plan(root, &file(root, "pick"), None).unwrap();
    let arts: Vec<_> = plan.copies.iter().map(|c| c.arts[0].clone().unwrap()).collect();
    assert_eq!(arts, ["card art/Bolt – 2.png", "card art/Bolt—3.png", "card art/bolt.png"]);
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
    run_as(root, "dfc", "kind = \"print-run\"\n", &["2 delver", "bolt"]);

    // No backs: each copy's back is a card of its own, right after it.
    let plan = print::plan(root, &file(root, "dfc"), None).unwrap();
    assert_eq!(plan.total(), 5);
    let sides: Vec<_> = plan.printed().into_iter().map(|(card, _, side)| (card, side)).collect();
    assert_eq!(sides, [(0, 0), (0, 1), (0, 0), (0, 1), (1, 0)]);
    let (images, slots) = plan.images();
    assert_eq!((images.len(), slots), (3, vec![0, 1, 0, 1, 2]));
    print::write_pdf(&plan, &root.join("separate.pdf")).unwrap();

    // Duplex backs: the back goes behind its front.
    image::RgbaImage::from_pixel(63, 88, image::Rgba([20, 20, 120, 255])).save(root.join("back.png")).unwrap();
    run_as(root, "dfc", "kind = \"print-run\"\n[print]\nbacks = true\n", &["2 delver", "bolt"]);
    let plan = print::plan(root, &file(root, "dfc"), None).unwrap();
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
    run_as(root, "dfc", "kind = \"print-run\"\n", &["2 delver"]);
    let plan = print::plan(root, &file(root, "dfc"), None).unwrap();
    let backs: Vec<_> = plan.printed().into_iter().filter(|image| image.2 == 1).map(|image| image.1).collect();
    assert_eq!(backs, [Some("art/aberration.png"), Some("art/aberration-2.png")]);

    // Behind their fronts with duplex backs, still cycling; a back version
    // named per copy (`v/2`) wins.
    image::RgbaImage::from_pixel(63, 88, image::Rgba([20, 20, 120, 255])).save(root.join("back.png")).unwrap();
    run_as(root, "dfc", "kind = \"print-run\"\n[print]\nbacks = true\n", &["2 delver", "delver v/2"]);
    let plan = print::plan(root, &file(root, "dfc"), None).unwrap();
    let (images, _) = plan.images();
    let behind: Vec<_> = plan.back_images(&images).into_iter().map(|ix| images[ix.unwrap()].1).collect();
    assert_eq!(behind, [Some("art/aberration.png"), Some("art/aberration-2.png"), Some("art/aberration-2.png")]);
}

#[test]
fn plans_say_which_cards_they_skip_and_find_cards_in_subfolders() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fixture_in(root, "card");
    std::fs::write(root.join("card/broken.toml"), "name = \"Broken\nmana_cost = 1\n").unwrap();
    std::fs::create_dir(root.join("card/extra")).unwrap();
    std::fs::write(root.join("card/extra/deep.toml"), "name = \"Deep\"\ntype_line = \"Instant\"\n").unwrap();
    let recipe = "kind = \"print-run\"\n";
    let path = run_as(root, "list", recipe, &["2 bolt", "gone", "broken", "deep", "bolt"]);
    let text = std::fs::read_to_string(&path).unwrap();
    let art = card::art_match::ArtFolders::new(root);
    let cards = print_run::generate::set_cards_in(&art);
    let plan = print::plan_text_with(&art, &cards, &path, &text, None).unwrap();
    assert_eq!(plan.skipped.len(), 2, "{:?}", plan.skipped);
    assert_eq!(plan.skipped[0], "gone: no file card/gone.toml");
    assert!(plan.skipped[1].starts_with("broken: invalid TOML ("), "{:?}", plan.skipped);
    let names: Vec<(&str, &Path, &str)> =
        plan.cards.iter().map(|c| (c.name.as_str(), c.path.as_path(), c.card.name.as_str())).collect();
    assert_eq!(
        names,
        [("bolt", root.join("card/bolt.toml").as_path(), "Bolt"), ("deep", &root.join("card/extra/deep.toml"), "Deep")]
    );
    let copies: Vec<usize> = plan.copies.iter().map(|c| c.card).collect();
    assert_eq!(copies, [0, 0, 1, 0]);
    // The same as planning from the file alone.
    let alone = print::plan_text(root, &path, &text, None).unwrap();
    assert_eq!((alone.skipped, alone.copies.len()), (plan.skipped.clone(), plan.copies.len()));
}
