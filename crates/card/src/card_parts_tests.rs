use super::*;

fn parsed(stem: &str) -> Option<(String, String, u32)> {
    parse_part_stem(stem)
}

fn p(part: &str, key: &str, number: u32) -> Option<(String, String, u32)> {
    Some((part.into(), key.into(), number))
}

#[test]
fn the_cached_index_follows_the_folder() {
    let dir = tempfile::tempdir().unwrap();
    assert!(PartIndex::cached(dir.path()).files.is_empty(), "no folder");
    let parts = dir.path().join("template/cards/blue");
    std::fs::create_dir_all(&parts).unwrap();
    std::fs::write(parts.join("landsymbol-Island.png"), b"").unwrap();
    assert_eq!(PartIndex::cached(dir.path()).files.len(), 1);
    std::thread::sleep(std::time::Duration::from_millis(20));
    std::fs::write(parts.join("landsymbol-Island-2.png"), b"").unwrap();
    let index = PartIndex::cached(dir.path());
    assert_eq!(index.files.len(), 2);
    assert_eq!(index.files, PartIndex::scan(dir.path()).files);
    std::thread::sleep(std::time::Duration::from_millis(20));
    std::fs::remove_dir_all(dir.path().join("template/cards")).unwrap();
    assert!(PartIndex::cached(dir.path()).files.is_empty(), "removed");
}

#[test]
fn keywords_take_any_dash_or_underscore() {
    assert_eq!(parsed("textbox – Island"), p("textbox", "island", 1));
    assert_eq!(parsed("landsymbol-island"), p("landsymbol", "island", 1));
    assert_eq!(parsed("frame_Serra Angel-2"), p("frame", "serra angel", 2));
    assert_eq!(parsed("Frame—Serra_Angel – 3"), p("frame", "serra angel", 3));
    assert_eq!(parsed("PT - Grizzly Bears"), p("pt", "grizzly bears", 1));
    assert_eq!(parsed("setsymbol\u{2212}Island"), p("setsymbol", "island", 1));
}

#[test]
fn mana_parts_carry_their_code() {
    assert_eq!(parsed("mana-u-Island"), p("mana-u", "island", 1));
    assert_eq!(parsed("Mana_WU_Azorius Signet-2"), p("mana-wu", "azorius signet", 2));
    assert_eq!(parsed("mana-2 – Sol Ring"), p("mana-2", "sol ring", 1));
    // Without a code, or without a card after it, it isn't a part file.
    assert_eq!(parsed("mana-Island"), None);
    assert_eq!(parsed("mana-u"), None);
}

#[test]
fn a_keyword_needs_a_separator() {
    // A card whose name starts with a keyword isn't misparsed.
    assert_eq!(parsed("Frame of Mind"), None);
    assert_eq!(parsed("Titlewave"), None);
    assert_eq!(parsed("frame-Frame of Mind"), p("frame", "frame of mind", 1));
    assert_eq!(parsed("type-Type Changer-2"), p("type", "type changer", 2));
    // Unknown keywords and bare keywords aren't parts.
    assert_eq!(parsed("tmpl-Island"), None);
    assert_eq!(parsed("frame"), None);
    assert_eq!(parsed("frame-"), None);
    assert_eq!(parsed("frame - 2"), None);
}

#[test]
fn longest_keyword_wins() {
    assert_eq!(parsed("loyaltyplus-Jace"), p("loyaltyplus", "jace", 1));
    assert_eq!(parsed("loyaltyzero_Jace"), p("loyaltyzero", "jace", 1));
}

fn write(root: &Path, file: &str) {
    let path = root.join(PARTS_DIR).join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, b"x").unwrap();
}

#[test]
fn index_groups_versions_and_shows_the_chosen_one() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for file in [
        "landsymbol-Island.png",
        "landsymbol – island-2.svg",
        "textbox_Island.png",
        "frame-Forest.png",
        "notes.txt",
        "Island.png",
        ".hidden-Island.png",
    ] {
        write(root, file);
    }
    let index = PartIndex::scan(root);
    let mut island = Card::named("Island");
    let parts: Vec<(String, Vec<u32>)> = index
        .for_card(&island)
        .into_iter()
        .map(|(part, versions)| (part, versions.iter().map(|f| f.number).collect()))
        .collect();
    assert_eq!(parts, vec![("landsymbol".into(), vec![1, 2]), ("textbox".into(), vec![1])]);
    let shown = index.shown(&island);
    assert_eq!(shown[0].1.path, "template/cards/landsymbol-Island.png");
    assert_eq!(shown[0].1.template_rel(), "cards/landsymbol-Island.png");
    island.parts.insert("landsymbol".into(), 2);
    assert_eq!(index.shown(&island)[0].1.path, "template/cards/landsymbol – island-2.svg");
    // An unknown version falls back to the lowest.
    island.parts.insert("landsymbol".into(), 9);
    assert_eq!(index.shown(&island)[0].1.number, 1);
    assert!(index.for_card(&Card::named("Plains")).is_empty());
}

#[test]
fn new_paths_and_choosing_versions() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let card = Card::named("Jace, the Mind Sculptor");
    let index = PartIndex::scan(root);
    assert_eq!(new_part_path(&index, &card, "frame", "png"), "template/cards/frame-Jace the Mind Sculptor.png");
    write(root, "frame-Jace the Mind Sculptor.png");
    let index = PartIndex::scan(root);
    assert_eq!(new_part_path(&index, &card, "frame", "png"), "template/cards/frame-Jace the Mind Sculptor-2.png");
    write(root, "frame-Jace the Mind Sculptor-2.png");
    let index = PartIndex::scan(root);
    let text = "name = \"Jace, the Mind Sculptor\"\nmystery = 1 # kept\n";
    let two = use_part_text(&index, text, 0, "frame", 2).unwrap();
    assert!(two.contains("mystery = 1 # kept"), "{two}");
    assert_eq!(Card::from_toml(&two).unwrap().parts.get("frame"), Some(&2));
    let back = use_part_text(&index, &two, 0, "frame", 1).unwrap();
    assert!(!back.contains("parts"), "{back}");
    assert_eq!(back, text);
}

#[test]
fn a_later_face_chooses_its_own_parts() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "frame-Insectile Aberration.png");
    write(root, "frame-Insectile Aberration-2.png");
    let index = PartIndex::scan(root);
    let text = "name = \"Delver of Secrets\"\nlayout = \"transform\"\n\n[[faces]]\nname = \"Insectile Aberration\"\n\n[[faces]]\nname = \"Third\"\n";
    let two = use_part_text(&index, text, 1, "frame", 2).unwrap();
    let card = Card::from_toml(&two).unwrap();
    assert!(card.parts.is_empty(), "{two}");
    assert_eq!(card.faces[0].parts.get("frame"), Some(&2), "{two}");
    assert_eq!(card.faces[1].name, "Third", "{two}");
    assert_eq!(index.shown(&card.face(1).unwrap())[0].1.number, 2);
    assert_eq!(use_part_text(&index, &two, 1, "frame", 1).unwrap(), text);
}
