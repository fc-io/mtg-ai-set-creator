//! Replacing a library file only when nobody changed it since it was read.
//! Two apps (the installed one and a dev build) share the library and hold
//! no lock on it, so a write that merges or checks what it read
//! ([`super::Library::save_sets`], [`super::Library::save_deck_checked`])
//! first looks again: when the file's content is no longer what was read,
//! the write is left undone and the caller reads and merges again.
//!
//! Without a lock a sliver of a race remains: another app may replace the
//! file between the last look and the rename. Both writes are then whole
//! files, never a mix, and the next read shows which one won.

use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::{Context as _, Result};

/// How many times a write reads and merges again when another app keeps
/// writing the file meanwhile.
pub(super) const TRIES: usize = 5;

/// How a library file looked when read: `None` when it wasn't there, else
/// a hash of its kind and content (at most `max` + 1 bytes of it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Fingerprint(Option<u64>);

impl Fingerprint {
    pub(super) fn of(file: &Path, max: u64) -> Fingerprint {
        let Ok(meta) = file.symlink_metadata() else { return Fingerprint(None) };
        let mut hasher = DefaultHasher::new();
        (meta.is_file(), meta.is_symlink(), meta.len()).hash(&mut hasher);
        if meta.is_file() {
            let mut bytes = Vec::new();
            let read = std::fs::File::open(file).and_then(|f| f.take(max + 1).read_to_end(&mut bytes));
            (read.is_ok(), bytes).hash(&mut hasher);
        }
        Fingerprint(Some(hasher.finish()))
    }

    pub(super) fn exists(self) -> bool {
        self.0.is_some()
    }
}

/// A temporary file beside `file` that no other writer (in this app or
/// another) uses: `.sets.toml.<pid>-<n>.partial`, which the history never
/// records.
fn temporary(file: &Path) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let name = file.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    file.with_file_name(format!(".{name}.{}-{n}.partial", std::process::id()))
}

/// Writes `text` to `file` in one step, if `file` still looks as `before`
/// (`max` as for [`Fingerprint::of`]); whether it wrote.
pub(super) fn replace_if_unchanged(file: &Path, before: Fingerprint, max: u64, text: &str) -> Result<bool> {
    let tmp = temporary(file);
    let result = (|| -> std::io::Result<bool> {
        let mut out = std::fs::File::create_new(&tmp)?;
        out.write_all(text.as_bytes())?;
        out.sync_all()?;
        drop(out);
        if Fingerprint::of(file, max) != before {
            return Ok(false);
        }
        std::fs::rename(&tmp, file)?;
        Ok(true)
    })();
    if !matches!(result, Ok(true)) {
        std::fs::remove_file(&tmp).ok();
    }
    result.with_context(|| format!("Can't write {}", file.display()))
}
