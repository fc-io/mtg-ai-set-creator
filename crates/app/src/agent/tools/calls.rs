//! What each of the server's tools does ([`call`]), read-only and inside
//! one set folder: cards are found among the set's card files and lore
//! pages through `card::lore::checked_path`, and a file whose real path
//! (symlinks followed) leaves the set is refused. Every answer is cut to
//! [`MAX_OUTPUT`] characters, and lists to at most [`MAX_RESULTS`] lines.
//! Only `scryfall_search` uses the network, through
//! [`crate::agent::scryfall`] (its User-Agent, rate limit and cache).

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::SystemTime;

use anyhow::{Context as _, bail};
use card::{Card, SetMeta};
use serde_json::Value;

use super::For;
use crate::agent::prompt::file_name;

/// The most characters a tool's answer has; longer ones are cut, saying so.
pub const MAX_OUTPUT: usize = 24_000;
/// The most lines a search answers with (`limit` picks fewer).
pub const MAX_RESULTS: usize = 40;
/// The default number of lines a search answers with.
pub const DEFAULT_RESULTS: usize = 15;
/// The most characters of proposed TOML a check takes.
pub const MAX_TOML: usize = 40_000;
/// The longest Scryfall query taken.
pub const MAX_QUERY: usize = 300;
/// A real card's Oracle text is cut to this many characters.
const ORACLE_CHARS: usize = 400;
/// A card's rules text in a search line is cut to this many characters.
const RULES_CHARS: usize = 200;

/// A card file of the set.
struct CardFile {
    /// As the agent names it: `bolt.toml`, `red/bolt.toml`.
    name: String,
    text: String,
    card: Option<Card>,
}

/// What a server's tools look in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Scope {
    /// The set in this folder.
    Set(PathBuf),
    /// The sets of a collection of the Play library at `library`: the one in
    /// this folder of it, or every collection's.
    Collection { library: PathBuf, folder: Option<String> },
}

impl Scope {
    /// The names of the tools it has.
    pub fn tools(&self) -> &'static [&'static str] {
        match self {
            Scope::Set(_) => &super::TOOLS,
            Scope::Collection { .. } => &super::PLAY_TOOLS,
        }
    }
}

/// The set as the tools read it, fresh for each call (the files may have
/// changed since the last).
struct Set {
    root: PathBuf,
    meta: SetMeta,
    cards: Vec<CardFile>,
}

/// A card file as the last call read it, by its path: its stamp (size,
/// modification time, inode), name, text and card as parsed (the set's
/// card types are given to it again with each call, as
/// `SetMeta::parse_card` does).
type Kept = HashMap<PathBuf, ((u64, Option<SystemTime>, u64), Arc<(String, String, Option<Card>)>)>;
/// By the set's folder: the server answers for one set, a test for many.
static KEPT: LazyLock<Mutex<HashMap<PathBuf, Kept>>> = LazyLock::new(Default::default);

#[cfg(test)]
thread_local! {
    /// Card files [`Set::load`] read on this thread, for the tests.
    pub static READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl Set {
    /// The set at `root` as it is now: a card file whose stamp is the one
    /// the last call read isn't read again.
    fn load(root: &Path) -> anyhow::Result<Set> {
        let root = card::platform::canonical(root)
            .with_context(|| format!("the set folder {} isn't there", root.display()))?;
        let meta = card::project::load_set(&root)?;
        let mut kept = KEPT.lock().ok().and_then(|mut kept| kept.remove(&root)).unwrap_or_default();
        let mut now = Kept::new();
        let mut real_dirs: HashMap<PathBuf, Option<PathBuf>> = HashMap::new();
        let mut cards = Vec::new();
        for path in card::project::card_files(&root) {
            let Ok(link) = path.symlink_metadata() else { continue };
            // A file that isn't a link is where its folder really is.
            let within = match (link.file_type().is_symlink(), path.parent(), path.file_name()) {
                (false, Some(dir), Some(name)) => real_dirs
                    .entry(dir.to_path_buf())
                    .or_insert_with(|| card::platform::canonical(dir).ok())
                    .as_ref()
                    .is_some_and(|real| real.join(name).starts_with(&root)),
                _ => inside(&root, &path),
            };
            if !within {
                continue;
            }
            let Ok(meta_now) = (if link.file_type().is_symlink() { path.metadata() } else { Ok(link) }) else {
                continue;
            };
            let stamp = (meta_now.len(), meta_now.modified().ok(), inode(&meta_now));
            let read = match kept.remove(&path) {
                Some((was, read)) if was == stamp => read,
                _ => {
                    #[cfg(test)]
                    READS.with(|reads| reads.set(reads.get() + 1));
                    let Ok(text) = std::fs::read_to_string(&path) else { continue };
                    let card = Card::from_toml(&text).ok();
                    Arc::new((file_name(&path), text, card))
                }
            };
            let (name, text, card) = &*read;
            let card = card.clone().map(|card| Card { types: meta.card_types.clone(), ..card });
            cards.push(CardFile { name: name.clone(), text: text.clone(), card });
            now.insert(path, (stamp, read));
        }
        if let Ok(mut kept) = KEPT.lock() {
            kept.insert(root.clone(), now);
        }
        Ok(Set { root, meta, cards })
    }

    /// The cards of a format's sets together, tokens left out, each named
    /// as decks name it (`SWE:shock`). The library is only read.
    fn load_collection(library: &Path, folder: Option<&str>) -> anyhow::Result<Set> {
        let library = card::play::Library::at(library);
        let (sets, _) = library.sets();
        let collections = library.collections().0.list;
        let mut codes: Vec<String> = match folder {
            Some(folder) => library.collection(folder)?.format.sets,
            None => collections.into_iter().flat_map(|collection| collection.format.sets).collect(),
        };
        codes.sort();
        codes.dedup();
        let mut all = Set { root: library.root().to_path_buf(), meta: SetMeta::default(), cards: Vec::new() };
        for (code, root) in sets.roots_of(&codes) {
            let ids = card::card_ids::ids(&root);
            let Ok(set) = Set::load(&root) else { continue };
            for file in set.cards {
                let is_token = file.card.as_ref().is_some_and(card::game::setup::is_token);
                let id = ids.iter().find(|id| file_name(&id.path) == file.name);
                if let Some(id) = id.filter(|_| !is_token) {
                    all.cards.push(CardFile { name: format!("{code}:{}", id.id), ..file });
                }
            }
        }
        Ok(all)
    }

    /// The card a `file` (`bolt.toml`, `card/red/bolt.toml`) or `name`
    /// names: a file name first, then a card name (any case, accents folded).
    fn find(&self, file: Option<&str>, name: Option<&str>) -> anyhow::Result<&CardFile> {
        if let Some(file) = file.map(str::trim).filter(|file| !file.is_empty()) {
            let file = file.replace('\\', "/");
            let file = file.trim_start_matches("./");
            let file = file.strip_prefix("card/").or_else(|| file.strip_prefix("cards/")).unwrap_or(file);
            // A format's cards are named without the ending: `SWE:shock`.
            let bare = file.trim_end_matches(".toml");
            if let Some(found) = self.cards.iter().find(|card| card.name.eq_ignore_ascii_case(bare)) {
                return Ok(found);
            }
            let with_ext = if file.ends_with(".toml") { file.to_string() } else { format!("{file}.toml") };
            if let Some(found) = self.cards.iter().find(|card| card.name == with_ext) {
                return Ok(found);
            }
            let base = |name: &str| name.rsplit('/').next().unwrap_or(name).to_string();
            let mut same: Vec<_> = self.cards.iter().filter(|card| base(&card.name) == base(&with_ext)).collect();
            if same.len() == 1 {
                return Ok(same.remove(0));
            }
            if name.is_none() {
                bail!("There is no card file {file} in this set.");
            }
        }
        let Some(name) = name.map(str::trim).filter(|name| !name.is_empty()) else {
            bail!("Give a file or a name.");
        };
        let wanted = card::fold::fold(name).to_lowercase();
        let matches = |card: &Card| {
            let full = card::fold::fold(&card.full_name()).to_lowercase();
            let front = card::fold::fold(&card.name).to_lowercase();
            full == wanted || front == wanted || full.split(" // ").any(|face| face == wanted)
        };
        self.cards
            .iter()
            .find(|file| file.card.as_ref().is_some_and(matches))
            .with_context(|| format!("No card in this set is named {name}."))
    }

    fn parsed(&self) -> impl Iterator<Item = (&CardFile, &Card)> {
        self.cards.iter().filter_map(|file| Some((file, file.card.as_ref()?)))
    }
}

/// Whether `path`'s real location is inside `root` (already canonical).
/// The file's inode: a file written anew (through a temporary file) is
/// another file.
fn inode(meta: &std::fs::Metadata) -> u64 {
    #[cfg(unix)]
    return std::os::unix::fs::MetadataExt::ino(meta);
    #[cfg(not(unix))]
    return 0;
}

fn inside(root: &Path, path: &Path) -> bool {
    card::platform::canonical(path).is_ok_and(|real| real.starts_with(root))
}

/// [`told`] the model: runs tool `name` with `args` in `scope`: its text answer, or
/// what went wrong (an MCP tool error the model reads).
pub fn call_in(scope: &Scope, name: &str, args: &Value) -> anyhow::Result<String> {
    told(scope, name, args, For::Model)
}

/// Runs tool `name` with `args` in `scope`, its answer worded for `reader`.
pub fn told(scope: &Scope, name: &str, args: &Value, reader: For) -> anyhow::Result<String> {
    let (library, folder) = match scope {
        Scope::Set(root) => return in_set(root, name, args, reader),
        Scope::Collection { library, folder } => (library, folder.as_deref()),
    };
    let text = match name {
        "read_card" => read_card(&Set::load_collection(library, folder)?, args)?,
        "search_cards" => search_cards(&Set::load_collection(library, folder)?, args)?,
        "read_decks" => super::play::read_decks(library, folder, args, reader)?,
        "read_comments" => super::comments::decks(library, folder, args, reader)?,
        "read_history" => super::history::library(library, folder, args, reader)?,
        "draw_odds" => super::play::draw_odds(library, folder, args, reader)?,
        "suggest_swaps" => super::play::suggest_swaps(library, folder, args, reader)?,
        "sample_hands" => super::play::sample_hands(library, folder, args, reader)?,
        "how_to" => how_to(&crate::agent::play::guide::TOPICS, args)?,
        other => bail!("There is no tool {other}."),
    };
    Ok(bound(&text, MAX_OUTPUT))
}

/// [`call_in`] a set, for the tests.
#[cfg(test)]
pub fn call(root: &Path, name: &str, args: &Value) -> anyhow::Result<String> {
    in_set(root, name, args, For::Model)
}

fn in_set(root: &Path, name: &str, args: &Value, reader: For) -> anyhow::Result<String> {
    let text = match name {
        "read_card" => read_card(&Set::load(root)?, args)?,
        "search_cards" => search_cards(&Set::load(root)?, args)?,
        "read_lore" => read_lore(&Set::load(root)?, args)?,
        "search_lore" => search_lore(&Set::load(root)?, args)?,
        "lint_card" => lint_card(&Set::load(root)?, args)?,
        "check_fit" => check_fit(&Set::load(root)?, args)?,
        "set_facts" => set_facts(&Set::load(root)?),
        "scryfall_search" => scryfall_search(args)?,
        "compare_sets" => {
            let set = Set::load(root)?;
            let cards: Vec<&Card> = set.parsed().map(|(_, card)| card).collect();
            super::compare::sets(&set.root, &set.meta.name, &cards, args, reader)?
        }
        "list_lints" => list_lints(&Set::load(root)?, args, reader)?,
        "how_to" => how_to(&crate::agent::guide::topics(), args)?,
        "read_history" => read_history(root, args, reader)?,
        "read_comments" => read_comments(&Set::load(root)?, args, reader)?,
        other => bail!("There is no tool {other}."),
    };
    Ok(bound(&text, MAX_OUTPUT))
}

/// Every lint of the set's cards (or of those asked for), counted by kind.
fn list_lints(set: &Set, args: &Value, reader: For) -> anyhow::Result<String> {
    use crate::agent::set_lints::{Linted, check_ids, list, of_card};
    let asked = super::play::names(args.get("cards"));
    let files: Vec<&CardFile> = match asked.is_empty() {
        true => set.cards.iter().collect(),
        false => asked.iter().map(|name| set.find(Some(name), Some(name))).collect::<anyhow::Result<_>>()?,
    };
    let linted = |file: &&CardFile| Linted {
        file: file.name.clone(),
        name: file.card.as_ref().map_or_else(|| file.name.clone(), Card::full_name),
        lints: of_card(&set.root, &set.meta, &file.text),
    };
    let cards: Vec<Linted> = files.iter().map(linted).collect();
    let ids = crate::agent::set_lints::ids_of(&set.meta, &super::play::names(args.get("kinds")))?;
    check_ids(&cards, &ids)?;
    Ok(list(&cards, &ids, !asked.is_empty(), reader))
}

/// The history of a card, a page or the goals, or the set's last changes.
fn read_history(root: &Path, args: &Value, reader: For) -> anyhow::Result<String> {
    let Some(of) = str_arg(args, "of") else { return super::history::set(root, None, args, reader) };
    let set = Set::load(root)?;
    let plain = [card::goals::GOALS_FILE, card::project::SET_FILE, "notes.md"];
    let file = if plain.contains(&of) {
        let title = match of {
            card::goals::GOALS_FILE => "the goals",
            card::project::SET_FILE => "the set's settings",
            _ => "the Agent Instructions",
        };
        (of.to_owned(), if reader == For::Person { title.to_owned() } else { of.to_owned() })
    } else if of.ends_with(".md") || of.starts_with("lore/") {
        let path = card::lore::checked_path(&set.root, of.trim_start_matches("lore/"))?;
        let rel = card::paths::rel(&set.root, &path);
        let title = crate::agent::archiving::page_title(&path).filter(|_| reader == For::Person);
        (rel.clone(), title.unwrap_or(rel))
    } else {
        let file = set.find(Some(of), Some(of))?;
        let path = card::folders::cards_dir(&set.root).join(&file.name);
        (card::paths::rel(&set.root, &path), file.card.as_ref().map_or_else(|| file.name.clone(), Card::full_name))
    };
    super::history::set(&set.root, Some(file), args, reader)
}

/// The review thread of a card, whole, or which cards have one.
fn read_comments(set: &Set, args: &Value, reader: For) -> anyhow::Result<String> {
    use super::comments;
    let path = |file: &CardFile| card::folders::cards_dir(&set.root).join(&file.name);
    let title = |file: &CardFile| {
        let name = file.card.as_ref().map(Card::full_name).unwrap_or_default();
        if reader == For::Person { name } else { format!("{name} ({})", file.name) }
    };
    let flagged = |file: &CardFile| file.card.as_ref().is_some_and(|card| card.flag.is_some());
    let Some(of) = str_arg(args, "of") else {
        let mut threads = card::reviews::index(&set.root);
        let all =
            set.cards.iter().map(|file| (title(file), flagged(file), threads.remove(&path(file)).unwrap_or_default()));
        return Ok(comments::list(all.collect(), reader));
    };
    let file = set.find(Some(of), Some(of))?;
    Ok(comments::thread(&title(file), flagged(file), &card::reviews::thread_of(&set.root, &path(file)), reader))
}

/// How the actions of the topics asked for work.
fn how_to(topics: &[super::Topic], args: &Value) -> anyhow::Result<String> {
    let asked = super::play::names(args.get("topics").or_else(|| args.get("topic")));
    let all = || topics.iter().map(|topic| topic.name).collect::<Vec<_>>().join(", ");
    if asked.is_empty() {
        bail!("Give a topic: {}.", all());
    }
    let mut out = Vec::new();
    for name in &asked {
        // An action's name finds its topic too.
        let is = |topic: &&super::Topic| {
            topic.name.eq_ignore_ascii_case(name)
                || topic.about.split(|c: char| !c.is_alphanumeric() && c != '_').any(|word| word == name)
        };
        let Some(topic) = topics.iter().find(is) else { bail!("There is no topic {name}: {}.", all()) };
        let text = format!("# {}\n{}", topic.name, topic.text);
        if !out.contains(&text) {
            out.push(text);
        }
    }
    Ok(out.join("\n\n"))
}

/// `text` cut to `max` characters, saying how much was left out.
pub fn bound(text: &str, max: usize) -> String {
    let count = text.chars().count();
    if count <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max).collect();
    let _ = write!(out, "\n… (cut: {} more characters)", count - max);
    out
}

fn cut(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max).collect();
    out.push('…');
    out
}

pub(super) fn str_arg<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key)?.as_str().map(str::trim).filter(|value| !value.is_empty())
}

fn limit(args: &Value) -> usize {
    args.get("limit").and_then(Value::as_u64).map_or(DEFAULT_RESULTS, |n| n as usize).clamp(1, MAX_RESULTS)
}

fn read_card(set: &Set, args: &Value) -> anyhow::Result<String> {
    let file = set.find(str_arg(args, "file"), str_arg(args, "name"))?;
    let note = if file.card.is_none() { " (it doesn't parse)" } else { "" };
    Ok(format!("# {}{note}\n```toml\n{}\n```", file.name, file.text.trim_end()))
}

/// The card's line, as the request's card list has it (shorter).
fn card_line(file: &CardFile, card: &Card) -> String {
    let field = |value: &Option<String>| value.clone().unwrap_or_default();
    let pt = match (&card.power, &card.toughness, &card.loyalty) {
        (Some(p), Some(t), _) => format!("{p}/{t}"),
        (_, _, Some(l)) => format!("loyalty {l}"),
        _ => String::new(),
    };
    let cost = match card.mana_cost.as_deref().map(str::trim) {
        None | Some("") => String::new(),
        Some(cost) => format!("{cost} ({})", card.mana_value()),
    };
    format!(
        "{} | {} | {} | {} | {} | {} | {}",
        file.name,
        card.full_name(),
        cost,
        field(&card.type_line),
        field(&card.rarity),
        pt,
        cut(&field(&card.rules_text).replace('\n', " / "), RULES_CHARS)
    )
}

/// Every face's text, lower case and accents folded, for searching.
fn searchable(card: &Card, field: impl Fn(&Card) -> Option<String>) -> String {
    let faces: Vec<String> = card.face_cards().iter().map(|face| field(face).unwrap_or_default()).collect();
    card::fold::fold(&faces.join("\n")).to_lowercase()
}

/// The card's colors as WUBRG letters, from its costs (every face) and
/// color indicator.
fn color_letters(card: &Card) -> String {
    let mut letters: Vec<char> = Vec::new();
    for face in card.face_cards() {
        let cost = face.mana_cost.clone().unwrap_or_default();
        letters.extend(card::mana::colors(&cost).into_iter().map(|color| color.letter()));
        // A color indicator: only on a face without a cost (a back face's
        // given color is its frame's).
        if let Some(color) = face.color.as_deref().filter(|_| cost.trim().is_empty() && face.faces.is_empty()) {
            let color = color.to_lowercase();
            for (word, letter) in [("white", 'W'), ("blue", 'U'), ("black", 'B'), ("red", 'R'), ("green", 'G')] {
                if color.contains(word) {
                    letters.push(letter);
                }
            }
        }
    }
    letters.sort_by_key(|letter| "WUBRG".find(*letter));
    letters.dedup();
    letters.into_iter().collect()
}

/// Whether `card` has the colors `wanted` asks for: WUBRG letters (the
/// card has each), `colorless` or `multicolor`.
fn color_matches(card: &Card, wanted: &str) -> bool {
    let have = color_letters(card);
    match wanted.trim().to_lowercase().as_str() {
        "c" | "colorless" => have.is_empty(),
        "m" | "multicolor" | "multicolored" | "gold" => have.len() > 1,
        letters => letters.chars().filter(|c| !c.is_whitespace()).all(|c| have.contains(c.to_ascii_uppercase())),
    }
}

/// What a search asks of a card: all that is given.
pub(super) struct Filter {
    text: Option<String>,
    name: Option<String>,
    kind: Option<String>,
    keyword: Option<String>,
    rarity: Option<String>,
    color: Option<String>,
    mana_value: Option<u64>,
}

impl Filter {
    pub(super) fn of(args: &Value) -> Filter {
        let fold = |key: &str| str_arg(args, key).map(|text| card::fold::fold(text).to_lowercase());
        Filter {
            text: fold("text"),
            name: fold("name"),
            kind: fold("type"),
            keyword: fold("keyword"),
            rarity: str_arg(args, "rarity").map(str::to_lowercase),
            color: str_arg(args, "color").map(str::to_owned),
            mana_value: args.get("mana_value").and_then(Value::as_u64),
        }
    }

    pub(super) fn takes(&self, card: &Card) -> bool {
        self.name.as_ref().is_none_or(|name| searchable(card, |c| Some(c.name.clone())).contains(name))
            && self.text.as_ref().is_none_or(|text| {
                searchable(card, |c| Some(format!("{}\n{}", c.name, c.rules_text.clone().unwrap_or_default())))
                    .contains(text)
            })
            && self.kind.as_ref().is_none_or(|kind| searchable(card, |c| c.type_line.clone()).contains(kind))
            && self.keyword.as_ref().is_none_or(|keyword| searchable(card, |c| c.rules_text.clone()).contains(keyword))
            && (self.rarity.as_ref())
                .is_none_or(|rarity| card.rarity.as_deref().is_some_and(|r| r.eq_ignore_ascii_case(rarity)))
            && self.color.as_ref().is_none_or(|color| color_matches(card, color))
            && self.mana_value.is_none_or(|mv| u64::from(card.mana_value()) == mv)
    }
}

fn search_cards(set: &Set, args: &Value) -> anyhow::Result<String> {
    let filter = Filter::of(args);
    let found: Vec<String> =
        set.parsed().filter(|(_, card)| filter.takes(card)).map(|(file, card)| card_line(file, card)).collect();
    if found.is_empty() {
        return Ok("No cards match.".into());
    }
    let shown = limit(args);
    let mut out = format!(
        "{} of {} cards match: file | name | cost (mana value) | type | rarity | P/T | rules\n",
        found.len(),
        set.cards.len()
    );
    for line in found.iter().take(shown) {
        let _ = writeln!(out, "{line}");
    }
    if found.len() > shown {
        let _ = writeln!(out, "… {} more (narrow the search, or raise limit up to {MAX_RESULTS})", found.len() - shown);
    }
    Ok(out)
}

fn read_lore(set: &Set, args: &Value) -> anyhow::Result<String> {
    let Some(page) = str_arg(args, "page") else { bail!("Give a page: characters/keiga.md.") };
    let path = card::lore::checked_path(&set.root, page)?;
    if !path.is_file() || !inside(&set.root, &path) {
        bail!("There is no lore page {page} in this set.");
    }
    let text = std::fs::read_to_string(&path)?;
    let id = card::lore::page_id(&set.root, &path).unwrap_or_else(|| page.to_string());
    Ok(format!("# lore/{id}.md\n{}", text.trim_end()))
}

fn search_lore(set: &Set, args: &Value) -> anyhow::Result<String> {
    let Some(query) = str_arg(args, "query") else { bail!("Give a query.") };
    let wanted = card::fold::fold(query).to_lowercase();
    let shown = limit(args);
    let mut found = Vec::new();
    for page in card::lore::pages(&set.root) {
        if !inside(&set.root, &page.path) {
            continue;
        }
        let in_id = card::fold::fold(&page.id).to_lowercase().contains(&wanted);
        let lines: Vec<&str> =
            page.text.lines().filter(|line| card::fold::fold(line).to_lowercase().contains(&wanted)).take(3).collect();
        if in_id || !lines.is_empty() {
            let snippets: Vec<String> = lines.iter().map(|line| cut(line.trim(), 160)).collect();
            found.push(format!("{}.md: {}", page.id, snippets.join(" / ")));
        }
    }
    if found.is_empty() {
        return Ok(format!("No lore page mentions “{query}”."));
    }
    let mut out = format!("{} lore pages match (read one with read_lore):\n", found.len());
    for line in found.iter().take(shown) {
        let _ = writeln!(out, "{line}");
    }
    if found.len() > shown {
        let _ = writeln!(out, "… {} more", found.len() - shown);
    }
    Ok(out)
}

/// The card a check is about: proposed `toml`, else a card of the set.
fn card_to_check(set: &Set, args: &Value) -> anyhow::Result<(String, Card)> {
    if let Some(text) = args.get("toml").and_then(Value::as_str).filter(|text| !text.trim().is_empty()) {
        if text.chars().count() > MAX_TOML {
            bail!("The TOML is over {MAX_TOML} characters.");
        }
        let card = set.meta.parse_card(text).map_err(|err| anyhow::anyhow!("The TOML doesn't parse: {err}"))?;
        return Ok(("The proposed card".into(), card));
    }
    let file = set.find(str_arg(args, "file"), str_arg(args, "name"))?;
    match &file.card {
        Some(card) => Ok((file.name.clone(), card.clone())),
        None => {
            let err = set.meta.parse_card(&file.text).err().map(|err| err.to_string()).unwrap_or_default();
            bail!("{} doesn't parse: {err}", file.name)
        }
    }
}

fn lint_card(set: &Set, args: &Value) -> anyhow::Result<String> {
    let (what, card) = card_to_check(set, args)?;
    let lints = card::lint::lint_for_set(&card, &set.meta);
    Ok(match lints.is_empty() {
        true => format!("{what}: no lints."),
        false => format!("{what}: {} lints\n{}", lints.len(), card::lint::summary(&lints)),
    })
}

fn check_fit(set: &Set, args: &Value) -> anyhow::Result<String> {
    let (what, card) = card_to_check(set, args)?;
    let overflows = card_render::fit::overflows(&card, &set.meta, &set.root);
    Ok(match overflows.is_empty() {
        true => format!("{what}: everything fits at a readable size."),
        false => {
            let lines: Vec<String> = overflows.iter().map(|overflow| overflow.message()).collect();
            format!("{what}: {}\nShorten the text (or move flavor text out) until it fits.", lines.join("\n"))
        }
    })
}

fn set_facts(set: &Set) -> String {
    let cards: Vec<&Card> = set.parsed().map(|(_, card)| card).collect();
    let facts = card::set_facts::summary(&set.meta, &cards);
    match facts.is_empty() {
        true => "The set has no cards yet.".into(),
        false => facts,
    }
}

fn scryfall_search(args: &Value) -> anyhow::Result<String> {
    let Some(query) = str_arg(args, "query") else {
        bail!("Give a Scryfall query: t:creature c=r mv=2 r:common.");
    };
    if query.chars().count() > MAX_QUERY {
        bail!("The query is over {MAX_QUERY} characters.");
    }
    let cards = crate::agent::scryfall::search(query)?;
    Ok(scryfall_lines(query, &cards, limit(args)))
}

/// Real cards as compact Oracle lines.
pub fn scryfall_lines(query: &str, cards: &[crate::agent::scryfall::RealCard], shown: usize) -> String {
    if cards.is_empty() {
        return format!("Scryfall finds no cards for “{query}”.");
    }
    let mut out =
        format!("{} real cards (most played first): name | cost | type | rarity | P/T | Oracle text\n", cards.len());
    for real in cards.iter().take(shown) {
        let _ = writeln!(
            out,
            "{} | {} | {} | {} | {} | {}",
            real.name,
            real.mana_cost,
            real.type_line,
            real.rarity,
            real.stats(),
            cut(&real.oracle_text.replace('\n', " / "), ORACLE_CHARS)
        );
    }
    if cards.len() > shown {
        let _ = writeln!(out, "… {} more on this page", cards.len() - shown);
    }
    out
}
