//! The versions of the files open in card tabs ([`History::file_versions`]),
//! kept between reads: each file's `git log` and count cost two git runs,
//! and the app lists every open tab's again whenever a tab opens or the
//! history gets a commit. A file's are read again only when the history
//! may have changed them: the commits since the last read touched it, or
//! the history didn't just get commits on top (a merge, moved back,
//! rewritten), which reads every file again.

use std::collections::{HashMap, HashSet};

use super::{Entry, History};

/// A file's versions as a card tab lists them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileVersions {
    /// Newest first, as many as asked for.
    pub log: Vec<Entry>,
    /// How many there are in all.
    pub count: usize,
}

/// The files' versions as last read, and the history they were read from.
#[derive(Clone, Debug, Default)]
pub struct FileLogs {
    /// The commit the history was at, `None` before its first.
    head: Option<String>,
    /// Who "you" were ([`History::me`]): entries are marked by it.
    me: Option<String>,
    /// Each file's versions, by how many were asked for.
    files: HashMap<String, (usize, FileVersions)>,
    /// How many times a file's versions were read from git.
    reads: usize,
}

impl FileLogs {
    /// How many times a file's versions were read from git rather than
    /// kept: for tests that what can't have changed isn't read again.
    pub fn reads(&self) -> usize {
        self.reads
    }
}

impl History {
    /// The commit the history is at; `None` before its first.
    pub fn head(&self) -> anyhow::Result<Option<String>> {
        let out = self.run(&["rev-parse", "-q", "--verify", "HEAD"])?;
        Ok(out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string()))
    }

    /// Each of `files` (relative to the set, with how many versions to
    /// list) as [`Self::file_log`] and [`Self::file_count`] read them, from
    /// `logs` where they can't have changed since; `logs` keeps what was read.
    pub fn file_versions(&self, logs: &mut FileLogs, files: &[(String, usize)]) -> Vec<FileVersions> {
        let head = self.head().ok();
        let known = head.is_some();
        let me = self.me();
        match head {
            Some(head) if head == logs.head && me == logs.me => {}
            Some(head) => {
                let touched = match (&logs.head, &head) {
                    (Some(old), Some(new)) if me == logs.me => self.touched_since(old, new),
                    _ => None,
                };
                match touched {
                    Some(touched) => logs.files.retain(|file, _| !touched.contains(file)),
                    None => logs.files.clear(),
                }
                logs.head = head;
                logs.me = me.clone();
            }
            // Not known: read each and keep nothing.
            None => {
                logs.head = None;
                logs.files.clear();
            }
        }
        files
            .iter()
            .map(|(file, limit)| {
                if let Some((kept, versions)) = logs.files.get(file)
                    && kept == limit
                {
                    return versions.clone();
                }
                logs.reads += 1;
                // A deck's, through the names it has had: those from before
                // stay as they are, as the commits do.
                let followed = super::followed::is_followed(file);
                let (read, versions) = match followed {
                    true => {
                        let versions = self.followed_versions(file, *limit, me.as_deref());
                        (versions.is_ok(), versions.unwrap_or_default())
                    }
                    false => {
                        let log = self.file_log_as(file, 0, *limit, me.as_deref());
                        let count = self.file_count(file);
                        let read = log.is_ok() && count.is_ok();
                        (read, FileVersions { log: log.unwrap_or_default(), count: count.unwrap_or_default() })
                    }
                };
                // A pathspec with wildcards matches other files' commits too.
                let own = followed || !file.contains(['*', '?', '[', '\\']) && !file.starts_with(':');
                if known && read && own {
                    logs.files.insert(file.clone(), (*limit, versions.clone()));
                }
                versions
            })
            .collect()
    }

    /// The files the commits from `old` to `new` changed, when they are a
    /// line of commits of one parent each on top of `old`; `None` when
    /// they aren't (or git fails), so every file may have changed.
    fn touched_since(&self, old: &str, new: &str) -> Option<HashSet<String>> {
        let range = format!("{old}..{new}");
        let out = self
            .git(&["log", "--topo-order", "--format=%x1e%H %P", "--name-only", "--no-renames", "-z", &range, "--"])
            .ok()?;
        let mut expected = new;
        let mut touched = HashSet::new();
        for record in out.split('\u{1e}').filter(|record| !record.is_empty()) {
            let mut fields = record.split('\0');
            let ids: Vec<&str> = fields.next()?.split(' ').collect();
            let [id, parent] = ids[..] else { return None };
            if id != expected {
                return None;
            }
            expected = parent;
            touched.extend(
                fields.map(|name| name.trim_start_matches('\n')).filter(|name| !name.is_empty()).map(String::from),
            );
        }
        (expected == old && expected != new).then_some(touched)
    }
}

#[cfg(test)]
#[path = "versions_tests.rs"]
mod tests;
