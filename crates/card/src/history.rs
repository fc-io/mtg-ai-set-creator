//! The set's history: every change to the set folder is committed to a
//! git repository of the app's own, `<set>/.mtg/history.git` (bare, used
//! with `GIT_DIR` and `GIT_WORK_TREE`), never to a repository the folder
//! may sit in (the sample set is inside this one). The git CLI does the
//! work; the user's and the system's git config (hooks, signing, aliases)
//! are left out, so a commit never runs anything else. `.mtg/` and
//! `export/` aren't recorded.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use anyhow::{Context as _, bail};

/// The app's folder in a set.
pub const APP_DIR: &str = ".mtg";
/// What the history doesn't record (`info/exclude`).
const EXCLUDE: &str = ".mtg/\nexport/\n.DS_Store\n*.partial\n";

/// One commit that touched a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    /// Seconds since the Unix epoch.
    pub time: i64,
    pub message: String,
}

pub struct History {
    root: PathBuf,
    git_dir: PathBuf,
}

impl History {
    /// The history of the set at `root`, created if it doesn't exist.
    pub fn open(root: &Path) -> anyhow::Result<History> {
        let git_dir = root.join(APP_DIR).join("history.git");
        let history = History {
            root: root.to_path_buf(),
            git_dir,
        };
        if !history.git_dir.join("HEAD").exists() {
            std::fs::create_dir_all(&history.git_dir)?;
            let output = Command::new("git")
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .env_remove("GIT_DIR")
                .env_remove("GIT_WORK_TREE")
                .args(["init", "-q", "--bare", "--initial-branch=main"])
                .arg(&history.git_dir)
                .output()
                .context("couldn't run git")?;
            if !output.status.success() {
                bail!("git init failed: {}", String::from_utf8_lossy(&output.stderr).trim());
            }
        }
        let info = history.git_dir.join("info");
        std::fs::create_dir_all(&info)?;
        if std::fs::read_to_string(info.join("exclude")).ok().as_deref() != Some(EXCLUDE) {
            std::fs::write(info.join("exclude"), EXCLUDE)?;
        }
        Ok(history)
    }

    fn command(&self) -> Command {
        let mut command = Command::new("git");
        command
            .env("GIT_DIR", &self.git_dir)
            .env("GIT_WORK_TREE", &self.root)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env_remove("GIT_INDEX_FILE")
            .current_dir(&self.root)
            .args([
                "-c", "core.hooksPath=/dev/null",
                "-c", "commit.gpgSign=false",
                "-c", "core.autocrlf=false",
                "-c", "core.quotePath=false",
                "-c", "user.name=MTG AI Set Creator",
                "-c", "user.email=history@mtg-ai-set-creator.invalid",
            ]);
        command
    }

    fn run(&self, args: &[&str]) -> anyhow::Result<Output> {
        self.command()
            .args(args)
            .stdin(std::process::Stdio::null())
            .output()
            .context("couldn't run git")
    }

    /// Runs git; its stdout, or an error with its stderr.
    fn git(&self, args: &[&str]) -> anyhow::Result<String> {
        let output = self.run(args)?;
        if !output.status.success() {
            bail!(
                "git {} failed: {}",
                args.first().unwrap_or(&""),
                String::from_utf8_lossy(&output.stderr).trim()
            );
        }
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }

    /// The files that changed since the last commit, relative to the set.
    pub fn changed_files(&self) -> anyhow::Result<Vec<String>> {
        let out = self.git(&["status", "--porcelain", "-z", "--untracked-files=all"])?;
        let mut files = Vec::new();
        let mut entries = out.split('\0').filter(|entry| !entry.is_empty());
        while let Some(entry) = entries.next() {
            let (status, path) = entry.split_at(entry.len().min(3));
            files.push(path.to_string());
            // A rename is followed by its old name.
            if status.starts_with('R') {
                entries.next();
            }
        }
        Ok(files)
    }

    /// Commits everything that changed with `message`; the commit's id, or
    /// `None` when nothing changed.
    pub fn commit(&self, message: &str) -> anyhow::Result<Option<String>> {
        self.git(&["add", "-A", "."])?;
        let staged = self.run(&["diff", "--cached", "--quiet"])?;
        let has_head = self.run(&["rev-parse", "-q", "--verify", "HEAD"])?.status.success();
        if staged.status.success() && has_head {
            return Ok(None);
        }
        self.git(&["commit", "-q", "--allow-empty", "--no-verify", "-m", message])?;
        Ok(Some(self.git(&["rev-parse", "HEAD"])?.trim().to_string()))
    }

    /// The last `limit` commits that changed `file` (relative to the set),
    /// newest first.
    pub fn file_log(&self, file: &str, limit: usize) -> anyhow::Result<Vec<Entry>> {
        let limit = format!("-n{limit}");
        let out = match self.git(&["log", &limit, "--format=%H%x1f%ct%x1f%s", "--", file]) {
            Ok(out) => out,
            // No commits yet.
            Err(_) if !self.run(&["rev-parse", "-q", "--verify", "HEAD"])?.status.success() => {
                return Ok(Vec::new());
            }
            Err(err) => return Err(err),
        };
        Ok(out
            .lines()
            .filter_map(|line| {
                let mut parts = line.splitn(3, '\u{1f}');
                Some(Entry {
                    id: parts.next()?.to_string(),
                    time: parts.next()?.parse().ok()?,
                    message: parts.next().unwrap_or_default().to_string(),
                })
            })
            .collect())
    }

    /// `file` (relative to the set) as commit `id` had it; `None` if it
    /// didn't exist there.
    pub fn file_at(&self, id: &str, file: &str) -> anyhow::Result<Option<Vec<u8>>> {
        let output = self.run(&["show", &format!("{id}:{file}")])?;
        Ok(output.status.success().then_some(output.stdout))
    }
}

/// A commit message for changes to `files`: "Edit cards/x.toml", "Edit
/// cards/x.toml, cards/y.toml", "Edit 5 files".
pub fn describe(verb: &str, files: &[String]) -> String {
    match files {
        [] => verb.to_string(),
        [one] => format!("{verb} {one}"),
        [a, b] => format!("{verb} {a}, {b}"),
        more => format!("{verb} {} files", more.len()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_changes_in_its_own_repository() {
        let outer = tempfile::tempdir().unwrap();
        // The set sits inside another repository, which must not change.
        Command::new("git").args(["init", "-q"]).current_dir(outer.path()).output().unwrap();
        let root = outer.path().join("set");
        std::fs::create_dir_all(root.join("cards")).unwrap();
        std::fs::create_dir_all(root.join("export")).unwrap();
        std::fs::write(root.join("cards/a.toml"), "name = \"A\"\n").unwrap();
        std::fs::write(root.join("export/x.xml"), "x").unwrap();

        let history = History::open(&root).unwrap();
        assert_eq!(history.changed_files().unwrap(), ["cards/a.toml"]);
        let first = history.commit("Snapshot").unwrap().expect("a first commit");
        assert_eq!(history.commit("Nothing").unwrap(), None);

        std::fs::write(root.join("cards/a.toml"), "name = \"A2\"\n").unwrap();
        std::fs::write(root.join("cards/b.toml"), "name = \"B\"\n").unwrap();
        let changed = history.changed_files().unwrap();
        assert_eq!(changed, ["cards/a.toml", "cards/b.toml"]);
        assert_eq!(describe("Edit", &changed), "Edit cards/a.toml, cards/b.toml");
        history.commit(&describe("Edit", &changed)).unwrap().unwrap();

        let log = history.file_log("cards/a.toml", 20).unwrap();
        assert_eq!(log.len(), 2);
        assert_eq!(log[0].message, "Edit cards/a.toml, cards/b.toml");
        assert_eq!(log[1].id, first);
        assert_eq!(history.file_at(&first, "cards/a.toml").unwrap().unwrap(), b"name = \"A\"\n");
        assert_eq!(history.file_at(&first, "cards/b.toml").unwrap(), None);
        assert_eq!(history.file_at(&first, "export/x.xml").unwrap(), None, "export/ isn't recorded");

        let outer_log = Command::new("git").args(["log", "--oneline"]).current_dir(outer.path()).output().unwrap();
        assert!(!outer_log.status.success() || outer_log.stdout.is_empty(), "the outer repository has no commits");
    }

    #[test]
    fn describes_changes() {
        assert_eq!(describe("Edit", &["cards/a.toml".into()]), "Edit cards/a.toml");
        let many: Vec<String> = (0..5).map(|i| format!("cards/{i}.toml")).collect();
        assert_eq!(describe("Edit", &many), "Edit 5 files");
    }
}
