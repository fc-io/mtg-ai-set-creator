use super::*;

fn root() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    card::art_styles::copy_default(dir.path()).unwrap();
    dir
}

#[test]
fn joins_the_scene_free_text_style_and_no_text() {
    let dir = root();
    let card = Card::from_toml(
        "name = \"Ember Hound\"\ntype_line = \"Creature — Elemental Dog\"\nart_prompt = \"A hound of living embers.\"",
    )
    .unwrap();
    let set = SetMeta { art_style: "Watercolor, muted palette".into(), ..Default::default() };
    let prompt = art_prompt(&card, &set, dir.path());
    assert!(
        prompt.starts_with(&format!(
            "A hound of living embers. {STYLE_OVERRIDES}: Watercolor, muted palette. Wide landscape"
        )),
        "{prompt}"
    );
    assert!(prompt.contains("No text"), "{prompt}");
    // A free-text style has no avoid line: the default one only.
    assert!(prompt.ends_with(&format!("Avoid: {DEFAULT_AVOID}.")), "{prompt}");
    // No art_style: the default style, with its avoid line.
    let default = art_prompt(&card, &SetMeta::default(), dir.path());
    assert!(default.contains(&squash(&default_style())), "{default}");
    assert!(default.contains("Avoid: Flat vector shading"), "{default}");
}

#[test]
fn a_style_id_brings_its_notes_and_avoid_line_last() {
    let dir = root();
    let card = Card::from_toml("name = \"Myr\"\nart_prompt = \"A small metal golem.\"").unwrap();
    let set = SetMeta { art_style: "mirrodin".into(), ..Default::default() };
    let prompt = art_prompt(&card, &set, dir.path());
    assert!(
        prompt.starts_with(&format!("A small metal golem. {STYLE_OVERRIDES}: The metal plane of Mirrodin.")),
        "{prompt}"
    );
    let palette = prompt.find("Palette: Polished silver").unwrap();
    let mood = prompt.find("Mood: Wondrous").unwrap();
    let no_text = prompt.find("No text").unwrap();
    let avoid = prompt.find("Avoid: Organic soft vegetation").unwrap();
    assert!(palette < mood && mood < no_text && no_text < avoid, "{prompt}");
    assert!(prompt.ends_with('.') && !prompt.contains('\n'), "{prompt}");
}

#[test]
fn a_card_face_or_one_off_style_wins() {
    let dir = root();
    let set = SetMeta { art_style: "noir".into(), ..Default::default() };
    let card = Card::from_toml(
        "name = \"Front\"\nart_style = \"ukiyo-e\"\nlayout = \"transform\"\n\n[[faces]]\nname = \"Back\"\nart_style = \"anime\"\n",
    )
    .unwrap();
    assert!(art_prompt(&card.face(0).unwrap(), &set, dir.path()).contains("woodblock"));
    assert!(art_prompt(&card.face(1).unwrap(), &set, dir.path()).contains("anime key visual"));
    let plain = Card::from_toml("name = \"Plain\"\nlayout = \"transform\"\n\n[[faces]]\nname = \"Back\"\n").unwrap();
    assert!(art_prompt(&plain.face(1).unwrap(), &set, dir.path()).contains("Film noir"));
    // A one-off style for one generation beats them all.
    let request = request_in(&card.face(0).unwrap(), &set, dir.path(), Some("pixel-art"), 1);
    assert!(request.prompt(0).contains("pixel art"), "{}", request.prompt(0));
}

#[test]
fn references_that_exist_go_with_the_request() {
    let dir = root();
    let folder = dir.path().join("art styles");
    std::fs::create_dir_all(folder.join("references")).unwrap();
    // A PNG, whatever its name: only an image goes with a request.
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbImage::new(2, 2).write_to(&mut png, image::ImageFormat::Png).unwrap();
    std::fs::write(folder.join("references/glass.jpg"), png.into_inner()).unwrap();
    std::fs::write(
        folder.join("glass.toml"),
        "name = \"Glass\"\nprompt = \"Sea glass\"\navoid = \"Rust\"\nreferences = [\"references/glass.jpg\", \"references/gone.jpg\"]\n",
    )
    .unwrap();
    let set = SetMeta { art_style: "glass".into(), ..Default::default() };
    let request = request(&Card::named("Bolt"), &set, dir.path(), 1);
    assert_eq!(request.references, [folder.join("references/glass.jpg")]);
    assert!(request.prompt(0).ends_with(&format!("Avoid: Rust; {DEFAULT_AVOID}.")), "{}", request.prompt(0));
    let inline = SetMeta { art_style: "Sea glass".into(), ..Default::default() };
    assert!(super::request(&Card::named("Bolt"), &inline, dir.path(), 1).references.is_empty());
}

#[test]
fn follows_the_cards_frame() {
    let card =
        Card::from_toml("name = \"Ajani\"\ntype_line = \"Legendary Planeswalker — Ajani\"\nflavor_text = \"Roar.\"")
            .unwrap();
    let dir = root();
    assert!(
        art_prompt(&card, &SetMeta::default(), dir.path())
            .starts_with("Ajani, a Legendary Planeswalker — Ajani. Mood: Roar.")
    );
    let walker = aspect(&card);
    let bolt = aspect(&Card::named("Bolt"));
    let window = card_render::Layout::m15().art.window;
    assert!((bolt - window.w / window.h).abs() < 0.01, "{bolt}");
    // A planeswalker's art runs down behind its abilities, as printed.
    assert!(walker < bolt, "{walker}");
}

fn creature(prompt: &str) -> Card {
    Card::from_toml(&format!("name = \"Knight\"\ntype_line = \"Creature — Human Knight\"\nart_prompt = \"{prompt}\"\n"))
        .unwrap()
}

/// A card the app builds the scene of: no art_prompt.
fn built(toml: &str) -> Card {
    Card::from_toml(toml).unwrap()
}

fn oil() -> SetMeta {
    SetMeta { art_style: "Oil painting".into(), ..Default::default() }
}

#[test]
fn a_written_art_prompt_gets_no_framing() {
    let dir = root();
    let card = creature("A knight holding a gate at dawn.");
    let request = request(&card, &oil(), dir.path(), 4);
    assert_eq!(request.prompts.len(), 4);
    for prompt in &request.prompts {
        assert!(
            prompt.starts_with(&format!(
                "A knight holding a gate at dawn. {STYLE_OVERRIDES}: Oil painting. Wide landscape"
            )),
            "{prompt}"
        );
        assert!(!prompt.contains("Framing") && !prompt.contains("side-profile"), "{prompt}");
    }
    // Four images of a written prompt: the same prompt four times.
    assert!(request.prompts.iter().all(|prompt| *prompt == request.prompts[0]));
    // A Swedish prompt's own framing isn't contradicted either.
    let swedish = creature("I närbild, sett nerifrån: en riddare vid porten");
    assert!(!art_prompt(&swedish, &oil(), dir.path()).contains("Framing"));
}

#[test]
fn a_style_with_composition_notes_owns_the_framing() {
    let dir = root();
    let card = built("name = \"Knight\"\ntype_line = \"Creature — Human Knight\"");
    for style in ["classic-painterly", "noir", "mirrodin"] {
        let set = SetMeta { art_style: style.into(), ..Default::default() };
        for prompt in request(&card, &set, dir.path(), 4).prompts {
            assert!(prompt.contains("Composition: ") && !prompt.contains("Framing"), "{prompt}");
            assert!(!prompt.contains("side-profile"), "{prompt}");
        }
    }
    // The default style has composition notes too.
    assert!(!art_prompt(&card, &SetMeta::default(), dir.path()).contains("Framing"));
}

#[test]
fn each_app_built_image_gets_its_own_framing() {
    let dir = root();
    let card = built("name = \"Knight\"\ntype_line = \"Creature — Human Knight\"\nflavor_text = \"Hold.\"");
    let request = request(&card, &oil(), dir.path(), 4);
    assert_eq!(request.prompts.len(), 4);
    for prompt in &request.prompts {
        assert!(prompt.starts_with("Knight, a Creature — Human Knight. Mood: Hold. Framing: "), "{prompt}");
        assert!(prompt.contains("not a side-profile view") && prompt.contains("Wide landscape"), "{prompt}");
    }
    let mut distinct = request.prompts.clone();
    distinct.dedup();
    assert_eq!(distinct.len(), 4, "{:#?}", request.prompts);
    // Each image a different distance.
    let distances: Vec<&str> = framing::choices(framing::Subject::Figure, framing::Axis::Distance)
        .iter()
        .filter(|distance| request.prompts.iter().any(|prompt| prompt.contains(*distance)))
        .copied()
        .collect();
    assert_eq!(distances.len(), 4, "{:#?}", request.prompts);
    // A framing never clashes: no small figure looking at the viewer.
    for seed in 0..200 {
        let mut rng = Rng::new(seed);
        for prompt in prompts_in(&card, &card::art_styles::Resolved::Inline("Oil".into()), 4, &mut rng) {
            let framing = prompt.split(". ").find(|part| part.starts_with("Framing")).unwrap();
            assert!(!(framing.contains("small") && framing.contains("at the viewer")), "{framing}");
        }
    }
    // The page's example is the same each time.
    assert_eq!(art_prompt(&card, &oil(), dir.path()), art_prompt(&card, &oil(), dir.path()));
}

#[test]
fn no_theatrical_framings() {
    let theatrical = ["dutch", "tilted", "over the shoulder", "from behind", "lunging", "toward the viewer", "extreme"];
    let subjects =
        [framing::Subject::Figure, framing::Subject::Moment, framing::Subject::Object, framing::Subject::Place];
    let axes = [framing::Axis::Distance, framing::Axis::Angle, framing::Axis::Gaze, framing::Axis::Placement];
    for subject in subjects {
        for axis in axes {
            for option in framing::choices(subject, axis) {
                assert!(!theatrical.iter().any(|word| option.contains(word)), "{option}");
            }
        }
    }
    assert!(!framing::describe().contains("dutch"));
}

#[test]
fn what_the_style_says_is_kept() {
    // An inline style that sets the angle keeps it; the rest is varied.
    let card = built("name = \"Knight\"\ntype_line = \"Creature — Human Knight\"");
    let low = card::art_styles::Resolved::Inline("Oil painting, low angles and looming towers".into());
    for prompt in prompts_in(&card, &low, 4, &mut Rng::new(1)) {
        let framing = prompt.split(". ").find(|part| part.starts_with("Framing")).unwrap().to_string();
        assert!(!framing.contains("seen "), "{framing}");
    }
    // Only at the start of a word: "bustling", "unlooking" set nothing.
    assert!(!framing::fixed("an unlooking crowd", framing::Axis::Gaze));
    assert!(framing::fixed("Low angles and looming towers", framing::Axis::Angle));
}

#[test]
fn lands_and_things_are_framed_without_a_gaze() {
    let dir = root();
    let set = oil();
    let land = built("name = \"Island\"\ntype_line = \"Basic Land — Island\"");
    assert_eq!(framing::subject(&land), framing::Subject::Place);
    let ring = built("name = \"Ring\"\ntype_line = \"Artifact\"");
    assert_eq!(framing::subject(&ring), framing::Subject::Object);
    let bolt = built("name = \"Bolt\"\ntype_line = \"Instant\"");
    assert_eq!(framing::subject(&bolt), framing::Subject::Moment);
    let saga = built("name = \"Tale\"\ntype_line = \"Enchantment — Saga\"");
    assert_eq!(framing::subject(&saga), framing::Subject::Moment);
    let golem = built("name = \"Golem\"\ntype_line = \"Artifact Creature — Golem\"");
    assert_eq!(framing::subject(&golem), framing::Subject::Figure);
    let gazes = framing::choices(framing::Subject::Figure, framing::Axis::Gaze);
    for card in [&land, &ring] {
        for prompt in request(card, &set, dir.path(), 4).prompts {
            assert!(prompt.contains("Framing: ") && !prompt.contains("profile"), "{prompt}");
            assert!(!gazes.iter().any(|gaze| prompt.contains(gaze)), "{prompt}");
        }
    }
    let land_prompt = art_prompt(&land, &set, dir.path());
    assert!(
        framing::choices(framing::Subject::Place, framing::Axis::Distance)
            .iter()
            .any(|view| land_prompt.contains(view)),
        "{land_prompt}"
    );
    let spell = art_prompt(&bolt, &set, dir.path());
    assert!(spell.contains("any figures turned toward or away from the viewer, not in side profile"), "{spell}");
}

#[test]
fn only_the_scenes_subjects_are_drawn() {
    let dir = root();
    // A style whose text gives people and animals as examples of its look.
    std::fs::write(
        dir.path().join("art styles/folk.toml"),
        "name = \"Folk\"\nprompt = \"Watercolor\"\ncomposition = \"Look up as a tomte lifts a latch.\"\n",
    )
    .unwrap();
    for set in [oil(), SetMeta { art_style: "folk".into(), ..Default::default() }, SetMeta::default()] {
        for card in [creature("A knight holding a gate at dawn."), built("name = \"Bolt\"\ntype_line = \"Instant\"")] {
            for prompt in request(&card, &set, dir.path(), 2).prompts {
                assert!(prompt.contains(ONLY_NAMED), "{prompt}");
                assert!(prompt.contains(DEFAULT_AVOID) && prompt.ends_with('.'), "{prompt}");
            }
        }
    }
    assert!(template().contains(ONLY_NAMED) && template().contains(DEFAULT_AVOID));
}

#[test]
fn two_named_subjects_both_stay() {
    let dir = root();
    let card = creature("A troll and its cat share a bowl of porridge by the hearth.");
    let prompt = art_prompt(&card, &oil(), dir.path());
    assert!(
        prompt.starts_with(&format!(
            "A troll and its cat share a bowl of porridge by the hearth. {STYLE_OVERRIDES}: Oil painting."
        )),
        "{prompt}"
    );
    assert!(prompt.contains(ONLY_NAMED), "{prompt}");
}

#[test]
fn no_creature_type_page_goes_into_a_prompt() {
    let dir = root();
    let types = dir.path().join("lore/creature types");
    std::fs::create_dir_all(&types).unwrap();
    std::fs::write(
        types.join("cats.md"),
        "# Cats\n\nCreature type: Cat\n\n## Art direction\n\nBarn cats with torn ears watch from every rafter.\n",
    )
    .unwrap();
    let knight = creature("A knight holding a gate at dawn.");
    let cat = Card::from_toml(
        "name = \"Barn Cat\"\ntype_line = \"Creature — Cat\"\nart_prompt = \"A gray cat asleep on a sack of grain.\"",
    )
    .unwrap();
    for card in [knight, cat] {
        let prompt = art_prompt(&card, &SetMeta::default(), dir.path());
        assert!(!prompt.contains("rafter") && !prompt.contains("Barn cats"), "{prompt}");
    }
}

#[test]
fn the_style_comes_after_the_scene_and_overrides_its_style_words() {
    let dir = root();
    let card = creature("A giant hurls a boulder across the river, in fine sepia ink");
    let set = SetMeta { art_style: "ukiyo-e".into(), ..Default::default() };
    let prompt = art_prompt(&card, &set, dir.path());
    let scene = prompt.find("A giant hurls a boulder").unwrap();
    let style = prompt.find(&format!("{STYLE_OVERRIDES}: ")).unwrap();
    let only_named = prompt.find(ONLY_NAMED).unwrap();
    assert!(scene < style && style < prompt.find("woodblock").unwrap() && style < only_named, "{prompt}");
    assert!(STYLE_OVERRIDES.contains("overrides any conflicting style words above"));
}

#[test]
fn the_agent_is_told_the_style_each_face_is_drawn_in() {
    let dir = root();
    let styles = card::art_styles::list(dir.path());
    let set = SetMeta { art_style: "noir".into(), ..Default::default() };
    let card = Card::from_toml(
        "name = \"Front\"\nart_style = \"ukiyo-e\"\nlayout = \"transform\"\n\n[[faces]]\nname = \"Back\"\nart_style = \"anime\"\n",
    )
    .unwrap();
    let context = style_context(&styles, &set, &card, None);
    let mut lines = context.lines();
    let front = lines.next().unwrap();
    assert!(front.starts_with(&format!("Art style ({STYLE_CONTEXT}): ")), "{context}");
    assert!(front.contains("(ukiyo-e) — "), "{context}");
    assert!(lines.next().unwrap().starts_with("face 2 (Back) art style: "), "{context}");
    assert!(STYLE_CONTEXT.contains("don't repeat or contradict it"));
    // Faces in the same style get one line; a one-off style wins.
    let plain = Card::from_toml("name = \"Plain\"\nlayout = \"transform\"\n\n[[faces]]\nname = \"Back\"\n").unwrap();
    assert_eq!(style_context(&styles, &set, &plain, None).lines().count(), 1);
    assert!(style_context(&styles, &set, &plain, Some("anime")).contains("(anime)"));
    // Text that isn't a style id is shown as it is.
    let inline = SetMeta { art_style: "Charcoal on gray paper".into(), ..Default::default() };
    assert!(style_context(&styles, &inline, &plain, None).contains("text, not a style id — Charcoal on gray paper"));
}

/// Generate with Reference: a composition or a sketch lays the art out, so
/// neither a random framing nor the style's composition notes do; the
/// other roles change nothing in the prompt itself.
#[test]
fn an_image_that_sets_the_layout_is_the_only_one_to() {
    use crate::art::photo::{Photo, tests::png};
    use crate::art::role::{Role, RoleImage};
    let dir = tempfile::tempdir().unwrap();
    let styles = card::folders::art_styles_dir(dir.path());
    std::fs::create_dir_all(&styles).unwrap();
    std::fs::write(styles.join("free.toml"), "name = \"Free\"\nprompt = \"ink\"\n").unwrap();
    std::fs::write(styles.join("high.toml"), "name = \"High\"\nprompt = \"ink\"\ncomposition = \"from far above\"\n")
        .unwrap();
    let card = Card::from_toml("name = \"Knight\"\ntype_line = \"Creature\"\n").unwrap();
    let set = SetMeta::default();
    let photo = std::sync::Arc::new(Photo::decode(&png(62, 8, 8)).unwrap());
    let ask = |style: &str, role: Option<Role>| {
        let images = role.map(|role| RoleImage::new(photo.clone(), role, "")).into_iter().collect();
        request_with(&card, &set, dir.path(), Some(style), 1, images)
    };
    for role in Role::ALL {
        let (free, set) = (ask("free", Some(role)), ask("high", Some(role)));
        assert_eq!(free.prompt(0).contains("Framing:"), !role.sets_layout(), "{role:?}: {}", free.prompt(0));
        assert_eq!(set.prompt(0).contains("from far above"), !role.sets_layout(), "{role:?}: {}", set.prompt(0));
        assert_eq!(attachments_note(&free).unwrap(), role.note(1));
        if !role.sets_layout() {
            assert_eq!(set.prompts, ask("high", None).prompts, "{role:?}");
        }
    }
    assert_eq!(attachments_note(&ask("free", None)), None);
    let styled = ArtRequest { references: vec!["/set/style.jpg".into()], ..ask("free", Some(Role::Setting)) };
    assert_eq!(attachments_note(&styled).unwrap(), format!("{} {REFERENCES_AFTER_IMAGES_NOTE}", Role::Setting.note(1)));
}
