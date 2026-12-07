//! Answers whose actions block didn't parse (its JSON broken or cut off),
//! kept as they came so someone can look at what went wrong:
//! `<set>/.mtg/agent/failed/<time>.txt`, the last [`KEPT`]. The CLI
//! backends run without a session of their own (`codex --ephemeral`), so
//! this is the only copy. `.mtg/` is neither in the set's history nor
//! synced (`card::history::EXCLUDE`).

use std::path::{Path, PathBuf};

/// How many answers are kept; older ones go.
pub const KEPT: usize = 10;

/// Where they are kept.
pub fn dir(root: &Path) -> PathBuf {
    root.join(card::history::APP_DIR).join("agent").join("failed")
}

/// Writes `answer` to a new file in [`dir`] named after the time
/// (`2026-12-07_110700.txt`), and removes the oldest past [`KEPT`]; the
/// file's path.
pub fn keep(root: &Path, answer: &str) -> std::io::Result<PathBuf> {
    keep_as(root, answer, &chrono::Local::now().format("%Y-%m-%d_%H%M%S").to_string())
}

/// [`keep`], the file named `<stamp>.txt` (`<stamp>_2.txt` when that is
/// taken, which sorts after it).
fn keep_as(root: &Path, answer: &str, stamp: &str) -> std::io::Result<PathBuf> {
    let dir = dir(root);
    std::fs::create_dir_all(&dir)?;
    let mut path = dir.join(format!("{stamp}.txt"));
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("{stamp}_{n}.txt"));
        n += 1;
    }
    std::fs::write(&path, answer)?;
    prune(&dir);
    Ok(path)
}

/// Removes all but the last [`KEPT`] answers in `dir`, by name (the time).
fn prune(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut files: Vec<PathBuf> = entries
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "txt"))
        .collect();
    files.sort();
    let over = files.len().saturating_sub(KEPT);
    for path in &files[..over] {
        let _ = std::fs::remove_file(path);
    }
}

#[cfg(test)]
mod tests {
    use super::{KEPT, dir, keep, keep_as};

    #[test]
    fn an_answer_is_kept_and_only_the_last_ten() {
        let set = tempfile::tempdir().unwrap();
        let root = set.path();
        let path = keep(root, "Here.\n```actions\n{nope\n```").unwrap();
        assert!(path.starts_with(root.join(".mtg/agent/failed")), "{path:?}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "Here.\n```actions\n{nope\n```");
        std::fs::remove_file(path).unwrap();
        // The same second twice: the second after the first.
        let first = keep_as(root, "1", "2026-12-07_110700").unwrap();
        let second = keep_as(root, "2", "2026-12-07_110700").unwrap();
        assert_eq!(second.file_name().unwrap(), "2026-12-07_110700_2.txt");
        assert!(first < second);
        for minute in 10..20 {
            keep_as(root, &minute.to_string(), &format!("2026-12-07_11{minute}00")).unwrap();
        }
        let mut names: Vec<String> = std::fs::read_dir(dir(root))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names.len(), KEPT);
        assert_eq!(names.first().unwrap(), "2026-12-07_111000.txt", "the oldest went");
        assert_eq!(names.last().unwrap(), "2026-12-07_111900.txt");
    }
}
