use super::*;

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn read(path: &Path) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

fn set() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "set.toml", "name = \"S\"\n");
    std::fs::create_dir_all(dir.path().join("card")).unwrap();
    dir
}

/// Plans `renames` (paths relative to the set), moves the files and
/// writes what the references need, as the workspace does.
fn rename(root: &Path, renames: &[(&str, &str)]) -> Vec<(CardRename, Vec<(PathBuf, PathBuf)>)> {
    let renames: Vec<(PathBuf, PathBuf)> = renames.iter().map(|(a, b)| (root.join(a), root.join(b))).collect();
    let before = crate::card_ids::ids(root);
    let plans = plan(root, &renames, &read);
    let done: Vec<_> = plans.into_iter().map(|plan| (plan.clone(), plan.apply().unwrap())).collect();
    let moves: Vec<(PathBuf, PathBuf)> = done.iter().flat_map(|(_, moves)| moves.clone()).collect();
    let fixed = crate::moves::fixups(root, &moves, &before, &read);
    for (path, text) in &fixed.texts {
        std::fs::write(path, text).unwrap();
    }
    done
}

#[test]
fn file_names_are_folded_to_ascii_slugs() {
    assert_eq!(file_slug("Häxans kittel"), "haxans_kittel");
    assert_eq!(file_slug("Ödets Hand"), "odets_hand");
    assert_eq!(file_slug("Straße der Æsir"), "strasse_der_aesir");
    assert_eq!(file_slug("sveda"), "sveda");
    assert_eq!(file_slug("Brännande  åska!"), "brannande_aska");
}

#[test]
fn targets_stay_in_the_card_folder_and_are_free() {
    let dir = set();
    let root = dir.path();
    write(root, "card/singe.toml", "name = \"Singe\"\n");
    write(root, "card/red/bolt.toml", "name = \"Bolt\"\n");
    write(root, "card/taken.toml", "name = \"Taken\"\n");
    let singe = root.join("card/singe.toml");
    let bolt = root.join("card/red/bolt.toml");
    assert_eq!(target(root, &singe, "sveda.toml"), Ok(root.join("card/sveda.toml")));
    assert_eq!(target(root, &singe, "Sveda"), Ok(root.join("card/sveda.toml")));
    assert_eq!(target(root, &singe, "Häxans kittel.toml"), Ok(root.join("card/haxans_kittel.toml")));
    // A plain name stays in the card's folder; a path is from card/.
    assert_eq!(target(root, &bolt, "blixt.toml"), Ok(root.join("card/red/blixt.toml")));
    assert_eq!(target(root, &bolt, "card/blixt.toml"), Ok(root.join("card/blixt.toml")));
    assert_eq!(target(root, &singe, "red/sveda.toml"), Ok(root.join("card/red/sveda.toml")));
    // Refused: out of the card folder, hidden, empty, taken.
    for bad in ["../sveda.toml", "red/../../x.toml", ".hidden.toml", "", "a\\b.toml", "/abs.toml", "red//x.toml"] {
        assert!(target(root, &singe, bad).is_err(), "{bad}");
    }
    assert_eq!(target(root, &singe, "taken.toml"), Err("card/taken.toml already exists".into()));
    assert_eq!(target(root, &singe, "red/bolt"), Err("card/red/bolt.toml already exists".into()));
    assert!(target(root, &singe, "!!!.toml").unwrap_err().contains("no letters"));
    // Its own name: nothing to do (the caller drops it).
    assert_eq!(target(root, &singe, "singe.toml"), Ok(singe));
}

#[test]
fn a_card_takes_its_art_versions_and_keeps_showing_its_art() {
    let dir = set();
    let root = dir.path();
    write(root, "card/singe.toml", "name = \"Sveda\"\nart = \"card art/singe.png\"\nprinted_art = [1, 2]\n");
    for file in ["card art/singe.png", "card art/singe-2.jpg", "card art/old/singe-3.png", "card art/other.png"] {
        write(root, file, "x");
    }
    let run = "name = \"R\"\nkind = \"print-run\"\n\n[generated]\nrecipe = \"x\"\n\n[[generated.group]]\nlabel = \"R\"\ncards = [\"singe\", \"singe\"]\n";
    write(root, "print runs/r.toml", run);
    let done = rename(root, &[("card/singe.toml", "card/sveda.toml")]);
    let moved: Vec<String> = done[0].1.iter().map(|(_, to)| rel(root, to)).collect();
    // The card first, then its versions by number.
    assert_eq!(moved, ["card/sveda.toml", "card art/sveda.png", "card art/sveda-2.jpg", "card art/old/sveda-3.png"]);
    assert!(!root.join("card/singe.toml").exists() && !root.join("card art/singe.png").exists());
    for file in ["card art/sveda.png", "card art/sveda-2.jpg", "card art/old/sveda-3.png", "card art/other.png"] {
        assert!(root.join(file).is_file(), "{file}");
    }
    let card = std::fs::read_to_string(root.join("card/sveda.toml")).unwrap();
    assert_eq!(card, "name = \"Sveda\"\nart = \"card art/sveda.png\"\nprinted_art = [1, 2]\n");
    // The card's versions are the renamed files, numbers kept.
    let card = Card::from_toml(&card).unwrap();
    let versions: Vec<(u32, String)> =
        crate::art_versions::card_versions(root, &card).into_iter().map(|v| (v.number, v.path)).collect();
    assert_eq!(versions[..2], [(1, "card art/sveda.png".into()), (2, "card art/sveda-2.jpg".into())]);
    assert_eq!(crate::art_versions::printed_art(root, &card), ["card art/sveda.png", "card art/sveda-2.jpg"]);
    let run = std::fs::read_to_string(root.join("print runs/r.toml")).unwrap();
    assert!(run.matches("\"sveda\"").count() == 2 && !run.contains("singe"), "{run}");
}

#[test]
fn art_of_a_card_still_named_after_its_file_stays() {
    let dir = set();
    let root = dir.path();
    // Singe shows Singe.png by its name: the file goes by another name
    // now, the art stays the name's.
    let text = "name = \"Singe\"\nart = \"card art/singe-2.png\"\n";
    write(root, "card/singe.toml", text);
    write(root, "card art/Singe.png", "x");
    write(root, "card art/singe-2.png", "x");
    let done = rename(root, &[("card/singe.toml", "card/brand.toml")]);
    assert_eq!(done[0].1.len(), 1, "only the card: {:?}", done[0].1);
    assert_eq!(std::fs::read_to_string(root.join("card/brand.toml")).unwrap(), text);
    let card = Card::from_toml(text).unwrap();
    assert_eq!(crate::art_versions::card_versions(root, &card).len(), 2);
}

#[test]
fn an_update_worked_out_before_the_rename_keeps_the_moved_art() {
    let dir = set();
    let root = dir.path();
    write(root, "card art/sveda.png", "x");
    let now =
        "name = \"Sveda\"\nart = \"card art/sveda.png\"\n\n[[faces]]\nname = \"B\"\nart = \"card art/sveda.png\"\n";
    let stale = "name = \"Sveda\"\nart = \"card art/singe.png\"\nflavor_text = \"Hett.\"\n\n[[faces]]\nname = \"B\"\nart = \"card art/singe.png\"\n";
    assert_eq!(keep_art(root, now, stale), stale.replace("singe.png", "sveda.png"));
    // A file that is there, or none in the card now: as the update says.
    write(root, "card art/other.png", "x");
    let other = "name = \"Sveda\"\nart = \"card art/other.png\"\n";
    assert_eq!(keep_art(root, now, other), other);
    assert_eq!(keep_art(root, "name = \"Sveda\"\n", stale), stale);
}

#[test]
fn another_cards_art_and_taken_names_stay() {
    let dir = set();
    let root = dir.path();
    // A copy of Serra Angel in serra_angel_2.toml: the art is the other
    // card's by name.
    write(root, "card/serra_angel.toml", "name = \"Serra Angel\"\n");
    write(root, "card/serra_angel_2.toml", "name = \"Serra Angel Copy\"\n");
    write(root, "card art/serra_angel.png", "x");
    let done = rename(root, &[("card/serra_angel_2.toml", "card/angel_copy.toml")]);
    assert_eq!(done[0].1.len(), 1, "only the card moved: {:?}", done[0].1);
    assert!(root.join("card art/serra_angel.png").is_file());
    // A new name with art of its own already: the old art stays where a
    // version of that number is taken.
    write(root, "card/singe.toml", "name = \"Sveda\"\nart = \"card art/singe.png\"\n");
    write(root, "card art/singe.png", "old");
    write(root, "card art/singe-2.png", "old 2");
    write(root, "card art/Sveda.png", "new");
    rename(root, &[("card/singe.toml", "card/sveda.toml")]);
    assert_eq!(std::fs::read_to_string(root.join("card art/singe.png")).unwrap(), "old");
    assert_eq!(std::fs::read_to_string(root.join("card art/sveda-2.png")).unwrap(), "old 2");
    assert_eq!(std::fs::read_to_string(root.join("card art/Sveda.png")).unwrap(), "new");
    let text = std::fs::read_to_string(root.join("card/sveda.toml")).unwrap();
    assert!(text.contains("art = \"card art/singe.png\""), "{text}");
}

#[test]
fn part_overrides_follow_when_the_name_matches_the_new_file() {
    let dir = set();
    let root = dir.path();
    write(root, "card/singe.toml", "name = \"Sveda\"\n");
    write(root, "card/bolt.toml", "name = \"Bolt\"\n");
    write(root, "template/cards/frame-Singe.png", "x");
    write(root, "template/cards/lands/textbox_singe-2.png", "x");
    write(root, "template/cards/frame-Bolt.png", "x");
    rename(root, &[("card/singe.toml", "card/sveda.toml"), ("card/bolt.toml", "card/blixt.toml")]);
    assert!(root.join("template/cards/frame-Sveda.png").is_file());
    assert!(root.join("template/cards/lands/textbox-Sveda-2.png").is_file());
    // Bolt is still called Bolt: its frame matches by that name, and stays.
    assert!(root.join("template/cards/frame-Bolt.png").is_file());
    assert!(root.join("card/blixt.toml").is_file());
    let parts = PartIndex::scan(root);
    let sveda = Card::named("Sveda");
    assert_eq!(parts.for_card(&sveda).len(), 2);
}

#[test]
fn many_renames_plan_and_move_together() {
    let dir = set();
    let root = dir.path();
    let n = 300;
    let mut cards = Vec::new();
    // Art keys are letters only: names that differ by letters.
    for i in 0..n {
        let old = format!("card_{}", letters(i));
        write(root, &format!("card/{old}.toml"), &format!("name = \"Kort {i}\"\nart = \"card art/{old}.png\"\n"));
        write(root, &format!("card art/{old}.png"), "x");
        cards.push(format!("\"{old}\""));
    }
    let run = format!(
        "name = \"R\"\nkind = \"print-run\"\n\n[generated]\nrecipe = \"x\"\n\n[[generated.group]]\nlabel = \"R\"\ncards = [{}]\n",
        cards.join(", ")
    );
    write(root, "print runs/r.toml", &run);
    let names: Vec<(String, String)> =
        (0..n).map(|i| (format!("card/card_{}.toml", letters(i)), format!("card/kort_{}.toml", letters(i)))).collect();
    let pairs: Vec<(&str, &str)> = names.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let started = std::time::Instant::now();
    rename(root, &pairs);
    let took = started.elapsed();
    eprintln!("{n} renames with their art, planned, moved and fixed up in {took:?}");
    assert!(took < std::time::Duration::from_secs(5), "{n} renames took {took:?}");
    for i in [0, 17, n - 1] {
        let new = format!("kort_{}", letters(i));
        let text = std::fs::read_to_string(root.join(format!("card/{new}.toml"))).unwrap();
        assert!(text.contains(&format!("art = \"card art/{new}.png\"")), "{text}");
    }
    let run = std::fs::read_to_string(root.join("print runs/r.toml")).unwrap();
    assert!(run.contains("\"kort_a\"") && !run.contains("card_"), "{run}");
    assert!(!root.join("card art/card_a.png").exists() && root.join("card art/kort_a.png").is_file());
}

/// `i` as letters (0 → a, 26 → ba), so art keys (letters only) differ.
fn letters(mut i: usize) -> String {
    let mut out = String::new();
    loop {
        out.insert(0, (b'a' + (i % 26) as u8) as char);
        i /= 26;
        if i == 0 {
            return out;
        }
    }
}

#[test]
fn undo_moves_the_files_back() {
    let dir = set();
    let root = dir.path();
    write(root, "card/singe.toml", "name = \"Sveda\"\nart = \"card art/singe.png\"\n");
    write(root, "card art/singe.png", "x");
    let done = rename(root, &[("card/singe.toml", "card/sveda.toml")]);
    let back = undo(&done[0].1);
    assert_eq!(back.len(), 2);
    assert!(root.join("card/singe.toml").is_file() && root.join("card art/singe.png").is_file());
    assert!(!root.join("card/sveda.toml").exists());
}
