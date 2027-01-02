//! The agent in Play Mode's Constructed (`docs/agent.md`, "Decks"): what a
//! request tells it of the Play library in place of a set
//! ([`PlayContext`], [`sections`]), its instructions ([`system_prompt`]),
//! the actions it changes decks and collections with ([`desk`]) and the check
//! of what it wrote ([`check`]). Everything around them is the set
//! editor's agent: the answer's block, the list of changes, the batches,
//! the repair round, Undo and the history's marks.
//!
//! It writes only the Play library's decks and `format.toml`s: an action
//! names a deck or a collection, never a path, and `card::play::Library`
//! writes the changes ([`card::play::PlayChange`]). A set's
//! [`super::AgentAction`]s are never read here, and refused by the workspace.

pub mod asking;
pub mod check;
pub mod deleted;
pub mod desk;
pub mod flagged;
pub mod guide;
pub mod index;
pub mod moving;
pub mod placing;
pub mod pools;
pub mod reading;
pub mod sorting;
pub mod stub;
pub mod written;

pub use guide::{TOOLS_PROMPT, system_prompt};

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::Arc;

use card::Card;
use card::decks::{Basics, DeckFile, Part, dir_of, in_dir};
use card::play::{Collection, How, Library, Pool, Sets, split_key};

use super::prompt_parts::{Priority, Section};
use super::relevance;
use super::review::FieldChange;
use crate::deck_view::DeckFacts;

/// The field of a change that says where a deck or folder goes.
pub const PLACE: &str = "in";

/// The field of a change that says to what size Suggest Lands filled a deck.
pub const LANDS: &str = "Suggested lands to";

/// The panel's first message in Constructed.
pub const GREETING: &str = "Hi! Ask me to build a deck from a format's cards, fix a deck's mana, trim it to 60 or put \
                            together a sideboard, or ask how the open deck plays. I change the decks and collections \
                            themselves, with Undo under each answer; I never touch a set's cards.";

/// A deck as the player has it now, edits not saved yet included.
#[derive(Clone, Debug, PartialEq)]
pub struct OpenDeck {
    /// Its key, `SWE + NOR/Burn`.
    pub key: String,
    pub deck: DeckFile,
    /// The columns each section is drawn with, as [`Part::ALL`] has them;
    /// none for one not drawn.
    pub across: [Option<usize>; 3],
}

impl OpenDeck {
    /// The deck `key`, not drawn anywhere.
    pub fn of(key: impl Into<String>, deck: DeckFile) -> OpenDeck {
        OpenDeck { key: key.into(), deck, across: [None; 3] }
    }

    pub fn across(&self, part: Part) -> Option<usize> {
        Part::ALL.iter().position(|of| *of == part).and_then(|at| self.across[at])
    }
}

/// A deck of the library, as the list has it.
#[derive(Clone, Debug, PartialEq)]
pub struct Listed {
    pub key: String,
    pub name: String,
    /// Cards in its main deck.
    pub main: usize,
    /// Flagged for review.
    pub flagged: bool,
}

/// What a request knows of the Play library.
#[derive(Clone, Debug, Default)]
pub struct PlayContext {
    /// The library's folder.
    pub root: PathBuf,
    pub sets: Sets,
    pub collections: Vec<Collection>,
    pub decks: Vec<Listed>,
    /// The folders of the collections' decks, as keys (`Modern/Aggro/Red`).
    pub dirs: Vec<String>,
    /// The folders of the collections shared on GitHub.
    pub shared: BTreeSet<String>,
    /// The player's own message, whose pasted deck list an answer may make a
    /// deck of ([`desk::pasted`]).
    pub message: String,
    /// The agent has no lookup tools, so what it could look up comes along
    /// when the message is about it.
    pub no_tools: bool,
    /// The app's question the player may be answering.
    pub question: Option<deleted::Question>,
    /// Or whether to make a swap in several decks.
    pub swap: Option<desk::swap::Question>,
    /// The folder of the open tab's collection, if any.
    pub collection: Option<String>,
    pub open: Option<OpenDeck>,
    /// The other decks open in tabs.
    pub tabs: Vec<OpenDeck>,
    /// The open format's cards (and those of other sets its open decks
    /// name), read off the main thread ([`Self::load`]).
    pub pool: Arc<Pool>,
    /// The sets [`Self::pool`] was read from when a view of the workspace
    /// read it (the open deck's, the collection's cards): [`Self::load`]
    /// keeps it while it is as read.
    pub pool_sets: Option<Sets>,
}

impl PlayContext {
    /// The library at `root` as its files have it, for a request without a
    /// window (the evals); `open`: the open deck's key, or a collection's folder.
    pub fn of_library(library: &Library, open: Option<&str>) -> anyhow::Result<PlayContext> {
        let (sets, _) = library.sets();
        let collections = library.collections().0.list;
        let mut context = PlayContext {
            root: library.root().to_path_buf(),
            decks: Listed::of_library(library, &collections),
            dirs: library.deck_folders(),
            shared: PlayContext::shared_of(library),
            collections,
            sets,
            ..Default::default()
        };
        context.collection = match (open, context.collections.as_slice()) {
            (Some(open), _) => Some(open.split('/').next().unwrap_or(open).to_owned()),
            (None, [only]) => Some(only.folder.clone()),
            _ => None,
        };
        if let Some(key) = open.filter(|open| open.contains('/')) {
            context.open = Some(OpenDeck::of(key, library.deck(key)?));
        }
        context.load();
        Ok(context)
    }

    /// The collections of `library` shared on GitHub, by their folders.
    pub fn shared_of(library: &Library) -> BTreeSet<String> {
        let folders = library.collections().0.list.into_iter().map(|collection| collection.folder);
        folders.filter(|folder| library.is_shared(folder)).collect()
    }

    /// What a folder of decks is called: "Aggro/Red in Modern", "Modern".
    pub fn place_name(&self, key: &str) -> String {
        let (folder, dir) = split_key(key).unwrap_or((key, ""));
        let name = self.collection_in(folder).map_or(folder, |collection| &collection.name);
        if dir.is_empty() { name.to_owned() } else { format!("{dir} in {name}") }
    }

    /// "Burn in Modern", "Aggro/Burn in Modern".
    fn deck_name(&self, open: &OpenDeck) -> String {
        let (folder, stem) = split_key(&open.key).unwrap_or(("", &open.key));
        let name = match open.deck.name.trim() {
            "" => card::decks::base_of(stem),
            name => name,
        };
        let place = self.collection_in(folder).map_or(folder, |collection| &collection.name);
        format!("{} in {place}", in_dir(dir_of(stem), name))
    }

    /// [`Self::deck_name`] of the deck `key` of the library.
    pub fn key_name(&self, key: &str) -> String {
        let name = self.decks.iter().find(|deck| deck.key == key).map(|deck| deck.name.clone());
        self.deck_name(&OpenDeck::of(key, DeckFile { name: name.unwrap_or_default(), ..Default::default() }))
    }

    pub fn collection_in(&self, folder: &str) -> Option<&Collection> {
        self.collections.iter().find(|collection| collection.folder == folder)
    }

    fn open_collection(&self) -> Option<&Collection> {
        self.collection_in(self.collection.as_deref()?)
    }

    /// Reads the open format's cards ([`Self::pool`]) as their files have
    /// them now: the pool a view read, or one read for an earlier request,
    /// while it is as read ([`pools::current`]); its sets as the views read
    /// them ([`Sets::for_format`]).
    pub fn load(&mut self) {
        let offered = self.pool_sets.take().map(|from| (self.pool.clone(), from));
        let Some(collection) = self.open_collection() else { return };
        let mut codes = collection.format.sets.clone();
        for open in self.open.iter().chain(&self.tabs) {
            codes.extend(crate::deck_view::deck_codes(&open.deck));
        }
        codes.sort();
        codes.dedup();
        let sets = self.sets.clone().for_format(Some(&collection.format));
        self.pool = pools::current(&sets, &codes, offered);
    }

    /// The format's cards a deck may hold, a reprint once: no tokens, none
    /// of another set's an old line names ([`index`], made once a pool).
    pub fn index(&self) -> Arc<index::CardIndex> {
        let format = self.open_collection().map(|collection| collection.format.sets.as_slice());
        index::of(&self.pool, format)
    }

    /// How many cards the request is about, for its size budget: a reprint
    /// once.
    pub fn card_count(&self) -> usize {
        self.index().len()
    }
}

impl Listed {
    /// Every deck of `collections` of `library`, in the sidebar's order, as
    /// its file has it (no cards read).
    pub fn of_library(library: &Library, collections: &[Collection]) -> Vec<Listed> {
        let mut out = Vec::new();
        for collection in collections {
            for stem in card::decks::stems(&library.collection_dir(&collection.folder)) {
                let key = card::play::deck_key(&collection.folder, &stem);
                let name = card::decks::base_of(&stem);
                out.push(match library.deck(&key) {
                    Ok(deck) => Listed {
                        name: match deck.name.trim() {
                            "" => name.to_owned(),
                            own => own.to_owned(),
                        },
                        main: deck.main_count(),
                        flagged: deck.is_flagged(),
                        key,
                    },
                    Err(_) => Listed { key, name: name.to_owned(), main: 0, flagged: false },
                });
            }
        }
        out
    }
}

/// Notes are cut to this many characters in a request.
const NOTES_CHARS: usize = 8_000;
fn cut(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text.to_owned(),
    }
}

/// A card on one line after its key: name, cost, type, stats and rules
/// text of every face, the rules cut to `rules` characters.
pub(in crate::agent) fn describe(card: &Card, rules: usize) -> String {
    let faces: Vec<String> = card
        .each_face()
        .iter()
        .map(|face| {
            let mut out = face.name.clone();
            if let Some(cost) = face.mana_cost.as_deref().filter(|cost| !cost.trim().is_empty()) {
                let _ = write!(out, " {cost}");
            }
            if let Some(colors) = face.untold_colors() {
                let _ = write!(out, " ({colors})");
            }
            if let Some(types) = &face.type_line {
                let _ = write!(out, " · {types}");
            }
            let _ = match (&face.power, &face.toughness, &face.loyalty) {
                (Some(power), Some(toughness), _) => write!(out, " · {power}/{toughness}"),
                (_, _, Some(loyalty)) => write!(out, " · loyalty {loyalty}"),
                _ => Ok(()),
            };
            if let Some(text) = face.rules_text.as_deref().filter(|text| !text.trim().is_empty()) {
                let _ = write!(out, " · {}", cut(&text.replace('\n', " / "), rules));
            }
            out
        })
        .collect();
    faces.join(" // ")
}

/// The request's parts: the library's collections and decks, the other decks
/// open in tabs, the collection's card list, its cards the message is most
/// about in full, and the open deck. The budget trims the card list to its
/// smaller forms as it does a set's; a form that can't fit in the budget at
/// all isn't made, and a format too big for every form gets a summary that
/// points at the lookup tools ([`index::CardIndex::forms`]).
/// AI prompt: constructed-request
pub fn sections(play: &PlayContext, message: &str) -> Vec<Section> {
    use Priority::*;
    let mut out = vec![library_section(play)];
    out.push(Section::new("other decks", "The other decks open in tabs", tabs_text(play)).priority(LorePages));
    let index = play.index();
    if !index.is_empty() {
        let mut forms = index.forms(super::prompt_parts::budget_chars(index.len()), !play.no_tools).into_iter();
        let list = forms.next().unwrap_or_default();
        out.push(Section::new("cards", "The format's cards", list).priority(SetMap).smaller(forms.collect()));
        let relevant = relevant_text(play, &index, message);
        out.push(Section::new("relevant", "The cards for this request", relevant).per_message().priority(LorePages));
    }
    if play.no_tools {
        let named = reading::named(play, message);
        out.push(Section::new("named decks", "The decks it names", named).per_message().priority(LorePages));
    }
    let mut archived = deleted::facts(play, message);
    if let Some(question) = &play.question {
        archived.push_str(&question.facts());
    }
    if !archived.is_empty() {
        out.push(Section::new("archived decks", "The archived decks", archived).per_message().priority(LorePages));
    }
    if let Some(swap) = &play.swap {
        out.push(Section::new("question", "The app's question", swap.facts()).per_message());
    }
    // Trimmable, unlike a set's open card: a deck may have hundreds of lines.
    let open = Section::new("open deck", "The open deck", open_text(play, true)).always();
    out.push(open.priority(SetFacts).smaller(vec![open_text(play, false)]));
    out
}

fn library_section(play: &PlayContext) -> Section {
    let text = |decks: bool| {
        let mut out = String::from("# The Play library\nSets to make collections of: ");
        let sets: Vec<String> = play
            .sets
            .list()
            .iter()
            .filter(|set| !set.is_missing())
            .map(|set| format!("{} ({})", set.code, set.name))
            .collect();
        out.push_str(&if sets.is_empty() { "none".to_owned() } else { sets.join(", ") });
        out.push_str("\nCollections: each with its sets and its decks (cards in the main deck); Aggro/Burn is the deck Burn in the folder Aggro\n");
        if play.collections.is_empty() {
            out.push_str("- none yet\n");
        }
        for collection in &play.collections {
            let open =
                if play.collection.as_deref() == Some(&collection.folder) { " (the open collection)" } else { "" };
            let shared = if play.shared.contains(&collection.folder) { " (shared)" } else { "" };
            let _ = write!(out, "- {}{open}{shared}: {}", collection.name, collection.format.sets.join(", "));
            if collection.folder != collection.name {
                let _ = write!(out, "; its decks' keys start with {}/", collection.folder);
            }
            let own: Vec<String> = play
                .decks
                .iter()
                .filter(|deck| deck.key.split('/').next() == Some(&collection.folder))
                .map(|deck| {
                    let dir = split_key(&deck.key).map_or("", |(_, stem)| dir_of(stem));
                    let flag = if deck.flagged { ", FLAGGED" } else { "" };
                    format!("{} ({}{flag})", in_dir(dir, &deck.name), deck.main)
                })
                .collect();
            let _ = match (own.is_empty(), decks) {
                (true, _) => writeln!(out, ". No decks"),
                (false, true) => writeln!(out, ". Decks: {}", own.join(", ")),
                (false, false) => writeln!(out, ". {} decks", own.len()),
            };
            // Those with a deck show in its name.
            let empty = |dir: &str| !play.decks.iter().any(|deck| deck.key.starts_with(&format!("{dir}/")));
            let none: Vec<&str> = (play.dirs.iter())
                .filter(|dir| empty(dir))
                .filter_map(|dir| split_key(dir).filter(|(own, _)| *own == collection.folder))
                .map(|(_, dir)| dir)
                .collect();
            if decks && !none.is_empty() {
                let _ = writeln!(out, "  Folders without decks: {}", none.join(", "));
            }
        }
        out
    };
    Section::new("library", "The Play library", text(true)).priority(Priority::SetFacts).smaller(vec![text(false)])
}

/// The list `deck`, part by part; each card's text with `text`, else its
/// name alone.
fn list_text(play: &PlayContext, deck: &DeckFile, text: bool) -> String {
    let mut out = String::new();
    for part in Part::ALL {
        let mut lines = Vec::new();
        for line in deck.lines(part).0 {
            let key = line.key();
            lines.push(match play.pool.get(&key) {
                Some(card) if text => format!("{} {key} | {}", line.count, describe(card, usize::MAX)),
                Some(card) => format!("{} {key} | {}", line.count, card.full_name()),
                None if card::decks::name_of(&key).is_some() => {
                    format!("{} {key} (only a name: no set of the format has it)", line.count)
                }
                None => format!("{} {key} (not in the format's sets)", line.count),
            });
        }
        lines.extend(basics_text(deck.basics_of(part)).map(|line| format!("{line} (basic lands)")));
        if !lines.is_empty() {
            let _ = writeln!(out, "## {} ({})\n{}", part.title(), deck.part_count(part), lines.join("\n"));
        }
    }
    if out.is_empty() {
        out.push_str("(It has no cards yet.)\n");
    }
    out
}

/// "10 Island, 14 Mountain"; nothing for none.
fn basics_text(basics: Basics) -> Option<String> {
    let counts = basics.counts().into_iter().enumerate().filter(|(_, n)| *n > 0);
    let some: Vec<String> = counts.map(|(ix, n)| format!("{n} {}", card::decks::basic_name(ix))).collect();
    (!some.is_empty()).then(|| some.join(", "))
}

fn deck_title(play: &PlayContext, open: &OpenDeck) -> String {
    let (folder, stem) = open.key.split_once('/').unwrap_or(("", &open.key));
    let name = if open.deck.name.trim().is_empty() { card::decks::base_of(stem) } else { open.deck.name.trim() };
    let collection = play.collection_in(folder).map_or(folder, |collection| &collection.name);
    format!("{name} (collection {collection}, key {})", open.key)
}

fn tabs_text(play: &PlayContext) -> String {
    if play.tabs.is_empty() {
        return String::new();
    }
    let mut out = String::from("\n# Other decks open in tabs\n");
    for open in &play.tabs {
        let list = list_text(play, &open.deck, false);
        let _ = writeln!(out, "# {}\n{list}{}\n", deck_title(play, open), sorting::facts(&open.deck));
    }
    out
}

/// The format's cards most like what `message` asks, whole, by the set
/// editor's ranking (over the facts `index` took of them once); the open
/// deck's own are in its list, and a card goes in once, however many
/// printings or versions it has. A message naming no color asks for the
/// open deck's.
fn relevant_text(play: &PlayContext, index: &index::CardIndex, message: &str) -> String {
    let lower = message.to_lowercase();
    let words = ["white", "blue", "black", "red", "green"];
    let mut asked = message.to_owned();
    if let Some(open) = play.open.as_ref().filter(|_| !words.iter().any(|word| card::lore::mentions(&lower, word))) {
        let mut colors = BTreeSet::new();
        for line in open.deck.lines(Part::Main).0 {
            let own = play.pool.get(&line.key()).map(|card| card.colors()).unwrap_or_default();
            colors.extend(own.into_iter().map(|color| color as usize));
        }
        for color in colors {
            let _ = write!(asked, " {}", words[color]);
        }
    }
    let held: BTreeSet<String> = (play.open.iter())
        .flat_map(|open| Part::ALL.into_iter().flat_map(|part| open.deck.lines(part).0))
        .map(|line| line.key())
        .collect();
    let mut names = std::collections::HashSet::new();
    let ranked: Vec<relevance::Scored> = relevance::rank_corpus(&index.corpus, &asked)
        .into_iter()
        .filter(|scored| !index.entries[scored.at].keys.iter().any(|key| held.contains(key)))
        .filter(|scored| {
            let name = play.pool.get(index.entries[scored.at].key()).map(Card::full_name);
            names.insert(name.unwrap_or_default())
        })
        .collect();
    let chosen = relevance::top_n(index.len(), ranked, |scored| scored.score);
    if chosen.is_empty() {
        return String::new();
    }
    let mut out = String::from(
        "\n# The format's cards this request is most about, whole (chosen by the app; the list above has every card)\n",
    );
    for scored in chosen {
        let key = index.entries[scored.at].key();
        if let Some(card) = play.pool.get(key) {
            let _ = writeln!(out, "{key} | {} ({})", describe(card, usize::MAX), scored.why.join(", "));
        }
    }
    out
}

/// The open deck: its list, notes, facts and the app's checks.
fn open_text(play: &PlayContext, text: bool) -> String {
    deck_text(play, "The open deck", text)
}

/// [`open_text`] of the open deck of `play`, called `what`.
fn deck_text(play: &PlayContext, what: &str, text: bool) -> String {
    let Some(open) = &play.open else {
        return match play.open_collection() {
            Some(collection) => format!("\n# No deck is open. The open collection is {}.\n", collection.name),
            None => "\n# No deck and no collection is open.\n".to_owned(),
        };
    };
    let deck = &open.deck;
    let mut out = format!("\n# {what}: {}\n{}", deck_title(play, open), list_text(play, deck, text));
    let _ = writeln!(out, "{}", sorting::facts(deck));
    if text {
        out.push_str(&placing::facts(open, &play.pool));
    }
    if !deck.notes.trim().is_empty() {
        let _ = writeln!(out, "## Its notes\n{}", cut(deck.notes.trim(), NOTES_CHARS));
    }
    out.push_str(&flagged::open_text(&play.root, &open.key, deck).unwrap_or_default());
    let collection = open.key.split_once('/').and_then(|(folder, _)| play.collection_in(folder));
    let facts = DeckFacts::of(&open.key, deck, &play.sets, &play.pool, collection);
    if facts.main > 0 {
        let _ = writeln!(out, "## Facts of the main deck, counted by the app\n{}", facts_text(play, deck, &facts));
    }
    let notes: Vec<String> =
        facts.illegal.iter().map(|illegal| &illegal.message).chain(&facts.hints).cloned().collect();
    if !notes.is_empty() {
        let shown: Vec<String> = notes.iter().take(40).map(|note| format!("- {note}")).collect();
        let _ = writeln!(out, "## The app's checks of it\n{}", shown.join("\n"));
    }
    out
}

/// "12 red, 4 green": counts by color, WUBRG then colorless.
fn colors_text(counts: &[usize]) -> String {
    let names = ["white", "blue", "black", "red", "green", "colorless"];
    let some: Vec<String> =
        counts.iter().zip(names).filter(|(n, _)| **n > 0).map(|(n, name)| format!("{n} {name}")).collect();
    if some.is_empty() { "none".to_owned() } else { some.join(", ") }
}

fn facts_text(play: &PlayContext, deck: &DeckFile, facts: &DeckFacts) -> String {
    let mut out = format!(
        "{} cards: {} lands, {} creatures, {} other spells",
        facts.main,
        facts.lands,
        facts.creatures,
        facts.main.saturating_sub(facts.lands + facts.creatures)
    );
    let curve = facts.curve.iter().enumerate().map(|(mv, n)| format!("{mv}{}: {n}", if mv == 6 { "+" } else { "" }));
    let _ = write!(out, "\nSpells by mana value: {}", curve.collect::<Vec<_>>().join(", "));
    let _ = write!(out, "\nSpells by color (a multicolor one in each): {}", colors_text(&facts.colors));
    let mut symbols = [0usize; 5];
    for line in deck.lines(Part::Main).0 {
        for symbol in
            play.pool.get(&line.key()).map(|card| card::mana::symbols(&card.colour_costs())).unwrap_or_default()
        {
            if let card::mana::SymbolKind::Color(color) = symbol.kind() {
                symbols[color as usize] += line.count as usize;
            }
        }
    }
    let _ = write!(out, "\nColored mana symbols in their costs: {}", colors_text(&symbols));
    if let Some(lands) = basics_text(card::decks::suggest_basics(deck, &play.pool.cards, card::decks::MIN_MAIN)) {
        let _ = write!(out, "\nBasic lands the app's Suggest Lands would give it (to 60 cards): {lands}");
    }
    out
}

/// One change of an answer to the library, for its list of changes.
#[derive(Clone, Debug, PartialEq)]
pub struct PlayEdit {
    pub change: card::play::PlayChange,
    /// The deck's or collection's name.
    pub title: String,
    /// Its file once written, relative to the library.
    pub file: String,
    pub changes: Vec<FieldChange>,
    /// What the answer asked of it that can't be made, a line each (a card
    /// the collection doesn't have): not written, shown in the list, and asked
    /// to be put right in the repair round ([`check::refused`]).
    pub refused: Vec<String>,
}

/// What a change is, in the list: "New deck".
pub fn label(change: &card::play::PlayChange) -> &'static str {
    use card::play::PlayChange::*;
    match change {
        NewCollection { .. } => "New collection",
        FormatSets { .. } => "Format",
        ArchiveDeck { .. } => "To the archive",
        EditDeck { .. } => "Deck",
        Comment { .. } => "Comment",
        NewDeck { .. } => "New deck",
        Transfer { is_dir: false, how: How::Move, .. } => "Move deck",
        Transfer { is_dir: true, how: How::Move, .. } => "Move folder",
        Transfer { is_dir: false, how: How::Copy, .. } => "Copy deck",
        Transfer { is_dir: true, how: How::Copy, .. } => "Copy folder",
        NewFolder { .. } => "New folder",
        RenameFolder { .. } => "Rename folder",
        RemoveFolder { .. } => "Remove folder",
        RenameCollection { .. } => "Rename collection",
        RestoreDeck { .. } => "From the archive",
    }
}

#[cfg(test)]
mod big_tests;
#[cfg(test)]
mod perf_tests;
#[cfg(test)]
pub(crate) mod tests;
