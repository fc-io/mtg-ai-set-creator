//! The files that belong to a card, beside its own: every version of each
//! face's art ([`crate::art_versions`]) and its per-card template part
//! overrides ([`crate::card_parts`]). Archiving a card from the set
//! overview or the file tree takes them with it, as one archive entry
//! ([`crate::archive::Archive::archive_with`]), so restoring the card
//! brings its art back too.
//!
//! The card's review thread ([`crate::reviews`]) goes with it too
//! ([`crate::archive_fixups::card_with`]).
//!
//! A file another card also uses (its name matches that card too, or that
//! card's `art` names it) stays: deleting one card never takes another's
//! art.

use std::collections::BTreeSet;
use std::path::Path;

use crate::Card;
use crate::art_match::{ArtFolders, ArtIndex};
use crate::art_versions;
use crate::card_parts::PartIndex;

/// Every art version and part file of `card`'s faces, relative to `root`
/// with `/`, in path order.
fn own_files(root: &Path, art: &ArtIndex, folders: &ArtFolders, parts: &PartIndex, card: &Card) -> BTreeSet<String> {
    let mut files = BTreeSet::new();
    for face in card.face_cards() {
        files.extend(art_versions::matched_versions(art, &face).into_iter().map(|v| v.path));
        if let Some(explicit) = face.art.as_deref().map(str::trim).filter(|art| !art.is_empty()) {
            files.extend(art_versions::art_versions_in(folders, explicit).into_iter().map(|v| v.path));
        }
        files.extend(parts.for_card(&face).into_iter().flat_map(|(_, versions)| versions).map(|f| f.path.clone()));
    }
    // Only the set's own files: an `art` naming a file outside it (`..`)
    // never moves that file into the set's archive.
    files.retain(|file| crate::paths::is_inside(file) && root.join(file).is_file());
    files
}

/// The files to archive with `card`: its art versions and part overrides
/// that none of `others` (the set's other cards) uses.
pub fn files_with<'a>(root: &Path, card: &Card, others: impl IntoIterator<Item = &'a Card>) -> Vec<String> {
    let art = ArtIndex::scan(root);
    let folders = ArtFolders::new(root);
    let parts = PartIndex::scan(root);
    let mut files = own_files(root, &art, &folders, &parts, card);
    for other in others {
        for used in own_files(root, &art, &folders, &parts, other) {
            files.remove(&used);
        }
    }
    files.into_iter().collect()
}

/// "the card, 3 art versions and 1 part override": what goes, for the
/// confirmation.
pub fn describe(files: &[String]) -> String {
    match describe_files(files) {
        none if none.is_empty() => "the card".into(),
        files if files.contains(" and ") => format!("the card, {files}"),
        files => format!("the card and {files}"),
    }
}

/// "3 art versions, 1 part override and 2 review comments"; empty for
/// none.
pub fn describe_files(files: &[String]) -> String {
    let comments = files.iter().filter(|f| crate::reviews::is_comment_file(f)).count();
    let art = files.iter().filter(|f| crate::archive::Kind::of(f) == crate::archive::Kind::Art).count();
    // Of a folder of constructed decks.
    let decks = files.iter().filter(|f| crate::play::key_of_rel(f).is_some()).count();
    let parts = files.len() - art - comments - decks;
    let plural = |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
    let mut kinds: Vec<String> = [
        (art, "art version", "art versions"),
        (decks, "deck", "decks"),
        (parts, "part override", "part overrides"),
        (comments, "review comment", "review comments"),
    ]
    .into_iter()
    .filter(|(n, ..)| *n > 0)
    .map(|(n, one, many)| plural(n, one, many))
    .collect();
    match kinds.pop() {
        None => String::new(),
        Some(last) if kinds.is_empty() => last,
        Some(last) => format!("{} and {last}", kinds.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(files: &[&str]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for file in files {
            let path = dir.path().join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, b"x").unwrap();
        }
        dir
    }

    /// A card whose `art` names images outside the set (`..`): deleting it
    /// never moves those files into the set's archive.
    #[test]
    fn files_outside_the_set_never_go_with_a_card() {
        let dir = project(&["photo.png", "photo-2.png", "set/card art/Bear.png"]);
        let root = dir.path().join("set");
        let card = Card { art: Some("../photo.png".into()), ..Card::named("Bear") };
        let files = files_with(&root, &card, []);
        assert_eq!(files, ["card art/Bear.png"], "only the card's own files inside the set");
    }

    #[test]
    fn a_card_takes_its_art_versions_and_parts_but_not_another_cards() {
        let dir = project(&[
            "card art/Serra Angel.png",
            "card art/serra_angel-2.jpg",
            "card art/Shared.png",
            "card art/Island.png",
            "template/cards/frame-Serra Angel.png",
        ]);
        let root = dir.path();
        let angel = Card::named("Serra Angel");
        let island = Card::named("Island");
        let mut sharer = Card::named("Copycat");
        sharer.art = Some("card art/Shared.png".into());
        let mut angel_shared = angel.clone();
        angel_shared.art = Some("card art/Shared.png".into());
        assert_eq!(
            files_with(root, &angel, [&island]),
            ["card art/Serra Angel.png", "card art/serra_angel-2.jpg", "template/cards/frame-Serra Angel.png"]
        );
        // Another card shows Shared.png: it stays.
        assert!(!files_with(root, &angel_shared, [&island, &sharer]).contains(&"card art/Shared.png".to_string()));
        assert!(files_with(root, &angel_shared, [&island]).contains(&"card art/Shared.png".to_string()));
        assert_eq!(describe(&files_with(root, &angel, [&island])), "the card, 2 art versions and 1 part override");
        assert_eq!(describe(&[]), "the card");
        assert_eq!(describe(&["card art/Serra Angel.png".into()]), "the card and 1 art version");
    }
}
