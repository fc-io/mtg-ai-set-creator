//! Cards, lore pages and keywords put into the set's archive by an answer
//! (`archive_files`), each as deleting it in the sidebar does and restorable
//! from the Archive. Up to [`ASKS_OVER`] go at once; for more the app says
//! how many and which under the answer and waits: only the person's yes to
//! that question ([`Question`]) archives them. Every card of a set is the
//! person's own to delete.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, bail, ensure};
use serde_json::Value;

use super::review::FieldChange;
use super::set_step::{SetEdit, SetStep};
use super::{AgentAction, AgentContext};

/// The most files an answer archives without asking.
pub const ASKS_OVER: usize = 10;

/// What the question starts and ends with, between them a line a file.
const ASKS: &str = "Nothing is archived yet: that is ";
const YES: &str = "\u{2060}Archive them all? Answer yes or no.";

/// The app's question its last answer ended with: which files the person
/// may be saying yes to.
#[derive(Clone, Debug, PartialEq)]
pub struct Question {
    /// What it called them, in its order; two cards of a name, twice.
    pub titles: Vec<String>,
}

impl Question {
    /// The question an answer's text ends with, if it asks one.
    pub fn in_answer(text: &str) -> Option<Question> {
        let from = text.rfind(ASKS)?;
        let asked = text[from..].trim_end().strip_suffix(YES)?;
        let titles: Vec<String> = asked.lines().filter_map(|line| line.strip_prefix("- ")).map(str::to_owned).collect();
        (!titles.is_empty()).then_some(Question { titles })
    }

    /// The files it named, as the set is now; an error when a name isn't there
    /// as many times as it was.
    fn files(&self, context: &AgentContext) -> anyhow::Result<Vec<PathBuf>> {
        let root = &context.root;
        let all = card::project::card_files(root)
            .into_iter()
            .chain(card::lore::pages(root).into_iter().map(|page| page.path))
            .chain(card::keywords::files::list(root).into_iter().map(|entry| entry.path));
        let mut known: std::collections::HashMap<String, Vec<PathBuf>> = Default::default();
        for path in all {
            known.entry(listed(context, &path)).or_default().push(path);
        }
        let mut out: Vec<PathBuf> = Vec::new();
        for title in &self.titles {
            let own = known.get(title).map(Vec::as_slice).unwrap_or_default();
            let asked = self.titles.iter().filter(|other| *other == title).count();
            ensure!(own.len() == asked, "{title} isn't what it was when the app asked: ask again");
            for path in own {
                if !out.contains(path) {
                    out.push(path.clone());
                }
            }
        }
        Ok(out)
    }

    /// For a request: what the person may be answering.
    pub fn facts(&self) -> String {
        format!(
            "\n# The app's last question, which the user may be answering now\nWhether to archive {} files. Only if \
             they say yes, answer with {{\"type\": \"archive_files\", \"confirmed\": true}}; if they say no, nothing is \
             archived; if they talk about something else, leave it.\n",
            self.titles.len()
        )
    }
}

/// The file `name` of an action: a card's file or name, a lore page
/// (`lore/world.md`, `characters/keiga.md`) or a keyword (`keywords/swarm.toml`
/// or its name).
fn file_of(
    context: &AgentContext,
    name: &str,
    card: &dyn Fn(&str) -> anyhow::Result<PathBuf>,
) -> anyhow::Result<PathBuf> {
    let root = &context.root;
    let bare = name.trim().trim_start_matches("./");
    let wanted = |text: &str| card::fold::fold(text).to_lowercase();
    // A keyword by its file, or by its name.
    let keyword = |name: &str| {
        let (entries, stem) = (card::keywords::files::list(root), name.trim_end_matches(".toml"));
        let named = |entry: &card::keywords::files::KeywordEntry| {
            entry.id.eq_ignore_ascii_case(stem) || wanted(&entry.keyword.name) == wanted(stem)
        };
        entries.into_iter().find(named).map(|entry| entry.path)
    };
    if let Some(name) = bare.strip_prefix(card::folders::KEYWORDS_DIR).and_then(|name| name.strip_prefix('/')) {
        return keyword(name).with_context(|| format!("there is no keyword {name}"));
    }
    if bare.ends_with(".md") || bare.starts_with("lore/") {
        let path = card::lore::checked_path(root, bare.trim_start_matches("lore/"))?;
        ensure!(path.is_file(), "there is no lore page {name}");
        return Ok(path);
    }
    match card(bare) {
        Ok(path) if path.is_file() => return Ok(path),
        _ => {}
    }
    let called: Vec<&PathBuf> = (context.cards.iter())
        .filter(|(_, card)| [card.full_name(), card.name.clone()].iter().any(|own| wanted(own) == wanted(bare)))
        .map(|(path, _)| path)
        .collect();
    match called.as_slice() {
        [path] => Ok((*path).clone()),
        [] => keyword(bare).with_context(|| format!("there is no card, lore page or keyword {name}")),
        several => {
            let files: Vec<String> = several.iter().map(|path| card::paths::rel(root, path)).collect();
            bail!("several cards are called {name}: say which file ({})", files.join(", "))
        }
    }
}

/// A lore page's title.
pub fn page_title(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok().filter(|_| path.extension().is_some_and(|ext| ext == "md"))?;
    text.lines().find_map(|line| line.strip_prefix("# ")).map(|title| title.trim().to_owned())
}

/// What the set's file `file` is called: the card's, page's or keyword's name;
/// `None` for one that isn't any of them.
pub fn name_of(root: &Path, file: &str) -> Option<String> {
    let path = root.join(file);
    if card::project::is_card_file(&path) {
        let card = std::fs::read_to_string(&path).ok().and_then(|text| card::Card::from_toml(&text).ok());
        // One archived since goes by its file's words.
        let words = || path.file_stem().map(|stem| stem.to_string_lossy().replace('_', " "));
        return card.map(|card| card.full_name()).or_else(words);
    }
    match file {
        card::goals::GOALS_FILE => return Some("the goals".into()),
        card::project::SET_FILE => return Some("the set's settings".into()),
        _ => {}
    }
    let keyword = || {
        let entries = card::keywords::files::list(root);
        entries.into_iter().find(|entry| entry.path == path).map(|entry| entry.keyword.name)
    };
    page_title(&path).or_else(keyword)
}

/// What a file is called in a list: a page and a keyword say that they are.
fn title(context: &AgentContext, path: &Path) -> String {
    let card = context.cards.iter().find(|(own, _)| own == path).map(|(_, card)| card.full_name());
    card.or_else(|| name_of(&context.root, &card::paths::rel(&context.root, path)))
        .unwrap_or_else(|| path.file_stem().unwrap_or_default().to_string_lossy().into_owned())
}

/// [`title`] as the question lists it, which tells a card, a page and a
/// keyword apart.
fn listed(context: &AgentContext, path: &Path) -> String {
    let kind = match () {
        _ if card::project::is_card_file(path) => "",
        _ if path.extension().is_some_and(|ext| ext == "md") => " (lore page)",
        _ => " (keyword)",
    };
    format!("{}{kind}", title(context, path))
}

/// Reads an answer's `archive_files`, together: a step for each file, or,
/// when they are many and nobody said yes, none and the question in `said`.
pub fn parse_actions(
    context: &AgentContext,
    actions: &[&Value],
    card: &dyn Fn(&str) -> anyhow::Result<PathBuf>,
    said: &mut Vec<String>,
) -> anyhow::Result<Vec<AgentAction>> {
    let mut names = Vec::new();
    let mut confirmed = false;
    for action in actions {
        names.extend(super::tools::names(action.get("files").or_else(|| action.get("filename"))));
        confirmed |= action.get("confirmed").and_then(Value::as_bool).unwrap_or(false);
    }
    let asked = match context.question.as_ref().filter(|_| confirmed) {
        Some(question) => Some(question.files(context)?),
        None => None,
    };
    let mut paths: Vec<PathBuf> = Vec::new();
    if names.is_empty() {
        paths = asked.clone().context("no file is named")?;
    }
    for name in &names {
        let path = file_of(context, name, card)?;
        if !paths.contains(&path) {
            paths.push(path);
        }
    }
    let cards = paths.iter().filter(|path| card::project::is_card_file(path)).count();
    ensure!(
        cards < context.cards.len() || cards <= 1,
        "that is every card of the set: delete them yourself in the sidebar if you mean to"
    );
    let files: Vec<String> = paths.iter().map(|path| card::paths::rel(&context.root, path)).collect();
    // A yes is to the files the question named, no others.
    let agreed = asked.is_some_and(|asked| paths.iter().all(|path| asked.contains(path)));
    if files.len() > ASKS_OVER && !agreed {
        let mut question = format!("{ASKS}{}.\n\n", counted(&paths));
        for path in &paths {
            let _ = writeln!(question, "- {}", listed(context, path));
        }
        said.push(format!("{question}\n{YES}"));
        return Ok(Vec::new());
    }
    let title = match paths.as_slice() {
        [path] => title(context, path),
        _ => counted(&paths),
    };
    let gone = |path: &PathBuf| FieldChange {
        field: listed(context, path),
        before: None,
        after: Some("in the archive, where it can be restored".into()),
    };
    let changes = paths.iter().map(gone).collect();
    Ok(vec![AgentAction::Step(Box::new(SetEdit { step: SetStep::Archive { files }, title, changes }))])
}

/// "11 cards", "9 cards and 2 lore pages".
fn counted(paths: &[PathBuf]) -> String {
    let of = |is: &dyn Fn(&Path) -> bool| paths.iter().filter(|path| is(path)).count();
    let page = |path: &Path| path.extension().is_some_and(|ext| ext == "md");
    let card = |path: &Path| card::project::is_card_file(path);
    let kinds = [
        (of(&card), "card", "cards"),
        (of(&page), "lore page", "lore pages"),
        (of(&|path| !card(path) && !page(path)), "keyword", "keywords"),
    ];
    let some: Vec<String> =
        kinds.into_iter().filter(|(n, ..)| *n > 0).map(|(n, one, many)| crate::ui::count(n, one, many)).collect();
    match some.as_slice() {
        [first @ .., last] if !first.is_empty() => format!("{} and {last}", first.join(", ")),
        some => some.join(""),
    }
}

/// Whether `message` is a plain yes or no, for the stub.
pub fn yes_or_no(message: &str) -> Option<bool> {
    match message.trim().trim_end_matches(['.', '!']).to_lowercase().as_str() {
        "yes" | "yes please" | "ja" | "ja tack" | "archive them" | "arkivera dem" => Some(true),
        "no" | "no thanks" | "nej" | "nej tack" => Some(false),
        _ => None,
    }
}

#[cfg(test)]
#[path = "archiving_tests.rs"]
mod tests;
