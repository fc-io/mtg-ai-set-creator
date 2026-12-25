//! Printing at scale: quality sets the cards' pixels, each different card
//! is embedded once per file, big runs split into files by boosters or
//! pages, and a job can be canceled.

use std::path::Path;
use std::sync::atomic::AtomicBool;

use card::print_run::{self, PrintSettings, Quality};

/// Three instants in `root/card/`, and twenty more of mixed rarity.
fn fixture(root: &Path) {
    std::fs::write(root.join("set.toml"), "name = \"Fixture\"\ncode = \"FIX\"\n").unwrap();
    std::fs::create_dir(root.join("card")).unwrap();
    for i in 0..20 {
        let rarity = ["common", "common", "uncommon", "rare"][i % 4];
        std::fs::write(
            root.join(format!("card/c{i:02}.toml")),
            format!("name = \"C{i}\"\ntype_line = \"Instant\"\nrarity = \"{rarity}\"\n"),
        )
        .unwrap();
    }
}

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

fn count(bytes: &[u8], needle: &[u8]) -> usize {
    bytes.windows(needle.len()).filter(|w| *w == needle).count()
}

#[test]
fn quality_sets_the_pixels_of_each_card() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fixture(root);
    run(root, "set", "kind = \"print-run\"\n[sheet]\norder = \"list\"\ncards = [\"c00\"]\n");
    for (quality, width, height) in
        [(Quality::High, 1488, 2078), (Quality::Standard, 744, 1039), (Quality::Draft, 496, 693)]
    {
        assert_eq!(quality.card_px(), (width, height));
        let settings = PrintSettings { quality, ..Default::default() };
        let plan = print::plan(root, &file(root, "set"), Some(settings.clone())).unwrap();
        let image = print::render::render_card(&plan, &plan.images().0[0]).unwrap();
        assert_eq!(image.dimensions(), (width, height), "{quality:?}");
        let out = root.join(format!("{}.pdf", quality.key()));
        print::write_pdf(&plan, &out).unwrap();
        let bytes = std::fs::read(&out).unwrap();
        assert_eq!(count(&bytes, format!("/Width {width}").as_bytes()), 1, "{quality:?}");
        // Bleed adds pixels at the same density: 3 mm at 300 dpi is 35 px a side.
        if quality == Quality::Standard {
            let bled = PrintSettings { bleed_mm: 3., ..settings };
            let plan = print::plan(root, &file(root, "set"), Some(bled)).unwrap();
            print::write_pdf(&plan, &out).unwrap();
            assert_eq!(count(&std::fs::read(&out).unwrap(), b"/Width 814"), 1);
        }
    }
    // The default is standard at JPEG 85; jpeg_quality overrides it.
    let settings = PrintSettings::default();
    assert_eq!((settings.quality, settings.jpeg()), (Quality::Standard, 85));
    assert_eq!(PrintSettings { quality: Quality::High, ..Default::default() }.jpeg(), 92);
    assert_eq!(PrintSettings { jpeg_quality: Some(70), ..Default::default() }.jpeg(), 70);
}

#[test]
fn boosters_split_into_files_each_embedding_its_cards_once() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fixture(root);
    // 7 boosters of 14 cards, split every 3: boosters 1–3, 4–6, 7.
    let recipe = "name = \"Night\"\nkind = \"play-booster\"\nseed = 3\n[booster]\ncount = 7\n\
                  [print]\nquality = \"draft\"\nsplit_every = 3\n";
    run(root, "night", recipe);
    let plan = print::plan(root, &file(root, "night"), None).unwrap();
    let out = plan.default_out();
    let parts = print::parts(&plan, &out);
    let names: Vec<String> = parts.iter().map(|p| p.path.file_name().unwrap().to_string_lossy().into_owned()).collect();
    assert_eq!(
        names,
        ["FIX-night-a4-boosters-1-3.pdf", "FIX-night-a4-boosters-4-6.pdf", "FIX-night-a4-boosters-7-7.pdf"]
    );
    let labels: Vec<&str> = parts.iter().map(|p| p.label.as_str()).collect();
    assert_eq!(labels, ["boosters 1–3", "boosters 4–6", "boosters 7–7"]);
    // Every copy in exactly one file, in order, each file starting a page.
    let copies: usize = parts.iter().map(|p| p.plan.copies.len()).sum();
    assert_eq!(copies, plan.copies.len());
    assert_eq!(parts.iter().map(|p| p.plan.pages()).collect::<Vec<_>>(), [5, 5, 2], "42, 42 and 14 cards");

    let progress = std::sync::Mutex::new(Vec::new());
    let report = |p: print::Progress| progress.lock().unwrap().push(p);
    let job = print::Job { progress: Some(&report), ..print::Job::default() };
    let written = print::write_parts(&plan, &parts, &job).unwrap();
    assert_eq!(written.len(), 3);
    let progress = progress.into_inner().unwrap();
    assert_eq!(progress.last().unwrap().line(), "Printing 12/12 pages…");
    let drawn = progress.iter().filter(|p| p.stage == print::Stage::Drawing && p.done > 0).count();
    assert_eq!(drawn, plan.images().0.len(), "each different card drawn once for all three files");
    for (ix, (part, w)) in parts.iter().zip(&written).enumerate() {
        let bytes = std::fs::read(&w.path).unwrap();
        // Each different card once, however often it prints in the file
        // (three boosters from 20 cards repeat some; one booster doesn't).
        let images = part.plan.images().0.len();
        assert!(ix == 2 || images < part.plan.copies.len(), "repeated cards");
        assert_eq!(count(&bytes, b"/DCTDecode"), images);
        assert_eq!(count(&bytes, b"/Width 496"), images);
    }
    // Footers: page numbers start again in each file; booster numbers stay the run's.
    let hex = |text: &str| -> String {
        text.chars()
            .map(|ch| match ch {
                '\u{2013}' => 0x96,
                ch => ch as u32 as u8,
            })
            .map(|b| format!("{b:02X}"))
            .collect()
    };
    let second = String::from_utf8_lossy(&std::fs::read(&written[1].path).unwrap()).to_uppercase();
    assert!(second.contains(&hex("Night \u{b7} page 1 of 5 \u{b7} booster 4")), "page 1, booster 4");
    // split_every = 0 or a run that fits: one file, with the usual name.
    let one = PrintSettings { split_every: 0, ..plan.settings.clone() };
    let plan = print::plan(root, &file(root, "night"), Some(one)).unwrap();
    assert_eq!(print::parts(&plan, &out).len(), 1);
    let big = PrintSettings { split_every: 24, ..plan.settings.clone() };
    let plan = print::plan(root, &file(root, "night"), Some(big)).unwrap();
    assert_eq!(print::parts(&plan, &out)[0].path, out);
}

#[test]
fn other_runs_split_by_pages_and_a_job_cancels() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fixture(root);
    // 20 cards × 4 = 80 copies: 9 pages; split every 4 pages: 4, 4, 1.
    run(
        root,
        "playset",
        "kind = \"print-run\"\n[sheet]\nmythic = 4\nrare = 4\nuncommon = 4\ncommon = 4\nspecial = 4\norder = \"name\"\n[print]\nquality = \"draft\"\nsplit_pages = 4\n",
    );
    let plan = print::plan(root, &file(root, "playset"), None).unwrap();
    let parts = print::parts(&plan, &plan.default_out());
    let names: Vec<String> = parts.iter().map(|p| p.path.file_name().unwrap().to_string_lossy().into_owned()).collect();
    assert_eq!(
        names,
        ["FIX-run-playset-a4-pages-1-4.pdf", "FIX-run-playset-a4-pages-5-8.pdf", "FIX-run-playset-a4-pages-9-9.pdf"]
    );
    assert_eq!(parts.iter().map(|p| p.plan.copies.len()).collect::<Vec<_>>(), [36, 36, 8]);

    // Canceled before it starts: an error saying so, and no file left.
    let cancel = AtomicBool::new(true);
    let job = print::Job { cancel: Some(&cancel), ..print::Job::default() };
    let err = print::write_parts(&plan, &parts, &job).unwrap_err();
    assert!(err.is::<print::Cancelled>(), "{err:#}");
    let left = std::fs::read_dir(root.join("export/print")).map_or(0, |d| d.count());
    assert_eq!(left, 0);
}

/// A part's file can't be put in place (a folder of that name; on
/// Windows, a PDF a viewer holds open): the error names it and how many
/// went before it, and no temporary file is left behind.
#[test]
fn a_part_that_cant_be_put_in_place_leaves_no_temporary_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fixture(root);
    run(
        root,
        "playset",
        "kind = \"print-run\"\n[sheet]\nmythic = 4\nrare = 4\nuncommon = 4\ncommon = 4\nspecial = 4\norder = \"name\"\n[print]\nquality = \"draft\"\nsplit_pages = 4\n",
    );
    let plan = print::plan(root, &file(root, "playset"), None).unwrap();
    let parts = print::parts(&plan, &plan.default_out());
    assert_eq!(parts.len(), 3);
    std::fs::create_dir_all(parts[1].path.join("in the way")).unwrap();
    let err = print::write_parts(&plan, &parts, &print::Job::default()).unwrap_err();
    let said = format!("{err:#}");
    assert!(said.contains("FIX-run-playset-a4-pages-5-8.pdf") && said.contains("1 of 3"), "{said}");
    let mut left: Vec<String> = std::fs::read_dir(root.join("export/print"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    assert_eq!(left, ["FIX-run-playset-a4-pages-1-4.pdf", "FIX-run-playset-a4-pages-5-8.pdf"], "no .partial left");
    assert!(parts[1].path.join("in the way").is_dir(), "what was there is left as it was");
}
