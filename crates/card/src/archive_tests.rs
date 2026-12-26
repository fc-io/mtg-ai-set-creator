use super::*;
use crate::deleted::art_deleted_text;

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (file, text) in files {
        let path = dir.path().join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn read(root: &Path, rel: &str) -> Option<String> {
    std::fs::read_to_string(root.join(rel)).ok()
}

const CARD: &str =
    "name = \"Serra Angel\"\nart = \"art/serra_angel-2.png\" # chosen\nprinted_art = [1, 2]\nrarity = \"uncommon\"\n";

/// Deletes `rel` as the app does: the card fix-ups first, then the archive.
fn delete_art(root: &Path, rel: &str) -> Entry {
    let after = art_deleted_text(root, CARD, rel).unwrap().unwrap();
    std::fs::write(root.join("cards/serra_angel.toml"), &after).unwrap();
    let fixup = Fixup { file: "cards/serra_angel.toml".into(), before: CARD.into(), after };
    Archive::new(root).archive(rel, Some("Serra Angel".into()), vec![fixup]).unwrap()
}

fn restore(root: &Path, entry: &Entry) -> RestorePlan {
    let archive = Archive::new(root);
    let plan = archive.plan_restore(entry, |file| read(root, file));
    archive.finish_restore(&plan).unwrap();
    for (file, text) in &plan.fixes {
        std::fs::write(root.join(file), text).unwrap();
    }
    plan
}

#[test]
fn archives_and_restores_with_the_card_fixups_undone() {
    let dir =
        project(&[("art/serra_angel.png", "v1"), ("art/serra_angel-2.png", "v2"), ("cards/serra_angel.toml", CARD)]);
    let root = dir.path();
    let entry = delete_art(root, "art/serra_angel-2.png");
    assert!(!root.join("art/serra_angel-2.png").exists());
    let card = read(root, "cards/serra_angel.toml").unwrap();
    assert!(!card.contains("\nart = "), "the card falls back to name matching: {card}");
    assert!(card.contains("printed_art = [1]"));

    let archive = Archive::new(root);
    let listed = archive.list();
    assert_eq!(listed, std::slice::from_ref(&entry));
    assert_eq!(listed[0].kind, Kind::Art);
    assert_eq!(std::fs::read_to_string(archive.file_path(&entry)).unwrap(), "v2");
    assert!(archive.entry_dir(&entry.id).starts_with(root.join(".mtg/archive")));

    let plan = restore(root, &entry);
    assert!(!plan.renamed(&entry));
    assert_eq!(read(root, "art/serra_angel-2.png").unwrap(), "v2");
    assert_eq!(read(root, "cards/serra_angel.toml").unwrap(), CARD, "the card is back as it was");
    assert!(archive.list().is_empty());
}

#[test]
fn a_taken_path_restores_as_the_next_free_version() {
    let dir = project(&[
        ("art/serra_angel.png", "v1"),
        ("art/serra_angel-2.png", "v2"),
        ("art/serra_angel-3.png", "v3"),
        ("cards/serra_angel.toml", CARD),
    ]);
    let root = dir.path();
    let entry = delete_art(root, "art/serra_angel-2.png");
    // A new version took 2 meanwhile (with another dash: still number 2).
    std::fs::write(root.join("art/Serra Angel – 2.jpg"), "new").unwrap();
    assert_eq!(free_path(root, "art/serra_angel-2.png"), "art/serra_angel-2.png");
    std::fs::write(root.join("art/serra_angel-2.png"), "newer").unwrap();
    assert_eq!(free_path(root, "art/serra_angel-2.png"), "art/serra_angel-4.png");

    let plan = restore(root, &entry);
    assert!(plan.renamed(&entry));
    assert_eq!(read(root, "art/serra_angel-4.png").unwrap(), "v2");
    assert_eq!(read(root, "art/serra_angel-2.png").unwrap(), "newer");
    let card = read(root, "cards/serra_angel.toml").unwrap();
    assert!(card.contains("art = \"art/serra_angel-4.png\" # chosen"), "{card}");
    assert!(card.contains("printed_art = [1, 4]"), "{card}");
}

#[test]
fn fixups_reverse_field_by_field_after_later_edits() {
    let fixup = Fixup {
        file: "cards/a.toml".into(),
        before: "name = \"A\"\nart = \"art/a-2.png\"\nprinted_art = [1, 2]\n[parts]\nframe = 2\n".into(),
        after: "name = \"A\"\nprinted_art = [1]\n".into(),
    };
    // The rules text changed since; the art lines can still go back.
    let now = "name = \"A\"\nprinted_art = [1]\nrules = \"Flying\"\n";
    let back = reverse_fixup(now, &fixup, None).unwrap();
    let card = crate::Card::from_toml(&back).unwrap();
    assert_eq!(card.art.as_deref(), Some("art/a-2.png"));
    assert_eq!(card.printed_art, [1, 2]);
    assert_eq!(card.parts.get("frame"), Some(&2));
    assert!(back.contains("rules = \"Flying\""));
    // A card that picked another art since keeps it.
    let now = "name = \"A\"\nart = \"art/a-3.png\"\nprinted_art = [1, 2]\n";
    let back = reverse_fixup(now, &fixup, None).unwrap();
    assert!(back.contains("art = \"art/a-3.png\""));
    assert!(back.contains("printed_art = [1, 2]"));
}

#[test]
fn a_card_restores_beside_one_with_its_name() {
    let dir = project(&[("cards/bolt.toml", "name = \"Bolt\"\n")]);
    let root = dir.path();
    let archive = Archive::new(root);
    let entry = archive.archive("cards/bolt.toml", Some("Bolt".into()), Vec::new()).unwrap();
    assert_eq!(entry.kind, Kind::Card);
    std::fs::write(root.join("cards/bolt.toml"), "name = \"New Bolt\"\n").unwrap();
    let plan = restore(root, &entry);
    assert_eq!(plan.target, "cards/bolt-2.toml");
    assert_eq!(read(root, "cards/bolt-2.toml").unwrap(), "name = \"Bolt\"\n");
}

#[test]
fn entries_list_newest_first_and_survive_a_reload() {
    let dir = project(&[("export/a.xml", "a"), ("template/template.toml", "t")]);
    let root = dir.path();
    let archive = Archive::new(root);
    let first = archive.archive("export/a.xml", None, Vec::new()).unwrap();
    let second = archive.archive("template/template.toml", None, Vec::new()).unwrap();
    assert_ne!(first.id, second.id);
    let ids: Vec<String> = archive.list().into_iter().map(|entry| entry.id).collect();
    assert_eq!(ids, [second.id.clone(), first.id.clone()]);
    assert_eq!(archive.entry(&second.id).unwrap().kind, Kind::Template);
    assert_eq!(Kind::of("template/cards/frame-a.png"), Kind::Part);
}

#[test]
fn stamps_are_utc() {
    assert_eq!(utc_stamp(0), "19700101-000000");
    assert_eq!(utc_stamp(1_795_283_943), "20261121-175903");
}

#[test]
fn a_card_goes_and_comes_back_with_its_art_as_one_entry() {
    let dir = project(&[
        ("cards/serra_angel.toml", "name = \"Serra Angel\"\n"),
        ("art/Serra Angel.png", "one"),
        ("art/Serra Angel-2.png", "two"),
        ("template/cards/frame-Serra Angel.png", "frame"),
    ]);
    let root = dir.path();
    let with: Vec<String> = ["art/Serra Angel.png", "art/Serra Angel-2.png", "template/cards/frame-Serra Angel.png"]
        .map(String::from)
        .into();
    let archive = Archive::new(root);
    let entry =
        archive.archive_with("cards/serra_angel.toml", with.clone(), Some("Serra Angel".into()), vec![]).unwrap();
    for file in std::iter::once("cards/serra_angel.toml").chain(with.iter().map(String::as_str)) {
        assert!(!root.join(file).exists(), "{file} is still in the set");
    }
    // One entry, with its files listed.
    let listed = archive.list();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].with, with);
    assert_eq!(listed[0].kind, Kind::Card);
    // A new version 2 has been drawn meanwhile: the old one comes back as 3.
    std::fs::write(root.join("art/Serra Angel-2.png"), "new").unwrap();
    let plan = restore(root, &entry);
    assert_eq!(plan.target, "cards/serra_angel.toml");
    assert_eq!(read(root, "art/Serra Angel.png").as_deref(), Some("one"));
    assert_eq!(read(root, "art/Serra Angel-2.png").as_deref(), Some("new"));
    assert_eq!(read(root, "art/Serra Angel-3.png").as_deref(), Some("two"));
    assert_eq!(read(root, "template/cards/frame-Serra Angel.png").as_deref(), Some("frame"));
    assert!(archive.list().is_empty());
}

#[test]
fn unrestore_puts_the_entry_back_as_it_was() {
    let dir = project(&[("card/bolt.toml", "name = \"Bolt\"\n"), ("card art/Bolt.png", "art")]);
    let root = dir.path();
    let archive = Archive::new(root);
    let entry =
        archive.archive_with("card/bolt.toml", vec!["card art/Bolt.png".into()], Some("Bolt".into()), vec![]).unwrap();
    let text = archive.entry_text(&entry.id).unwrap();
    // Restored under another name, as when the path was taken.
    std::fs::write(root.join("card/bolt.toml"), "name = \"Other\"\n").unwrap();
    let plan = archive.plan_restore(&entry, |file| read(root, file));
    assert_eq!(plan.target, "card/bolt-2.toml");
    archive.finish_restore(&plan).unwrap();
    assert!(archive.list().is_empty());

    let mut moved = vec![(entry.original.clone(), plan.target.clone())];
    moved.extend(plan.with.iter().cloned());
    archive.unrestore(&entry.id, &text, &moved).unwrap();
    assert_eq!(archive.list(), std::slice::from_ref(&entry), "the same entry, id and all");
    assert_eq!(std::fs::read_to_string(archive.file_path(&entry)).unwrap(), "name = \"Bolt\"\n");
    assert!(!root.join("card/bolt-2.toml").exists() && !root.join("card art/Bolt.png").exists());
    assert_eq!(read(root, "card/bolt.toml").unwrap(), "name = \"Other\"\n", "the other file stays");
    assert!(archive.unrestore(&entry.id, &text, &moved).is_err(), "not over an entry that is there");
}

/// An archive entry's folder is made by this call or not used: something
/// already at the name it would take (another entry made that second, here
/// a link to nowhere, which looks like nothing is there) is left alone and
/// the next name taken. The name was taken, the folder couldn't be made,
/// and the cleanup removed what was there.
#[cfg(unix)]
#[test]
fn keeping_text_never_takes_or_removes_what_is_at_its_entrys_name() {
    let dir = tempfile::tempdir().unwrap();
    let archive = Archive::new(dir.path());
    std::fs::create_dir_all(archive.dir()).unwrap();
    let now = now();
    let others: Vec<PathBuf> =
        (now..now + 3).map(|secs| archive.dir().join(format!("{}-1", utc_stamp(secs)))).collect();
    for other in &others {
        std::os::unix::fs::symlink(dir.path().join("elsewhere"), other).unwrap();
    }
    let entry = archive.keep_text("card/bear.toml", "name = \"Bear\"\n", None).expect("kept");
    assert!(entry.id.ends_with("-2"), "{}", entry.id);
    for other in &others {
        assert!(other.symlink_metadata().is_ok(), "{} left alone", other.display());
    }
    assert_eq!(std::fs::read_to_string(archive.file_path(&entry)).unwrap(), "name = \"Bear\"\n");
}
