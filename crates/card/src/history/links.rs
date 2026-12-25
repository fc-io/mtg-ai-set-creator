//! How a shared set's history stages and commits links. Every command on a
//! shared set's repository pins `core.symlinks=false` (`crate::git::
//! SHARED_PINS`), so git writes no link into the set's folder: a link in
//! the repository is a small text file there holding where it points. But
//! with that setting, git records a regular file at a path the index has as
//! a link as a link still, with the file's bytes as its target: a
//! placeholder rewritten as a page, or a real link the app saved over in an
//! older clone, would go to GitHub as a link to "# Readme\n\nA real page…",
//! and every plain clone of it would break (a long target can't be made:
//! "File name too long").
//!
//! So the history stages and commits with `core.symlinks=true` ([`STAGING`]):
//! a real link is recorded as a link and a file as a file, as git does
//! without the pin. And what would then be taken for a change but isn't, a
//! placeholder holding exactly its link's target, is left out of every
//! staging and commit ([`History::unchanged_placeholders`]): it stays the
//! link it stands for. Anything else in its place is the person's change,
//! recorded as what it is: a file (any other bytes, a line end added
//! included: nobody edits a link by typing into a text file), a link
//! elsewhere, a folder. `git status` keeps the pin, so an unchanged
//! placeholder reads as no change and an edited one as a change.

use std::path::Path;

/// What a shared set's history stages and commits with ([`self`]).
pub(super) const STAGING: [&str; 2] = ["-c", "core.symlinks=true"];

impl super::History {
    /// The paths the index has as links (`120000`) whose path in the set's
    /// folder is a regular file holding exactly the link's target: a
    /// placeholder git wrote under `core.symlinks=false`, unchanged. None
    /// outside a shared set, whose history writes no placeholder.
    pub(super) fn unchanged_placeholders(&self) -> anyhow::Result<Vec<String>> {
        if !self.shared {
            return Ok(Vec::new());
        }
        // `<mode> <oid> <stage>\t<path>` each.
        let listed = self.git(&["ls-files", "-s", "-z"])?;
        let links: Vec<(&str, &str)> = listed
            .split('\0')
            .filter_map(|entry| {
                let (meta, path) = entry.split_once('\t')?;
                let mut parts = meta.split(' ');
                (parts.next()? == "120000").then_some((parts.next()?, path))
            })
            .filter(|(_, path)| is_regular_file(&self.root.join(path)))
            .collect();
        if links.is_empty() {
            return Ok(Vec::new());
        }
        let ids: String = links.iter().map(|(oid, _)| format!("{oid}\n")).collect();
        let targets = self.run_input(&["cat-file", "--batch"], Some(ids.into_bytes()))?;
        let targets = parse_batch(&targets.stdout);
        Ok(links
            .into_iter()
            .filter(|(oid, path)| {
                let on_disk = std::fs::read(self.root.join(path)).ok();
                targets.get(*oid).is_some_and(|target| on_disk.as_deref() == Some(target.as_slice()))
            })
            .map(|(_, path)| path.to_string())
            .collect())
    }
}

/// Whether `path` is a regular file, not a link to one.
fn is_regular_file(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|meta| meta.is_file())
}

/// The blobs of `git cat-file --batch`'s output, by id.
fn parse_batch(mut out: &[u8]) -> std::collections::HashMap<String, Vec<u8>> {
    let mut found = std::collections::HashMap::new();
    // "<oid> <type> <size>\n<bytes>\n" each, or "<oid> missing\n".
    while let Some(end) = out.iter().position(|&byte| byte == b'\n') {
        let header = String::from_utf8_lossy(&out[..end]).into_owned();
        out = &out[end + 1..];
        let mut parts = header.split(' ');
        let (Some(oid), Some(kind), Some(size)) = (parts.next(), parts.next(), parts.next()) else { continue };
        let Ok(size) = size.parse::<usize>() else { break };
        let Some(bytes) = out.get(..size) else { break };
        if kind == "blob" {
            found.insert(oid.to_string(), bytes.to_vec());
        }
        out = out.get(size + 1..).unwrap_or_default();
    }
    found
}

#[cfg(all(test, unix))]
mod tests {
    use crate::history::History;
    use std::fs;
    use std::os::unix::fs::symlink;
    use std::path::Path;

    /// A shared set whose history records `lore/readme.md` and
    /// `lore/same.md` as links to `world.md`, both then turned into the
    /// placeholders a pinned checkout writes.
    fn set_with_placeholders(dir: &Path) -> History {
        let root = dir.join("set");
        fs::create_dir_all(root.join("lore")).unwrap();
        fs::write(root.join("set.toml"), "name = \"A\"\n").unwrap();
        fs::write(root.join("lore/world.md"), "# World\n").unwrap();
        for args in [&["init", "-q", "--initial-branch=main"][..], &["config", "mtg.sync", "true"]] {
            let output = crate::git::command().current_dir(&root).args(args).output().unwrap();
            assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        }
        for name in ["readme.md", "same.md"] {
            symlink("world.md", root.join("lore").join(name)).unwrap();
        }
        let history = History::open(&root).unwrap();
        history.commit("Links").unwrap().unwrap();
        for name in ["readme.md", "same.md"] {
            fs::remove_file(root.join("lore").join(name)).unwrap();
            fs::write(root.join("lore").join(name), "world.md").unwrap();
        }
        history
    }

    fn mode(history: &History, path: &str) -> String {
        let out = history.git(&["ls-tree", "HEAD", "--", path]).unwrap();
        out.split(' ').next().unwrap_or_default().to_string()
    }

    /// Through the history's own commits (every edit's, and one file's):
    /// an unchanged placeholder is no change and stays a link; a rewritten
    /// one is committed as a file; neither commit records a link holding a
    /// file's bytes.
    #[test]
    fn a_rewritten_placeholder_is_committed_as_a_file_and_an_unchanged_one_as_its_link() {
        let dir = tempfile::tempdir().unwrap();
        let history = set_with_placeholders(dir.path());
        let root = history.root().to_path_buf();
        assert_eq!(history.changed_files().unwrap(), Vec::<String>::new(), "placeholders are no change");
        assert_eq!(history.commit("Nothing").unwrap(), None);
        assert_eq!(history.commit_files("Nothing", &["lore/same.md".into()]).unwrap(), None);
        assert_eq!(history.commit_files("Nothing", &["lore".into()]).unwrap(), None);
        fs::write(root.join("lore/readme.md"), "# Readme\n\nA real page.\n").unwrap();
        assert_eq!(history.changed_files().unwrap(), ["lore/readme.md"]);
        history.commit_files("Edit", &["lore".into()]).unwrap().unwrap();
        assert_eq!(mode(&history, "lore/readme.md"), "100644");
        assert_eq!(mode(&history, "lore/same.md"), "120000");
        fs::write(root.join("lore/same.md"), "a\0b").unwrap();
        history.commit("Edit").unwrap().unwrap();
        assert_eq!(mode(&history, "lore/same.md"), "100644");
        assert_eq!(history.git(&["show", "HEAD:lore/same.md"]).unwrap(), "a\0b");
        assert_eq!(history.changed_files().unwrap(), Vec::<String>::new());
    }
}
