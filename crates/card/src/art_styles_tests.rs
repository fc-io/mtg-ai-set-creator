use super::*;

fn set_with_styles() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    copy_default(dir.path()).unwrap();
    dir
}

#[test]
fn every_builtin_is_detailed() {
    let styles = builtins();
    assert_eq!(styles.len(), ORDER.len());
    assert_eq!(styles[0].id, DEFAULT_ID);
    for entry in &styles {
        let style = &entry.style;
        assert!(!style.name.is_empty() && !style.description.is_empty(), "{}", entry.id);
        assert!(style.prompt.len() > 250, "{} has a short prompt", entry.id);
        assert!(!style.avoid.is_empty() && !style.palette.is_empty() && !style.mood.is_empty(), "{}", entry.id);
    }
    // Every file in the folder is in the order, and the other way round.
    let files = DEFAULT.files().filter(|file| file.path().extension().is_some_and(|ext| ext == "toml")).count();
    assert_eq!(files, ORDER.len());
}

#[test]
fn builtins_describe_the_look_and_bring_no_cast() {
    // People, creatures or animals a style names as examples are drawn
    // into every card; the card's art_prompt brings its cast.
    let cast = [
        "crowds",
        "tiny figures",
        "looming figures",
        "figures before",
        "figures dwarfed",
        "expedition parties",
        "brave mice",
        "vampire aristocrats",
        "samurai",
        "inhabitants",
        "wizards in robes",
        "scarecrows",
        "kithkin",
        "initiates",
        "heroes in",
        "satyrs",
        "messengers",
        "the character ",
        "the figure ",
    ];
    for entry in builtins() {
        let style = &entry.style;
        let text = format!("{} {} {} {}", style.prompt, style.palette, style.mood, style.composition).to_lowercase();
        for word in cast {
            assert!(!text.contains(word), "{} says {word:?}", entry.id);
        }
    }
}

#[test]
fn copy_default_writes_the_folder_and_never_overwrites() {
    let dir = tempfile::tempdir().unwrap();
    let written = copy_default(dir.path()).unwrap();
    assert_eq!(written.len(), ORDER.len() + 1);
    let folder = dir.path().join("art styles");
    assert!(folder.join("README.md").is_file() && folder.join("mirrodin.toml").is_file());
    std::fs::write(folder.join("noir.toml"), "name = \"Mine\"\nprompt = \"x\"\n").unwrap();
    std::fs::remove_file(folder.join("anime.toml")).unwrap();
    assert_eq!(copy_default(dir.path()).unwrap(), [folder.join("anime.toml")]);
    assert!(std::fs::read_to_string(folder.join("noir.toml")).unwrap().contains("Mine"));
}

#[test]
fn a_set_file_overrides_the_builtin_and_a_missing_one_falls_back() {
    let dir = set_with_styles();
    let folder = dir.path().join("art styles");
    // Copied unchanged: built-in.
    assert_eq!(find(dir.path(), "noir").unwrap().origin, Origin::BuiltIn);
    std::fs::write(folder.join("noir.toml"), "name = \"Neon noir\"\nprompt = \"Rain and neon.\"\n").unwrap();
    let noir = find(dir.path(), "noir").unwrap();
    assert_eq!((noir.origin, noir.style.name.as_str()), (Origin::Edited, "Neon noir"));
    std::fs::remove_file(folder.join("mirrodin.toml")).unwrap();
    let mirrodin = find(dir.path(), "mirrodin").unwrap();
    assert_eq!((mirrodin.origin, mirrodin.path.is_none()), (Origin::BuiltIn, true));
    // A broken file: the built-in, with the error.
    std::fs::write(folder.join("anime.toml"), "name = ").unwrap();
    let anime = find(dir.path(), "anime").unwrap();
    assert!(anime.error.is_some() && anime.style.prompt.contains("anime"));
    // Reset brings the built-in back.
    reset_to_builtin(dir.path(), "noir").unwrap();
    assert_eq!(find(dir.path(), "noir").unwrap().origin, Origin::BuiltIn);
    assert!(reset_to_builtin(dir.path(), "mine").is_err());
}

#[test]
fn own_styles_come_after_the_builtins() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("art styles");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("glass-coast.toml"), "name = \"Glass Coast\"\nprompt = \"Sea glass.\"\n").unwrap();
    let styles = list(dir.path());
    let last = styles.last().unwrap();
    assert_eq!((last.id.as_str(), last.origin), ("glass-coast", Origin::Own));
    assert!(summary(dir.path()).contains("- glass-coast: Glass Coast"));
    assert!(summary(dir.path()).contains("- mirrodin: Mirrodin — "));
}

#[test]
fn resolves_ids_free_text_and_overrides() {
    let dir = set_with_styles();
    let root = dir.path();
    assert_eq!(resolve(root, "", &[]).id(), Some(DEFAULT_ID));
    assert_eq!(resolve(root, "noir", &[]).id(), Some("noir"));
    assert_eq!(resolve(root, "Oil painting, muted", &[]), Resolved::Inline("Oil painting, muted".into()));
    // A card's (or face's, or one-off) style wins, the first that is set.
    assert_eq!(resolve(root, "noir", &[Some("ukiyo-e")]).id(), Some("ukiyo-e"));
    assert_eq!(resolve(root, "noir", &[None, Some(" "), Some("anime")]).id(), Some("anime"));
    assert_eq!(resolve(root, "noir", &[Some("pencil sketch")]), Resolved::Inline("pencil sketch".into()));
    // Without the folder, the built-ins are there all the same.
    let empty = tempfile::tempdir().unwrap();
    assert_eq!(resolve(empty.path(), "theros", &[]).id(), Some("theros"));
}

#[test]
fn cards_in_a_style_are_those_drawn_in_it_by_default() {
    let card = |name: &str, text: &str| {
        (
            PathBuf::from(format!("card/{name}.toml")),
            crate::Card::from_toml(&format!("name = \"{name}\"\n{text}")).unwrap(),
        )
    };
    let cards = vec![
        card("own", "art_style = \"noir\"\n"),
        card("plain", ""),
        card("other", "art_style = \"anime\"\n"),
        card("text", "art_style = \"pencil sketch\"\n"),
        // Only the back is drawn in noir; the front in the set's default.
        card("dfc", "layout = \"transform\"\n[[faces]]\nname = \"Back\"\nart_style = \"noir\"\n"),
        // An adventure shares its creature's art: its face doesn't count.
        card(
            "adventure",
            "layout = \"adventure\"\nart_style = \"noir\"\n[[faces]]\nname = \"Tale\"\nart_style = \"anime\"\n",
        ),
    ];
    let styles = builtins();
    let listed = |set_style: &str, id: &str| -> Vec<(String, Vec<usize>, bool)> {
        cards_in_style(&styles, set_style, id, &cards)
            .into_iter()
            .map(|found| (found.card.name.clone(), found.faces, found.by_set))
            .collect()
    };
    let row = |name: &str, faces: &[usize], by_set: bool| (name.to_string(), faces.to_vec(), by_set);
    // Its own style; another style or style text is left out.
    assert_eq!(
        listed("watercolor", "noir"),
        [row("own", &[], false), row("dfc", &[1], false), row("adventure", &[], false)]
    );
    // The set's default: every card without a style of its own.
    assert_eq!(listed("watercolor", "watercolor"), [row("plain", &[], true), row("dfc", &[0], true)]);
    // No art_style in set.toml is the built-in default.
    assert_eq!(listed("", DEFAULT_ID), [row("plain", &[], true), row("dfc", &[0], true)]);
    assert_eq!(listed("noir", "noir").len(), 4);
    assert!(listed("watercolor", "theros").is_empty());
}

/// A small PNG at `path`, whatever its name says.
fn png(path: &Path) {
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::RgbImage::new(2, 2).write_to(&mut bytes, image::ImageFormat::Png).unwrap();
    std::fs::write(path, bytes.into_inner()).unwrap();
}

#[test]
fn references_must_be_images_inside_the_folder() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("art styles");
    std::fs::create_dir_all(folder.join("references")).unwrap();
    png(&folder.join("references/a.jpg"));
    // Named as an image, but not one (what a link to another file holds):
    // never sent with a request.
    std::fs::write(folder.join("references/b.jpg"), "token = \"SECRET\"\n").unwrap();
    std::fs::write(
        folder.join("mine.toml"),
        "name = \"Mine\"\nprompt = \"p\"\nreferences = [\"references/a.jpg\", \"references/b.jpg\", \"references/gone.jpg\", \"../set.toml\"]\n",
    )
    .unwrap();
    let mine = find(dir.path(), "mine").unwrap();
    assert_eq!(mine.reference_paths(dir.path()), [folder.join("references/a.jpg")]);
}

#[test]
fn validates_new_style_paths_and_ids() {
    assert_eq!(validate_style_path("art styles/glass-coast.toml").unwrap(), "glass-coast");
    for bad in
        ["card/x.toml", "art styles/../set.toml", "art styles/a/b.toml", "art styles/X Y.toml", "art styles/x.md"]
    {
        assert!(validate_style_path(bad).is_err(), "{bad}");
    }
    assert_eq!(slug("The Glass Coast!"), "the-glass-coast");
    assert_eq!(slug("Träsnitt på fönster"), "trasnitt-pa-fonster");
    assert_eq!(slug("Clair-obscur à l'Œil"), "clair-obscur-a-l-oeil");
    let dir = set_with_styles();
    assert_eq!(free_id(dir.path(), "Noir"), "noir-2");
    assert_eq!(free_id(dir.path(), "Sea Glass"), "sea-glass");
}

#[test]
fn a_style_round_trips() {
    let style = ArtStyle {
        name: "Mine".into(),
        prompt: "p".into(),
        references: vec!["references/a.jpg".into()],
        ..Default::default()
    };
    assert_eq!(ArtStyle::from_toml(&style.to_toml()).unwrap(), style);
}

#[test]
fn sets_and_clears_a_card_or_face_style() {
    let text = "name = \"Delver\"\nlayout = \"transform\" # flips\n\n[[faces]]\nname = \"Aberration\"\n";
    let front = set_card_style(text, 0, Some("ukiyo-e")).unwrap();
    assert!(front.contains("layout = \"transform\" # flips\nart_style = \"ukiyo-e\"\n"), "{front}");
    let back = set_card_style(&front, 1, Some("anime")).unwrap();
    let card = crate::Card::from_toml(&back).unwrap();
    assert_eq!(card.art_style.as_deref(), Some("ukiyo-e"));
    assert_eq!(card.faces[0].art_style.as_deref(), Some("anime"));
    assert_eq!(card.face(1).unwrap().art_style.as_deref(), Some("anime"));
    let cleared = set_card_style(&back, 1, None).unwrap();
    let card = crate::Card::from_toml(&cleared).unwrap();
    // A face without its own takes the card's.
    assert_eq!(card.face(1).unwrap().art_style.as_deref(), Some("ukiyo-e"));
    assert_eq!(set_card_style(&cleared, 0, None).unwrap(), text);
    assert!(set_card_style(text, 3, Some("noir")).is_err());
}

#[test]
fn a_style_file_reads_as_the_list_shows_it() {
    let dir = set_with_styles();
    let root = dir.path();
    let path = art_styles_dir(root).join(format!("{DEFAULT_ID}.toml"));
    assert!(is_style_file(&path));
    assert!(!is_style_file(&art_styles_dir(root).join(README)));
    assert!(!is_style_file(&art_styles_dir(root).join(".draft.toml")));
    assert!(!is_style_file(&art_styles_dir(root).join(REFERENCES_DIR).join("x.toml")));
    assert!(!is_style_file(&root.join("card/bolt.toml")));
    let text = builtin_text(DEFAULT_ID).unwrap();
    let entry = entry_from_text(&path, text).unwrap();
    assert_eq!(entry, list(root).into_iter().find(|entry| entry.id == DEFAULT_ID).unwrap());
    let edited = entry_from_text(&path, &text.replace("Classic MTG painterly", "Mine")).unwrap();
    assert_eq!((edited.origin, edited.label()), (Origin::Edited, "Mine"));
    let own = entry_from_text(&art_styles_dir(root).join("mine.toml"), "name = \"Mine\"").unwrap();
    assert_eq!((own.id.as_str(), own.origin), ("mine", Origin::Own));
    assert!(entry_from_text(&path, "name = ").is_err());
}

#[test]
fn edits_fields_keeping_comments_order_and_others() {
    let text = "# Mine\nname = \"Ink\" # short\nprompt = \"Old.\"\nmood = \"Calm.\"\nseed = 4\n";
    let new = with_fields(text, &[("prompt", "New."), ("mood", ""), ("palette", "Teal."), ("name", "")]).unwrap();
    assert_eq!(new, "# Mine\nname = \"Ink\" # short\nprompt = \"New.\"\nseed = 4\npalette = \"Teal.\"\n");
    assert!(with_fields("name = ", &[]).is_err());
}

#[test]
fn a_builtin_with_no_file_is_edited_as_its_text() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (path, text, copied) = editable(root, "ukiyo-e").unwrap();
    assert_eq!(
        (path, text.as_str(), copied),
        (art_styles_dir(root).join("ukiyo-e.toml"), builtin_text("ukiyo-e").unwrap(), true)
    );
    std::fs::create_dir_all(art_styles_dir(root)).unwrap();
    std::fs::write(art_styles_dir(root).join("ukiyo-e.toml"), "name = \"Mine\"\n").unwrap();
    assert!(!editable(root, "ukiyo-e").unwrap().2);
    assert!(editable(root, "nothing").is_none());
}

#[test]
fn duplicates_a_style_beside_it_as_a_copy() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let sub = art_styles_dir(root).join("night");
    std::fs::create_dir_all(&sub).unwrap();
    std::fs::write(sub.join("ink.toml"), "# keep\nname = \"Ink\"\nprompt = \"Ink.\"\n").unwrap();
    let copy = duplicate(root, "night/ink").unwrap();
    assert_eq!(copy, sub.join("ink-2.toml"));
    assert_eq!(std::fs::read_to_string(&copy).unwrap(), "# keep\nname = \"Ink copy\"\nprompt = \"Ink.\"\n");
    // A copy of the copy: the next number, not ink-2-2.
    assert_eq!(duplicate(root, "night/ink-2").unwrap(), sub.join("ink-3.toml"));
    // A built-in with no file in the set: its text, in the folder itself.
    let copy = duplicate(root, "noir").unwrap();
    assert_eq!(copy, art_styles_dir(root).join("noir-2.toml"));
    let style = ArtStyle::from_toml(&std::fs::read_to_string(&copy).unwrap()).unwrap();
    assert!(style.name.ends_with(" copy"), "{}", style.name);
    assert_eq!(style.prompt, find(root, "noir").unwrap().style.prompt);
    assert!(duplicate(root, "nothing").is_err());
}

#[test]
fn a_blank_style_has_every_field_commented_and_empty() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = create_blank(root, "Ink \"wash\"").unwrap();
    assert_eq!(path, art_styles_dir(root).join("ink-wash.toml"));
    let text = std::fs::read_to_string(&path).unwrap();
    let style = ArtStyle::from_toml(&text).unwrap();
    assert_eq!(style, ArtStyle { name: "Ink \"wash\"".into(), ..Default::default() });
    for field in FIELDS.iter().chain(&["references"]) {
        let line = text.lines().position(|line| line.starts_with(&format!("{field} = "))).expect(field);
        assert!(text.lines().nth(line - 1).unwrap().starts_with("# "), "{field} has a comment");
    }
    assert!(text.contains("\nprompt = \"\"\n") && text.contains("\nreferences = []\n"), "{text}");
    // Another of the same name, or a built-in's: a free id.
    assert_eq!(create_blank(root, "Ink wash").unwrap(), art_styles_dir(root).join("ink-wash-2.toml"));
    assert_eq!(create_blank(root, "Noir").unwrap(), art_styles_dir(root).join("noir-2.toml"));
    assert!(create_blank(root, "  ").is_err());
}

#[test]
fn copies_are_named_copy_then_copy_2() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let folder = art_styles_dir(root);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("x.toml"), "name = \"X\"\nprompt = \"X.\"\n").unwrap();
    let name = |path: &Path| ArtStyle::from_toml(&std::fs::read_to_string(path).unwrap()).unwrap().name;
    assert_eq!(name(&duplicate(root, "x").unwrap()), "X copy");
    assert_eq!(name(&duplicate(root, "x").unwrap()), "X copy 2");
    // A copy of a copy takes the next number too.
    assert_eq!(name(&duplicate(root, "x-2").unwrap()), "X copy 3");
    assert_eq!(copy_name(root, "x COPY"), "x COPY copy");
    assert_eq!(copy_name(root, "Watercolor"), "Watercolor copy");
}

/// A set from someone else can bring a link where a built-in style goes,
/// to a file outside the set that isn't there yet: it is left alone.
#[cfg(unix)]
#[test]
fn copy_default_leaves_a_link_and_writes_nothing_through_it() {
    let dir = tempfile::tempdir().unwrap();
    let folder = art_styles_dir(dir.path());
    std::fs::create_dir_all(&folder).unwrap();
    let outside = dir.path().join("outside.toml");
    std::os::unix::fs::symlink(&outside, folder.join("anime.toml")).unwrap();
    let written = copy_default(dir.path()).unwrap();
    assert!(!outside.exists(), "nothing was written outside the set");
    assert!(std::fs::symlink_metadata(folder.join("anime.toml")).unwrap().is_symlink());
    assert!(!written.contains(&folder.join("anime.toml")) && !written.is_empty());
}
