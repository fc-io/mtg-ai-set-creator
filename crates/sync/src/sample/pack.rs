//! Zipping a set for download and unpacking it again. The zip holds the
//! set's files at its top (no enclosing folder), sorted, with a fixed
//! date, so the same files make the same zip byte for byte. Left out: the
//! app's own `.mtg/` (history, caches, archive), `export/`, `.git`, and
//! `.DS_Store` and `*.partial` anywhere.

use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};

use anyhow::{Context as _, bail};
use sha2::{Digest as _, Sha256};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipArchive, ZipWriter};

use super::Manifest;

/// Top-level folders that stay out of the zip.
const SKIPPED_DIRS: &[&str] = &[".mtg", "export", ".git"];

fn skipped(rel: &Path) -> bool {
    let top = rel.components().next().and_then(|part| part.as_os_str().to_str()).unwrap_or_default();
    let name = rel.file_name().and_then(|name| name.to_str()).unwrap_or_default();
    SKIPPED_DIRS.contains(&top) || name == ".DS_Store" || name.ends_with(".partial")
}

/// The set's files that go in the zip, relative to `root`, sorted, with
/// `/` between folders.
pub fn files(root: &Path) -> anyhow::Result<Vec<String>> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) -> anyhow::Result<()> {
        for entry in std::fs::read_dir(dir).with_context(|| format!("couldn't read {}", dir.display()))? {
            let path = entry?.path();
            let rel = path.strip_prefix(root).expect("under the root");
            if skipped(rel) {
                continue;
            }
            if path.is_dir() {
                walk(root, &path, out)?;
            } else if path.is_file() {
                let parts: Vec<String> =
                    rel.components().map(|part| part.as_os_str().to_string_lossy().into_owned()).collect();
                out.push(parts.join("/"));
            }
        }
        Ok(())
    }
    if !root.join("set.toml").is_file() {
        bail!("{} isn't a set (no set.toml)", root.display());
    }
    let mut out = Vec::new();
    walk(root, root, &mut out)?;
    out.sort();
    Ok(out)
}

/// Images are already compressed: they go in stored.
fn method(name: &str) -> CompressionMethod {
    let lower = name.to_ascii_lowercase();
    if [".png", ".jpg", ".jpeg", ".webp", ".gif", ".ttf", ".otf"].iter().any(|ext| lower.ends_with(ext)) {
        CompressionMethod::Stored
    } else {
        CompressionMethod::Deflated
    }
}

/// A file's SHA-256, hex.
pub fn sha256_file(path: &Path) -> anyhow::Result<String> {
    let mut file = std::fs::File::open(path).with_context(|| format!("couldn't open {}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0; 1 << 16];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex(&hasher.finalize()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub(super) fn set_field(root: &Path, key: &str) -> String {
    std::fs::read_to_string(root.join("set.toml"))
        .ok()
        .and_then(|text| text.parse::<toml::Table>().ok())
        .and_then(|table| table.get(key).and_then(|value| value.as_str()).map(String::from))
        .unwrap_or_default()
}

/// Zips the set at `root` into `out_dir` as version `version`: the zip
/// and its manifest ([`super::zip_name`], [`super::manifest_name`]).
pub fn pack(root: &Path, out_dir: &Path, version: u32) -> anyhow::Result<(PathBuf, Manifest)> {
    let names = files(root)?;
    std::fs::create_dir_all(out_dir)?;
    let zip_path = out_dir.join(super::zip_name(version));
    let partial = zip_path.with_extension("zip.partial");
    let mut zip = ZipWriter::new(std::fs::File::create(&partial)?);
    let mut content = Sha256::new();
    for name in &names {
        let bytes = std::fs::read(root.join(name)).with_context(|| format!("couldn't read {name}"))?;
        content.update(name.as_bytes());
        content.update([0]);
        content.update((bytes.len() as u64).to_le_bytes());
        content.update(&bytes);
        let options = SimpleFileOptions::default()
            .compression_method(method(name))
            .last_modified_time(DateTime::default())
            .unix_permissions(0o644);
        zip.start_file(name.as_str(), options)?;
        zip.write_all(&bytes)?;
    }
    zip.finish()?.sync_all()?;
    std::fs::rename(&partial, &zip_path)?;
    let manifest = Manifest {
        set_code: set_field(root, "code"),
        set_name: set_field(root, "name"),
        version,
        files: names.len(),
        size: std::fs::metadata(&zip_path)?.len(),
        sha256: sha256_file(&zip_path)?,
        content_sha256: hex(&content.finalize()),
    };
    manifest.write(&out_dir.join(super::manifest_name(version)))?;
    Ok((zip_path, manifest))
}

/// Checks a downloaded zip against its manifest.
pub fn verify(zip: &Path, manifest: &Manifest) -> anyhow::Result<()> {
    let sha = sha256_file(zip)?;
    if sha != manifest.sha256 {
        bail!("the sample set download is damaged (its checksum doesn't match): try again");
    }
    Ok(())
}

/// Unpacks the zip into `dest`, which must not exist yet: into a
/// `.partial` folder beside it first, renamed once whole. Returns how
/// many files it wrote.
pub fn unpack(zip: &Path, dest: &Path) -> anyhow::Result<usize> {
    if dest.exists() {
        bail!("{} is already there", dest.display());
    }
    let file = std::fs::File::open(zip).with_context(|| format!("couldn't open {}", zip.display()))?;
    let mut archive = ZipArchive::new(file).context("the sample set download isn't a zip")?;
    let name = dest.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let partial = dest.with_file_name(format!("{name}.partial"));
    if partial.exists() {
        std::fs::remove_dir_all(&partial)?;
    }
    std::fs::create_dir_all(&partial)?;
    let mut written = 0;
    for ix in 0..archive.len() {
        let mut entry = archive.by_index(ix)?;
        let Some(rel) = entry.enclosed_name() else {
            bail!("the sample set zip has an unsafe path in it");
        };
        let out = partial.join(rel);
        if entry.is_dir() {
            std::fs::create_dir_all(&out)?;
            continue;
        }
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut file = std::fs::File::create(&out).with_context(|| format!("couldn't write {}", out.display()))?;
        std::io::copy(&mut entry, &mut file)?;
        written += 1;
    }
    if !partial.join("set.toml").is_file() {
        std::fs::remove_dir_all(&partial).ok();
        bail!("the sample set zip holds no set.toml");
    }
    std::fs::rename(&partial, dest).with_context(|| format!("couldn't make {}", dest.display()))?;
    Ok(written)
}
