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
        for key in keys {
            let rel = rel.replace("{frame}", key);
            assert!(template.image(&rel).is_some(), "{rel}");
        }
    }
    for file in manifest.faces.night.files.values().chain(manifest.faces.night.mdfc.values()) {
        for key in keys {
            let rel = file.replace("{frame}", key);
            assert!(template.image(&rel).is_some(), "{rel}");
        }
    }
    // Two colors' halves: the five colors'.
    for file in manifest.layers.iter().filter_map(|layer| layer.split_file.as_ref()) {
        for key in ["w", "u", "b", "r", "g"] {
            let rel = file.replace("{frame}", key);
            assert!(template.image(&rel).is_some(), "{rel}");
        }
    }
    for effect in manifest.effects.values() {
        // An empty file leaves the layer out.
        for file in effect.files.values().filter(|file| !file.is_empty()) {
            for key in keys {
                let rel = file.replace("{frame}", key);
                assert!(template.image(&rel).is_some(), "{rel}");
            }
        }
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

/// The default template's part of every fingerprint is the hash of its
/// files as built in (path, length, bytes, sorted by path), so a binary
/// with other default files never shares a card image cache key.
#[test]
fn the_default_templates_fingerprint_is_the_hash_of_its_files() {
    let mut hasher = blake3::Hasher::new();
    let files = builtin_files();
    assert!(files.len() > 100, "{} files", files.len());
    for (path, bytes) in files {
        hasher.update(path.to_string_lossy().as_bytes());
        hasher.update(&(bytes.len() as u64).to_le_bytes());
        hasher.update(bytes);
    }
    let expected = blake3::hash(hasher.finalize().as_bytes());
    assert_eq!(files::fingerprint(None), expected);
    assert_eq!(Template::builtin().fingerprint, expected);
    let dir = set_dir();
    std::fs::write(dir.path().join(MANIFEST), "name = \"One\"\n").unwrap();
    assert_ne!(files::fingerprint(Some(dir.path())), expected);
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
        [
            "frame",
            "crown_border",
            "textbox",
            "adventure",
            "hint",
            "back_pt_notch",
            "indicator",
            "level_band",
            "level_badge",
            "level_shade",
            "stamp_notch",
            "stamp",
            "shield",
            "defense"
        ]
    );
    let textbox = &template.manifest.layers[2];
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
    assert_eq!(
        names,
        [
            "textbox",
            "back_pt_notch",
            "indicator",
            "level_band",
            "level_badge",
            "level_shade",
            "pt",
            "stamp_notch",
            "stamp",
            "crown_border"
        ]
    );
    assert_eq!(template.manifest.layers[0].when, manifest::When::Always);
    assert_eq!(template.manifest.layers[4].when, manifest::When::Leveler);
    // Its P/T box draws the default's image: the default's placing, in one
    // color on a hybrid.
    let pt = &template.manifest.layers[6];
    assert!(pt.neutral);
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
    image::RgbaImage::from_pixel(40, 20, image::Rgba([200, 190, 170, 255])).save(tdir.join("frames/r/pt.png")).unwrap();
    let template = Template::load(Some(tdir));
    let names: Vec<&str> = template.manifest.layers.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["pt", "stamp_notch", "stamp", "level_shade", "crown_border", "back_pt_notch", "indicator"]);
    let pt = &template.manifest.layers[0];
    assert_eq!(pt.margin, [2., 2., 2., 6.]);
    assert_eq!(pt.pinline_mask.as_deref(), Some("masks/pinline/pt.png"));
    assert!(!pt.one_color);
}

#[test]
fn a_sets_old_copy_of_a_default_image_is_the_defaults_now() {
    let dir = set_dir();
    let frames = dir.path().join("template/frames/w");
    std::fs::create_dir_all(&frames).unwrap();
    // The default's white level band before the frames were measured.
    let old = include_bytes!("../../tests/fixtures/old-default-level-band.png");
    std::fs::write(frames.join("level-band.png"), old).unwrap();
    // A set's own image, and an old copy the default no longer has.
    image::RgbaImage::from_pixel(8, 8, image::Rgba([0, 255, 0, 255])).save(frames.join("level-shade.png")).unwrap();
    std::fs::write(frames.join("gone.png"), old).unwrap();
    let template = Template::for_set(dir.path());
    let band = template.image("frames/w/level-band.png").unwrap();
    let builtin = Template::builtin().image("frames/w/level-band.png").unwrap();
    assert_eq!(band.data(), builtin.data());
    assert_eq!(template.image("frames/w/level-shade.png").unwrap().width(), 8);
    assert!(template.image("frames/w/gone.png").is_some());
}

#[test]
fn a_sets_old_copy_of_the_defaults_values_takes_the_defaults_now() {
    let dir = set_dir();
    let tdir = dir.path().join(DIR);
    std::fs::create_dir_all(tdir.join("layouts")).unwrap();
    // Version 1's rules font and P/T layer (the default's then), the set's
    // own title color, and every layer as version 1 had it.
    let old = "version = 1\n[text.rules]\nfont = \"fonts/CrimsonPro-wght.ttf\"\nweight = 400\ncolor = \"#111010\"\n[text.title]\ncolor = \"#ff0000\"\n\n[[layers]]\nname = \"pt\"\nfile = \"frames/{frame}/pt.png\"\nbox = \"pt\"\nmargin = [2, 2, 2, 6]\nslice = [18, 18, 18, 18]\nwhen = \"pt\"\npinline_mask = \"masks/pinline/pt.png\"\nland_tint = 0.5\n";
    std::fs::write(tdir.join(MANIFEST), old).unwrap();
    // An old layout value, and one of the set's own.
    std::fs::write(tdir.join("layouts/m15.toml"), "[rules]\nline_height = 1.08\n[title]\nsize = 30\n").unwrap();
    let template = Template::load(Some(tdir));
    let builtin = Template::builtin();
    assert_eq!(template.manifest.text.rules.font, builtin.manifest.text.rules.font);
    assert_eq!(template.manifest.text.title.color.rgb, 0xff0000);
    let names = |t: &Template| t.manifest.layers.iter().map(|l| l.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&template), names(&builtin));
    let pt = template.manifest.layers.iter().find(|l| l.name == "pt").unwrap();
    assert!(pt.neutral && pt.pinline_mask.is_none());
    assert_eq!(template.regular.rules.line_height, builtin.regular.rules.line_height);
    assert_eq!(template.regular.title.size, 30.);
    assert_eq!(template.manifest.version, manifest::VERSION);
}

#[test]
fn the_stock_history_has_every_default_file() {
    // Else a set's copy of it isn't recognized once it changes: run
    // `card-render stock-history . crates/card_render/stock/history.toml`.
    for (rel, bytes) in builtin_files() {
        assert!(stock::is_stock(bytes), "{} isn't in stock/history.toml", rel.display());
    }
}

fn has_image(group: &usvg::Group) -> bool {
    group.children().iter().any(|node| match node {
        usvg::Node::Image(_) => true,
        usvg::Node::Group(group) => has_image(group),
        _ => false,
    })
}

/// An SVG of the set's template draws an image it names only from inside
/// its own folder (or a data URL), never another file on the disk, which
/// would end up in the card's images, exports and print sheets.
#[test]
fn an_svg_never_draws_an_image_from_outside_its_folder() {
    let dir = set_dir();
    let root = dir.path().join("set");
    let tdir = root.join(DIR);
    std::fs::create_dir_all(tdir.join("art")).unwrap();
    let png = |path: &Path| image::RgbaImage::from_pixel(4, 4, image::Rgba([255, 0, 0, 255])).save(path).unwrap();
    png(&dir.path().join("photo.png"));
    png(&tdir.join("art/inside.png"));
    let full = dir.path().join("photo.png").to_string_lossy().replace('\\', "/");
    let files =
        [("full.svg", full.as_str(), false), ("up.svg", "../../photo.png", false), ("own.svg", "art/inside.png", true)];
    for (name, href, _) in files {
        let svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" viewBox=\"0 0 4 4\"><image width=\"4\" height=\"4\" xlink:href=\"{href}\"/></svg>"
        );
        std::fs::write(tdir.join(name), svg).unwrap();
    }
    crate::invalidate_template(&root);
    let template = Template::for_set(&root);
    for (name, href, drawn) in files {
        let tree = template.svg(name).unwrap();
        assert_eq!(has_image(tree.root()), drawn, "{name} naming {href}");
    }
}

#[test]
fn the_files_a_manifest_names_outside_the_template_are_listed() {
    let dir = set_dir();
    let tdir = dir.path().join(DIR);
    std::fs::create_dir_all(&tdir).unwrap();
    std::fs::write(
        tdir.join(MANIFEST),
        "[loyalty]\nplus = \"../shared/plus.svg\"\nminus = \"loyalty/minus.svg\"\nzero = \"/Users/ann/zero.svg\"\n\
         [set_symbol]\ngem = \"..\\\\shared\\\\gem.svg\"\n",
    )
    .unwrap();
    assert_eq!(outside_files(dir.path()), ["../shared/plus.svg", "/Users/ann/zero.svg", "..\\shared\\gem.svg"]);
    assert!(outside_files(&dir.path().join("none")).is_empty());
}
