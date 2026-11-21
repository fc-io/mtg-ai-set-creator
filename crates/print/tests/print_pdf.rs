//! Writes PDFs for a three-card set and checks their pages.

use std::path::Path;

use card::pickorder::{Paper, PrintSettings};

/// `/Type /Page` objects (not `/Pages`) in the PDF.
fn page_count(pdf: &[u8]) -> usize {
    let needle = b"/Type /Page";
    pdf.windows(needle.len() + 1)
        .filter(|w| &w[..needle.len()] == needle && w[needle.len()] != b's')
        .count()
}

fn fixture(root: &Path) {
    std::fs::write(root.join("set.toml"), "name = \"Fixture\"\ncode = \"FIX\"\n").unwrap();
    std::fs::create_dir(root.join("cards")).unwrap();
    for (file, name, cost) in [("bolt", "Bolt", "{R}"), ("growth", "Growth", "{G}"), ("think", "Think", "{U}")] {
        std::fs::write(
            root.join(format!("cards/{file}.toml")),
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
