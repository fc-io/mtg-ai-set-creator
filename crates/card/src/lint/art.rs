//! Lints about a card's art and the set's `card art/` folder, which need the
//! disk: art that matches no card, cards that match no art, two cards
//! matching the same images ([`crate::art_match`]), an image whose
//! extension isn't its format ([`crate::image_file`]).

use std::collections::{HashMap, HashSet};
use std::path::Path;

use super::{FieldEdit, FileRename, Fix, Lint, Severity};
use crate::art_match::{self, ArtFolders, ArtIndex};
use crate::{Card, art_versions, image_file};

fn lint(id: &'static str, severity: Severity, message: String) -> Lint {
    Lint { id, severity, message, fix: None }
}

/// The card's art lints: no art, a missing `art` file, two files for one
/// version, `printed_art` numbers with no file; for each face that wants
/// art of its own ([`Card::face_wants_art`]), a later face's naming it.
pub fn card_art_lints(root: &Path, card: &Card) -> Vec<Lint> {
    card_art_lints_in(&ArtFolders::new(root), card)
}

/// [`card_art_lints`] with the art folders read once for many cards.
pub fn card_art_lints_in(art: &ArtFolders, card: &Card) -> Vec<Lint> {
    let mut lints = face_art_lints(art, card);
    for (ix, face) in card.face_cards().into_iter().enumerate().skip(1) {
        if card.face_wants_art(ix) {
            lints.extend(face_art_lints(art, &face).into_iter().map(|lint| Lint {
                message: format!("{}: {}", face.name.trim(), lint.message),
                fix: lint.fix.map(|fix| Fix { face: ix, ..fix }),
                ..lint
            }));
        }
    }
    lints
}

fn face_art_lints(art: &ArtFolders, card: &Card) -> Vec<Lint> {
    let root = art.root();
    let mut lints = Vec::new();
    let explicit = card.art.as_deref().map(str::trim).filter(|art| !art.is_empty());
    let versions = art_versions::card_versions_in(art, card);
    match explicit {
        Some(art) if !root.join(art).is_file() => {
            lints.push(lint("art-missing", Severity::Warn, format!("`art` names {art}, which isn't there")))
        }
        None if versions.is_empty() && card.card_image.is_none() => lints.push(lint(
            "no-art",
            Severity::Warn,
            format!(
                "No image in {}/ matches \"{}\" (name an image after the card, e.g. \"{}\")",
                crate::folders::art_dir_name(root),
                card.name,
                crate::folders::strip_art_dir(&art_versions::version_base(root, card)).unwrap_or_default(),
            ),
        )),
        _ => {}
    }
    let index = art.names();
    if explicit.is_none_or(|art| versions.iter().any(|v| v.path == art)) {
        for (number, paths) in index.name_duplicates(&card.name) {
            lints.push(lint(
                "art-duplicate-version",
                Severity::Warn,
                format!("{} are all version {number}; {} is used", paths.join(", "), paths[0]),
            ));
        }
    }
    let unknown: Vec<String> = card
        .printed_art
        .iter()
        .filter(|number| !versions.iter().any(|v| v.number == **number))
        .map(|number| format!("v{number}"))
        .collect();
    if !unknown.is_empty() {
        lints.push(lint(
            "printed-art-unknown",
            Severity::Warn,
            format!("`printed_art` names {}, which the card has no image for", unknown.join(", ")),
        ));
    }
    let card_image = card.card_image.as_deref().map(str::trim).filter(|path| !path.is_empty());
    let mut files: Vec<&str> = explicit.into_iter().chain(versions.iter().map(|v| v.path.as_str())).collect();
    files.extend(card_image);
    files.dedup();
    let mut seen = HashSet::new();
    for file in files.into_iter().filter(|file| seen.insert(*file)) {
        lints.extend(extension_lint(root, file, explicit, card_image));
    }
    lints
}

/// A lint if the image `rel` isn't in the format its extension says (a
/// JPEG named `.png`), with a fix renaming it to the right extension and
/// changing the `art` or `card_image` line naming it; no fix when a file
/// has that name.
fn extension_lint(root: &Path, rel: &str, art: Option<&str>, card_image: Option<&str>) -> Option<Lint> {
    let format = image_file::sniff_file(&root.join(rel))?;
    let ext = Path::new(rel).extension().and_then(|ext| ext.to_str()).unwrap_or("");
    if image_file::extension_fits(ext, format) {
        return None;
    }
    let real = image_file::extension_of(format);
    let to = image_file::with_extension(rel, real);
    let file = |path: &str| path.rsplit('/').next().unwrap_or(path).to_string();
    let edits: Vec<FieldEdit> = [("art", art), ("card_image", card_image)]
        .into_iter()
        .filter(|(_, named)| *named == Some(rel))
        .map(|(field, _)| FieldEdit { field, value: Some(to.clone()), lang: None })
        .collect();
    let fix = (!root.join(&to).exists()).then(|| Fix {
        label: format!("Rename to {}", file(&to)),
        face: 0,
        edits,
        rename: Some(FileRename { from: rel.to_string(), to: to.clone() }),
        key: None,
    });
    let message = format!("{rel} is a {} image: the file's extension doesn't match its content", real.to_uppercase());
    Some(Lint { id: "art-extension-mismatch", severity: Severity::Warn, message, fix })
}

/// For each card in `cards` (by position), a lint if another card's name
/// has the same key, so both match the same images.
pub fn shared_key_lints(cards: &[&Card]) -> Vec<Option<Lint>> {
    let mut by_key: HashMap<String, Vec<usize>> = HashMap::new();
    for (ix, card) in cards.iter().enumerate() {
        let key = art_match::name_key(&card.name);
        if !key.is_empty() {
            by_key.entry(key).or_default().push(ix);
        }
    }
    let mut lints = vec![None; cards.len()];
    for (key, owners) in by_key {
        if owners.len() < 2 {
            continue;
        }
        for &ix in &owners {
            let others: Vec<String> = owners
                .iter()
                .filter(|&&other| other != ix)
                .map(|&other| format!("\"{}\"", cards[other].name))
                .collect();
            lints[ix] = Some(lint(
                "art-key-shared",
                Severity::Warn,
                format!("{} matches the same art as this card (both are \"{key}\")", others.join(", ")),
            ));
        }
    }
    lints
}

/// The images directly in `card art/` that are no card's art: they match no
/// card's or face's name and no card's `art` (or its versions) names them.
pub fn unmatched_art(root: &Path, cards: &[&Card]) -> Vec<String> {
    let index = ArtIndex::cached(root);
    let art = ArtFolders::new(root);
    let faces: Vec<Card> = cards.iter().flat_map(|card| card.face_cards()).collect();
    let keys: HashSet<String> = faces.iter().flat_map(|card| art_match::name_keys(&card.name)).collect();
    let used: HashSet<String> = faces
        .iter()
        .filter(|card| card.art.is_some())
        .flat_map(|card| art_versions::card_versions_in(&art, card))
        .map(|version| version.path)
        .collect();
    index
        .files
        .iter()
        .filter(|file| !keys.contains(&file.key) && !used.contains(&file.path))
        .map(|file| file.path.clone())
        .collect()
}

/// [`unmatched_art`] as info lints.
pub fn unmatched_art_lints(root: &Path, cards: &[&Card]) -> Vec<(String, Lint)> {
    unmatched_art(root, cards)
        .into_iter()
        .map(|path| {
            let message = format!("{path} matches no card's name");
            (path, lint("art-unmatched", Severity::Info, message))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lints_art_by_name() {
        let dir = tempfile::tempdir().unwrap();
        let art = dir.path().join("art");
        std::fs::create_dir_all(&art).unwrap();
        for file in ["serra_angel.png", "Serra Angel-1.png", "Serra Angel – 2.png", "stray.png", "old.png"] {
            std::fs::write(art.join(file), b"").unwrap();
        }
        let root = dir.path();
        let ids = |lints: Vec<Lint>| lints.into_iter().map(|l| l.id).collect::<Vec<_>>();

        let mut angel = Card::named("Serra Angel");
        assert_eq!(ids(card_art_lints(root, &angel)), ["art-duplicate-version"]);
        angel.printed_art = vec![2, 5];
        let lints = card_art_lints(root, &angel);
        assert!(lints[1].message.contains("v5"), "{lints:?}");

        let dragon = Card::named("Shivan Dragon");
        let lints = card_art_lints(root, &dragon);
        assert_eq!(ids(lints.clone()), ["no-art"]);
        assert!(lints[0].message.contains("shivan_dragon.png"));

        let mut moved = Card::named("Moved");
        moved.art = Some("art/gone.png".into());
        assert_eq!(ids(card_art_lints(root, &moved)), ["art-missing"]);
        moved.art = Some("art/old.png".into());
        assert!(card_art_lints(root, &moved).is_empty());

        let twin = Card::named("serra angel!");
        let cards = [&angel, &dragon, &twin, &moved];
        let shared = shared_key_lints(&cards);
        assert_eq!(shared.iter().filter(|lint| lint.is_some()).count(), 2);
        assert!(shared[0].as_ref().unwrap().message.contains("\"serra angel!\""));
        assert_eq!(unmatched_art(root, &cards), ["art/stray.png"]);
        assert_eq!(unmatched_art_lints(root, &cards)[0].1.severity, Severity::Info);

        // A back face's art is its own, by the face's name.
        let mut dfc =
            Card::from_toml("name = \"Day\"\nlayout = \"transform\"\n\n[[faces]]\nname = \"Stray\"\n").unwrap();
        assert!(unmatched_art(root, &[&dfc]).iter().all(|path| path != "art/stray.png"));
        dfc.faces[0].name = "Night".into();
        let lints = card_art_lints(root, &dfc);
        assert!(lints.iter().any(|lint| lint.id == "no-art" && lint.message.starts_with("Night: ")), "{lints:?}");
    }

    #[test]
    fn a_jpeg_named_png_is_renamed() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("art")).unwrap();
        let jpeg = b"\xFF\xD8\xFF\xE0\0\x10JFIF\0";
        std::fs::write(root.join("art/divination.jpg"), jpeg).unwrap();
        std::fs::write(root.join("art/divination-2.png"), jpeg).unwrap();
        let text = "name = \"Divination\"\nart = \"art/divination-2.png\" # v2\nprinted_art = [2]\n";
        let card = Card::from_toml(text).unwrap();
        let lints = card_art_lints(root, &card);
        let found: Vec<&Lint> = lints.iter().filter(|lint| lint.id == "art-extension-mismatch").collect();
        assert_eq!(found.len(), 1, "only the misnamed file: {lints:?}");
        assert!(found[0].message.contains("art/divination-2.png is a JPG image"), "{}", found[0].message);
        let fix = found[0].fix.clone().unwrap();
        assert_eq!(fix.label, "Rename to divination-2.jpg");

        crate::lint::apply_rename(root, &fix).unwrap();
        let out = crate::lint::apply_fix(text, &fix).unwrap();
        assert_eq!(out, "name = \"Divination\"\nart = \"art/divination-2.jpg\" # v2\nprinted_art = [2]\n");
        assert!(root.join("art/divination-2.jpg").is_file() && !root.join("art/divination-2.png").exists());
        let card = Card::from_toml(&out).unwrap();
        assert!(card_art_lints(root, &card).iter().all(|lint| lint.id != "art-extension-mismatch"));
        // The fix never renames over another file.
        assert!(
            crate::lint::apply_rename(
                root,
                &Fix {
                    rename: Some(FileRename { from: "art/divination.jpg".into(), to: "art/divination-2.jpg".into() }),
                    key: None,
                    ..fix
                }
            )
            .is_err()
        );
    }
}
