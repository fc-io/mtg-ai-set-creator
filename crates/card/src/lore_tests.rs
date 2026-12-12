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
    // As an agent may write it: `./` at the start or within, or the full
    // path to this set's lore/.
    assert_eq!(checked_path(root, "./att_valja_gubbtyp.md").unwrap(), lore("att_valja_gubbtyp.md"));
    assert_eq!(checked_path(root, "lore/./world.md").unwrap(), lore("world.md"));
    assert_eq!(checked_path(root, "./lore/characters/keiga.md").unwrap(), lore("characters/keiga.md"));
    assert_eq!(checked_path(root, "/set/lore/world.md").unwrap(), lore("world.md"));
    for bad in [
        "./../set.toml",
        "/set/card/x.md",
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
    let found: Vec<(&str, Reference)> = references(jace, &pages, &Dictionary::default(), &cards)
        .into_iter()
        .map(|(_, card, why)| (card.name.as_str(), why))
        .collect();
    assert_eq!(found, [("Mind Spring", Reference::Linked), ("Brainstorm", Reference::Mentioned)]);
    let keiga = &pages[1];
    assert_eq!(references(keiga, &pages, &Dictionary::default(), &cards).len(), 1);
    let kamigawa = pages.iter().find(|page| page.id == "places/kamigawa").unwrap();
    let found: Vec<&str> = references(kamigawa, &pages, &Dictionary::default(), &cards)
        .into_iter()
        .map(|(_, card, _)| card.name.as_str())
        .collect();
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
    let digest = digest(&pages, &Dictionary::default(), None, &["characters/c007".to_string()]);
    let (list, full) = digest.split_once("\n## lore/").unwrap();
    assert!(list.len() <= DIGEST_CHARS + 40, "{}", list.len());
    assert!(list.contains("- characters/c000: Character 0 — A long first line"));
    assert!(list.contains("more pages"));
    assert!(full.starts_with("characters/c007.md (in full)\n# Character 7"));
    // Only the README: nothing.
    let readme = Page::new(PathBuf::from("/set/lore/README.md"), "README".into(), README.into());
    assert_eq!(super::digest(&[readme], &Dictionary::default(), None, &[]), "");
    // Linked pages in full are capped too, with a note.
    let big = Page::new(PathBuf::from("/set/lore/world.md"), "world".into(), "x".repeat(50_000));
    let digest = super::digest(std::slice::from_ref(&big), &Dictionary::default(), None, &["world".into()]);
    assert!(digest.len() < FULL_CHARS, "{}", digest.len());
    assert!(digest.contains("(Cut: only the first 6000 of its 50000 characters are here"), "{digest}");
}

#[test]
fn the_open_page_goes_whole_and_linked_pages_share_a_budget() {
    let page = |id: &str, len: usize| {
        Page::new(PathBuf::from(format!("/set/lore/{id}.md")), id.into(), format!("# {id}\n{}", "y".repeat(len)))
    };
    // A long world page, open: whole up to OPEN_PAGE_CHARS (82,000
    // characters, as a 200-entry list of a real set), and not again as a
    // linked page.
    let pages = vec![page("world", 82_000), page("a", 5_000), page("b", 5_000), page("c", 5_000)];
    let linked: Vec<String> = ["world", "a", "b", "c"].map(String::from).to_vec();
    let shown = in_full(&pages, Some("world"), &linked);
    let ids: Vec<&str> = shown.iter().map(|s| s.page.id.as_str()).collect();
    assert_eq!(ids, ["world", "a", "b", "c"]);
    assert_eq!(shown[0].cut_from, None);
    assert_eq!(shown[0].text, pages[0].text.trim());
    // a and b fit; c gets what is left of FULL_CHARS, cut.
    assert_eq!((shown[1].cut_from, shown[2].cut_from), (None, None));
    let left = FULL_CHARS - shown[1].text.chars().count() - shown[2].text.chars().count();
    assert_eq!((shown[3].text.chars().count(), shown[3].cut_from), (left, Some(5_000 + "# c\n".len())));
    let text = digest(&pages, &Dictionary::default(), Some("world"), &linked);
    assert_eq!(text.matches("## lore/world.md (in full)").count(), 1);
    assert_eq!(text.matches("(Cut: ").count(), 1, "only c is cut");

    // Past OPEN_PAGE_CHARS the open page is cut too, with the note.
    let huge = vec![page("world", OPEN_PAGE_CHARS + 10)];
    let shown = in_full(&huge, Some("world"), &[]);
    assert_eq!(shown[0].text.chars().count(), OPEN_PAGE_CHARS);
    assert_eq!(shown[0].cut_from, Some(OPEN_PAGE_CHARS + 10 + "# world\n".len()));
    assert!(
        digest(&huge, &Dictionary::default(), Some("world"), &[]).contains("don't rewrite this page with update_lore")
    );
}

#[test]
fn templates_make_numbered_pages() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(init(dir.path()).unwrap().len(), 3);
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

#[test]
fn a_page_in_a_folder_is_named_and_titled_from_what_is_typed() {
    let dir = set_with(&[("gods/sun-king.md", "# Sun King\n")]);
    let root = dir.path();
    let gods = root.join("lore/gods");
    assert_eq!(Template::for_folder(root, &root.join("lore/characters")), Template::Character);
    assert_eq!(Template::for_folder(root, &gods), Template::Blank);
    let (path, text) = Template::Blank.page_in(&gods, "Moon Queen");
    assert_eq!(path, gods.join("moon-queen.md"));
    assert!(text.starts_with("# Moon Queen\n"));
    let (path, _) = Template::Blank.page_in(&gods, " Sun King ");
    assert_eq!(path, gods.join("sun-king-2.md"), "numbered past a page there");
    let (path, text) = Template::Character.page_in(&gods, "  ");
    assert_eq!((path, text.lines().next()), (gods.join("new-character.md"), Some("# New Character")));
    assert_eq!(page_slug("Gisela and Bruna"), "gisela-and-bruna");
    assert_eq!(page_slug("!!"), "page");
}

#[test]
fn a_duplicate_page_is_retitled_and_keeps_its_header_lines() {
    let dir = set_with(&[("creature types/troll.md", "")]);
    let path = dir.path().join("lore/creature types/troll.md");
    let text = "# Troll\nCreature type: Troll\nAgent: always\n\nBig.\n# Not the title\n";
    let (copy, copied) = duplicate_page(&path, text);
    assert_eq!(copy, path.with_file_name("troll-copy.md"));
    assert_eq!(copied, "# Troll Copy\nCreature type: Troll\nAgent: always\n\nBig.\n# Not the title\n");
    std::fs::write(&copy, &copied).unwrap();
    assert_eq!(duplicate_page(&path, text).0, path.with_file_name("troll-copy-2.md"));
    assert_eq!(duplicate_page(&path, "No title.\n").1, "# troll Copy\n\nNo title.\n");
}

#[test]
fn reads_the_always_marker_in_both_languages() {
    let page = |text: &str| Page::new("x.md".into(), "x".into(), text.into());
    let marked = page("# Språkbruk\nAgent: always\n\nGubbe för Creature.\n");
    assert!(marked.always_for_agent);
    assert_eq!(marked.summary(), "Gubbe för Creature.");
    assert!(page("# S\nAGENTEN: Alltid\n").always_for_agent);
    assert!(page("# S\n**Agent:** always.\n").always_for_agent);
    assert!(!page("# S\nAgent: sometimes\n").always_for_agent);
    assert!(!page("# S\nThe agent always lies.\n").always_for_agent);
    // Only in the page's head, before its first section.
    assert!(!page("# S\n\n## Notes\nAgent: always\n").always_for_agent);
    assert!(is_always_line("  agent : always ") || is_always_line("agent: always"));
}

#[test]
fn the_marker_is_left_out_of_the_shown_text_and_toggles() {
    let text = "# Språkbruk\nAgent: always\n\nGubbe för Creature.\n\n## Agent: always\nkept\n";
    assert_eq!(without_always_line(text), "# Språkbruk\n\nGubbe för Creature.\n\n## Agent: always\nkept\n");
    let plain = "# Språkbruk\n\nGubbe för Creature.\n";
    let on = set_always(plain, true);
    assert_eq!(on, "# Språkbruk\nAgent: always\n\nGubbe för Creature.\n");
    assert_eq!(set_always(&on, true), on);
    assert_eq!(set_always(&on, false), plain);
    assert_eq!(set_always("No heading", true), "Agent: always\nNo heading");
    assert_eq!(set_always("# Only", true), "# Only\nAgent: always\n");
}

#[test]
fn marked_pages_go_whole_into_every_prompt_within_their_cap() {
    let page = |id: &str, body: &str| Page::new(format!("{id}.md").into(), id.into(), format!("# {id}\n{body}"));
    let rules = page("sprakbruk", "Agent: always\n\nGubbe för Creature.");
    let pages = vec![page("world", "A vault."), rules.clone(), page("keiga", "A moon dragon.")];
    let section = always_section(&pages, None);
    assert!(section.starts_with("\n# The set's own rules (lore pages marked 'Agent: always')"), "{section}");
    assert!(section.contains("## lore/sprakbruk.md (in full)\n# sprakbruk\nAgent: always\n\nGubbe för Creature."));
    assert!(!section.contains("world"));
    assert!(always_section(&pages[..1], None).is_empty());
    // In the digest it says so, and isn't repeated as a linked page.
    let digest = digest(&pages, &Dictionary::default(), None, &["sprakbruk".into(), "keiga".into()]);
    assert!(digest.starts_with("- sprakbruk: sprakbruk (always read) — Gubbe för Creature.\n"), "{digest}");
    assert!(!digest.contains("sprakbruk.md (in full)") && digest.contains("keiga.md (in full)"));
    // Open, it goes once, as the open page.
    assert!(always(&pages, Some("sprakbruk")).is_empty());
    assert!(always_section(&pages, Some("sprakbruk")).contains("is the open lore page"));
    assert_eq!(in_full(&pages, Some("sprakbruk"), &[]).len(), 1);

    // Past ALWAYS_CHARS: cut by id, the later ones empty, with the note.
    let long = |id: &str| page(id, &format!("Agent: always\n{}", "x".repeat(ALWAYS_CHARS / 2)));
    let pages = vec![long("c"), long("a"), long("b")];
    let shown = always(&pages, None);
    let ids: Vec<&str> = shown.iter().map(|shown| shown.page.id.as_str()).collect();
    assert_eq!(ids, ["a", "b", "c"]);
    assert_eq!(shown.iter().map(|shown| shown.text.chars().count()).sum::<usize>(), ALWAYS_CHARS);
    assert!(shown[0].cut_from.is_none() && shown[1].cut_from.is_some() && shown[2].text.is_empty());
    assert_eq!(always_section(&pages, None).matches("(Cut: ").count(), 2);
}

fn swedish() -> Dictionary {
    crate::lang::Locale::built_in("sv").dict
}

#[test]
fn reads_creature_type_lines_in_the_head() {
    assert_eq!(creature_type_line("Creature type: Dragon"), Some(vec!["Dragon".to_string()]));
    assert_eq!(creature_type_line("**Creature types:** Dragon, Drake."), Some(vec!["Dragon".into(), "Drake".into()]));
    assert_eq!(creature_type_line("varelsetyp: Drake"), Some(vec!["Drake".into()]));
    assert_eq!(creature_type_line("Gubbtyper: Vätte; Drake"), Some(vec!["Vätte".into(), "Drake".into()]));
    assert_eq!(creature_type_line("Creature typed things"), None);
    assert_eq!(creature_type_line("The creature type: Dragon"), None);
    let text = "# Dragons\nCreature types: Dragon, Drake\nVarelsetyp: dragon\n\nBig and old.\n\n## Notes\nCreature type: Elf\n";
    let page = Page::new("dragons.md".into(), "creature_types/dragons".into(), text.into());
    // Each once, and not from below the head.
    assert_eq!(page.creature_types, ["Dragon", "Drake"]);
    assert_eq!(page.summary(), "Big and old.");
    assert_eq!(without_badge_lines(text), "# Dragons\n\nBig and old.\n\n## Notes\nCreature type: Elf\n");
    assert!(!Page::new("x.md".into(), "x".into(), "# X\n".into()).is_creature_type_page());
}

#[test]
fn matches_cards_of_a_creature_type() {
    let types = vec!["Dragon".to_string()];
    assert!(is_of_type(&card("name = \"S\"\ntype_line = \"Creature — Dragon\"\n"), &types));
    assert!(is_of_type(&card("name = \"S\"\ntype_line = \"creature — elder dragon\"\n"), &types));
    assert!(!is_of_type(&card("name = \"S\"\ntype_line = \"Creature — Dragonkin\"\n"), &types));
    assert!(!is_of_type(&card("name = \"S\"\ntype_line = \"Creature — Drake\"\n"), &types));
    // Any face.
    let mdfc = card(
        "name = \"A\"\nlayout = \"transform\"\ntype_line = \"Creature — Human\"\n\n[[faces]]\nname = \"A\"\ntype_line = \"Creature — Human\"\n\n[[faces]]\nname = \"B\"\ntype_line = \"Creature — Dragon\"\n",
    );
    assert!(is_of_type(&mdfc, &types));

    // In a Swedish set, the Swedish word maps back to English (Drake is
    // Dragon there, before the English Drake); English words stay.
    let sv = swedish();
    assert_eq!(english_type("Drake", &sv), "Dragon");
    assert_eq!(english_type("drake", &sv), "Dragon");
    assert_eq!(english_type("Dragon", &sv), "Dragon");
    assert_eq!(english_type("Varelse", &sv), "Creature");
    assert_eq!(english_type("Blorb", &sv), "Blorb");
    assert_eq!(english_type("Drake", &Dictionary::default()), "Drake");
    let page = |text: &str| Page::new("d.md".into(), "creature_types/dragons".into(), text.into());
    let pages = vec![page("# Drakar\nVarelsetyp: Drake\n"), page("# Dragons\nCreature type: Dragon\n")];
    let shivan = card("name = \"Shivan Dragon\"\ntype_line = \"Creature — Dragon\"\n");
    assert_eq!(by_type(&shivan, &pages, &sv).len(), 2);
    assert_eq!(by_type(&shivan, &pages, &Dictionary::default()).len(), 1);
}

#[test]
fn creature_type_pages_list_their_cards_by_type() {
    let dir = set_with(&[("creature_types/dragons.md", "# Dragons\nCreature type: Dragon\n")]);
    let pages = pages(dir.path());
    let cards = vec![
        (PathBuf::from("card/s.toml"), card("name = \"Shivan Dragon\"\ntype_line = \"Creature — Dragon\"\n")),
        (PathBuf::from("card/b.toml"), card("name = \"Bolt\"\ntype_line = \"Instant\"\n")),
        (
            PathBuf::from("card/k.toml"),
            card("name = \"Keiga\"\ntype_line = \"Creature — Dragon Spirit\"\nlore = [\"creature_types/dragons\"]\n"),
        ),
        (
            PathBuf::from("card/a.toml"),
            card("name = \"Archer\"\ntype_line = \"Creature — Elf\"\nflavor_text = \"Dragons!\"\n"),
        ),
    ];
    let dict = Dictionary::default();
    let refs: Vec<(&str, Reference)> = references(&pages[0], &pages, &dict, &cards)
        .into_iter()
        .map(|(_, card, why)| (card.name.as_str(), why))
        .collect();
    assert_eq!(
        refs,
        [("Keiga", Reference::Linked), ("Shivan Dragon", Reference::ByType), ("Archer", Reference::Mentioned)]
    );
    let of_type: Vec<&str> =
        cards_of_type(&pages[0], &dict, &cards).into_iter().map(|(_, card)| card.name.as_str()).collect();
    assert_eq!(of_type, ["Keiga", "Shivan Dragon"]);
    let digest = digest(&pages, &swedish(), None, &[]);
    assert!(digest.starts_with(TYPE_NOTE), "{digest}");
    assert!(digest.contains("- creature_types/dragons: Dragons (Creature type: Dragon) — "), "{digest}");
    let sv = vec![Page::new("d.md".into(), "drakar".into(), "# Drakar\nVarelsetyp: Drake\n".into())];
    assert!(super::digest(&sv, &swedish(), None, &[]).contains("(Creature type: Drake = Dragon)"));
}

#[test]
fn rewrites_keep_the_creature_type_lines() {
    let old = "# Dragons\nCreature type: Dragon\n\nOld.\n";
    assert_eq!(keep_type_lines(old, "# Dragons\n\nNew.\n"), "# Dragons\nCreature type: Dragon\n\nNew.\n");
    assert_eq!(
        keep_type_lines(old, "# Dragons\nCreature types: Dragon, Wyrm\n"),
        "# Dragons\nCreature types: Dragon, Wyrm\n"
    );
    assert_eq!(keep_type_lines(old, "No title"), "Creature type: Dragon\nNo title");
    assert_eq!(keep_type_lines("# X\n", "# Y\n"), "# Y\n");
}

#[test]
fn finds_pages_to_add_creature_types_to() {
    let cards = vec![
        (PathBuf::from("a"), card("name = \"S\"\ntype_line = \"Creature — Dragon\"\n")),
        (PathBuf::from("b"), card("name = \"T\"\ntype_line = \"Legendary Creature — Dragon Spirit\"\n")),
        (PathBuf::from("c"), card("name = \"U\"\ntype_line = \"Artifact — Equipment\"\n")),
        (PathBuf::from("d"), card("name = \"V\"\ntype_line = \"Creature — Goblin\"\n")),
    ];
    let subtypes = set_subtypes(&cards);
    assert_eq!(
        subtypes.iter().map(|(w, n)| format!("{w} {n}")).collect::<Vec<_>>(),
        ["Dragon 2", "Goblin 1", "Spirit 1"]
    );
    let page = |id: &str, text: &str| Page::new(format!("{id}.md").into(), id.into(), text.into());
    let pages = vec![
        page("creature_types/vattar", "# Vättar\n"),
        page("creature_types/oddities", "# Oddities\n"),
        page("dragons", "# Dragons of the North\n"),
        page("done", "# Dragons\nCreature type: Dragon\n"),
        page("world", "# The World\n"),
    ];
    let found: Vec<(&str, Vec<String>)> = type_page_candidates(&pages, &subtypes, &swedish())
        .into_iter()
        .map(|(page, words)| (page.id.as_str(), words))
        .collect();
    assert_eq!(
        found,
        [
            ("creature_types/vattar", vec!["Goblin".to_string()]),
            ("creature_types/oddities", vec![]),
            ("dragons", vec!["Dragon".to_string()]),
        ]
    );
}

#[test]
fn pages_in_the_creature_types_folder_go_by_their_names() {
    let page = |id: &str, text: &str| Page::new(format!("{id}.md").into(), id.into(), text.into());
    let sv = swedish();
    let en = Dictionary::default();
    assert_eq!(type_from_name("Drakar", &sv), "Dragon");
    assert_eq!(type_from_name("Vättar", &sv), "Goblin");
    assert_eq!(type_from_name("Dragons", &sv), "Dragon");
    assert_eq!(type_from_name("dragons", &en), "Dragon");
    assert_eq!(type_from_name("Wolves", &sv), "Wolf");
    assert_eq!(type_from_name("Troll", &en), "Troll");
    assert_eq!(type_from_name("Moss", &en), "Moss");
    let drakar = page("creature types/drakar", "# Drakar\n\nGamla.\n");
    assert!(drakar.in_type_folder() && drakar.is_creature_type_page());
    assert_eq!(drakar.english_types(&sv), ["Dragon"]);
    // A long title: the file name.
    let long = page("creature types/dragons", "# The Dragons of the Northern Wastes\n");
    assert_eq!(long.english_types(&en), ["Dragon"]);
    // The line wins; a page elsewhere needs it.
    assert_eq!(page("creature types/x", "# X\nCreature type: Wurm\n").english_types(&en), ["Wurm"]);
    let elsewhere = page("factions/dragons", "# Dragons\n");
    assert!(!elsewhere.is_creature_type_page() && elsewhere.english_types(&en).is_empty());
    assert!(!page("creature types", "# Creature types\n").in_type_folder());
    let shivan = card("name = \"Shivan Dragon\"\ntype_line = \"Creature — Dragon\"\n");
    let pages = vec![drakar.clone(), elsewhere];
    assert_eq!(by_type(&shivan, &pages, &sv).len(), 1);
    let digest = digest(&pages, &sv, None, &[]);
    assert!(
        digest.contains("- creature types/drakar: Drakar (Creature type: Dragon, from its name) — Gamla."),
        "{digest}"
    );
}

#[test]
fn moves_an_old_creature_types_folder_and_its_links() {
    for old in ["creature_types", "Creature Types", "creature-types"] {
        let dir = set_with(&[(&format!("{old}/dragons.md"), "# Dragons\n"), ("world.md", "# World\n")]);
        let root = dir.path();
        std::fs::create_dir_all(root.join("card")).unwrap();
        let link = format!("name = \"Shivan Dragon\"\nlore = [\"{old}/dragons\", \"world\"]\n");
        std::fs::write(root.join("card/shivan.toml"), link).unwrap();
        assert!(type_folder_needs_migration(root));
        assert_eq!(migrate_type_folder(root).unwrap().as_deref(), Some(old));
        assert!(root.join("lore/creature types/dragons.md").is_file());
        let names: Vec<String> = std::fs::read_dir(root.join("lore"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert!(names.contains(&"creature types".to_string()) && !names.contains(&old.to_string()), "{names:?}");
        let card = std::fs::read_to_string(root.join("card/shivan.toml")).unwrap();
        assert!(card.contains("lore = [\"creature types/dragons\", \"world\"]"), "{card}");
        assert!(!type_folder_needs_migration(root));
        assert_eq!(migrate_type_folder(root).unwrap(), None);
    }
    // Both there: nothing moves.
    let dir = set_with(&[("creature_types/a.md", "# A\n"), ("creature types/b.md", "# B\n")]);
    assert!(!type_folder_needs_migration(dir.path()));
    assert_eq!(migrate_type_folder(dir.path()).unwrap(), None);
    assert!(dir.path().join("lore/creature_types/a.md").is_file());
}

#[test]
fn new_creature_type_pages_come_from_a_template() {
    let dir = set_with(&[("creature types/troll.md", "# Troll\n")]);
    let (path, text) = new_type_page(dir.path(), "troll", &Dictionary::default());
    assert_eq!(path, dir.path().join("lore/creature types/troll-2.md"));
    assert!(text.starts_with("# Troll\nCreature type: Troll\n\n"), "{text}");
    for section in ["## Look", "## Behaviour", "## Art direction", "## Example cards"] {
        assert!(text.contains(section), "{section}");
    }
    let page = Page::new(path, "creature types/troll-2".into(), text);
    assert_eq!(page.creature_types, ["Troll"]);
    // In a Swedish set the English subtype comes from the dictionary.
    let (path, text) = new_type_page(dir.path(), "Vätte", &swedish());
    assert_eq!(path, dir.path().join("lore/creature types/vatte.md"));
    assert!(text.starts_with("# Vätte\nCreature type: Goblin\n"), "{text}");
}

#[test]
fn the_readme_explains_the_special_pages() {
    for said in [
        "Also known as:",
        "Agent: always",
        "sprakbruk.md",
        "Creature type: Dragon",
        "(creature%20types/)",
        "lore = [",
        "locales/<lang>.toml",
    ] {
        assert!(README.contains(said), "{said}");
    }
    // It is no page of its own kind.
    let readme = Page::new("README.md".into(), "README".into(), README.into());
    assert!(!readme.always_for_agent && !readme.is_creature_type_page());
    let dir = tempfile::tempdir().unwrap();
    init(dir.path()).unwrap();
    assert!(dir.path().join("lore/creature types").is_dir());
    assert_eq!(std::fs::read_to_string(dir.path().join("lore/README.md")).unwrap(), README);
}
