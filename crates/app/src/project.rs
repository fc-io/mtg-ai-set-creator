//! The open set project: its folder and `set.toml`, and the files the
//! left dock lists.

use std::path::{Path, PathBuf};

use card::SetMeta;

pub struct Project {
    pub root: PathBuf,
    pub original: bool,
    pub set: SetMeta,
    /// Last comparison view selected in this project, never a card setting.
    pub prefer_original: std::cell::Cell<bool>,
    /// Why `set.toml` doesn't parse; the set keeps its last good metadata.
    pub set_error: Option<String>,
    /// The files opened in this window since the set opened, newest first,
    /// for Go to File (`workspace::finder`).
    pub recent_files: Vec<PathBuf>,
    /// The set's art styles for the style menus, read again when
    /// `art styles/` or `set.toml` changes (`workspace/art_styles.rs`).
    /// Each window's own: two windows can be on two sets.
    pub art_styles: crate::card_tab::ArtStyleChoices,
}

/// How many files [`Project::recent_files`] keeps.
const RECENT_FILES: usize = 50;

impl Project {
    pub fn open(root: PathBuf) -> Self {
        card::magic_set::managed::remember(&root);
        let art_styles = crate::card_tab::ArtStyleChoices::read(&root);
        let mut project = Self {
            original: card::magic_set::managed::is_original(&root),
            root,
            set: SetMeta::default(),
            set_error: None,
            recent_files: Vec::new(),
            art_styles,
            prefer_original: std::cell::Cell::new(true),
        };
        project.reload_set();
        project
    }

    pub fn reload_set(&mut self) {
        self.original |= card::magic_set::managed::is_original(&self.root);
        match card::project::load_set(&self.root) {
            Ok(set) => {
                self.set = set;
                let errors = self.set.card_types.errors();
                self.set_error = (!errors.is_empty()).then(|| errors.join("\n"));
            }
            Err(err) => self.set_error = Some(format!("set.toml: {err}")),
        }
    }

    /// The set's name, or the folder's while it has none.
    pub fn display_name(&self) -> String {
        if !self.set.name.is_empty() {
            return self.set.name.clone();
        }
        self.root.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
    }

    /// Puts `path` first among [`Self::recent_files`].
    pub fn touch_file(&mut self, path: &Path) {
        self.recent_files.retain(|recent| recent != path);
        self.recent_files.insert(0, path.to_path_buf());
        self.recent_files.truncate(RECENT_FILES);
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
        .map(|entry| {
            let path = entry.path();
            // The listing tells the kind without a stat, but for a link,
            // whose target's decides.
            let is_dir = match entry.file_type() {
                Ok(kind) if !kind.is_symlink() => kind.is_dir(),
                _ => path.is_dir(),
            };
            (is_dir, path)
        })
        .collect();
    children.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    for (is_dir, path) in children {
        out.push(Entry { path: path.clone(), depth, is_dir });
        if is_dir && expanded(&path) {
            walk(&path, depth + 1, expanded, out);
        }
    }
}

/// A set code from its name: the initials of its words, or the first
/// letters of one word, three letters in capitals.
pub fn set_code(name: &str) -> String {
    let words: Vec<&str> = name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let mut code: String = if words.len() >= 2 {
        words.iter().filter_map(|w| w.chars().next()).collect()
    } else {
        words.first().map(|w| w.chars().take(3).collect()).unwrap_or_default()
    };
    code = code.to_uppercase().chars().take(3).collect();
    if code.is_empty() { "SET".into() } else { code }
}

/// The sets folder, `~/Documents/MTG Sets`: where New Set…, New Set from
/// Sample…, Duplicate Set… and the sample set put sets, and where Play Mode
/// and the agent find the Sample Set's copy. A run scripted by
/// `MTG_SCREENSHOT_STEPS` and unit tests get one of their own in the
/// temporary folder ([`sets_dir_for`]), as they get their own Play library
/// ([`crate::play_library::dir`]): they never offer, open or write the
/// user's sets.
pub fn sets_dir() -> PathBuf {
    let apart = cfg!(test) || std::env::var_os("MTG_SCREENSHOT_STEPS").is_some();
    let run = std::env::temp_dir().join(format!("mtg-ai-set-creator-sets-{}", std::process::id()));
    sets_dir_for(apart, run, dirs::document_dir().or_else(dirs::home_dir))
}

/// The app's copy of the Sample Set in the sets folder, for this run: none
/// in a screenshot run or a unit test, whose sets folder ([`sets_dir`]) is
/// their own. Play Mode ([`crate::play_library::candidates`]) and the
/// agent (`agent::other_sets::discover`) offer it; a test that wants one
/// passes its folder to what they call (`candidates_from`, `list`).
pub fn sample_copy() -> Option<PathBuf> {
    sync::sample::local_copy(&sets_dir()).map(|copy| card::platform::canonical_or_same(&copy))
}

/// `MTG Sets` in `documents` (else the current folder); for a run kept
/// `apart` from the user's sets (scripted, or a unit test), its own `run`.
fn sets_dir_for(apart: bool, run: PathBuf, documents: Option<PathBuf>) -> PathBuf {
    if apart {
        return run;
    }
    documents.unwrap_or_else(|| PathBuf::from(".")).join("MTG Sets")
}

/// Makes `dir` a set project: `set.toml` (named `name`, or after the
/// folder), `goals.toml` ([`card::goals`]), `card/`, `card art/`, `lore/` with its README
/// ([`card::lore::README`]), the default card
/// template in `template/` and the built-in art styles in `art styles/`
/// ([`card::art_styles`]), for the user to change. Files already there are kept.
/// Returns the files and folders it made.
pub fn init(dir: &Path, name: Option<&str>, code: Option<&str>) -> anyhow::Result<Vec<PathBuf>> {
    let mut made = Vec::new();
    std::fs::create_dir_all(dir)?;
    let set_file = dir.join(card::project::SET_FILE);
    if !set_file.exists() {
        let name = name
            .map(str::to_string)
            .unwrap_or_else(|| dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
        let set =
            SetMeta { code: code.map(str::to_string).unwrap_or_else(|| set_code(&name)), name, ..Default::default() };
        card::project::atomic_write(&set_file, &set.to_toml())?;
        made.push(set_file);
    }
    // The goals, based on the default (an older set's `[targets]` moves
    // here when the app opens it).
    let goals_file = dir.join(card::goals::GOALS_FILE);
    if !goals_file.exists() && !card::goals::needs_migration(dir) {
        card::project::atomic_write(&goals_file, &card::goals::template())?;
        made.push(goals_file);
    }
    // An older set keeps its `cards/` and `art/`.
    for path in [card::folders::cards_dir(dir), card::folders::art_dir(dir)] {
        if !path.exists() {
            card::links::create_dir_all(&path)?;
            made.push(path);
        }
    }
    made.extend(card::lore::init(dir)?);
    made.extend(eject_template(dir)?);
    made.extend(card::art_styles::copy_default(dir)?);
    // The keywords' folder, with its README, for New Keyword… to fill.
    let readme = card::folders::keywords_dir(dir).join(card::keywords::files::README);
    if !readme.exists() {
        card::keywords::files::write_readme(dir)?;
        made.push(readme);
    }
    Ok(made)
}

/// Copies the default card template into the set's `template/` folder,
/// leaving any file already there as it is. Returns the files written.
pub fn eject_template(root: &Path) -> std::io::Result<Vec<PathBuf>> {
    card_render::template::copy_default(&root.join(card_render::template::DIR))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The user's sets folder, as the app finds it outside tests.
    fn users_sets_dir() -> PathBuf {
        sets_dir_for(false, PathBuf::new(), dirs::document_dir().or_else(dirs::home_dir))
    }

    #[test]
    fn unit_tests_never_use_the_users_sets_folder() {
        assert_ne!(sets_dir(), users_sets_dir());
        assert_eq!(sample_copy(), None, "no Sample Set to offer");
    }

    /// Run with `MTG_RECENT_FILE` set (only screenshot runs should), the
    /// agent looks for other sets in a test too: it finds none in the
    /// user's sets folder, nor does Play Mode get its Sample Set.
    #[test]
    fn a_test_run_lists_no_set_from_the_users_sets_folder() {
        let users = users_sets_dir();
        let open = tempfile::tempdir().unwrap();
        let found: Vec<PathBuf> =
            crate::agent::other_sets::discover(open.path()).into_iter().map(|set| set.root).collect();
        assert!(found.iter().all(|root| !root.starts_with(&users)), "{found:?}");
        assert!(sample_copy().is_none_or(|copy| !copy.starts_with(&users)));
    }

    #[test]
    fn a_scripted_run_keeps_to_a_sets_folder_of_its_own() {
        let (run, documents) = (PathBuf::from("/tmp/run-sets"), PathBuf::from("/Users/ann/Documents"));
        assert_eq!(sets_dir_for(true, run.clone(), Some(documents.clone())), run);
        assert_eq!(sets_dir_for(false, run.clone(), Some(documents)), PathBuf::from("/Users/ann/Documents/MTG Sets"));
        assert_eq!(sets_dir_for(false, run, None), PathBuf::from("./MTG Sets"));
    }

    #[test]
    fn lists_folders_first_and_skips_hidden() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("cards")).unwrap();
        std::fs::write(dir.path().join("cards/a.toml"), "name = \"A\"").unwrap();
        std::fs::write(dir.path().join("cards/.a.toml.tmp"), "").unwrap();
        std::fs::write(dir.path().join("set.toml"), "name = \"S\"").unwrap();
        let all = entries(dir.path(), &|_| true);
        let names: Vec<_> = all.iter().map(|e| e.path.strip_prefix(dir.path()).unwrap().to_owned()).collect();
        assert_eq!(names, vec![PathBuf::from("cards"), PathBuf::from("cards/a.toml"), PathBuf::from("set.toml")]);
        assert_eq!(entries(dir.path(), &|_| false).len(), 2);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_to_a_folder_lists_as_a_folder() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("real/inner")).unwrap();
        std::fs::write(dir.path().join("real/inner/x.md"), "x").unwrap();
        std::fs::write(dir.path().join("note.md"), "n").unwrap();
        std::os::unix::fs::symlink(dir.path().join("real"), dir.path().join("linked")).unwrap();
        std::os::unix::fs::symlink(dir.path().join("note.md"), dir.path().join("a-link.md")).unwrap();
        std::os::unix::fs::symlink(dir.path().join("nowhere"), dir.path().join("broken")).unwrap();
        let all = entries(dir.path(), &|path| path.ends_with("linked"));
        let rows: Vec<(String, usize, bool)> =
            all.iter().map(|e| (card::paths::rel(dir.path(), &e.path), e.depth, e.is_dir)).collect();
        let row = |path: &str, depth, is_dir| (path.to_string(), depth, is_dir);
        assert_eq!(
            rows,
            [
                row("linked", 0, true),
                row("linked/inner", 1, true),
                row("real", 0, true),
                row("a-link.md", 0, false),
                row("broken", 0, false),
                row("note.md", 0, false),
            ]
        );
    }

    #[test]
    fn codes_come_from_names() {
        assert_eq!(set_code("Shadows over Lorwyn"), "SOL");
        assert_eq!(set_code("Dominaria"), "DOM");
        assert_eq!(set_code(""), "SET");
    }

    #[test]
    fn init_makes_a_set_with_a_template_and_keeps_what_is_there() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("my-set");
        let made = init(&root, Some("Glass Kingdoms"), None).unwrap();
        assert!(made.len() > 100, "{}", made.len());
        let set = card::project::load_set(&root).unwrap();
        assert_eq!((set.name.as_str(), set.code.as_str()), ("Glass Kingdoms", "GK"));
        assert!(root.join("card").is_dir() && root.join("card art").is_dir());
        assert!(root.join("lore/README.md").is_file());
        assert!(!root.join("print").exists(), "no print run until Print… asks");
        assert!(root.join("template/template.toml").is_file());
        assert!(root.join("template/frames/r/frame.png").is_file());
        assert!(
            root.join("art styles/README.md").is_file() && root.join("art styles/classic-painterly.toml").is_file()
        );
        assert!(root.join("art styles/mirrodin.toml").is_file());
        assert!(root.join("keywords/README.md").is_file());
        // Again: nothing to do, and an edited file stays.
        std::fs::write(root.join("template/symbols/r.svg"), "<svg/>").unwrap();
        assert!(init(&root, Some("Other"), None).unwrap().is_empty());
        assert_eq!(std::fs::read_to_string(root.join("template/symbols/r.svg")).unwrap(), "<svg/>");
        assert_eq!(card::project::load_set(&root).unwrap().name, "Glass Kingdoms");
    }

    #[test]
    fn init_keeps_an_older_sets_folders() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("cards")).unwrap();
        std::fs::create_dir_all(dir.path().join("art")).unwrap();
        init(dir.path(), None, None).unwrap();
        assert!(!dir.path().join("card").exists() && !dir.path().join("card art").exists());
    }
}
