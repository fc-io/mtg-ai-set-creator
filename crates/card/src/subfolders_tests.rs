//! Subfolders in every content folder: each kind is read at any depth.

use std::path::{Path, PathBuf};

use crate::Card;
use crate::art_match::ArtIndex;
use crate::print_run::{self, Folder};

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn set() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "set.toml", "name = \"S\"\ncode = \"S\"\n");
    dir
}

fn card(name: &str, rarity: &str) -> String {
    format!("name = \"{name}\"\ntype_line = \"Instant\"\nrarity = \"{rarity}\"\n")
}

#[test]
fn art_in_subfolders_matches_by_name_and_numbers_across_them() {
    let dir = set();
    let root = dir.path();
    write(root, "card art/red/Lightning Bolt.png", "");
    write(root, "card art/blue/deep/lightning_bolt-2.jpg", "");
    write(root, "card art/.hidden/lightning_bolt-3.png", "");
    let index = ArtIndex::scan(root);
    let paths: Vec<&str> = index.versions("lightning bolt").iter().map(|file| file.path.as_str()).collect();
    assert_eq!(paths, ["card art/red/Lightning Bolt.png", "card art/blue/deep/lightning_bolt-2.jpg"]);
    let bolt = Card::from_toml(&card("Lightning Bolt", "common")).unwrap();
    let versions = crate::art_versions::card_versions(root, &bolt);
    assert_eq!(versions.len(), 2);
    // A new version goes beside the lowest, numbered after the highest anywhere.
    assert_eq!(crate::art_versions::next_card_version(root, &bolt), 3);
    assert_eq!(crate::art_versions::card_version_path(root, &bolt, 3), "card art/red/Lightning Bolt-3.png");
    // An explicit `art` in a subfolder sees the versions in the others too.
    assert_eq!(crate::art_versions::art_versions(root, "card art/blue/deep/lightning_bolt-2.jpg").len(), 2);
}

#[test]
fn new_art_for_a_card_in_a_subfolder_goes_to_the_same_art_subfolder() {
    use crate::art_versions::{card_subfolder, card_version_path_at, next_card_version_at, version_base_at};
    let dir = set();
    let root = dir.path();
    write(root, "card/red/goblin.toml", &card("Goblin Guide", "rare"));
    write(root, "card/blue/drake.toml", &card("Wind Drake", "common"));
    write(root, "card/top.toml", &card("Top Card", "common"));
    write(root, "card art/red/.keep", "");
    let goblin = Card::from_toml(&card("Goblin Guide", "rare")).unwrap();
    let drake = Card::from_toml(&card("Wind Drake", "common")).unwrap();
    let top = Card::from_toml(&card("Top Card", "common")).unwrap();
    let file = |rel: &str| root.join(rel);
    assert_eq!(card_subfolder(root, &file("card/red/goblin.toml")).as_deref(), Some("red"));
    assert_eq!(card_subfolder(root, &file("card/top.toml")), None);
    // card art/red/ exists: the goblin's first art goes there.
    assert_eq!(version_base_at(root, &goblin, Some(&file("card/red/goblin.toml"))), "card art/red/goblin_guide.png");
    assert_eq!(next_card_version_at(root, &goblin, Some(&file("card/red/goblin.toml"))), 1);
    // No card art/blue/: the art folder, as before; so for a card at the top.
    assert_eq!(version_base_at(root, &drake, Some(&file("card/blue/drake.toml"))), "card art/wind_drake.png");
    assert_eq!(version_base_at(root, &top, Some(&file("card/top.toml"))), "card art/top_card.png");
    // Art the card already has decides: a new version goes beside it.
    write(root, "card art/blue/Wind Drake.png", "");
    write(root, "card art/Goblin Guide.png", "");
    assert_eq!(
        card_version_path_at(root, &drake, 2, Some(&file("card/blue/drake.toml"))),
        "card art/blue/Wind Drake-2.png"
    );
    assert_eq!(
        card_version_path_at(root, &goblin, 2, Some(&file("card/red/goblin.toml"))),
        "card art/Goblin Guide-2.png"
    );
}

#[test]
fn the_art_index_follows_changes_in_subfolders() {
    let dir = set();
    let root = dir.path();
    write(root, "card art/red/bolt.png", "");
    assert_eq!(ArtIndex::cached(root).versions("bolt").len(), 1);
    std::thread::sleep(std::time::Duration::from_millis(20));
    write(root, "card art/red/bolt-2.png", "");
    assert_eq!(ArtIndex::cached(root).versions("bolt").len(), 2);
}

#[test]
fn print_runs_and_boosters_in_subfolders() {
    let dir = set();
    let root = dir.path();
    write(root, "print runs/rares.toml", "name = \"Rares\"\nkind = \"print-run\"\n");
    write(root, "print runs/events/draft.toml", "name = \"Draft\"\nkind = \"print-run\"\n");
    write(root, "boosters/events/night.toml", "name = \"Night\"\nkind = \"draft-booster\"\n");
    assert_eq!(print_run::runs(root), ["events/draft", "rares"]);
    assert_eq!(print_run::booster_files(root), ["events/night"]);
    let draft = root.join("print runs/events/draft.toml");
    assert_eq!(print_run::folder_of(&draft), Some(Folder::Runs));
    assert_eq!(print_run::stem_of(&draft), "events/draft");
    assert_eq!(print_run::root_of(&draft), root);
    assert_eq!(print_run::run_path(root, "events/draft"), draft);
    assert_eq!(print_run::folder_of(&root.join("boosters/events/night.toml")), Some(Folder::Boosters));
    assert_eq!(print_run::all_paths(root).len(), 3);
}

#[test]
fn cards_in_subfolders_are_printed_and_ambiguous_names_warned() {
    let dir = set();
    let root = dir.path();
    write(root, "card/red/bolt.toml", &card("Bolt", "common"));
    write(root, "card/blue/bolt.toml", &card("Blue Bolt", "common"));
    write(root, "card/green/elf.toml", &card("Elf", "common"));
    let cards = print_run::generate::set_cards(root);
    let ids: Vec<&str> = cards.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(ids, ["blue/bolt", "elf", "red/bolt"]);
    let text = "name = \"R\"\nkind = \"print-run\"\n\n[generated]\nrecipe = \"x\"\n\n[[generated.group]]\nlabel = \"R\"\ncards = [\"bolt\", \"elf\", \"red/bolt\"]\n";
    let (run, problems) = print_run::Run::parse(text).unwrap();
    let warnings = print_run::check(&run, &problems, &cards, &[]);
    let ambiguous = warnings.iter().find_map(|w| match w {
        print_run::Warning::Ambiguous(names) => Some(names.clone()),
        _ => None,
    });
    assert_eq!(ambiguous, Some(vec![("bolt".to_string(), vec!["blue/bolt".to_string(), "red/bolt".to_string()])]));
    assert!(!warnings.iter().any(|w| matches!(w, print_run::Warning::Missing(_))));
}

#[test]
fn art_styles_in_subfolders_go_by_their_path() {
    let dir = set();
    let root = dir.path();
    write(root, "art styles/ukiyo/night.toml", "name = \"Night\"\nprompt = \"ink\"\n");
    let path = root.join("art styles/ukiyo/night.toml");
    assert!(crate::art_styles::is_style_file(&path));
    assert_eq!(crate::art_styles::id_of(&path), "ukiyo/night");
    assert!(crate::art_styles::find(root, "ukiyo/night").is_some());
}

#[test]
fn part_overrides_in_subfolders() {
    let dir = set();
    let root = dir.path();
    write(root, "template/cards/lands/textbox-Island.png", "");
    let index = crate::card_parts::PartIndex::scan(root);
    let island = Card::from_toml(&card("Island", "common")).unwrap();
    let shown = index.shown(&island);
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].1.path, "template/cards/lands/textbox-Island.png");
}

#[test]
fn lore_pages_in_subfolders_keep_their_links() {
    let dir = set();
    let root = dir.path();
    write(root, "lore/characters/keiga.md", "# Keiga\n");
    let pages = crate::lore::pages(root);
    assert!(crate::lore::resolve("characters/keiga", &pages).is_some());
    let files: Vec<PathBuf> = crate::folders::files_under(&root.join("lore"));
    assert_eq!(files, [root.join("lore/characters/keiga.md")]);
}
