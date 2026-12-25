//! The print files as one answer's actions leave them: the set's
//! `print runs/` and `boosters/` on disk with the answer's earlier writes
//! over them, so `create_boosters` + `size_runs` + `generate` in one answer
//! each see what the one before made. Nothing is written here: generation,
//! sizing and checks are `card::print_run`'s, given these texts.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use card::print_run::content::{self, RunContent};
use card::print_run::{self, Folder, Run, SetCard, Warning};

pub struct Desk {
    pub root: PathBuf,
    pub cards: Vec<SetCard>,
    /// Files written by earlier actions: their text, `None` when archived.
    files: BTreeMap<PathBuf, Option<String>>,
}

impl Desk {
    pub fn new(root: &Path) -> Self {
        Desk::with_cards(root, print_run::generate::set_cards(root))
    }

    /// The desk of the set at `root` whose cards are `cards`
    /// (as [`print_run::generate::set_cards`] reads them).
    pub fn with_cards(root: &Path, cards: Vec<SetCard>) -> Self {
        Desk { root: root.to_path_buf(), cards, files: BTreeMap::new() }
    }

    pub fn path(&self, folder: Folder, stem: &str) -> PathBuf {
        print_run::path(&self.root, folder, stem)
    }

    /// The file's text now: an earlier action's, else the disk's.
    pub fn text(&self, folder: Folder, stem: &str) -> Option<String> {
        let path = self.path(folder, stem);
        match self.files.get(&path) {
            Some(text) => text.clone(),
            // Never one behind a link out of the set nobody allowed.
            None => crate::agent::linked::read(&path),
        }
    }

    /// The text on disk, before this answer.
    pub fn disk_text(&self, folder: Folder, stem: &str) -> Option<String> {
        crate::agent::linked::read(&self.path(folder, stem))
    }

    pub fn exists(&self, folder: Folder, stem: &str) -> bool {
        self.text(folder, stem).is_some()
    }

    /// The folder's files, by stem: on disk and made since, less those archived.
    pub fn stems(&self, folder: Folder) -> Vec<String> {
        let mut stems = print_run::stems(&self.root, folder);
        for (path, text) in &self.files {
            if print_run::folder_of(path) != Some(folder) {
                continue;
            }
            let stem = print_run::stem_of(path);
            match text {
                Some(_) if !stems.contains(&stem) => stems.push(stem),
                None => stems.retain(|s| *s != stem),
                _ => {}
            }
        }
        stems.sort();
        stems
    }

    /// A stem for `name` not taken in `folder`: `draft-night`, `draft-night-2`.
    pub fn free_stem(&self, folder: Folder, name: &str) -> String {
        let base = print_run::slug(name);
        (1..)
            .map(|n| if n == 1 { base.clone() } else { format!("{base}-{n}") })
            .find(|stem| !self.exists(folder, stem) && !self.path(folder, stem).exists())
            .expect("a free name")
    }

    pub fn write(&mut self, folder: Folder, stem: &str, text: Option<String>) -> PathBuf {
        let path = self.path(folder, stem);
        self.files.insert(path.clone(), text);
        path
    }

    /// Every print run's text, by stem.
    pub fn run_texts(&self) -> HashMap<String, String> {
        self.stems(Folder::Runs)
            .into_iter()
            .filter_map(|stem| Some((stem.clone(), self.text(Folder::Runs, &stem)?)))
            .collect()
    }

    /// The run `stem` as boosters read it ([`content::read_run`], from these texts).
    pub fn read_run(&self, stem: &str, cards: &[SetCard]) -> Result<RunContent, String> {
        match self.text(Folder::Runs, stem) {
            Some(text) => content::run_content(stem, &text, cards),
            None => Err(format!("no print run {}/{stem}.toml", print_run::RUNS_DIR)),
        }
    }

    /// The file `text` generated ([`print_run::generate::generate_text_with`]).
    pub fn generate(&self, text: &str) -> Result<(String, Vec<String>), String> {
        print_run::generate::generate_text_with(text, &self.cards, &|stem, cards| self.read_run(stem, cards))
    }

    /// The warnings for the file `text` ([`print_run::check`]).
    pub fn warnings(&self, text: &str) -> Result<Vec<Warning>, String> {
        let (run, problems) = Run::parse(text)?;
        let runs: Vec<_> = match run.recipe.kind.boosters() {
            true => run.recipe.runs_used().iter().map(|stem| self.read_run(stem, &self.cards)).collect(),
            false => Vec::new(),
        };
        Ok(print_run::check(&run, &problems, &self.cards, &runs))
    }

    /// The booster files that use the run `stem`, by stem.
    pub fn used_by(&self, stem: &str) -> Vec<String> {
        self.stems(Folder::Boosters)
            .into_iter()
            .filter(|file| {
                let text = self.text(Folder::Boosters, file).unwrap_or_default();
                Run::parse(&text).is_ok_and(|(run, _)| run.recipe.runs_used().iter().any(|r| r == stem))
            })
            .collect()
    }
}
