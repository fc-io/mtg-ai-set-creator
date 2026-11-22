//! Print runs as boosters see them: a run's physical copies in sheet
//! order with its content hash ([`RunContent`], [`read_run`]), and which
//! booster files use a run ([`used_by`]).

use std::collections::HashMap;
use std::path::Path;

use super::{CopyLine, Folder, Generated, Run, SetCard, content_hash};

/// One physical card of a run: the card, the art it prints and whether
/// it is foil.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Copy {
    pub card: String,
    pub art: Option<u32>,
    pub back_art: Option<u32>,
    pub foil: bool,
}

impl Copy {
    /// As a line of a booster.
    pub fn line(&self) -> CopyLine {
        CopyLine { art: self.art, back_art: self.back_art, foil: self.foil, ..CopyLine::new(self.card.clone()) }
    }
}

/// A print run's physical copies.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunContent {
    pub stem: String,
    /// Its name as shown.
    pub title: String,
    /// In sheet order.
    pub copies: Vec<Copy>,
    /// [`content_hash`] of its generated print.
    pub hash: String,
    /// Whether the file has a generated print (else it was generated here,
    /// as Generate would, and not written).
    pub saved: bool,
}

/// `generated`'s copies one by one, each with the art it prints: a line's
/// own, else (a compact line) its copies cycling through the card's
/// printed art, as the PDF prints them.
pub fn copies_of(generated: &Generated, cards: &[SetCard]) -> Vec<Copy> {
    let by_name: HashMap<&str, &SetCard> = cards.iter().map(|c| (c.name.as_str(), c)).collect();
    let cycle = |card: &str, side: usize, k: usize| {
        let arts = by_name.get(card)?.arts.get(side)?;
        (arts.len() > 1).then(|| arts[k % arts.len()])
    };
    generated
        .groups
        .iter()
        .flat_map(|g| g.cards.iter())
        .flat_map(|line| {
            (0..line.count as usize).map(move |k| Copy {
                card: line.card.clone(),
                art: line.art.or_else(|| cycle(&line.card, 0, k)),
                back_art: line.back_art.or_else(|| cycle(&line.card, 1, k)),
                foil: line.foil,
            })
        })
        .collect()
}

/// The run `stem` of the set at `root`, its generated print or, when it
/// has none, what Generate would make. An error when the file is missing
/// or isn't TOML.
pub fn read_run(root: &Path, stem: &str, cards: &[SetCard]) -> Result<RunContent, String> {
    let path = super::run_path(root, stem);
    let text = std::fs::read_to_string(&path).map_err(|_| format!("no print run {}/{stem}.toml", super::RUNS_DIR))?;
    run_content(stem, &text, cards)
}

/// [`read_run`] from the run file's text.
pub fn run_content(stem: &str, text: &str, cards: &[SetCard]) -> Result<RunContent, String> {
    let (run, _) = Run::parse(text).map_err(|err| format!("{}/{stem}.toml: {err}", super::RUNS_DIR))?;
    if run.recipe.kind.boosters() {
        return Err(format!("{}/{stem}.toml is boosters, not a print run", super::RUNS_DIR));
    }
    let saved = run.generated.is_some();
    let generated = run
        .generated
        .clone()
        .unwrap_or_else(|| Generated { groups: super::generate(&run.recipe, cards, &[]).groups, ..Default::default() });
    Ok(RunContent {
        stem: stem.to_string(),
        title: run.title(stem),
        copies: copies_of(&generated, cards),
        hash: content_hash(&generated),
        saved,
    })
}

/// The runs `stems`, each read or why it can't be.
pub fn read_runs(root: &Path, stems: &[String], cards: &[SetCard]) -> Vec<Result<RunContent, String>> {
    stems.iter().map(|stem| read_run(root, stem, cards)).collect()
}

/// The booster files that use the run `run` (in `[sources]` or
/// `[extras]`): each file's stem and name.
pub fn used_by(root: &Path, run: &str) -> Vec<(String, String)> {
    super::stems(root, Folder::Boosters)
        .into_iter()
        .filter_map(|stem| {
            let text = std::fs::read_to_string(super::path(root, Folder::Boosters, &stem)).ok()?;
            let (file, _) = Run::parse(&text).ok()?;
            file.recipe.runs_used().iter().any(|r| r == run).then(|| (stem.clone(), file.title(&stem)))
        })
        .collect()
}
