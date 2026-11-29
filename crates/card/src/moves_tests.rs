use super::*;

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn set() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "set.toml", "name = \"S\"\nart_style = \"ink\"\n");
    for folder in ["card/red", "card art/red", "lore/places", "print runs/events", "boosters", "art styles/old"] {
        std::fs::create_dir_all(root.join(folder)).unwrap();
    }
    dir
}

fn read(path: &Path) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

#[test]
fn drops_stay_inside_their_own_folder() {
    let dir = set();
    let root = dir.path();
    write(root, "card/bolt.toml", "name = \"Bolt\"\n");
    write(root, "card art/bolt.png", "");
    let card = root.join("card/bolt.toml");
    assert_eq!(destination(root, &card, &root.join("card/red")), Ok(root.join("card/red/bolt.toml")));
    // Onto its own folder: nothing to do.
    assert_eq!(destination(root, &card, &root.join("card")), Err(String::new()));
    // Not into another content folder.
    let refused = destination(root, &card, &root.join("card art/red")).unwrap_err();
    assert_eq!(refused, "Cards stay in card/: bolt.toml can't move into card art/");
    assert!(destination(root, &root.join("card art/bolt.png"), &root.join("card/red")).is_err());
    // The content folders themselves don't move, a folder not into itself.
    assert!(destination(root, &root.join("card"), &root.join("lore")).is_err());
    assert!(destination(root, &root.join("card/red"), &root.join("card/red")).is_err());
    std::fs::create_dir_all(root.join("card/red/deep")).unwrap();
    assert!(destination(root, &root.join("card/red"), &root.join("card/red/deep")).unwrap_err().contains("itself"));
    // A folder moves with everything in it.
    std::fs::create_dir_all(root.join("card/blue")).unwrap();
    assert_eq!(destination(root, &root.join("card/blue"), &root.join("card/red")), Ok(root.join("card/red/blue")));
    // A taken name; the folder named with `/` whatever the platform's
    // separator (the tree's rows are joined natively).
    write(root, "card/red/bolt.toml", "");
    let red = root.join("card").join("red");
    assert_eq!(destination(root, &card, &red), Err("card/red/ already has a bolt.toml".into()));
    // Part overrides are their own folder, apart from the template.
    std::fs::create_dir_all(root.join("template/cards/lands")).unwrap();
    write(root, "template/cards/textbox-Island.png", "");
    write(root, "template/frame.png", "");
    let part = root.join("template/cards/textbox-Island.png");
    assert!(destination(root, &part, &root.join("template/cards/lands")).is_ok());
    assert_eq!(
        destination(root, &part, &root.join("template")),
        Err("Part overrides stay in template/cards/: textbox-Island.png can't move into template/".into())
    );
    assert!(destination(root, &root.join("set.toml"), &root.join("card")).is_err());
}

#[test]
fn moving_a_card_keeps_print_runs_pointing_at_it() {
    let dir = set();
    let root = dir.path();
    write(root, "card/bolt.toml", "name = \"Bolt\"\n");
    write(root, "card/red/bolt.toml", "name = \"Red Bolt\"\n");
    write(root, "card/blue_bolt.toml", "name = \"Blue Bolt\"\n");
    let run = "name = \"R\"\nkind = \"print-run\"\n\n[generated]\nrecipe = \"x\"\n\n[[generated.group]]\nlabel = \"R\"\ncards = [\"bolt\", \"red/bolt\", \"blue_bolt\"]\n";
    write(root, "print runs/r.toml", run);
    // A unique name into a subfolder: nothing to change.
    let before = card_ids::ids(root);
    let (from, to) = (root.join("card/blue_bolt.toml"), root.join("card/red/blue_bolt.toml"));
    move_path(&from, &to).unwrap();
    let fixed = fixups(root, &[(from, to)], &before, &read);
    assert_eq!(fixed, Fixups::default());
    // A shared name: the moved card's id follows its path.
    let before = card_ids::ids(root);
    std::fs::create_dir_all(root.join("card/green")).unwrap();
    let (from, to) = (root.join("card/red/bolt.toml"), root.join("card/green/bolt.toml"));
    move_path(&from, &to).unwrap();
    let fixed = fixups(root, &[(from, to)], &before, &read);
    assert_eq!(fixed.card_ids, [("red/bolt".to_string(), "green/bolt".to_string())]);
    assert_eq!(fixed.texts.len(), 1);
    let (path, text) = &fixed.texts[0];
    assert_eq!(*path, root.join("print runs/r.toml"));
    assert!(text.contains("\"green/bolt\"") && !text.contains("red/bolt") && text.contains("\"bolt\""));
}

#[test]
fn moving_art_pages_styles_and_runs_repoints_what_names_them() {
    let dir = set();
    let root = dir.path();
    write(root, "card art/odd.png", "");
    write(root, "lore/keiga.md", "# Keiga\n");
    write(root, "art styles/ink.toml", "name = \"Ink\"\n");
    write(
        root,
        "card/bolt.toml",
        "name = \"Bolt\"\nart = \"card art/odd.png\" # mine\nlore = [\"keiga\", \"other\"]\nart_style = \"ink\"\n\n[[faces]]\nname = \"Back\"\nart = \"card art/odd.png\"\n",
    );
    write(root, "print runs/rares.toml", "name = \"Rares\"\nkind = \"print-run\"\n");
    let booster = "name = \"B\"\nkind = \"play-booster\"\n\n[sources]\nrare = [\"rares\"]\n";
    write(root, "boosters/b.toml", booster);
    let before = card_ids::ids(root);
    let moves = [
        (root.join("card art/odd.png"), root.join("card art/red/odd.png")),
        (root.join("lore/keiga.md"), root.join("lore/places/keiga.md")),
        (root.join("art styles/ink.toml"), root.join("art styles/old/ink.toml")),
        (root.join("print runs/rares.toml"), root.join("print runs/events/rares.toml")),
    ];
    for (from, to) in &moves {
        move_path(from, to).unwrap();
    }
    let fixed = fixups(root, &moves, &before, &read);
    let text = |rel: &str| fixed.texts.iter().find(|(path, _)| *path == root.join(rel)).map(|(_, text)| text.clone());
    assert_eq!(
        text("card/bolt.toml").unwrap(),
        "name = \"Bolt\"\nart = \"card art/red/odd.png\" # mine\nlore = [\"places/keiga\", \"other\"]\nart_style = \"old/ink\"\n\n[[faces]]\nname = \"Back\"\nart = \"card art/red/odd.png\"\n"
    );
    assert_eq!(text("set.toml").unwrap(), "name = \"S\"\nart_style = \"old/ink\"\n");
    assert!(text("boosters/b.toml").unwrap().contains("rare = [\"events/rares\"]"));
}

#[test]
fn a_moved_folder_takes_its_runs_along() {
    let dir = set();
    let root = dir.path();
    write(root, "print runs/events/draft.toml", "name = \"D\"\nkind = \"print-run\"\n");
    write(root, "boosters/b.toml", "name = \"B\"\nkind = \"play-booster\"\n\n[sources]\ncommon = [\"events/draft\"]\n");
    std::fs::create_dir_all(root.join("print runs/old")).unwrap();
    let before = card_ids::ids(root);
    let (from, to) = (root.join("print runs/events"), root.join("print runs/old/events"));
    assert_eq!(destination(root, &from, &root.join("print runs/old")), Ok(to.clone()));
    move_path(&from, &to).unwrap();
    let fixed = fixups(root, &[(from, to)], &before, &read);
    assert!(fixed.texts[0].1.contains("common = [\"old/events/draft\"]"));
}

#[test]
fn new_folder_names() {
    let dir = set();
    let root = dir.path();
    assert_eq!(free_folder(&root.join("card"), "red"), root.join("card/red 2"));
    assert_eq!(free_folder(&root.join("card"), " "), root.join("card/New Folder"));
    assert!(valid_folder_name("Red cards") && !valid_folder_name("a/b") && !valid_folder_name(".x"));
}
