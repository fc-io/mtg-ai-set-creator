use super::*;

fn set_dir() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

#[test]
fn the_default_has_every_file_its_manifest_names() {
    let template = Template::builtin();
    let manifest = &template.manifest;
    let keys = Frame::ALL.map(frame_key);
    for layer in &manifest.layers {
        let Some(file) = &layer.file else { continue };
        for key in keys {
            for border in ["black", "white", "silver"] {
                let rel = file.replace("{frame}", key).replace("{border}", border);
                assert!(template.image(&rel).is_some(), "{rel}");
            }
        }
        if let Some(mask) = &layer.pinline_mask {
            assert!(template.image(mask).is_some(), "{mask}");
        }
    }
    let faces = &manifest.faces;
    for rel in [&faces.sun, &faces.moon, &faces.mdfc_front, &faces.mdfc_back, &faces.chapter] {
        assert!(template.image(rel).is_some(), "{rel}");
    }
    for name in crate::template::OTHER_LAYOUTS {
        assert_eq!(template.layout_named(name).name, name);
    }
    for rel in [
        &manifest.loyalty.plus,
        &manifest.loyalty.minus,
        &manifest.loyalty.zero,
        &manifest.frames.split_mask,
        &manifest.frames.vertical_mask,
    ] {
        assert!(template.image(rel).is_some(), "{rel}");
    }
    for face in [&manifest.text.title, &manifest.text.rules, &manifest.text.collector] {
        assert!(template.font(&face.font).is_some(), "{}", face.font);
    }
    for rarity in ["common", "uncommon", "rare", "mythic", "special"] {
        assert!(template.svg(&manifest.set_symbol.gem.replace("{rarity}", rarity)).is_some());
    }
    // Part images are drawn at 2×.
    let title = template.image("frames/r/title.png").unwrap();
    let layer = manifest.layers.iter().find(|l| l.name == "title").unwrap();
    let plate = template.regular.title.plate;
    assert_eq!(title.width() as f32, (plate.w + layer.margin[0] + layer.margin[2]) * 2.);
    assert_eq!(template.asset_scale(), 2.);
}

#[test]
fn a_set_without_a_template_uses_the_default() {
    let dir = set_dir();
    let template = Template::for_set(dir.path());
    assert!(Arc::ptr_eq(&template, &Template::builtin()));
}

#[test]
fn a_users_file_replaces_the_defaults_and_a_broken_one_falls_back() {
    let dir = set_dir();
    let frames = dir.path().join("template/frames/r");
    std::fs::create_dir_all(&frames).unwrap();
    image::RgbaImage::from_pixel(8, 8, image::Rgba([0, 255, 0, 255])).save(frames.join("frame.png")).unwrap();
    std::fs::write(frames.join("title.png"), b"not a png").unwrap();
    let template = Template::for_set(dir.path());
    let frame = template.image("frames/r/frame.png").unwrap();
    assert_eq!(frame.width(), 8);
    assert_eq!(frame.pixel(0, 0).unwrap().green(), 255);
    // Broken: the default's, with a warning.
    let title = template.image("frames/r/title.png").unwrap();
    assert!(title.width() > 100);
    // Missing: the default's.
    assert!(template.image("frames/u/frame.png").unwrap().width() > 1000);
}

#[test]
fn a_partial_manifest_and_layout_merge_over_the_defaults() {
    let dir = set_dir();
    let root = dir.path().join("template");
    std::fs::create_dir_all(root.join("layouts")).unwrap();
    std::fs::write(root.join(MANIFEST), "name = \"Mine\"\n[text.title]\ncolor = \"#ff0000\"\n").unwrap();
    std::fs::write(root.join("layouts/m15.toml"), "[title]\nsize = 30\n").unwrap();
    let template = Template::for_set(dir.path());
    assert_eq!(template.manifest.name, "Mine");
    assert_eq!(template.manifest.text.title.color.rgb, 0xff0000);
    assert_eq!(template.manifest.text.title.font, Template::builtin().manifest.text.title.font);
    assert_eq!(template.regular.title.size, 30.);
    assert_eq!(template.regular.title.plate, Layout::m15().title.plate);
    // A manifest that doesn't parse is the default's.
    std::fs::write(root.join(MANIFEST), "name = [").unwrap();
    invalidate(dir.path());
    assert_eq!(Template::for_set(dir.path()).manifest.name, Template::builtin().manifest.name);
}

#[test]
fn edits_load_the_template_anew() {
    let dir = set_dir();
    let root = dir.path().join("template");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join(MANIFEST), "name = \"One\"\n").unwrap();
    let one = Template::for_set(dir.path());
    std::fs::write(root.join(MANIFEST), "name = \"Two!\"\n").unwrap();
    // Within the recheck interval the old one stands, unless invalidated.
    invalidate(dir.path());
    let two = Template::for_set(dir.path());
    assert_eq!(two.manifest.name, "Two!");
    assert_ne!(one.fingerprint, two.fingerprint);
}

#[test]
fn copying_the_default_keeps_what_is_there() {
    let dir = set_dir();
    let root = dir.path().join("template");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join(MANIFEST), "name = \"Mine\"\n").unwrap();
    let written = copy_default(&root).unwrap();
    assert_eq!(written.len(), builtin_files().len() - 1);
    assert_eq!(std::fs::read_to_string(root.join(MANIFEST)).unwrap(), "name = \"Mine\"\n");
    assert!(root.join("frames/r/frame.png").is_file());
    assert!(root.join("symbols/w.svg").is_file());
    assert!(copy_default(&root).unwrap().is_empty());
}

#[test]
fn an_older_sets_manifest_gets_the_layers_of_cards_with_more_faces() {
    let dir = set_dir();
    let tdir = dir.path().join(DIR);
    std::fs::create_dir_all(&tdir).unwrap();
    // A version 1 manifest: its own layer list, without the new layers.
    let old = "version = 1\n[[layers]]\nname = \"frame\"\nfile = \"frames/{frame}/frame.png\"\n\n[[layers]]\nname = \"textbox\"\nfile = \"frames/{frame}/textbox.png\"\nbox = \"rules\"\n\n[[layers]]\nname = \"shield\"\nfile = \"loyalty/shield.png\"\nbox = \"shield\"\nwhen = \"loyalty\"\n";
    std::fs::write(tdir.join(MANIFEST), old).unwrap();
    let template = Template::load(Some(tdir));
    let names: Vec<&str> = template.manifest.layers.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(
        names,
        ["frame", "textbox", "adventure", "hint", "level_band", "level_badge", "level_shade", "shield", "defense"]
    );
    let textbox = &template.manifest.layers[1];
    assert_eq!(textbox.when, manifest::When::Text);
    assert_ne!(template.manifest.layers[0].slice, [0.; 4]);
    assert_eq!(template.manifest.version, manifest::VERSION);
}

#[test]
fn a_version_2_manifest_gets_the_leveler_layers() {
    let dir = set_dir();
    let tdir = dir.path().join(DIR);
    std::fs::create_dir_all(&tdir).unwrap();
    // Its own layers, the textbox left always drawn as the set chose.
    let old = "version = 2\n[[layers]]\nname = \"textbox\"\nfile = \"frames/{frame}/textbox.png\"\nbox = \"rules\"\n\n[[layers]]\nname = \"pt\"\nfile = \"frames/{frame}/pt.png\"\nbox = \"pt\"\nwhen = \"pt\"\n";
    std::fs::write(tdir.join(MANIFEST), old).unwrap();
    let template = Template::load(Some(tdir));
    let names: Vec<&str> = template.manifest.layers.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["textbox", "level_band", "level_badge", "level_shade", "pt"]);
    assert_eq!(template.manifest.layers[0].when, manifest::When::Always);
    assert_eq!(template.manifest.layers[2].when, manifest::When::Leveler);
    // Its P/T box draws the default's image: the default's placing, in one
    // colour on a hybrid.
    let pt = &template.manifest.layers[4];
    assert!(pt.one_color);
    assert_eq!(pt.margin, Template::builtin().manifest.layers.iter().find(|l| l.name == "pt").unwrap().margin);
}

#[test]
fn a_version_3_manifest_keeps_its_own_pt_box() {
    let dir = set_dir();
    let tdir = dir.path().join(DIR);
    std::fs::create_dir_all(tdir.join("frames/r")).unwrap();
    // The old default's P/T layer, with the set's own copy of its image.
    let old = "version = 3\n[[layers]]\nname = \"pt\"\nfile = \"frames/{frame}/pt.png\"\nbox = \"pt\"\nmargin = [2, 2, 2, 6]\nwhen = \"pt\"\npinline_mask = \"masks/pinline/pt.png\"\n";
    std::fs::write(tdir.join(MANIFEST), old).unwrap();
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("template-default/frames/r/pt.png"),
        tdir.join("frames/r/pt.png"),
    )
    .unwrap();
    let template = Template::load(Some(tdir));
    let names: Vec<&str> = template.manifest.layers.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["pt", "level_shade"]);
    let pt = &template.manifest.layers[0];
    assert_eq!(pt.margin, [2., 2., 2., 6.]);
    assert_eq!(pt.pinline_mask.as_deref(), Some("masks/pinline/pt.png"));
    assert!(!pt.one_color);
}
