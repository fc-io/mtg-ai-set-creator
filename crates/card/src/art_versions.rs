//! Versions of a card's art: files beside it with the same name and a
//! `-<number>` suffix. `art/serra_angel.png` is version 1,
//! `art/serra_angel-2.png` version 2, and so on, in any image format. A
//! card's `art` points at the one it uses.

use std::path::Path;

use crate::Card;
use crate::project::{ART_DIR, slug};

/// The file extensions art can have, as the preview loads them.
pub const IMAGE_EXTENSIONS: [&str; 5] = ["png", "jpg", "jpeg", "webp", "gif"];

/// One version of a card's art.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArtVersion {
    /// 1 for the file without a suffix.
    pub number: u32,
    /// Relative to the project folder, with `/`, as `art` holds it.
    pub path: String,
}

/// A file stem's base and version: `serra_angel-2` is `("serra_angel", 2)`,
/// `serra_angel` `("serra_angel", 1)`. Only numbers from 2 count, so
/// `-1` and `-0` stay part of the name.
pub fn split_version(stem: &str) -> (&str, u32) {
    if let Some((base, number)) = stem.rsplit_once('-')
        && !base.is_empty()
        && !number.is_empty()
        && number.bytes().all(|b| b.is_ascii_digit())
        && let Ok(number) = number.parse::<u32>()
        && number >= 2
    {
        return (base, number);
    }
    (stem, 1)
}

/// Whether `path` names an image the preview can show.
pub fn is_image(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| IMAGE_EXTENSIONS.contains(&ext.to_lowercase().as_str()))
}

/// The art path a card uses, or would use: its `art`, else
/// `art/<card name>.png`.
pub fn card_art_path(card: &Card) -> String {
    match card.art.as_deref() {
        Some(art) if !art.trim().is_empty() => art.trim().to_string(),
        _ => format!("{ART_DIR}/{}.png", slug(&card.name)),
    }
}

/// `art`'s folder (as written, `""` for the project's) and its base name.
fn folder_and_base(art: &str) -> (String, String, String) {
    let path = Path::new(art);
    let folder = path
        .parent()
        .map(|dir| dir.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default();
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    let ext = path
        .extension()
        .map(|ext| ext.to_string_lossy().into_owned())
        .unwrap_or_else(|| "png".into());
    (folder, split_version(&stem).0.to_string(), ext)
}

fn join(folder: &str, file: &str) -> String {
    if folder.is_empty() {
        file.to_string()
    } else {
        format!("{folder}/{file}")
    }
}

/// Every version of the art at `art` (relative to `root`) on disk: the
/// image files in its folder whose name is its base, with or without a
/// `-<number>` suffix, by number (then name).
pub fn art_versions(root: &Path, art: &str) -> Vec<ArtVersion> {
    let (folder, base, _) = folder_and_base(art);
    let Ok(entries) = std::fs::read_dir(root.join(&folder)) else {
        return Vec::new();
    };
    let mut versions: Vec<ArtVersion> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && is_image(path))
        .filter_map(|path| {
            let stem = path.file_stem()?.to_str()?;
            let file = path.file_name()?.to_str()?;
            let (stem_base, number) = split_version(stem);
            (stem_base == base).then(|| ArtVersion {
                number,
                path: join(&folder, file),
            })
        })
        .collect();
    versions.sort_by(|a, b| (a.number, &a.path).cmp(&(b.number, &b.path)));
    versions
}

/// Where the next version of `art` goes: its base with the number after
/// the highest on disk (at least 2), in `art`'s format.
pub fn next_version_path(root: &Path, art: &str) -> String {
    let (folder, base, ext) = folder_and_base(art);
    let highest = art_versions(root, art)
        .iter()
        .map(|version| version.number)
        .max()
        .unwrap_or(1);
    join(&folder, &format!("{base}-{}.{ext}", highest + 1))
}

/// Version `number` of the art at `art`, as a file with extension `ext`:
/// `art/serra_angel.png`, 3, `png` is `art/serra_angel-3.png`.
pub fn numbered_path(art: &str, number: u32, ext: &str) -> String {
    let (folder, base, _) = folder_and_base(art);
    let file = if number <= 1 {
        format!("{base}.{ext}")
    } else {
        format!("{base}-{number}.{ext}")
    };
    join(&folder, &file)
}

/// The highest version number of the art at `art` on disk (1 if none).
pub fn highest_version(root: &Path, art: &str) -> u32 {
    art_versions(root, art)
        .iter()
        .map(|version| version.number)
        .max()
        .unwrap_or(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_the_version_suffix() {
        assert_eq!(split_version("serra_angel"), ("serra_angel", 1));
        assert_eq!(split_version("serra_angel-2"), ("serra_angel", 2));
        assert_eq!(split_version("serra_angel-12"), ("serra_angel", 12));
        assert_eq!(split_version("serra_angel-1"), ("serra_angel-1", 1));
        assert_eq!(split_version("serra-angel"), ("serra-angel", 1));
        assert_eq!(split_version("-3"), ("-3", 1));
        assert_eq!(split_version("bolt-2b"), ("bolt-2b", 1));
    }

    #[test]
    fn finds_every_version_by_number() {
        let dir = tempfile::tempdir().unwrap();
        let art = dir.path().join("art");
        std::fs::create_dir_all(&art).unwrap();
        for file in [
            "serra_angel.png",
            "serra_angel-10.png",
            "serra_angel-2.jpg",
            "serra_angel-3.WEBP",
            "serra_angel-notes.txt",
            "serra_angel-2.txt",
            "serra_angels.png",
            "shivan_dragon.png",
        ] {
            std::fs::write(art.join(file), b"").unwrap();
        }
        let versions = art_versions(dir.path(), "art/serra_angel-2.jpg");
        let found: Vec<_> = versions
            .iter()
            .map(|v| (v.number, v.path.as_str()))
            .collect();
        assert_eq!(
            found,
            [
                (1, "art/serra_angel.png"),
                (2, "art/serra_angel-2.jpg"),
                (3, "art/serra_angel-3.WEBP"),
                (10, "art/serra_angel-10.png"),
            ]
        );
        assert_eq!(art_versions(dir.path(), "art/serra_angel.png"), versions);
        assert_eq!(next_version_path(dir.path(), "art/serra_angel.png"), "art/serra_angel-11.png");
        assert_eq!(next_version_path(dir.path(), "art/shivan_dragon.png"), "art/shivan_dragon-2.png");
        assert_eq!(next_version_path(dir.path(), "art/missing.jpg"), "art/missing-2.jpg");
        assert!(art_versions(dir.path(), "nowhere/x.png").is_empty());
        assert_eq!(highest_version(dir.path(), "art/serra_angel.png"), 10);
        assert_eq!(highest_version(dir.path(), "art/missing.png"), 1);
        assert_eq!(numbered_path("art/serra_angel-2.jpg", 12, "png"), "art/serra_angel-12.png");
        assert_eq!(numbered_path("x.png", 1, "png"), "x.png");
    }

    #[test]
    fn a_card_without_art_uses_its_name() {
        let mut card = Card::named("Serra Angel");
        assert_eq!(card_art_path(&card), "art/serra_angel.png");
        card.art = Some("art/angel-2.png".into());
        assert_eq!(card_art_path(&card), "art/angel-2.png");
    }
}
