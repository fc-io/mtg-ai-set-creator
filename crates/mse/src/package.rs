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

/// Writes a `.mse-set` zip: `set` first, then `files` in order, deflated.
pub fn write_zip(path: &Path, set: &str, files: &[(String, Vec<u8>)]) -> anyhow::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = path.with_file_name(format!(".{name}.tmp"));
    {
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&tmp)?);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .last_modified_time(zip::DateTime::default());
        zip.start_file(SET_FILE, options)?;
        zip.write_all(set.as_bytes())?;
        for (name, bytes) in files {
            zip.start_file(name.as_str(), options)?;
            zip.write_all(bytes)?;
        }
        zip.finish()?;
    }
    std::fs::rename(&tmp, path)?;
    Ok(())
}
