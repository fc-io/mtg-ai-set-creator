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
    let set = SetMeta { art_style: "Watercolour, muted palette".into(), ..Default::default() };
    let prompt = art_prompt(&card, &set, dir.path());
    assert!(prompt.starts_with("A hound of living embers. Framing: "), "{prompt}");
    assert!(prompt.contains("not a side-profile view. Watercolour, muted palette. Wide landscape"), "{prompt}");
    assert!(prompt.contains("No text") && !prompt.contains("Avoid:"), "{prompt}");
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
    assert!(prompt.starts_with("A small metal golem. Framing: "), "{prompt}");
    assert!(prompt.contains("not in side profile. The metal plane of Mirrodin."), "{prompt}");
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
    std::fs::write(folder.join("references/glass.jpg"), "x").unwrap();
    std::fs::write(
        folder.join("glass.toml"),
        "name = \"Glass\"\nprompt = \"Sea glass\"\navoid = \"Rust\"\nreferences = [\"references/glass.jpg\", \"references/gone.jpg\"]\n",
    )
    .unwrap();
    let set = SetMeta { art_style: "glass".into(), ..Default::default() };
    let request = request(&Card::named("Bolt"), &set, dir.path(), 1);
    assert_eq!(request.references, [folder.join("references/glass.jpg")]);
    assert!(request.prompt(0).ends_with("Avoid: Rust."), "{}", request.prompt(0));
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

#[test]
fn each_image_gets_its_own_framing() {
    let dir = root();
    let card = creature("A knight holding a gate at dawn.");
    let request = request(&card, &SetMeta::default(), dir.path(), 4);
    assert_eq!(request.prompts.len(), 4);
    for prompt in &request.prompts {
        assert!(prompt.starts_with("A knight holding a gate at dawn. Framing: "), "{prompt}");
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
    // A framing never clashes: no close-up from behind, no looking at the
    // viewer from behind.
    for seed in 0..200 {
        let mut rng = Rng::new(seed);
        for prompt in prompts_in(&card, &card::art_styles::Resolved::Inline("Oil".into()), 4, &mut rng) {
            assert!(!(prompt.contains("close-up") && prompt.contains("from behind")), "{prompt}");
            assert!(!(prompt.contains("from behind") && prompt.contains("at the viewer")), "{prompt}");
        }
    }
    // The page's example is the same each time.
    assert_eq!(art_prompt(&card, &SetMeta::default(), dir.path()), art_prompt(&card, &SetMeta::default(), dir.path()));
}

#[test]
fn what_the_scene_or_style_says_is_kept() {
    let dir = root();
    let set = SetMeta { art_style: "Oil painting".into(), ..Default::default() };
    let close = creature("A close-up of a knight seen from behind, looking at a burning city, centred");
    let prompts = request(&close, &set, dir.path(), 4).prompts;
    assert!(
        prompts.iter().all(|prompt| !prompt.contains("Framing") && !prompt.contains("side-profile")),
        "{prompts:#?}"
    );
    assert_eq!(prompts.len(), 4);
    // A profile asked for is drawn, with the rest varied.
    let profile = creature("A knight in profile against the sunset");
    let prompt = art_prompt(&profile, &set, dir.path());
    assert!(prompt.contains("Framing: ") && !prompt.contains("side-profile"), "{prompt}");
    for angle in framing::choices(framing::Subject::Figure, framing::Axis::Angle) {
        assert!(!prompt.contains(angle), "{prompt}");
    }
    // The style's notes count too: noir's dutch angles.
    let noir = SetMeta { art_style: "noir".into(), ..Default::default() };
    for prompt in request(&creature("A knight"), &noir, dir.path(), 4).prompts {
        let framing = prompt.split(". ").find(|part| part.starts_with("Framing")).unwrap().to_string();
        assert!(!framing.contains("seen ") && !framing.contains("dutch"), "{framing}");
    }
    // Only at the start of a word: "bustling", "unlooking" set nothing.
    assert!(!framing::fixed("an unlooking crowd", framing::Axis::Gaze));
    assert!(framing::fixed("Low angles and looming towers", framing::Axis::Angle));
}

#[test]
fn lands_and_things_are_framed_without_a_gaze() {
    let dir = root();
    let set = SetMeta { art_style: "Oil painting".into(), ..Default::default() };
    let land =
        Card::from_toml("name = \"Island\"\ntype_line = \"Basic Land — Island\"\nart_prompt = \"Rocky islands.\"")
            .unwrap();
    assert_eq!(framing::subject(&land), framing::Subject::Place);
    let ring = Card::from_toml("name = \"Ring\"\ntype_line = \"Artifact\"\nart_prompt = \"A bronze ring.\"").unwrap();
    assert_eq!(framing::subject(&ring), framing::Subject::Object);
    let bolt = Card::from_toml("name = \"Bolt\"\ntype_line = \"Instant\"\nart_prompt = \"Lightning.\"").unwrap();
    assert_eq!(framing::subject(&bolt), framing::Subject::Moment);
    let saga = Card::from_toml("name = \"Tale\"\ntype_line = \"Enchantment — Saga\"").unwrap();
    assert_eq!(framing::subject(&saga), framing::Subject::Moment);
    let golem = Card::from_toml("name = \"Golem\"\ntype_line = \"Artifact Creature — Golem\"").unwrap();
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
