//! New sets in the default sets folder, and File ▸ Duplicate Set…
//! (`docs/features.md`, "Sets"): the folder a new set gets from its name
//! ([`folder_for`], "Draft Night 2" when "Draft Night" is taken), the
//! set's content copied without what belongs to the original's machine or
//! history ([`copy_content`]) and the copy named in its `set.toml`
//! ([`rename`]). Sharing the copy on GitHub is `sync::setup::share_duplicate`.

use std::path::{Path, PathBuf};

use crate::set_edit::{self, SetField};

/// What a duplicate leaves out, at the top of the set's folder: the git
/// repository of a shared set, the app's own folder (the private history,
/// session, caches and archive), exports, and the review threads (the
/// original's conversation, by its people; the cards keep their flags and
/// notes).
pub const DROPPED: [&str; 4] = [".git", crate::history::APP_DIR, "export", crate::reviews::DIR];

/// Files left out anywhere in the folder: the system's and unfinished
/// downloads.
fn junk(name: &str) -> bool {
    matches!(name, ".DS_Store" | "Thumbs.db") || name.ends_with(".partial")
}

/// A folder name for a set called `name`: characters that can't be in a
/// file name on some system become `-`; "My Set" if nothing is left.
pub fn folder_name(name: &str) -> String {
    let cleaned: String =
        name.trim().chars().map(|c| if c.is_control() || r#"/\:*?"<>|"#.contains(c) { '-' } else { c }).collect();
    let cleaned = cleaned.trim().trim_end_matches('.').trim();
    if cleaned.is_empty() { "My Set".into() } else { cleaned.into() }
}

/// `parent/<name>`, or `<name> 2`, `<name> 3`… if that's taken.
pub fn free_folder(parent: &Path, name: &str) -> PathBuf {
    let first = parent.join(name);
    if !first.exists() {
        return first;
    }
    (2..).map(|n| parent.join(format!("{name} {n}"))).find(|path| !path.exists()).expect("some number is free")
}

/// Where a new set called `name` goes in `parent` (the sets folder).
pub fn folder_for(parent: &Path, name: &str) -> PathBuf {
    free_folder(parent, &folder_name(name))
}

/// A link in the original set, and the link the copy has in its place
/// ([`copy_content`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CopiedLink {
    /// Its path in the set, with `/`.
    pub rel: String,
    /// Where the copy's link points.
    pub target: PathBuf,
    /// Whether that is outside the copy: a folder (or file) the copy
    /// shares with the original, which the copy's bar asks about.
    pub outside: bool,
    /// Whether what it points at is there now.
    pub there: bool,
    /// Why the copy has no link there, when it couldn't be made (on
    /// Windows, making one may need rights the person doesn't have).
    pub failed: Option<String>,
}

/// Copies the set at `from` into `to` (missing or empty), leaving out
/// [`DROPPED`] and junk files. The cards, art, template, lore, keywords,
/// print runs, boosters, goals and art styles all come along.
///
/// A link is made again, nothing behind it copied: one leading out of the
/// set points where the original's really leads, so the copy shares that
/// folder with the original, and its bar asks about it as about any link
/// out (an allowance is for the original's folder, not the copy's). With
/// the original link's own text when that leads to the same place from the
/// copy (a relative link, the copy beside the original), else by the
/// absolute path (no home folder's name written into a copy that needn't
/// have it); one leading nowhere now points where the original's would
/// lead, likewise; one inside the set leads to the same place in the copy. The links, and
/// what became of each ([`CopiedLink`]); one that can't be made is left
/// out and said, never the copy failed for it.
pub fn copy_content(from: &Path, to: &Path) -> anyhow::Result<Vec<CopiedLink>> {
    crate::magic_set::managed::check_write(to)?;
    let magic = crate::magic_set::is_real(from);
    if magic {
        anyhow::ensure!(
            !crate::platform::canonical_or_same(to).starts_with(crate::platform::canonical_or_same(from)),
            "Make the copy outside the original set."
        );
    }
    if to.exists() && std::fs::read_dir(to)?.next().is_some() {
        anyhow::bail!("{} isn't empty", to.display());
    }
    std::fs::create_dir_all(to)?;
    let mut copy = Copy { from_real: crate::platform::canonical_or_same(from), to, links: Vec::new(), magic };
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name();
        if DROPPED.iter().any(|dropped| name == *dropped) {
            continue;
        }
        if magic && name == crate::project::SET_FILE {
            anyhow::ensure!(entry.file_type()?.is_file(), "The original set metadata must be a regular file.");
            let text = crate::platform::read_text(&entry.path())?;
            let text = crate::magic_set::managed::copy_text(&text, to)?;
            crate::project::atomic_write(&to.join(&name), &text)?;
        } else {
            copy.entry(&entry, &to.join(&name))?;
        }
    }
    copy.links.sort_by(|a, b| a.rel.cmp(&b.rel));
    Ok(copy.links)
}

/// A copy being made.
struct Copy<'a> {
    magic: bool,
    from_real: PathBuf,
    to: &'a Path,
    links: Vec<CopiedLink>,
}

impl Copy<'_> {
    fn entry(&mut self, entry: &std::fs::DirEntry, target: &Path) -> std::io::Result<()> {
        if junk(&entry.file_name().to_string_lossy()) {
            return Ok(());
        }
        let kind = entry.file_type()?;
        if kind.is_symlink() {
            if self.magic {
                return Err(std::io::Error::other(
                    "A Magic copy can't share linked files with its original. Replace the link with an independent file first.",
                ));
            }
            self.link(&entry.path(), target);
        } else if kind.is_dir() {
            std::fs::create_dir_all(target)?;
            for child in std::fs::read_dir(entry.path())? {
                let child = child?;
                self.entry(&child, &target.join(child.file_name()))?;
            }
        } else if kind.is_file() && self.magic && crate::project::is_card_file(&entry.path()) {
            let text = crate::platform::read_text(&entry.path())?;
            crate::project::atomic_write(target, &crate::magic_set::without_ids(&text))?;
        } else if kind.is_file() {
            std::fs::copy(entry.path(), target)?;
        }
        Ok(())
    }

    /// Makes the copy's link at `at` for the original's link at `link`.
    fn link(&mut self, link: &Path, at: &Path) {
        let rel = crate::paths::slashed(at.strip_prefix(self.to).unwrap_or(at));
        let Ok(text) = std::fs::read_link(link) else { return };
        // Where the original's leads: really, or by its text when nothing
        // is there.
        let real = crate::platform::canonical(link).ok();
        let there = real.is_some();
        let leads = real.unwrap_or_else(|| {
            let parent = link.parent().map(crate::platform::canonical_or_same).unwrap_or_default();
            lexical(&parent.join(&text))
        });
        let inside = leads.starts_with(&self.from_real);
        let target = match (inside, text.is_relative()) {
            (true, true) => text,
            (true, false) => self.to.join(leads.strip_prefix(&self.from_real).unwrap_or(Path::new(""))),
            (false, _) if leads_from(at, &text, there) == leads => text,
            (false, _) => leads,
        };
        let dir = std::fs::metadata(link).map_or_else(|_| was_folder_link(link), |meta| meta.is_dir());
        let failed = make_link(&target, at, dir).err().map(|err| err.to_string());
        self.links.push(CopiedLink { rel, target, outside: !inside, there, failed });
    }
}

/// Where the link text `text` leads from a link at `at`: really, when
/// `there` (what the original's leads to is there), else as text.
fn leads_from(at: &Path, text: &Path, there: bool) -> PathBuf {
    let parent = at.parent().map(crate::platform::canonical_or_same).unwrap_or_default();
    let joined = parent.join(text);
    match there {
        true => crate::platform::canonical(&joined).unwrap_or_else(|_| lexical(&joined)),
        false => lexical(&joined),
    }
}

/// `path` with its `.` and `..` parts worked out as text.
fn lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            part => out.push(part),
        }
    }
    out
}

/// Makes a link at `at` to `target` with the system's own call: on
/// Windows a folder's or a file's, as `dir` says.
fn make_link(target: &Path, at: &Path, dir: bool) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        let _ = dir;
        std::os::unix::fs::symlink(target, at)
    }
    #[cfg(windows)]
    {
        match dir {
            true => std::os::windows::fs::symlink_dir(target, at),
            false => std::os::windows::fs::symlink_file(target, at),
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (target, at, dir);
        Err(std::io::ErrorKind::Unsupported.into())
    }
}

/// Whether the link at `link`, leading nowhere now, was made for a folder
/// (Windows tells; elsewhere a link is a link).
fn was_folder_link(link: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::FileTypeExt as _;
        link.symlink_metadata().is_ok_and(|meta| meta.file_type().is_symlink_dir())
    }
    #[cfg(not(windows))]
    {
        let _ = link;
        false
    }
}

/// How many links each part of [`links_notice`] names; then how many more.
const NAMED: usize = 5;

/// What Duplicate Set says of the copy's links ([`copy_content`]): those
/// it shares with the original (its bar will ask about them), those
/// leading nowhere now, and those left out; each written out safely
/// ([`crate::links::shown`]). `None` when there are none of those.
pub fn links_notice(links: &[CopiedLink]) -> Option<String> {
    fn list<'a>(links: impl Iterator<Item = &'a CopiedLink>, row: impl Fn(&CopiedLink) -> String) -> String {
        let links: Vec<&CopiedLink> = links.collect();
        let mut rows: Vec<String> = links.iter().take(NAMED).map(|link| row(link)).collect();
        if links.len() > NAMED {
            rows.push(format!("and {} more", links.len() - NAMED));
        }
        rows.join(", ")
    }
    let shown = |text: &str| crate::links::shown(text);
    let row = |link: &CopiedLink| {
        let gone = if link.there { "" } else { " (not there now)" };
        format!("“{}” → {}{gone}", shown(&link.rel), shown(&link.target.to_string_lossy()))
    };
    let mut said = Vec::new();
    let shared: Vec<&CopiedLink> = links.iter().filter(|link| link.outside && link.failed.is_none()).collect();
    if !shared.is_empty() {
        said.push(format!(
            "The copy shares {} with the original through links, which its bar will ask about: {}",
            match shared.len() {
                1 => "a folder".to_string(),
                n => format!("{n} folders"),
            },
            list(shared.into_iter(), row)
        ));
    }
    let failed: Vec<&CopiedLink> = links.iter().filter(|link| link.failed.is_some()).collect();
    if !failed.is_empty() {
        said.push(format!(
            "Left out, as the link couldn't be made in the copy: {}",
            list(failed.into_iter(), |link| format!(
                "{} ({})",
                row(link),
                shown(link.failed.as_deref().unwrap_or_default())
            ))
        ));
    }
    (!said.is_empty()).then(|| said.join(". "))
}

/// Names the set at `dir` `name` (and `code`, if given) in its
/// `set.toml`, keeping the rest of the file and its comments.
pub fn rename(dir: &Path, name: &str, code: Option<&str>) -> anyhow::Result<()> {
    let path = dir.join(crate::project::SET_FILE);
    let mut text = std::fs::read_to_string(&path)?;
    text = set_edit::with_field(&text, SetField::Name, name)?;
    if let Some(code) = code {
        text = set_edit::with_field(&text, SetField::Code, code)?;
    }
    crate::project::atomic_write(&path, &text)?;
    Ok(())
}

#[cfg(test)]
#[path = "duplicate_tests.rs"]
mod tests;
