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
    assert!(prompt.starts_with("A hound of living embers. Watercolour, muted palette. Wide landscape"), "{prompt}");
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
    assert!(prompt.starts_with("A small metal golem. The metal plane of Mirrodin."), "{prompt}");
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
    assert!(request.prompt.contains("pixel art"), "{}", request.prompt);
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
    assert!(request.prompt.ends_with("Avoid: Rust."), "{}", request.prompt);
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
    assert!((bolt - 632. / 468.).abs() < 0.01, "{bolt}");
    assert!(walker > bolt, "{walker}");
}
