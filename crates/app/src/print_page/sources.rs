//! What the Print page can print, apart from drawing it: the set's
//! booster files, then its print runs (each with what it makes, its pages
//! and whether it is out of date), then every card once. "All cards" is
//! no file: a print run made on the fly ([`all_cards_text`]), its print
//! setup kept by the page.

use std::path::{Path, PathBuf};

use card::art_match::ArtFolders;
use card::print_run::generate::SetCard;
use card::print_run::{self, Folder, PrintSettings, Run, Template};

/// A thing to print.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    /// A booster file or print run.
    File(PathBuf),
    /// Every card of the set once, by name.
    AllCards,
}

/// The name All cards' PDF goes by: `export/print/<code>-run-one-of-each-<paper>.pdf`.
const ALL_CARDS_STEM: &str = "one-of-each";

/// A source as the page lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct SourceSummary {
    pub source: Source,
    pub name: String,
    /// `24 Draft Boosters (seed 36591) · 40 pages`.
    pub what: String,
    /// Out of date, collated from a run changed since, or not generated.
    pub stale: bool,
    pub boosters: bool,
}

/// The set's booster files, then its runs (each by file name), then All
/// cards.
#[cfg(test)]
pub fn read_sources(root: &Path) -> Vec<SourceSummary> {
    let art = ArtFolders::new(root);
    read_sources_in(&art, &print_run::generate::set_cards_in(&art))
}

/// [`read_sources`] with the set's art folders and cards read once for
/// every file (and the plan: [`plan_in`]).
pub fn read_sources_in(art: &ArtFolders, cards: &[SetCard]) -> Vec<SourceSummary> {
    let (root, cards) = (art.root(), cards);
    let mut files: Vec<SourceSummary> = print_run::all_paths(root)
        .into_iter()
        .filter_map(|path| {
            let stem = print_run::stem_of(&path);
            let text = std::fs::read_to_string(&path).ok()?;
            let (run, problems) = Run::parse(&text).ok()?;
            // Pages as the PDF prints them, double-faced cards' backs and all.
            let pages = print::plan_text_with(art, cards, &path, &text, None).map_or(0, |plan| plan.pages());
            let what = format!("{} · {}", print::describe(&run), pages_line(pages));
            let runs = print::runs_of(root, &run, cards);
            let stale = run.generated.is_none()
                || print_run::check(&run, &problems, cards, &runs).iter().any(print_run::Warning::stale);
            let boosters = print_run::folder_of(&path) == Some(Folder::Boosters);
            Some(SourceSummary { source: Source::File(path), name: run.title(&stem), what, stale, boosters })
        })
        .collect();
    // Booster files first: what a set is mostly printed for.
    files.sort_by_key(|s| !s.boosters);
    files.push(SourceSummary {
        source: Source::AllCards,
        name: "All cards (one of each)".into(),
        what: "Every card once, by name".into(),
        stale: false,
        boosters: false,
    });
    files
}

pub fn pages_line(pages: usize) -> String {
    format!("{pages} page{}", if pages == 1 { "" } else { "s" })
}

/// The path All cards plans as: no such file, only its name.
pub fn all_cards_path(root: &Path) -> PathBuf {
    print_run::dir(root, Folder::Runs).join(format!("{ALL_CARDS_STEM}.toml"))
}

/// A print run of every card in the set once (basic lands too), by name,
/// generated, printed with `print`.
pub fn all_cards_text(root: &Path, print: &PrintSettings) -> Result<String, String> {
    let text = print_run::templates::run_text("All cards (one of each)", Template::All, 1, 1, print);
    let mut text = text;
    for key in ["mythic", "rare", "uncommon", "common", "special", "basic_land"] {
        text = print_run::edit::set_value(&text, &["sheet", key], print_run::edit::int(1))?;
    }
    print_run::generate::generate_text(root, &text).map(|(text, _)| text)
}

/// The plan for `source`, its print setup `settings` (All cards' own).
pub fn plan(root: &Path, source: &Source, settings: &PrintSettings) -> anyhow::Result<print::Plan> {
    let art = ArtFolders::new(root);
    plan_in(&art, &print_run::generate::set_cards_in(&art), source, settings)
}

/// [`plan`] with the set's art folders and cards read already.
pub fn plan_in(
    art: &ArtFolders,
    cards: &[SetCard],
    source: &Source,
    settings: &PrintSettings,
) -> anyhow::Result<print::Plan> {
    let root = art.root();
    match source {
        Source::File(path) => {
            let text = std::fs::read_to_string(path).map_err(|err| anyhow::anyhow!("{}: {err}", path.display()))?;
            print::plan_text_with(art, cards, path, &text, None)
        }
        Source::AllCards => {
            let text = all_cards_text(root, settings).map_err(|err| anyhow::anyhow!(err))?;
            print::plan_text_with(art, cards, &all_cards_path(root), &text, None)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A copy of the sample set, with its print runs and booster file.
    fn sample() -> tempfile::TempDir {
        let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sample-set");
        let dir = tempfile::tempdir().unwrap();
        copy_dir(&from, dir.path());
        dir
    }

    fn copy_dir(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for entry in std::fs::read_dir(from).unwrap().flatten() {
            let path = entry.path();
            let name = entry.file_name();
            // Art is big and not needed to plan.
            if path.is_dir() && name != "card art" && name != ".mtg" {
                copy_dir(&path, &to.join(&name));
            } else if path.extension().is_some_and(|e| e == "toml") {
                std::fs::copy(&path, to.join(&name)).unwrap();
            }
        }
    }

    #[test]
    fn lists_booster_files_then_runs_then_all_cards() {
        let set = sample();
        let sources = read_sources(set.path());
        let names: Vec<&str> = sources.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names[0], "Draft night");
        assert!(sources[0].boosters && sources[0].what.contains("pages"), "{:?}", sources[0]);
        assert!(names.contains(&"Rare sheet") && names.contains(&"Proxies 4x"), "{names:?}");
        assert!(sources[1..sources.len() - 1].iter().all(|s| !s.boosters));
        let last = sources.last().unwrap();
        assert_eq!(last.source, Source::AllCards);
        assert_eq!(names.len(), 1 + 7 + 1);
    }

    #[test]
    fn all_cards_prints_each_card_once() {
        let set = sample();
        let cards = print_run::generate::set_cards(set.path()).len();
        let plan = plan(set.path(), &Source::AllCards, &PrintSettings::default()).unwrap();
        // One copy of each, every card the template takes.
        assert_eq!(plan.copies.len(), plan.cards.len());
        assert!(plan.cards.len() + 2 >= cards && plan.cards.len() > 30, "{} of {cards}", plan.cards.len());
        assert_eq!(plan.stem, "run-one-of-each");
        // Its print setup is the page's.
        let letter = PrintSettings { paper: print_run::Paper::Letter, ..PrintSettings::default() };
        let plan = super::plan(set.path(), &Source::AllCards, &letter).unwrap();
        assert_eq!(plan.settings.paper, print_run::Paper::Letter);
    }
}
