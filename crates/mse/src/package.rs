//! A `.mse-set` package: a zip holding the `set` file and the files it
//! names (card images `image1`, `image2`, …, the set symbol), or, as MSE
//! can also save it, a folder of the same files.

use std::collections::BTreeMap;
use std::io::{Read as _, Write as _};
use std::path::Path;

use anyhow::{Context as _, bail};

use crate::tree::{self, Entry};

/// The file in the package that holds the set.
pub const SET_FILE: &str = "set";

/// A package read into memory.
#[derive(Clone, Debug, Default)]
pub struct Package {
    /// The `set` file's entries, with any top-level `include_file:` (MSE
    /// 0.3's card files) read in its place.
    pub set: Vec<Entry>,
    /// Every other file, by its name in the package.
    pub files: BTreeMap<String, Vec<u8>>,
}

impl Package {
    /// Reads a `.mse-set` zip, or a folder saved by MSE.
    pub fn read(path: &Path) -> anyhow::Result<Package> {
        let mut files = BTreeMap::new();
        if path.is_dir() {
            for entry in std::fs::read_dir(path)? {
                let entry = entry?;
                if entry.file_type()?.is_file() {
                    files.insert(entry.file_name().to_string_lossy().into_owned(), std::fs::read(entry.path())?);
                }
            }
        } else {
            let file = std::fs::File::open(path).with_context(|| format!("can't open {}", path.display()))?;
            let mut zip = zip::ZipArchive::new(file).context("not a .mse-set (zip) file")?;
            for ix in 0..zip.len() {
                let mut entry = zip.by_index(ix)?;
                if entry.is_dir() {
                    continue;
                }
                let name = entry.name()?.trim_start_matches("./").to_string();
                let mut bytes = Vec::with_capacity(entry.size() as usize);
                entry.read_to_end(&mut bytes)?;
                files.insert(name, bytes);
            }
        }
        Self::from_files(files)
    }

    /// A package of `files`, one of them `set`.
    pub fn from_files(mut files: BTreeMap<String, Vec<u8>>) -> anyhow::Result<Package> {
        let Some(bytes) = files.remove(SET_FILE) else {
            bail!("no `set` file in the package: not a Magic Set Editor set");
        };
        let text = String::from_utf8_lossy(&bytes);
        let mut set = Vec::new();
        for entry in tree::parse(&text) {
            if entry.key == "include_file" {
                let included = files.get(entry.value.trim()).map(|bytes| tree::parse(&String::from_utf8_lossy(bytes)));
                set.extend(included.unwrap_or_default());
            } else {
                set.push(entry);
            }
        }
        Ok(Package { set, files })
    }

    /// The `game:` the set is for (`magic`).
    pub fn game(&self) -> &str {
        tree::get(&self.set, "game").map_or("", |entry| entry.value.trim())
    }

    /// The `card:` blocks, in order.
    pub fn cards(&self) -> impl Iterator<Item = &Entry> {
        self.set.iter().filter(|entry| entry.key == "card")
    }
}

/// Writes a `.mse-set` zip: `set` first, then `files` in order, deflated,
/// but for images that are compressed already ([`compressed`]), which are
/// stored: deflate gained 0.2% on the sample set's art and took most of
/// the export's time.
pub fn write_zip(path: &Path, set: &str, files: &[(String, Vec<u8>)]) -> anyhow::Result<()> {
    // Through a new temporary file renamed into place, never through a
    // link at the export's name or beside it.
    card::project::atomic_write_with(path, |file| -> anyhow::Result<()> {
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .last_modified_time(zip::DateTime::default());
        let stored = options.compression_method(zip::CompressionMethod::Stored);
        zip.start_file(SET_FILE, options)?;
        zip.write_all(set.as_bytes())?;
        for (name, bytes) in files {
            zip.start_file(name.as_str(), if compressed(bytes) { stored } else { options })?;
            zip.write_all(bytes)?;
        }
        zip.finish()?;
        Ok(())
    })
}

/// Whether `bytes` are a JPEG, PNG, GIF or WebP image, which deflate
/// can't make smaller.
fn compressed(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0xFF, 0xD8, 0xFF])
        || bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        || bytes.starts_with(b"GIF8")
        || (bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A link beside the export, at the temporary name it once used, to a
    /// file outside: never written through.
    #[cfg(unix)]
    #[test]
    fn an_export_never_writes_through_a_link_beside_it() {
        let dir = tempfile::tempdir().unwrap();
        let (path, outside) = (dir.path().join("export/out.mse-set"), dir.path().join("outside.txt"));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&outside, "someone else's").unwrap();
        std::os::unix::fs::symlink(&outside, dir.path().join("export/.out.mse-set.tmp")).unwrap();
        write_zip(&path, "mse_version: 2.0.2\ngame: magic\n", &[]).unwrap();
        assert_eq!(std::fs::read_to_string(&outside).unwrap(), "someone else's");
        assert_eq!(Package::read(&path).unwrap().game(), "magic");
    }

    /// Images go in stored, everything else deflated, and every file reads
    /// back as written.
    #[test]
    fn images_are_stored_and_the_rest_deflated() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("out.mse-set");
        let png = [&b"\x89PNG\r\n\x1a\n"[..], &[3; 64]].concat();
        let mut webp = b"RIFF\0\0\0\0WEBPVP8 ".to_vec();
        webp.extend([0; 40]);
        let files = vec![
            ("image1".to_string(), [&[0xFF, 0xD8, 0xFF, 0xE0][..], &[1; 64]].concat()),
            ("image2".to_string(), png),
            ("image3".to_string(), [&b"GIF89a"[..], &[2; 64]].concat()),
            ("image4".to_string(), webp),
            ("symbol1.mse-symbol".to_string(), "mse_version: 0.3.8\n".repeat(20).into_bytes()),
            ("riff".to_string(), b"RIFF\0\0\0\0WAVEfmt ".repeat(8)),
        ];
        let set = "mse_version: 2.0.2\ngame: magic\n";
        write_zip(&path, set, &files).unwrap();

        let mut zip = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
        let method = |zip: &mut zip::ZipArchive<std::fs::File>, name: &str| zip.by_name(name).unwrap().compression();
        assert_eq!(method(&mut zip, SET_FILE), zip::CompressionMethod::Deflated);
        for name in ["image1", "image2", "image3", "image4"] {
            assert_eq!(method(&mut zip, name), zip::CompressionMethod::Stored, "{name}");
        }
        for name in ["symbol1.mse-symbol", "riff"] {
            assert_eq!(method(&mut zip, name), zip::CompressionMethod::Deflated, "{name}");
        }
        let package = Package::read(&path).unwrap();
        assert_eq!(package.game(), "magic");
        assert_eq!(package.files.len(), files.len());
        for (name, bytes) in &files {
            assert!(package.files[name] == *bytes, "{name}");
        }
    }
}
