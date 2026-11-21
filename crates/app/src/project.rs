//! The open set project: its folder and `set.toml`, and the files the
//! left dock lists.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use card::SetMeta;
use gpui_kit::{Pixels, Size, px, size};

pub struct Project {
    pub root: PathBuf,
    pub set: SetMeta,
    /// Why `set.toml` doesn't parse; the set keeps its last good metadata.
    pub set_error: Option<String>,
    /// The card preview's area, as last painted, which every card tab
    /// shares so that a new tab draws its card at the right size at once.
    pub preview_size: Rc<Cell<Size<Pixels>>>,
}

impl Project {
    pub fn open(root: PathBuf) -> Self {
        let mut project = Self {
            root,
            set: SetMeta::default(),
            set_error: None,
            preview_size: Rc::new(Cell::new(size(px(0.), px(0.)))),
        };
        project.reload_set();
        project
    }

    pub fn reload_set(&mut self) {
        match card::project::load_set(&self.root) {
            Ok(set) => {
                self.set = set;
                self.set_error = None;
            }
            Err(err) => self.set_error = Some(err.to_string()),
        }
    }

    /// The set's name, or the folder's while it has none.
    pub fn display_name(&self) -> String {
        if !self.set.name.is_empty() {
            return self.set.name.clone();
        }
        self.root
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default()
    }
}

/// One row of the file tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub path: PathBuf,
    pub depth: usize,
    pub is_dir: bool,
}

/// The folder's entries, depth first, folders before files and each sorted
/// by name, leaving out hidden files and `target`. Folders not in
/// `expanded` are listed without their contents.
pub fn entries(root: &Path, expanded: &dyn Fn(&Path) -> bool) -> Vec<Entry> {
    let mut out = Vec::new();
    walk(root, 0, expanded, &mut out);
    out
}

fn walk(dir: &Path, depth: usize, expanded: &dyn Fn(&Path) -> bool, out: &mut Vec<Entry>) {
    if depth > 6 {
        return;
    }
    let mut children: Vec<(bool, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|entry| {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            !name.starts_with('.') && name != "target"
        })
        .map(|entry| (entry.path().is_dir(), entry.path()))
        .collect();
    children.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    for (is_dir, path) in children {
        out.push(Entry {
            path: path.clone(),
            depth,
            is_dir,
        });
        if is_dir && expanded(&path) {
            walk(&path, depth + 1, expanded, out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_folders_first_and_skips_hidden() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("cards")).unwrap();
        std::fs::write(dir.path().join("cards/a.toml"), "name = \"A\"").unwrap();
        std::fs::write(dir.path().join("cards/.a.toml.tmp"), "").unwrap();
        std::fs::write(dir.path().join("set.toml"), "name = \"S\"").unwrap();
        let all = entries(dir.path(), &|_| true);
        let names: Vec<_> = all
            .iter()
            .map(|e| e.path.strip_prefix(dir.path()).unwrap().to_owned())
            .collect();
        assert_eq!(
            names,
            vec![
                PathBuf::from("cards"),
                PathBuf::from("cards/a.toml"),
                PathBuf::from("set.toml")
            ]
        );
        assert_eq!(entries(dir.path(), &|_| false).len(), 2);
    }
}
