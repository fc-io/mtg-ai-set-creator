//! What the file tree's filter matches: every file of the project by its
//! name; cards also by name, type line and rules text, each face's and
//! every translation's (`[lang.sv]`); art images also by the name of the
//! card or face they are named after (`card::art_match`) or that has them
//! as its `art`, translated or not; a TOML file (a keyword, a card type, an art style, a print run,
//! `set.toml`) also by its `name` and its `[lang.<code>]` names, and a
//! Markdown file by its `# ` title. Words are
//! AND-ed and matched case-insensitively, either as typed or as name keys
//! (only ASCII letters and spaces, [`card::art_match::normalize`]), so
//! "niv mizzet" finds `Niv-Mizzet, Parun.png`. Lore pages are matched by
//! their text too. A word `art:`, `card:`, `lore:` or `template:` keeps the
//! filter to art, card files, `lore/` or the template folder; `flag:`
//! to the cards flagged for review (`card::flags`), a flagged card matched
//! by the comments of its review thread too (`card::reviews`, read only
//! when a card is flagged), and narrows the card views as the Filters
//! page's Flagged does; in Constructed, to the flagged decks, likewise.
//! The shared card filter (`card::filter`, [`crate::filters`]) hides the
//! card files it doesn't let through ([`Index::hidden_cards`]); other
//! files stay. No GPUI here, so it is tested on its own.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use card::art_match::{self, normalize};
use card::filter::{ArtFilter, CardFilter, Facts, LintFilter, RulesFilter};
use card::reviews::Comment;
use card::{Card, project as files};

use crate::agent::card_links::LinkNames;
use crate::project::{self, Entry};

/// Which files a query looks at.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scope {
    #[default]
    All,
    Art,
    Cards,
    Template,
    Lore,
    /// Card files, or decks, flagged for review.
    Flagged,
}

/// A parsed filter: its scope and its words, each lowercased as typed
/// and as a name key.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query {
    pub scope: Scope,
    words: Vec<(String, String)>,
}

impl Query {
    /// `None` for an empty filter, which shows the tree as it is.
    pub fn parse(text: &str) -> Option<Query> {
        let mut query = Query::default();
        let mut any = false;
        for token in text.split_whitespace() {
            any = true;
            let lower = token.to_lowercase();
            let word = match lower.split_once(':') {
                Some((prefix, rest)) if scope_of(prefix).is_some() => {
                    query.scope = scope_of(prefix).unwrap_or_default();
                    rest.to_string()
                }
                _ => lower,
            };
            if !word.is_empty() {
                let key = normalize(&word);
                query.words.push((word, key));
            }
        }
        any.then_some(query)
    }

    /// Whether every word is in `text` (lowercased) or, as a key, in `key`.
    fn matches(&self, text: &str, key: &str) -> bool {
        self.words
            .iter()
            .all(|(word, word_key)| text.contains(word) || (!word_key.is_empty() && key.contains(word_key)))
    }

    pub(super) fn matches_game(&self, name: &str) -> bool {
        self.scope == Scope::All && self.matches(&name.to_lowercase(), &normalize(name))
    }

    /// The words, for the cards' filter (`CardFilter::text`).
    pub fn card_words(&self) -> String {
        self.words.iter().map(|(word, _)| word.as_str()).collect::<Vec<_>>().join(" ")
    }
}

fn scope_of(prefix: &str) -> Option<Scope> {
    match prefix {
        "art" => Some(Scope::Art),
        "card" | "cards" => Some(Scope::Cards),
        "template" => Some(Scope::Template),
        "lore" => Some(Scope::Lore),
        "flag" | "flagged" => Some(Scope::Flagged),
        _ => None,
    }
}

/// One file the filter can match.
#[derive(Clone, Debug)]
struct Item {
    path: PathBuf,
    scope: Scope,
    /// The file name and what else it is matched by, lowercased.
    text: String,
    /// `text` as a name key.
    key: String,
    /// A folder of decks, not a file.
    folder: bool,
    /// A card file or a deck flagged for review.
    flagged: bool,
    /// What Go to File shows it by ([`Names`]).
    names: Names,
}

/// A file's own names beside its file name, for Go to File
/// ([`super::finder`]); a card's come from its [`Card`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Names {
    /// A Markdown file's `# ` title, a TOML file's `name`.
    pub title: Option<String>,
    /// A TOML file's `[lang.<code>]` names, by code.
    pub translated: Vec<(String, String)>,
    /// A lore page's other names (`Also known as:`).
    pub aliases: Vec<String>,
}

impl Names {
    /// A lore page's title and other names.
    fn of_page(page: &card::lore::Page) -> Names {
        let aliases = page.names().into_iter().filter(|name| *name != page.title).collect();
        Names { title: Some(page.title.clone()), translated: Vec::new(), aliases }
    }

    /// Another Markdown file's first `# ` heading.
    fn of_markdown(text: &str) -> Names {
        let title = text.lines().find_map(|line| line.trim().strip_prefix("# ").map(|t| t.trim().to_string()));
        Names { title: title.filter(|t| !t.is_empty()), ..Names::default() }
    }

    /// A TOML file's `name` and `lang.<code>.name`s (a keyword, an art
    /// style, a print run, `set.toml`).
    fn of_toml(text: &str) -> Names {
        let Ok(table) = text.parse::<toml::Table>() else { return Names::default() };
        let title = table.get("name").and_then(|name| name.as_str()).map(str::to_string);
        let translated = table
            .get("lang")
            .and_then(|lang| lang.as_table())
            .into_iter()
            .flatten()
            .filter_map(|(code, t)| Some((code.clone(), t.get("name")?.as_str()?.to_string())))
            .collect();
        Names { title, translated, aliases: Vec::new() }
    }
}

/// Every file and folder of a project, read for the filter.
#[derive(Clone, Debug, Default)]
pub struct Index {
    /// The whole tree, every folder open.
    entries: Vec<Entry>,
    items: Vec<Item>,
    root: PathBuf,
    /// The card files that parse.
    cards: Vec<(PathBuf, Card)>,
    /// Each one's place in `cards`, by its file.
    card_at: HashMap<PathBuf, usize>,
    /// What a flagged card's tree row says of its thread: the latest
    /// comment, `""` without one.
    flag_tips: HashMap<PathBuf, String>,
    /// Choices depend on this snapshot, not the current search or other filters.
    type_words: OnceLock<Vec<String>>,
    /// Each card's lints and art, worked out once a filter needs them.
    facts: OnceLock<Vec<Facts>>,
    /// The names the agent's answers link ([`crate::agent::card_links`]),
    /// made once the panel draws one.
    links: OnceLock<Arc<LinkNames>>,
}

/// What a flagged row says of its thread: the latest comment, cut.
fn flag_tip(thread: &[Comment]) -> String {
    let last = thread.iter().rev().find(|comment| !comment.is_system());
    let tip = last.map(|comment| format!("{}: {}", comment.author(), comment.text)).unwrap_or_default();
    card::reviews::cut(&tip, card::reviews::PREVIEW_CHARS)
}

/// A flagged row's comments, to be searched, a line each.
fn push_comments(text: &mut String, thread: Option<&Vec<Comment>>) {
    for comment in thread.into_iter().flatten().filter(|comment| !comment.is_system()) {
        text.push('\n');
        text.push_str(&comment.text.replace('\n', " "));
    }
}

/// Whether `path` is a deck of a collection of the Play library at `root`.
fn is_deck(root: &Path, path: &Path) -> bool {
    let key = card::paths::try_rel(root, path).and_then(|rel| card::play::key_of_rel(&rel));
    key.is_some_and(|key| card::play::split_key(&key).is_some())
}

impl Index {
    /// Reads the project at `root`: its files, its cards and which card
    /// each image in `card art/` belongs to.
    pub fn build(root: &Path) -> Index {
        Index::read(root, super::set_views::with_virtual_rows(root, project::entries(root, &|_| true), true))
    }

    /// The set at `root`'s, or the Play library's: its collections and decks,
    /// found by their file names and their own.
    pub fn of(root: &Path, library: Option<&card::play::Library>) -> Index {
        match library {
            Some(library) => Index::read(root, super::constructed::library_entries(library, &|_| true)),
            None => Index::build(root),
        }
    }

    fn read(root: &Path, entries: Vec<Entry>) -> Index {
        let set = files::load_set(root).unwrap_or_default();
        let cards: Vec<(PathBuf, Card)> = files::card_files(root)
            .into_iter()
            .filter_map(|path| {
                let card = set.parse_card(&card::platform::read_text(&path).ok()?).ok()?;
                Some((path, card))
            })
            .collect();
        // Flagged cards' threads: their comments are searched too.
        let threads = match cards.iter().any(|(_, card)| card.is_flagged()) {
            true => card::reviews::index(root),
            false => HashMap::new(),
        };
        let flag_tips: HashMap<PathBuf, String> = cards
            .iter()
            .filter(|(_, card)| card.is_flagged())
            .map(|(path, _)| (path.clone(), flag_tip(threads.get(path).map(Vec::as_slice).unwrap_or_default())))
            .collect();
        // The library's flagged decks, with their threads.
        let decks: HashMap<PathBuf, Vec<Comment>> = entries
            .iter()
            .filter(|entry| !entry.is_dir && is_deck(root, &entry.path))
            .filter(|entry| {
                let text = card::platform::read_text(&entry.path).unwrap_or_default();
                card::decks::DeckFile::parse(&text).is_ok_and(|deck| deck.is_flagged())
            })
            .map(|entry| (entry.path.clone(), card::reviews::thread_of(root, &entry.path)))
            .collect();
        let flag_tips =
            flag_tips.into_iter().chain(decks.iter().map(|(path, thread)| (path.clone(), flag_tip(thread)))).collect();
        let art_dir = card::folders::art_dir(root);
        let template_dir = root.join(card_render::template::DIR);
        let lore_dir = card::folders::lore_dir(root);
        // Each card by file, and by an image's key (in set order) the
        // names that image is found by: those of the card or face it is
        // named after, or that names it as its `art`, translations too. So
        // a file or image finds its cards at once rather than by a search.
        let mut by_path: HashMap<&Path, &Card> = HashMap::new();
        let mut by_key: HashMap<String, Vec<&str>> = HashMap::new();
        for (path, card) in &cards {
            by_path.entry(path.as_path()).or_insert(card);
            let faces = card.faces.iter().map(|face| (&face.name, &face.lang, &face.art));
            for (name, lang, art) in std::iter::once((&card.name, &card.lang, &card.art)).chain(faces) {
                let translated = lang.values().filter_map(|t| t.field("name"));
                let names: Vec<&str> = std::iter::once(name.as_str()).chain(translated).collect();
                let mut keys = art_match::name_keys(name);
                // Its own image, whatever that file is called.
                let own = art.as_deref().and_then(|art| Path::new(art.trim()).file_stem());
                if let Some(key) = own.map(|stem| art_match::art_key(&stem.to_string_lossy()).0)
                    && !key.is_empty()
                    && !keys.contains(&key)
                {
                    keys.push(key);
                }
                for key in keys {
                    by_key.entry(key).or_default().extend(&names);
                }
            }
        }
        let folder_key = |path: &Path| card::play::folder_key_of_rel(&card::paths::try_rel(root, path)?);
        let empty_folder = |entry: &Entry| {
            folder_key(&entry.path).is_some_and(|key| !key.ends_with('/'))
                && !entries.iter().any(|other| other.path.parent() == Some(entry.path.as_path()))
        };
        let deck_folders = |path: &Path| -> Vec<String> {
            let key = path.parent().and_then(folder_key).unwrap_or_default();
            card::play::split_key(&key)
                .map_or("", |(_, dir)| dir)
                .split('/')
                .filter(|part| !part.is_empty())
                .map(str::to_owned)
                .collect()
        };
        let items = entries
            .iter()
            // A folder of decks without any is found by its own name.
            .filter(|entry| !entry.is_dir || empty_folder(entry))
            .map(|entry| {
                let path = &entry.path;
                // Set overview, Cards overview, …: found by their names.
                let name = match super::set_views::Virtual::of(root, path) {
                    Some(v) => v.label().to_string(),
                    None => file_name(path),
                };
                let mut text = name.clone();
                // A collection's overviews by the collection too.
                if let Some((folder, _)) = super::set_views::collection_view(root, path) {
                    text.push('\n');
                    text.push_str(&folder);
                }
                // A deck by the folders it is in too.
                for folder in deck_folders(path) {
                    text.push('\n');
                    text.push_str(&folder);
                }
                let mut flagged = false;
                let mut names = Names::default();
                let scope = if files::is_card_file(path) {
                    if let Some(card) = by_path.get(path.as_path()) {
                        flagged = card.is_flagged();
                        let own = [Some(&card.name), card.type_line.as_ref(), card.rules_text.as_ref()];
                        // Its other faces too (an adventure's spell, a back
                        // face), and every translation (`[lang.sv]`, a
                        // face's), so any name it has finds it.
                        let faces = card
                            .faces
                            .iter()
                            .flat_map(|face| [Some(&face.name), face.type_line.as_ref(), face.rules_text.as_ref()]);
                        let langs = std::iter::once(&card.lang).chain(card.faces.iter().map(|face| &face.lang));
                        let translated = langs.flat_map(|lang| lang.values()).flat_map(|t| {
                            ["name", "type_line", "rules_text"].into_iter().filter_map(|key| t.field(key))
                        });
                        for part in own.into_iter().chain(faces).flatten().map(String::as_str).chain(translated) {
                            text.push('\n');
                            text.push_str(part);
                        }
                        push_comments(&mut text, threads.get(path).filter(|_| flagged));
                    }
                    Scope::Cards
                } else if path.starts_with(&art_dir) {
                    if art_match::has_art_extension(path) {
                        let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                        let (key, _) = art_match::art_key(&stem);
                        for name in by_key.get(&key).into_iter().flatten() {
                            text.push('\n');
                            text.push_str(name);
                        }
                    }
                    Scope::Art
                } else if path.starts_with(&template_dir) {
                    Scope::Template
                } else if path.starts_with(&lore_dir) {
                    if card::lore::is_page(root, path) {
                        let page_text = card::platform::read_text(path).unwrap_or_default();
                        if let Some(id) = card::lore::page_id(root, path) {
                            names = Names::of_page(&card::lore::Page::new(path.clone(), id, page_text.clone()));
                        }
                        text.push('\n');
                        text.push_str(&page_text);
                    }
                    Scope::Lore
                } else {
                    flagged = decks.contains_key(path);
                    push_comments(&mut text, decks.get(path));
                    Scope::All
                };
                // Other files' names, for Go to File and found by here too
                // (a keyword's `name` and its `[lang.sv]` one, an art
                // style's, a Markdown file's title); a set's few, read once.
                if scope != Scope::Lore && scope != Scope::Cards && scope != Scope::Art {
                    match path.extension().and_then(|ext| ext.to_str()) {
                        Some("toml") => names = Names::of_toml(&card::platform::read_text(path).unwrap_or_default()),
                        Some("md") => names = Names::of_markdown(&card::platform::read_text(path).unwrap_or_default()),
                        _ => {}
                    }
                    for name in names.title.iter().chain(names.translated.iter().map(|(_, name)| name)) {
                        text.push('\n');
                        text.push_str(name);
                    }
                }
                // Lines kept apart, so a word never matches across two.
                let key = text.lines().map(normalize).collect::<Vec<_>>().join("\n");
                Item { path: path.clone(), folder: entry.is_dir, scope, text: text.to_lowercase(), key, flagged, names }
            })
            .collect();
        let card_at = cards.iter().enumerate().map(|(ix, (path, _))| (path.clone(), ix)).collect();
        Index {
            entries,
            items,
            root: root.to_path_buf(),
            cards,
            card_at,
            flag_tips,
            type_words: OnceLock::new(),
            facts: OnceLock::new(),
            links: OnceLock::new(),
        }
    }

    /// Every file the tree can show (whatever a filter hides), in tree
    /// order, with its own names; virtual rows (Set overview, Cards, …) too.
    pub fn files(&self) -> impl Iterator<Item = (&Path, &Names)> {
        self.items.iter().filter(|item| !item.folder).map(|item| (item.path.as_path(), &item.names))
    }

    /// The set's cards, lore pages and keywords by name, for the agent's
    /// answers; one set of them per read of the set.
    pub fn link_names(&self) -> &Arc<LinkNames> {
        self.links.get_or_init(|| {
            let cards = self.cards.iter().map(|(path, card)| (path.as_path(), card));
            Arc::new(LinkNames::build(&self.root, cards, self.files()))
        })
    }

    /// The set's cards that parse.
    pub fn cards(&self) -> impl Iterator<Item = &Card> {
        self.cards.iter().map(|(_, card)| card)
    }

    pub fn type_words(&self) -> &[String] {
        self.type_words.get_or_init(|| card::filter::type_words(self.cards()).into_iter().map(str::to_owned).collect())
    }

    /// The card in the file at `path` as last read, if it parses.
    pub fn card(&self, path: &Path) -> Option<&Card> {
        self.card_at.get(path).map(|&ix| &self.cards[ix].1)
    }

    /// The flag of the card file at `path` as last read, if it is flagged
    /// for review: its thread's latest comment ("@anna: Make it 5 mana"),
    /// `""` without one.
    pub fn flag(&self, path: &Path) -> Option<&str> {
        self.flag_tips.get(path).map(String::as_str)
    }

    /// Each card's lints and art, in `cards` order: worked out (linting
    /// every card) the first time a filter needs them.
    fn facts(&self) -> &[Facts] {
        self.facts.get_or_init(|| {
            let art = card::art_match::ArtFolders::new(&self.root);
            let set = card::project::load_set(&self.root).unwrap_or_default();
            self.cards.iter().map(|(_, card)| Facts::of_in(&art, card, &set)).collect()
        })
    }

    /// Works out now what `filter` will need, so an index read in the
    /// background doesn't lint every card on the UI thread when it's taken in.
    pub fn prepare(&self, filter: &CardFilter) {
        if needs_facts(filter) {
            self.facts();
        }
    }

    /// Whether each card passes `filter` (its text aside), in `cards` order.
    fn passing(&self, filter: &CardFilter) -> Vec<bool> {
        let facts = needs_facts(filter).then(|| self.facts());
        let filter = CardFilter { text: String::new(), ..filter.clone() };
        self.cards
            .iter()
            .enumerate()
            .map(|(ix, (_, card))| filter.matches(card, facts.map_or_else(Facts::default, |facts| facts[ix])))
            .collect()
    }

    /// The card files `filter` hides; none while it is empty.
    pub fn hidden_cards(&self, filter: &CardFilter) -> HashSet<PathBuf> {
        if filter.active_groups().is_empty() {
            return HashSet::new();
        }
        let passing = self.passing(filter);
        self.cards.iter().zip(passing).filter(|(_, pass)| !pass).map(|((path, _), _)| path.clone()).collect()
    }

    /// The card files `filter` lets through (every card while it is
    /// empty), in the set's order.
    pub fn shown_cards(&self, filter: &CardFilter) -> Vec<PathBuf> {
        let hidden = self.hidden_cards(filter);
        self.cards.iter().map(|(path, _)| path).filter(|path| !hidden.contains(*path)).cloned().collect()
    }

    /// (cards `filter` lets through, cards in the set).
    #[cfg(test)]
    pub fn card_counts(&self, filter: &CardFilter) -> (usize, usize) {
        let hidden = self.hidden_cards(filter).len();
        (self.cards.len() - hidden, self.cards.len())
    }

    /// The rows to show for `query`, leaving out the `hidden` cards: the
    /// files that match and the folders they are in, in tree order, and
    /// how many files match.
    pub fn rows(&self, query: &Query, hidden: &HashSet<PathBuf>) -> (Vec<Entry>, usize) {
        let matched: HashSet<&Path> = self
            .items
            .iter()
            .filter(|item| !hidden.contains(&item.path))
            .filter(|item| match query.scope {
                Scope::All => true,
                Scope::Flagged => item.flagged,
                scope => item.scope == scope,
            })
            .filter(|item| query.matches(&item.text, &item.key))
            .map(|item| item.path.as_path())
            .collect();
        let mut folders: HashSet<&Path> = matched.iter().flat_map(|path| path.ancestors().skip(1)).collect();
        let symbols = self.root.join(card::set_symbol::DIR);
        if matched.contains(self.root.join(crate::symbol_view::TAB_FILE).as_path()) {
            folders.extend(symbols.ancestors());
        }
        let rows = self
            .entries
            .iter()
            .filter(|entry| {
                let path = entry.path.as_path();
                matched.contains(path) || entry.is_dir && folders.contains(path)
            })
            .cloned()
            .collect();
        (rows, matched.len())
    }
}

/// Whether `filter` looks at the cards' lints, art or rules text.
fn needs_facts(filter: &CardFilter) -> bool {
    filter.lints != LintFilter::Any || filter.art != ArtFilter::Any || filter.rules_text != RulesFilter::Any
}

/// The card files of the set at `root` that `filter` hides, read afresh
/// ([`Index::hidden_cards`]): for `generate-art --all --filtered`, which
/// has no workspace and its index.
pub fn hidden_card_files(root: &Path, filter: &CardFilter) -> HashSet<PathBuf> {
    Index::build(root).hidden_cards(filter)
}

/// The byte ranges of `name` that the query's words match as typed,
/// sorted and merged, for highlighting.
pub fn highlights(name: &str, query: &Query) -> Vec<Range<usize>> {
    let lower = name.to_lowercase();
    // Lowercasing changed byte offsets (rare non-ASCII letters): no highlight.
    if lower.len() != name.len() {
        return Vec::new();
    }
    let mut ranges: Vec<Range<usize>> = query
        .words
        .iter()
        .flat_map(|(word, _)| lower.match_indices(word.as_str()).map(|(at, m)| at..at + m.len()))
        .collect();
    ranges.sort_by_key(|range| range.start);
    let mut merged: Vec<Range<usize>> = Vec::new();
    for range in ranges {
        match merged.last_mut() {
            Some(last) if range.start <= last.end => last.end = last.end.max(range.end),
            _ => merged.push(range),
        }
    }
    merged
}

fn file_name(path: &Path) -> String {
    path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for sub in ["cards", "art", "template/frames/u", "export"] {
            std::fs::create_dir_all(root.join(sub)).unwrap();
        }
        let card = |file: &str, name: &str, type_line: &str, rules: &str| {
            let text = format!("name = \"{name}\"\ntype_line = \"{type_line}\"\nrules_text = \"{rules}\"\n");
            std::fs::write(root.join("cards").join(file), text).unwrap();
        };
        card("serra_angel.toml", "Serra Angel", "Creature — Angel", "Flying, vigilance");
        card("niv_mizzet_parun.toml", "Niv-Mizzet, Parun", "Legendary Creature — Dragon Wizard", "Flying");
        card("counterspell.toml", "Counterspell", "Instant", "Counter target spell.");
        for art in ["Serra Angel – 2.png", "serra_angel.png", "Niv-Mizzet, Parun.png", "counterspell.png"] {
            std::fs::write(root.join("art").join(art), "").unwrap();
        }
        std::fs::write(root.join("template/frames/u/frame.png"), "").unwrap();
        std::fs::write(root.join("template/template.toml"), "").unwrap();
        std::fs::write(root.join("set.toml"), "name = \"S\"").unwrap();
        std::fs::write(root.join("notes.toml"), "").unwrap();
        dir
    }

    fn names(dir: &tempfile::TempDir, query: &str) -> Vec<String> {
        let index = Index::build(dir.path());
        let (rows, count) = index.rows(&Query::parse(query).unwrap(), &HashSet::new());
        let names: Vec<String> = rows
            .iter()
            .map(|entry| {
                // With `/` on Windows too.
                let rel = card::paths::rel(dir.path(), &entry.path);
                if entry.is_dir { format!("{rel}/") } else { rel }
            })
            .collect();
        assert_eq!(count, rows.iter().filter(|entry| !entry.is_dir).count());
        names
    }

    #[test]
    fn an_empty_filter_is_none() {
        assert_eq!(Query::parse("   "), None);
        assert!(Query::parse("art:").is_some());
    }

    #[test]
    fn matches_art_and_cards_by_name() {
        let dir = project();
        assert_eq!(
            names(&dir, "serra"),
            ["art/", "art/Serra Angel – 2.png", "art/serra_angel.png", "cards/", "cards/serra_angel.toml"]
        );
        // Words are AND-ed, in any order and case.
        assert_eq!(names(&dir, "ANGEL serra 2"), ["art/", "art/Serra Angel – 2.png"]);
    }

    #[test]
    fn matches_names_as_keys() {
        let dir = project();
        assert_eq!(
            names(&dir, "niv mizzet"),
            ["art/", "art/Niv-Mizzet, Parun.png", "cards/", "cards/niv_mizzet_parun.toml"]
        );
        assert_eq!(names(&dir, "nivmizzet"), names(&dir, "niv mizzet"));
    }

    #[test]
    fn matches_card_text_and_art_by_its_card() {
        let dir = project();
        // Rules text matches the card, not its art.
        assert_eq!(names(&dir, "target spell"), ["cards/", "cards/counterspell.toml"]);
        // The card's name matches its art, whatever the file is called.
        std::fs::write(dir.path().join("art/counterspell-2.png"), "").unwrap();
        std::fs::write(
            dir.path().join("cards/counterspell.toml"),
            "name = \"Counter Spell\"\ntype_line = \"Instant\"\n",
        )
        .unwrap();
        assert_eq!(
            names(&dir, "counter spell"),
            ["art/", "art/counterspell-2.png", "art/counterspell.png", "cards/", "cards/counterspell.toml"]
        );
    }

    #[test]
    fn matches_cards_by_their_translations_too() {
        let dir = project();
        std::fs::write(
            dir.path().join("cards/serra_angel.toml"),
            "name = \"Serra Angel\"\ntype_line = \"Creature — Angel\"\n\n[lang.sv]\nname = \"Serras ängel\"\nrules_text = \"Flygande\"\n",
        )
        .unwrap();
        assert_eq!(names(&dir, "card: serras ängel"), ["cards/", "cards/serra_angel.toml"]);
        assert_eq!(names(&dir, "card: flygande"), ["cards/", "cards/serra_angel.toml"]);
        assert_eq!(names(&dir, "card: serra angel"), ["cards/", "cards/serra_angel.toml"]);
        let index = Index::build(dir.path());
        let angel = index.card(&dir.path().join("cards/serra_angel.toml")).unwrap();
        assert_eq!(angel.name, "Serra Angel");
        assert!(index.card(&dir.path().join("notes.toml")).is_none());
    }

    #[test]
    fn matches_a_card_by_its_other_faces_too() {
        let dir = project();
        std::fs::write(
            dir.path().join("cards/aland.toml"),
            "name = \"Åland\"\nlayout = \"adventure\"\ntype_line = \"Creature — Giant Rogue\"\n\n[[faces]]\nname = \"Carry Off the Mermaid\"\ntype_line = \"Sorcery — Adventure\"\nrules_text = \"Detain target creature.\"\n\n[faces.lang.sv]\nname = \"Röva bort sjöjungfrun\"\n",
        )
        .unwrap();
        let aland = ["cards/", "cards/aland.toml"];
        // The spell's own name, type line and rules text, as the card's.
        assert_eq!(names(&dir, "carry off the mermaid"), aland);
        assert_eq!(names(&dir, "sorcery adventure"), aland);
        assert_eq!(names(&dir, "detain"), aland);
        // Its translated name, with or without its marks.
        assert_eq!(names(&dir, "röva bort"), aland);
        assert_eq!(names(&dir, "rova sjojungfrun"), aland);
        // A word of the card and one of its spell together.
        assert_eq!(names(&dir, "åland mermaid"), aland);
    }

    #[test]
    fn matches_art_by_its_cards_translated_name() {
        let dir = project();
        std::fs::write(
            dir.path().join("cards/serra_angel.toml"),
            "name = \"Serra Angel\"\ntype_line = \"Creature — Angel\"\n\n[lang.sv]\nname = \"Serras ängel\"\nrules_text = \"Flygande\"\n\n[[faces]]\nname = \"Fallen Seraph\"\n\n[faces.lang.sv]\nname = \"Fallen seraf\"\n",
        )
        .unwrap();
        std::fs::write(dir.path().join("art/fallen_seraph.png"), "").unwrap();
        let card = ["cards/", "cards/serra_angel.toml"];
        // The Swedish name finds the images the English one does.
        let art = ["art/", "art/Serra Angel – 2.png", "art/serra_angel.png"];
        assert_eq!(names(&dir, "serras ängel"), [&art[..], &card[..]].concat());
        assert_eq!(names(&dir, "art: serras angel"), art);
        // A face's image is found by the face's names, not the card's.
        assert_eq!(names(&dir, "art: fallen seraf"), ["art/", "art/fallen_seraph.png"]);
        assert_eq!(names(&dir, "art: seraph"), ["art/", "art/fallen_seraph.png"]);
        // Translated rules text is the card's, not its art's.
        assert_eq!(names(&dir, "flygande"), card);
        // An image a card has as its `art` under another name, and that
        // image's other versions.
        std::fs::write(
            dir.path().join("cards/counterspell.toml"),
            "name = \"Counterspell\"\ntype_line = \"Instant\"\nart = \"art/spell.png\"\n\n[lang.sv]\nname = \"Motbesvärjelse\"\n",
        )
        .unwrap();
        for art in ["spell.png", "spell-2.png"] {
            std::fs::write(dir.path().join("art").join(art), "").unwrap();
        }
        assert_eq!(
            names(&dir, "art: motbesvärjelse"),
            ["art/", "art/counterspell.png", "art/spell-2.png", "art/spell.png"]
        );
        assert_eq!(names(&dir, "art: counterspell"), names(&dir, "art: motbesvärjelse"));
    }

    #[test]
    fn matches_other_files_by_their_names() {
        let dir = project();
        let root = dir.path();
        std::fs::create_dir_all(root.join("keywords")).unwrap();
        std::fs::write(
            root.join("keywords/stonecast.toml"),
            "name = \"Stonecast\"\nreminder = \"Throw a stone.\"\n\n[lang.sv]\nname = \"Stenkast\"\n",
        )
        .unwrap();
        std::fs::write(
            root.join("keywords/outnumbered.toml"),
            "name = \"Reinforcements\"\n\n[lang.sv]\nname = \"Undsättning\"\n",
        )
        .unwrap();
        std::fs::write(root.join("keywords/README.md"), "Some words first.\n\n# Ability words\n").unwrap();
        // A keyword by its translated name, and by a name its file doesn't have.
        assert_eq!(names(&dir, "stenkast"), ["keywords/", "keywords/stonecast.toml"]);
        assert_eq!(names(&dir, "reinforcements"), ["keywords/", "keywords/outnumbered.toml"]);
        assert_eq!(names(&dir, "undsattning"), ["keywords/", "keywords/outnumbered.toml"]);
        // A Markdown file by its title.
        assert_eq!(names(&dir, "ability words"), ["keywords/", "keywords/README.md"]);
        // Only names: the rest of a file isn't read for the filter.
        assert!(names(&dir, "throw a stone").is_empty());
        // The set's own name.
        std::fs::write(root.join("set.toml"), "name = \"Sagoland\"").unwrap();
        assert_eq!(names(&dir, "sagoland"), ["set.toml"]);
    }

    #[test]
    fn matches_every_folder_and_file() {
        let dir = project();
        assert_eq!(
            names(&dir, "frame"),
            ["template/", "template/frames/", "template/frames/u/", "template/frames/u/frame.png"]
        );
        assert_eq!(
            names(&dir, "toml"),
            [
                "cards/",
                "cards/counterspell.toml",
                "cards/niv_mizzet_parun.toml",
                "cards/serra_angel.toml",
                "template/",
                "template/template.toml",
                "notes.toml",
                "set.toml"
            ]
        );
        assert!(names(&dir, "nothing here").is_empty());
    }

    #[test]
    fn prefixes_limit_the_scope() {
        let dir = project();
        assert_eq!(names(&dir, "art: serra"), ["art/", "art/Serra Angel – 2.png", "art/serra_angel.png"]);
        assert_eq!(names(&dir, "card:serra"), ["cards/", "cards/serra_angel.toml"]);
        assert_eq!(names(&dir, "template: toml"), ["template/", "template/template.toml"]);
        assert_eq!(names(&dir, "art:").len(), 5); // `art/` and its four images
    }

    #[test]
    fn highlights_merge_and_skip_odd_case() {
        let query = Query::parse("serra ra angel").unwrap();
        assert_eq!(highlights("Serra Angel – 2.png", &query), [0..5, 6..11]);
        assert!(highlights("İstanbul", &Query::parse("i").unwrap()).is_empty());
    }

    #[test]
    fn matches_lore_pages_by_their_text() {
        let dir = project();
        std::fs::create_dir_all(dir.path().join("lore/characters")).unwrap();
        std::fs::write(dir.path().join("lore/characters/keiga.md"), "# Keiga\n\nA moon dragon of the tides.\n")
            .unwrap();
        assert_eq!(names(&dir, "moon dragon"), ["lore/", "lore/characters/", "lore/characters/keiga.md"]);
        assert_eq!(names(&dir, "lore:"), ["lore/", "lore/characters/", "lore/characters/keiga.md"]);
        assert_eq!(names(&dir, "lore:serra"), Vec::<String>::new());
        assert_eq!(names(&dir, "card:moon"), Vec::<String>::new());
    }

    #[test]
    fn the_card_filter_hides_cards_and_keeps_other_files() {
        let dir = project();
        let index = Index::build(dir.path());
        assert!(index.hidden_cards(&CardFilter::default()).is_empty());
        let creatures = CardFilter { types: vec!["creature".into()], ..Default::default() };
        let hidden = index.hidden_cards(&creatures);
        assert_eq!(hidden, HashSet::from([dir.path().join("cards/counterspell.toml")]));
        assert_eq!(index.card_counts(&creatures), (2, 3));
        // The search goes on matching art and other files.
        let (rows, count) = index.rows(&Query::parse("counter").unwrap(), &hidden);
        let rel: Vec<_> = rows.iter().map(|e| e.path.strip_prefix(dir.path()).unwrap().to_path_buf()).collect();
        assert_eq!(rel, [PathBuf::from("art"), PathBuf::from("art/counterspell.png")]);
        assert_eq!(count, 1);
        // Lints and art are worked out once a filter needs them.
        let missing = CardFilter { art: ArtFilter::Missing, ..Default::default() };
        assert_eq!(index.card_counts(&missing).1, 3);
        assert_eq!(Query::parse("card: Niv mizzet").unwrap().card_words(), "niv mizzet");
    }

    #[test]
    fn flag_prefix_keeps_flagged_cards_matched_by_their_comments() {
        let dir = project();
        assert!(names(&dir, "flag:").is_empty());
        let angel = dir.path().join("cards/serra_angel.toml");
        std::fs::write(&angel, "name = \"Serra Angel\"\ntype_line = \"Creature — Angel\"\nflag = true\n").unwrap();
        std::fs::write(dir.path().join("cards/counterspell.toml"), "name = \"Counterspell\"\nflag = true\n").unwrap();
        let anna = card::reviews::Author { login: Some("anna".into()), name: None };
        let comment = |text: &str, time: i64, kind| {
            card::reviews::write(dir.path(), &angel, &anna, text, time, kind).unwrap();
        };
        comment("Too strong at 3 mana?", 100, card::reviews::Kind::Comment);
        comment("@anna reopened", 200, card::reviews::Kind::Reopens);
        assert_eq!(names(&dir, "flag:"), ["cards/", "cards/counterspell.toml", "cards/serra_angel.toml"]);
        assert_eq!(names(&dir, "flag:mana"), ["cards/", "cards/serra_angel.toml"]);
        assert!(names(&dir, "flag:reopened").is_empty(), "Resolve and Reopen comments aren't searched");
        assert_eq!(names(&dir, "flagged: counter"), ["cards/", "cards/counterspell.toml"]);
        let index = Index::build(dir.path());
        assert_eq!(index.flag(&angel), Some("@anna: Too strong at 3 mana?"));
        assert_eq!(index.flag(&dir.path().join("cards/counterspell.toml")), Some(""));
        assert_eq!(index.flag(&dir.path().join("cards/niv_mizzet_parun.toml")), None);
        assert_eq!(Query::parse("flag:").unwrap().scope, Scope::Flagged);
        // A resolved card's thread isn't flagged, so not searched.
        std::fs::write(&angel, "name = \"Serra Angel\"\n").unwrap();
        assert!(names(&dir, "strong").is_empty());
    }
}
