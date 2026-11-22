use super::*;

fn set_with(pages: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (rel, text) in pages {
        let path = dir.path().join("lore").join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn card(toml: &str) -> Card {
    Card::from_toml(toml).unwrap()
}

#[test]
fn checks_paths_inside_lore() {
    let root = Path::new("/set");
    let lore = |rel: &str| root.join("lore").join(rel);
    assert_eq!(checked_path(root, "characters/keiga").unwrap(), lore("characters/keiga.md"));
    assert_eq!(checked_path(root, "characters/keiga.md").unwrap(), lore("characters/keiga.md"));
    assert_eq!(checked_path(root, "lore/world.md").unwrap(), lore("world.md"));
    assert_eq!(checked_path(root, " story ").unwrap(), lore("story.md"));
    for bad in [
        "",
        "../set.toml",
        "lore/../card/x.md",
        "/etc/passwd.md",
        "a//b.md",
        ".hidden.md",
        "x/.git/y.md",
        "world.txt",
        "card/bolt.toml",
        "C:/x.md",
        "lore/",
    ] {
        assert!(checked_path(root, bad).is_err(), "{bad:?} was allowed");
    }
}

#[test]
fn reads_pages_with_titles_and_ids() {
    let dir = set_with(&[
        ("README.md", "# Lore\n"),
        ("world.md", "# The Archive\n\nA vault between planes.\n"),
        ("characters/keiga.md", "# Keiga, the Tide Star\n\nAlso known as: The Tide Star\n\nA moon dragon.\n"),
        ("places/.draft.md", "hidden"),
        ("places/notes.txt", "not markdown"),
        ("places/otaria.md", "No heading here.\n"),
    ]);
    let pages = pages(dir.path());
    let ids: Vec<&str> = pages.iter().map(|page| page.id.as_str()).collect();
    assert_eq!(ids, ["README", "characters/keiga", "places/otaria", "world"]);
    assert_eq!(pages[2].title, "Otaria");
    assert_eq!(pages[1].names(), ["Keiga, the Tide Star", "Keiga", "The Tide Star"]);
    assert_eq!(pages[1].summary(), "A moon dragon.");
    assert!(is_page(dir.path(), &pages[1].path));
    assert!(!is_page(dir.path(), &dir.path().join("card/x.md")));
    assert_eq!(page_id(dir.path(), &pages[1].path).as_deref(), Some("characters/keiga"));
}

#[test]
fn finds_references_by_field_and_by_name() {
    let dir = set_with(&[
        ("characters/keiga.md", "# Keiga, the Tide Star\n"),
        ("characters/jace.md", "# Jace Beleren\n\nAlso known as: Jace\n"),
        ("places/kamigawa.md", "# Kamigawa\n"),
    ]);
    let pages = pages(dir.path());
    let cards = vec![
        (PathBuf::from("card/a.toml"), card("name = \"Keiga, the Tide Star\"\n")),
        (
            PathBuf::from("card/b.toml"),
            card("name = \"Mind Spring\"\nlore = [\"lore/places/kamigawa.md\", \"characters/jace\"]\n"),
        ),
        (
            PathBuf::from("card/c.toml"),
            card("name = \"Brainstorm\"\nflavor_text = \"\\\"Think.\\\"\\n—Jace Beleren\"\n"),
        ),
        // "Jacey" isn't "Jace".
        (PathBuf::from("card/d.toml"), card("name = \"Jacey's Gambit\"\n")),
        (
            PathBuf::from("card/e.toml"),
            card(
                "name = \"Sea Gate\"\nrules_text = \"Draw a card.\"\n\n[[faces]]\nname = \"Gate\"\nflavor_text = \"Kamigawa's tides.\"\n",
            ),
        ),
    ];
    let jace = pages.iter().find(|page| page.id == "characters/jace").unwrap();
    let found: Vec<(&str, Reference)> =
        references(jace, &pages, &cards).into_iter().map(|(_, card, why)| (card.name.as_str(), why)).collect();
    assert_eq!(found, [("Mind Spring", Reference::Linked), ("Brainstorm", Reference::Mentioned)]);
    let keiga = &pages[1];
    assert_eq!(references(keiga, &pages, &cards).len(), 1);
    let kamigawa = pages.iter().find(|page| page.id == "places/kamigawa").unwrap();
    let found: Vec<&str> =
        references(kamigawa, &pages, &cards).into_iter().map(|(_, card, _)| card.name.as_str()).collect();
    assert_eq!(found, ["Mind Spring", "Sea Gate"], "a later face's flavor counts");
    let linked: Vec<&str> = linked(&cards[1].1, &pages).into_iter().map(|page| page.id.as_str()).collect();
    assert_eq!(linked, ["places/kamigawa", "characters/jace"]);
}

#[test]
fn the_lore_field_round_trips() {
    let text = "name = \"X\"\nlore = [\"characters/keiga\"]\n";
    let card = card(text);
    assert_eq!(card.lore, ["characters/keiga"]);
    assert!(card.to_toml().contains("lore = [\"characters/keiga\"]"));
    assert_eq!(Card::from_toml("name = \"X\"\nlore = \"world\"\n").unwrap().lore, ["world"]);
    assert!(!Card::named("x").to_toml().contains("lore"));
}

#[test]
fn lints_a_quoted_character_without_a_page() {
    assert_eq!(quoted_speaker("\"Think.\"\n—Jace Beleren").as_deref(), Some("Jace Beleren"));
    assert_eq!(quoted_speaker("\"Ha.\"\n—Tezzeret, to Jace").as_deref(), Some("Tezzeret"));
    assert_eq!(quoted_speaker("\"Old words.\"\n—Ancient proverb"), None);
    assert_eq!(quoted_speaker("No quote here."), None);
    assert_eq!(quoted_speaker("\"Rage.\"\n—Observations of the Kami War"), None);
    assert_eq!(quoted_speaker("\"Hm.\"\n—Tars Olan, stoneforge mystic").as_deref(), Some("Tars Olan"));
    let quoted = card("name = \"X\"\nflavor_text = \"\\\"Ha.\\\"\\n—Tezzeret, to Jace\"\n");
    // No lore folder: no lint.
    let dir = tempfile::tempdir().unwrap();
    assert!(lints(dir.path(), &quoted, &[]).is_empty());
    let dir = set_with(&[("characters/jace.md", "# Jace Beleren\n")]);
    let found = lints(dir.path(), &quoted, &pages(dir.path()));
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].id, found[0].severity), ("lore-speaker-missing", Severity::Info));
    let dir = set_with(&[("characters/tezzeret.md", "# Tezzeret the Seeker\n")]);
    assert!(lints(dir.path(), &quoted, &pages(dir.path())).is_empty());
}

#[test]
fn caps_the_digest() {
    let pages: Vec<Page> = (0..200)
        .map(|i| {
            Page::new(
                PathBuf::from(format!("/set/lore/characters/c{i}.md")),
                format!("characters/c{i:03}"),
                format!("# Character {i}\n\n{}\n", "A long first line about them. ".repeat(20)),
            )
        })
        .collect();
    let digest = digest(&pages, &["characters/c007".to_string()]);
    let (list, full) = digest.split_once("\n## lore/").unwrap();
    assert!(list.len() <= DIGEST_CHARS + 40, "{}", list.len());
    assert!(list.contains("- characters/c000: Character 0 — A long first line"));
    assert!(list.contains("more pages"));
    assert!(full.starts_with("characters/c007.md (in full)\n# Character 7"));
    // Only the README: nothing.
    let readme = Page::new(PathBuf::from("/set/lore/README.md"), "README".into(), README.into());
    assert_eq!(super::digest(&[readme], &[]), "");
    // Pages in full are capped too.
    let big = Page::new(PathBuf::from("/set/lore/world.md"), "world".into(), "x".repeat(50_000));
    let digest = super::digest(&[big], &["world".into()]);
    assert!(digest.len() < FULL_CHARS, "{}", digest.len());
}

#[test]
fn templates_make_numbered_pages() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(init(dir.path()).unwrap().len(), 2);
    assert!(init(dir.path()).unwrap().is_empty());
    let path = Template::Character.new_path(dir.path());
    assert!(path.ends_with("lore/characters/new-character.md"));
    crate::project::atomic_write(&path, &Template::Character.text("New Character")).unwrap();
    assert!(Template::Character.new_path(dir.path()).ends_with("lore/characters/new-character-2.md"));
    assert!(Template::Blank.new_path(dir.path()).ends_with("lore/new-page.md"));
    for template in Template::ALL {
        assert!(template.text("T").starts_with("# T\n"));
    }
}
