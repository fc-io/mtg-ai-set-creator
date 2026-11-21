use super::*;

fn project(files: &[&str]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for file in files {
        let path = dir.path().join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"").unwrap();
    }
    dir
}

const ANGELS: [&str; 4] =
    ["art/serra_angel.png", "art/serra_angel-2.png", "art/serra_angel-3.png", "art/serra_angel-4.png"];

fn card(lines: &str) -> String {
    format!("name = \"Serra Angel\"\n{lines}rarity = \"uncommon\" # kept\n")
}

#[test]
fn the_shown_version_moves_to_the_next_one_up_else_down() {
    let dir = project(&ANGELS);
    let text = card("art = \"art/serra_angel-3.png\" # chosen\n");
    let after = art_deleted_text(dir.path(), &text, "art/serra_angel-3.png").unwrap();
    assert_eq!(after.unwrap(), card("art = \"art/serra_angel-4.png\" # chosen\n"));
    let text = card("art = \"art/serra_angel-4.png\"\n");
    let after = art_deleted_text(dir.path(), &text, "art/serra_angel-4.png").unwrap();
    assert_eq!(after.unwrap(), card("art = \"art/serra_angel-3.png\"\n"));
}

#[test]
fn the_art_line_goes_when_the_next_version_is_shown_by_name() {
    let dir = project(&ANGELS[..2]);
    let text = card("art = \"art/serra_angel-2.png\"\n");
    let after = art_deleted_text(dir.path(), &text, "art/serra_angel-2.png").unwrap();
    assert_eq!(after.unwrap(), card(""));
    // Deleting version 1 of 1, 2 while showing it: version 2 is shown by
    // name now, so the line goes too.
    let text = card("art = \"art/serra_angel.png\"\n");
    let after = art_deleted_text(dir.path(), &text, "art/serra_angel.png").unwrap();
    assert_eq!(after.unwrap(), card(""));
}

#[test]
fn deleting_the_last_version_falls_back_to_name_matching() {
    let dir = project(&ANGELS[..1]);
    let text = card("art = \"art/serra_angel.png\"\nprinted_art = [1]\n");
    let after = art_deleted_text(dir.path(), &text, "art/serra_angel.png").unwrap().unwrap();
    assert_eq!(after, card(""));
    let card = Card::from_toml(&after).unwrap();
    assert_eq!(card.art, None);
    assert!(card.printed_art.is_empty());
}

#[test]
fn a_card_shown_by_name_needs_no_change() {
    let dir = project(&ANGELS);
    let text = card("");
    assert_eq!(art_deleted_text(dir.path(), &text, "art/serra_angel.png").unwrap(), None);
    assert_eq!(art_deleted_text(dir.path(), &text, "art/serra_angel-3.png").unwrap(), None);
    // Another card's art.
    let other = "name = \"Shivan Dragon\"\n";
    assert_eq!(art_deleted_text(dir.path(), other, "art/serra_angel-3.png").unwrap(), None);
}

#[test]
fn printed_art_loses_the_deleted_number() {
    let dir = project(&ANGELS);
    let text = card("printed_art = [1, 3, 4] # printed\n");
    let after = art_deleted_text(dir.path(), &text, "art/serra_angel-3.png").unwrap();
    assert_eq!(after.unwrap(), card("printed_art = [1, 4] # printed\n"));
    let text = card("printed_art = [2, 3]\n");
    let after = art_deleted_text(dir.path(), &text, "art/serra_angel-2.png").unwrap();
    assert_eq!(after.unwrap(), card("printed_art = [3]\n"));
    let text = card("printed_art = [3]\n");
    let after = art_deleted_text(dir.path(), &text, "art/serra_angel-3.png").unwrap();
    assert_eq!(after.unwrap(), card(""));
}

#[test]
fn both_lines_change_together() {
    let dir = project(&ANGELS);
    let text = card("art = \"art/serra_angel-2.png\"\nprinted_art = [2, 4]\n");
    let after = art_deleted_text(dir.path(), &text, "art/serra_angel-2.png").unwrap();
    assert_eq!(after.unwrap(), card("art = \"art/serra_angel-3.png\"\nprinted_art = [4]\n"));
}

#[test]
fn a_duplicate_number_keeps_the_version() {
    let dir = project(&["art/serra_angel.png", "art/Serra Angel - 2.jpg", "art/serra_angel-2.png"]);
    let text = card("art = \"art/Serra Angel - 2.jpg\"\nprinted_art = [1, 2]\n");
    let after = art_deleted_text(dir.path(), &text, "art/Serra Angel - 2.jpg").unwrap();
    assert_eq!(after.unwrap(), card("art = \"art/serra_angel-2.png\"\nprinted_art = [1, 2]\n"));
}

#[test]
fn art_outside_the_name_rule_follows_its_own_versions() {
    let dir = project(&["art/angel_art.png", "art/angel_art-2.png"]);
    let text = card("art = \"art/angel_art-2.png\"\n");
    let after = art_deleted_text(dir.path(), &text, "art/angel_art-2.png").unwrap();
    assert_eq!(after.unwrap(), card("art = \"art/angel_art.png\"\n"));
}

fn parts_project(files: &[&str]) -> tempfile::TempDir {
    let files: Vec<String> = files.iter().map(|file| format!("template/cards/{file}")).collect();
    project(&files.iter().map(String::as_str).collect::<Vec<_>>())
}

#[test]
fn parts_follow_the_same_rule() {
    let dir = parts_project(&[
        "frame-Island.png",
        "frame-Island-2.png",
        "frame-Island-3.png",
        "textbox-Island.png",
        "textbox-Island-2.png",
    ]);
    let index = PartIndex::scan(dir.path());
    let text = "name = \"Island\"\n\n[parts]\nframe = 2 # chosen\ntextbox = 2\n";
    let after = part_deleted_text(&index, text, "template/cards/frame-Island-2.png").unwrap();
    assert_eq!(after.unwrap(), "name = \"Island\"\n\n[parts]\nframe = 3 # chosen\ntextbox = 2\n");
    // The next is the lowest left, shown anyway: the entry goes.
    let after = part_deleted_text(&index, text, "template/cards/textbox-Island-2.png").unwrap();
    assert_eq!(after.unwrap(), "name = \"Island\"\n\n[parts]\nframe = 2 # chosen\n");
    // The table goes when it empties.
    let text = "name = \"Island\"\n\n[parts]\ntextbox = 2\n";
    let after = part_deleted_text(&index, text, "template/cards/textbox-Island-2.png").unwrap();
    assert_eq!(after.unwrap(), "name = \"Island\"\n");
    // A version not shown changes nothing.
    assert_eq!(part_deleted_text(&index, text, "template/cards/frame-Island-3.png").unwrap(), None);
    assert_eq!(part_deleted_text(&index, "name = \"Plains\"\n", "template/cards/frame-Island.png").unwrap(), None);
}

#[test]
fn a_back_face_follows_its_deleted_art() {
    let dir =
        project(&["art/insectile_aberration.png", "art/insectile_aberration-2.png", "art/insectile_aberration-3.png"]);
    let text = "name = \"Delver of Secrets\"\nlayout = \"transform\"\n\n[[faces]]\nname = \"Insectile Aberration\"\nart = \"art/insectile_aberration-2.png\"\nprinted_art = [2, 3]\n";
    let after = art_deleted_text(dir.path(), text, "art/insectile_aberration-2.png").unwrap().unwrap();
    assert_eq!(
        after,
        "name = \"Delver of Secrets\"\nlayout = \"transform\"\n\n[[faces]]\nname = \"Insectile Aberration\"\nart = \"art/insectile_aberration-3.png\"\nprinted_art = [3]\n"
    );
    assert_eq!(art_deleted_text(dir.path(), text, "art/delver.png").unwrap(), None);
}
