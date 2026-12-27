//! A deck's versions through its moves. A set's files are listed by their
//! path alone; a deck moves between folders and formats, and its file is
//! renamed with it, so its History goes on with the versions it had under
//! its earlier names ([`History::names`]).
//!
//! A name is followed when the commit that brought the file there took it
//! from another ([`History::came_from`]): git's rename detection, checked
//! by what the decks hold, as every deck file starts with the same comment.
//! A file that came back from the archive goes on from where it left.

use super::*;

/// The most names of one file followed.
const MAX_NAMES: usize = 24;

/// A name a file had, and the newest commit it had it at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Named {
    pub(super) file: String,
    pub(super) at: String,
}

/// Whether the versions of `file` (relative to the repository) are followed
/// through its names: a deck's.
pub(super) fn is_followed(file: &str) -> bool {
    // In the Play library's own history, from before each collection had one.
    let folder = file.strip_prefix("collections/").or_else(|| file.strip_prefix("formats/"));
    let inside = folder.and_then(|rest| rest.split_once('/')).map_or(file, |(_, rest)| rest);
    inside.strip_prefix(crate::decks::DIR).is_some_and(|rest| rest.starts_with('/')) && file.ends_with(".toml")
}

/// `file` alone, whatever git would read in its name.
pub(super) fn literal(file: &str) -> String {
    format!(":(literal){file}")
}

/// What tells two versions of a deck are one: the lines that say
/// something of it (`"4 SWE:shock",`, `mountain = 8`), not the comment and
/// the tables every deck has, nor its name.
fn own_lines(text: &str) -> Vec<&str> {
    let own = |line: &&str| {
        !line.starts_with(['#', '['])
            && !line.starts_with("name")
            && line.contains(|c: char| c == '"' || c.is_ascii_digit())
    };
    text.lines().map(str::trim).filter(own).collect()
}

fn alike(old: &str, new: &str) -> bool {
    let (old, mut new) = (own_lines(old), own_lines(new));
    let most = old.len().max(new.len());
    let mut same = 0;
    for line in old {
        if let Some(at) = new.iter().position(|other| *other == line) {
            new.swap_remove(at);
            same += 1;
        }
    }
    same * 2 >= most
}

impl History {
    /// The names `file` has had, now first; its own alone unless it is
    /// followed ([`is_followed`]).
    pub(super) fn names(&self, file: &str) -> anyhow::Result<Vec<Named>> {
        let mut names = vec![Named { file: file.to_owned(), at: "HEAD".to_owned() }];
        while is_followed(file) && names.len() < MAX_NAMES {
            let last = &names[names.len() - 1];
            match self.came_from(&last.file, &last.at)? {
                Some(earlier) if !names.contains(&earlier) => names.push(earlier),
                _ => break,
            }
        }
        Ok(names)
    }

    /// [`Self::names`], each with the newest commit it had that name at.
    pub(crate) fn names_of(&self, file: &str) -> anyhow::Result<Vec<(String, String)>> {
        Ok(self.names(file)?.into_iter().map(|named| (named.file, named.at)).collect())
    }

    /// The contents of the blobs `ids`, read in one git run.
    pub(crate) fn blobs(&self, ids: &[String]) -> anyhow::Result<std::collections::HashMap<String, Vec<u8>>> {
        let out = self.cat_file_batch(ids.iter().map(|id| format!("{id}\n")).collect())?;
        let mut rest = out.as_slice();
        let mut found = std::collections::HashMap::new();
        while let Some(end) = rest.iter().position(|&byte| byte == b'\n') {
            // "<id> blob <size>", the contents and a newline.
            let header = String::from_utf8_lossy(&rest[..end]).into_owned();
            let [id, "blob", size] = header.split(' ').collect::<Vec<_>>()[..] else { bail!("no version {header}") };
            let (from, size) = (end + 1, size.parse::<usize>()?);
            let bytes = rest.get(from..from + size).context("a version cut short")?;
            found.insert(id.to_owned(), bytes.to_vec());
            rest = rest.get(from + size + 1..).unwrap_or_default();
        }
        Ok(found)
    }

    /// What `file`, as of the commit `at`, was called before the commit
    /// that brought it there; `None` for a file made there.
    fn came_from(&self, file: &str, at: &str) -> anyhow::Result<Option<Named>> {
        let path = literal(file);
        let mut at = at.to_owned();
        // Once through for each time it was away in the archive.
        for _ in 0..MAX_NAMES {
            let last = |filter: &str| {
                self.log_output(&["log", "-n1", "--no-renames", filter, "--format=%H %P", &at, "--", &path])
            };
            let added = last("--diff-filter=A")?;
            let ids: Vec<&str> = added.split_whitespace().collect();
            let [commit, parent] = ids[..] else { return Ok(None) };
            let renames =
                self.git(&["diff-tree", "-r", "-z", "-M40%", "--diff-filter=R", "--name-status", parent, commit])?;
            let mut fields = renames.split('\0').filter(|field| !field.is_empty());
            while let (Some(status), Some(from), Some(to)) = (fields.next(), fields.next(), fields.next()) {
                if to != file || !is_followed(from) {
                    continue;
                }
                let text = |id: &str, file: &str| {
                    self.file_at(id, file).ok().flatten().map(|b| String::from_utf8_lossy(&b).into_owned())
                };
                let same = status == "R100"
                    || matches!((text(parent, from), text(commit, to)), (Some(old), Some(new)) if alike(&old, &new));
                if same {
                    return Ok(Some(Named { file: from.to_owned(), at: parent.to_owned() }));
                }
            }
            // Back from the archive as it went: on from there.
            let gone = self.log_output(&[
                "log",
                "-n1",
                "--no-renames",
                "--diff-filter=D",
                "--format=%H %P",
                parent,
                "--",
                &path,
            ])?;
            let ids: Vec<&str> = gone.split_whitespace().collect();
            let [_, before] = ids[..] else { return Ok(None) };
            if self.file_at(before, file)? != self.file_at(commit, file)? {
                return Ok(None);
            }
            at = before.to_owned();
        }
        Ok(None)
    }

    /// [`Self::file_log`] and [`Self::file_count`] of `file` through the
    /// names it has had.
    pub(super) fn followed_versions(&self, file: &str, limit: usize, me: Option<&str>) -> anyhow::Result<FileVersions> {
        let mut out = FileVersions::default();
        for named in self.names(file)? {
            let path = literal(&named.file);
            let left = limit.saturating_sub(out.log.len());
            if left > 0 {
                let args = [format!("-n{left}"), format!("--format=%x1e{}", &LOG_FORMAT["--format=".len()..])];
                let log = self.log_output(&["log", &args[0], &args[1], &named.at, "--", &path])?;
                let entries = log.split('\u{1e}').filter_map(|record| parse_entry(record.trim_end_matches('\n'), me));
                out.log.extend(entries);
            }
            let count = self.log_output(&["rev-list", "--count", &named.at, "--", &path])?;
            out.count += count.trim().parse::<usize>().unwrap_or(0);
        }
        Ok(out)
    }

    /// `file` as its version `id` ([`Self::file_versions`]) has it, under
    /// the name it had then.
    pub fn version_at(&self, id: &str, file: &str) -> anyhow::Result<Option<Vec<u8>>> {
        if is_followed(file) {
            for named in self.names(file)? {
                // The commit is a version under the name it changed.
                let own = self.log_output(&["log", "-n1", "--format=%H", id, "--", &literal(&named.file)])?;
                if own.trim() == id
                    && let Some(bytes) = self.file_at(id, &named.file)?
                {
                    return Ok(Some(bytes));
                }
            }
        }
        self.file_at(id, file)
    }
}

#[cfg(test)]
#[path = "followed_tests.rs"]
mod tests;
