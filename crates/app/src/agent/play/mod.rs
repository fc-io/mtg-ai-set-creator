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

pub mod check;
pub mod deleted;
pub mod desk;
pub mod flagged;
pub mod moving;
pub mod placing;
pub mod sorting;
pub mod stub;
pub mod written;

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::Arc;

use card::Card;
use card::decks::{Basics, DeckFile, Part, dir_of, in_dir};
use card::play::{Collection, How, Library, Pool, Sets, split_key};

use super::prompt_parts::{Priority, Section};
use super::review::FieldChange;
use super::{AgentContext, relevance};
use crate::deck_view::DeckFacts;

/// The field of a change that says where a deck or folder goes.
pub const PLACE: &str = "in";

/// The field of a change that says to what size Suggest Lands filled a deck.
pub const LANDS: &str = "Suggested lands to";

/// The panel's first message in Constructed.
pub const GREETING: &str = "Hi! Ask me to build a deck from a format's cards, fix a deck's mana, trim it to 60 or put \
                            together a sideboard, or ask how the open deck plays. I change the decks and collections \
                            themselves, with Undo under each answer; I never touch a set's cards.";

/// AI prompt: constructed-system
const SYSTEM_PROMPT: &str = r#"You are the agent in the Constructed view of Card Set Creator, where a player builds constructed decks from the cards of custom Magic: The Gathering sets. Decks are kept in deck collections, folders with a history of their own. A collection has a format, the sets its decks may use: they hold those sets' cards and ordinary basic lands, and several collections may have the same format. A deck has a main deck, a sideboard and cards of interest (a list to keep in mind, not played). Each request shows the Play library's collections and decks, the open deck with each card's text, the app's facts and checks of it, the other decks open in tabs, and the open format's cards. Of any other deck you see only its name and size, not its cards: when the answer depends on what it holds, ask the player to open it, never guess.

Answer questions about decks in plain text or Markdown. When the player asks for a change, make it: write a short answer saying what you changed and why, then end with one block, exactly:

```actions
{"actions": [{"type": "add_cards", "deck": "Burn", "section": "main", "cards": ["4 SWE:shock"]}]}
```

The app checks the actions and writes them at once; the player sees a list of the changes and can undo the answer (a comment a flag posted stays). Without the block nothing changes, so never say you made a change you didn't put in it. Leave the block out when nothing is to change.

The actions:
- {"type": "create_deck", "name": "Izzet Burn", "collection": "SWE + NOR", "main": ["4 SWE:shock", "2 NOR:owl"], "sideboard": ["2 SWE:giant"], "interest": ["1 NOR:dragon"], "basics": {"island": 10, "mountain": 14}, "sideboard_basics": {}, "notes": "What the deck is trying to do."}: a new deck, whole, in one action. Only name is required; "folder": "Aggro/Red" puts it in that folder of the collection's decks (a new one is made), only when the player asks for a folder or keeps such decks in one.
- {"type": "add_cards", "deck": "Burn", "section": "main", "cards": ["2 SWE:shock"]}: this many more copies.
- {"type": "remove_cards", "deck": "Burn", "section": "main", "cards": ["1 SWE:shock", "all NOR:owl"]}: this many fewer, or all of them.
- {"type": "set_cards", "deck": "Burn", "section": "main", "cards": ["3 SWE:shock", "0 NOR:owl"]}: exactly this many copies, whatever there were.
- {"type": "move_cards", "deck": "Burn", "from": "main", "to": "sideboard", "cards": ["2 SWE:shock", "all NOR:owl"]}
- {"type": "set_basics", "deck": "Burn", "section": "main", "basics": {"mountain": 12, "forest": 8}}: exactly this many of the ordinary basic lands named; the others stay as they are (0 takes one out).
- {"type": "suggest_lands", "deck": "Burn", "total": 60}: the ordinary basic lands of the main deck as the app's Suggest Lands button sets them, by the colors of its spells, to that many cards in all (60 when left out). Asked for lands or a better mana base, use this rather than counting yourself, unless the player says which lands.
- {"type": "sort_deck", "deck": "Burn", "section": "main", "sort": "mana value"}: lays the section out as its Sort dropdown does. sort is mana value (what people also call mana cost, cost, CMC or curve), color, custom (columns to arrange by hand) or free (cards placed anywhere); section may also be a list, ["main", "sideboard"], or "all".
- {"type": "place_cards", "deck": "Burn", "section": "main", "places": [{"column": 3, "cards": ["SWE:shock", "2 NOR:owl"]}, {"row": 2, "cards": ["Mountain"]}]}: puts cards of the section in the columns and rows you choose, counted from 1 (row 1 when left out; without a column, a new one after the row's last). Without a number, every copy.
- {"type": "set_deck_notes", "deck": "Burn", "notes": "…"}
- {"type": "set_deck_flag", "deck": "Burn", "flag": "short note"}: flags the deck for a person to look at, the note posted to its review thread as your comment; "flag": "" clears the flag.
- {"type": "rename_deck", "deck": "Burn", "name": "Fire"}
- {"type": "duplicate_deck", "deck": "Burn", "name": "Burn, slower"}: a copy; later actions can change it by its name.
- {"type": "move_deck", "deck": "Burn", "to_collection": "NOR", "to_folder": "Aggro"}: to another collection or folder, its comments along; without to_collection, in its own collection; without to_folder, in no folder (a new folder is made). copy_deck, with the same fields, puts a copy there.
- {"type": "move_folder", "folder": "Aggro", "collection": "SWE", "to_collection": "NOR"}: a folder of decks with all in it; copy_folder the same. to_folder is the folder it goes into.
- {"type": "create_folder", "folder": "Aggro/Red", "collection": "SWE"}: a folder for decks. {"type": "rename_folder", "folder": "Aggro", "name": "Fast"}: its decks stay in it. {"type": "remove_folder", "folder": "Aggro"}: only one with nothing in it.
- {"type": "rename_collection", "collection": "SWE", "name": "Sweden"}: for everyone, when it is shared.
- {"type": "archive_deck", "deck": "Burn"}: into the archive, only when the player asks to delete or archive it.
- {"type": "restore_deck", "name": "Burn"}: a deck (or folder of them) back from the archive, where it was. Add "collection" or "folder" when the player says where it was. When several fit, the app asks them which under your answer, so don't choose for them; "number" is the one they pick of that list. Change a restored deck in a later answer.
- {"type": "create_collection", "sets": ["SWE", "NOR"], "name": "Northern"}: a new collection whose format is these sets, by code; without a name it is called after them.
- {"type": "set_format_sets", "collection": "SWE + NOR", "sets": ["SWE", "NOR", "DAN"]}: all of the sets of the collection's format from now on.

In them:
- deck is a deck's name, with its folder as the library lists it ("Aggro/Burn") when two of a collection have the name (or its key, "SWE + NOR/Aggro/Burn", when decks of two collections do); left out, the open deck. collection is a collection's name; left out, the open collection. section is main, sideboard or interest; left out, main.
- A card is written as the request and the card list give it, SET:card ("SWE:shock"), with the number of copies before it. Use only cards of the deck's collection that the request or a lookup shows; never a card you remember from the real game, and never a token. Ordinary basic lands (Plains, Island, Swamp, Mountain, Forest) need no set and go in basics, any number of them.
- Asked to sort or arrange a deck, in any language ("sort by CMC", "sortera efter mana"), use sort_deck. The request says how each section of the open decks is laid out now; the order of the lines in its lists says nothing about that, so never call a section sorted because its list looks sorted. When it already has the sort asked for, say so and leave the action out; when the request doesn't say, give the action.
- Asked to put cards in places ("removal in column 3", "lands on the second row", "creatures left, spells right"), use place_cards, naming each card meant. The request says which cards each column of the open deck has now. Cards you don't name keep their place, and a sorted section becomes columns arranged by hand. A free section has no columns: leave it, say so, and offer to make it columns with sort_deck custom first.
- A deck or folder goes where it is told after the answer's other changes to its decks. A name taken there gets a number, and the app says so. When its new format lacks sets it needs, the app offers to add them. Moving decks out of a collection marked shared takes them from the others who share it, so the app asks the player before it does: write that the move waits for their answer to the app's question, never that it is made. The app writes under your answer what came of it.
- Change a deck with the smallest actions that do it, not by making it again: the player's arrangement of the cards stays. Change only the decks the request is about.

Building decks: a constructed deck has at least 60 cards in the main deck, at most 4 copies of a card but basic lands (main deck and sideboard together), and at most 15 cards in the sideboard, unless the player asks otherwise. The app checks this after your answer and tells you what doesn't fit. Count before you answer: the copies of every line and the basic lands add up to the number asked for. Weigh the mana curve, about 24 lands in 60 cards (fewer in a low curve, more in a high one), and give each color lands in proportion to its mana symbols. The app counts the open deck for you: use its numbers, not your own.

Flags: a deck flagged for review is shown as FLAGGED, the open one with the last comments of its review thread: what to look at and people's discussion of what to change. Asked to address the feedback or the comments, make the changes they ask for and clear the flag in the same answer when that settles them; when they need a person's decision, say what the options are and leave the flag. Flag a deck only when you think it needs a person's look.

You can't change cards, sets, games or files; say so when asked, and that cards are edited in the set's own window. Name cards by their names in your text, not their keys. Be concise."#;

/// What the prompt adds with the tools on. AI prompt: constructed-tools
pub const TOOLS_PROMPT: &str = "\n\nLookup tools: the app gives you two read-only tools (the mtg_set MCP server), over \
the open format's cards only: search_cards to find cards by name, text, type, color, rarity, mana value or keyword, \
and read_card for a card's whole text. Use them when the card list is too short for what you need (a big collection's \
list has only names, or cuts the rules text): a few calls, not every card. They never change anything: changes go \
only through your actions block.";

/// The instructions, with [`TOOLS_PROMPT`] when it has the tools.
pub fn system_prompt(tools: bool) -> String {
    match tools {
        true => format!("{SYSTEM_PROMPT}{TOOLS_PROMPT}"),
        false => SYSTEM_PROMPT.to_string(),
    }
}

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
    /// The app's question the player may be answering.
    pub question: Option<deleted::Question>,
    /// The folder of the open tab's collection, if any.
    pub collection: Option<String>,
    pub open: Option<OpenDeck>,
    /// The other decks open in tabs.
    pub tabs: Vec<OpenDeck>,
    /// The open format's cards (and those of other sets its open decks
    /// name), read off the main thread ([`Self::load`]).
    pub pool: Arc<Pool>,
}

impl PlayContext {
    /// The library at `root` as its files have it, for a request without a
    /// window (the evals); `open`: the open deck's key, or a collection's folder.
    pub fn of_library(library: &Library, open: Option<&str>) -> anyhow::Result<PlayContext> {
        let (sets, _) = library.sets();
        let decks = library.all_decks(&sets).into_iter().map(|(_, deck)| Listed {
            key: deck.stem,
            name: deck.name,
            main: deck.main,
            flagged: deck.flagged,
        });
        let mut context = PlayContext {
            root: library.root().to_path_buf(),
            decks: decks.collect(),
            dirs: library.deck_folders(),
            shared: PlayContext::shared_of(library),
            collections: library.collections().0.list,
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

    pub fn collection_in(&self, folder: &str) -> Option<&Collection> {
        self.collections.iter().find(|collection| collection.folder == folder)
    }

    fn open_collection(&self) -> Option<&Collection> {
        self.collection_in(self.collection.as_deref()?)
    }

    /// Reads the open format's cards ([`Self::pool`]).
    pub fn load(&mut self) {
        let Some(collection) = self.open_collection() else { return };
        let mut codes = collection.format.sets.clone();
        for open in self.open.iter().chain(&self.tabs) {
            codes.extend(crate::deck_view::deck_codes(&open.deck));
        }
        codes.sort();
        codes.dedup();
        self.pool = Arc::new(Pool::load_unstamped(&self.sets, &codes));
    }

    /// The format's cards a deck may hold: no tokens, none of another
    /// set's an old line names.
    fn legal_cards(&self) -> impl Iterator<Item = (&str, &Card)> {
        let collection = self.open_collection();
        self.pool
            .iter()
            .filter(move |card| {
                !card.is_token() && collection.is_none_or(|collection| collection.format.allows(card.key))
            })
            .map(|card| (card.key, card.card))
    }

    /// The format's cards as a set's, for the ranking and the card list's
    /// smaller forms ([`relevance`], [`super::card_map`]): each by its key.
    fn as_set(&self) -> AgentContext {
        let cards = self.legal_cards().map(|(key, card)| (PathBuf::from(key), card.clone())).collect();
        AgentContext { cards, ..Default::default() }
    }

    /// How many cards the request is about, for its size budget.
    pub fn card_count(&self) -> usize {
        self.legal_cards().count()
    }
}

/// Notes are cut to this many characters in a request.
const NOTES_CHARS: usize = 8_000;
/// A card's rules text is cut to this many in the collection's card list, as
/// in a set's.
const RULES_CHARS: usize = 160;

fn cut(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text.to_owned(),
    }
}

/// A card on one line after its key: name, cost, type, stats and rules
/// text of every face, the rules cut to `rules` characters.
fn describe(card: &Card, rules: usize) -> String {
    let faces: Vec<String> = card
        .face_cards()
        .iter()
        .map(|face| {
            let mut out = face.name.clone();
            if let Some(cost) = face.mana_cost.as_deref().filter(|cost| !cost.trim().is_empty()) {
                let _ = write!(out, " {cost}");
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
/// smaller forms as it does a set's.
/// AI prompt: constructed-request
pub fn sections(play: &PlayContext, message: &str) -> Vec<Section> {
    use Priority::*;
    let mut out = vec![library_section(play)];
    out.push(Section::new("other decks", "The other decks open in tabs", tabs_text(play)).priority(LorePages));
    let set = play.as_set();
    if !set.cards.is_empty() {
        let note = "(What the list calls a card's file is the card as the actions name it: SWE:shock.)\n";
        let smaller = super::card_map::smaller(&set).into_iter().map(|form| format!("\n{note}{form}")).collect();
        out.push(Section::new("cards", "The format's cards", card_list(play)).priority(SetMap).smaller(smaller));
        let relevant = relevant_text(play, &set, message);
        out.push(Section::new("relevant", "The cards for this request", relevant).per_message().priority(LorePages));
    }
    let mut archived = deleted::facts(play, message);
    if let Some(question) = &play.question {
        archived.push_str(&question.facts());
    }
    if !archived.is_empty() {
        out.push(Section::new("archived decks", "The archived decks", archived).per_message().priority(LorePages));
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

fn card_list(play: &PlayContext) -> String {
    let mut out = format!(
        "\n# The format's cards ({}): card | name, cost, type, stats and rules text (cut) | rarity\n",
        play.card_count()
    );
    for (key, card) in play.legal_cards() {
        let rarity = card.rarity.as_deref().unwrap_or_default();
        let _ = writeln!(out, "{key} | {} | {rarity}", describe(card, RULES_CHARS));
    }
    out
}

/// The format's cards most like what `message` asks, whole, by the set
/// editor's ranking; the open deck's own are in its list. A message naming
/// no color asks for the open deck's.
fn relevant_text(play: &PlayContext, set: &AgentContext, message: &str) -> String {
    let lower = message.to_lowercase();
    let words = ["white", "blue", "black", "red", "green"];
    let mut asked = message.to_owned();
    if let Some(open) = play.open.as_ref().filter(|_| !words.iter().any(|word| card::lore::mentions(&lower, word))) {
        let mut colors = BTreeSet::new();
        for line in open.deck.lines(Part::Main).0 {
            let costs = play.pool.get(&line.key()).map(|card| card.colour_costs()).unwrap_or_default();
            colors.extend(card::mana::colors(&costs).into_iter().map(|color| color as usize));
        }
        for color in colors {
            let _ = write!(asked, " {}", words[color]);
        }
    }
    let held: BTreeSet<String> = (play.open.iter())
        .flat_map(|open| Part::ALL.into_iter().flat_map(|part| open.deck.lines(part).0))
        .map(|line| line.key())
        .collect();
    let mut ranked = relevance::rank_cards(set, &asked);
    ranked.retain(|card| !held.contains(card.path.to_string_lossy().as_ref()));
    let chosen = relevance::top_of(set, ranked);
    if chosen.is_empty() {
        return String::new();
    }
    let mut out = String::from(
        "\n# The format's cards this request is most about, whole (chosen by the app; the list above has every card)\n",
    );
    for ranked in chosen {
        let key = ranked.path.to_string_lossy();
        if let Some(card) = play.pool.get(&key) {
            let _ = writeln!(out, "{key} | {} ({})", describe(card, usize::MAX), ranked.why.join(", "));
        }
    }
    out
}

/// The open deck: its list, notes, facts and the app's checks.
fn open_text(play: &PlayContext, text: bool) -> String {
    let Some(open) = &play.open else {
        return match play.open_collection() {
            Some(collection) => format!("\n# No deck is open. The open collection is {}.\n", collection.name),
            None => "\n# No deck and no collection is open.\n".to_owned(),
        };
    };
    let deck = &open.deck;
    let mut out = format!("\n# The open deck: {}\n{}", deck_title(play, open), list_text(play, deck, text));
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
    let names = ["white", "blue", "black", "red", "green", "colorless"];
    let some = |counts: &[usize]| {
        let some: Vec<String> =
            counts.iter().zip(names).filter(|(n, _)| **n > 0).map(|(n, name)| format!("{n} {name}")).collect();
        if some.is_empty() { "none".to_owned() } else { some.join(", ") }
    };
    let _ = write!(out, "\nSpells by color (a multicolor one in each): {}", some(&facts.colors));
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
    let _ = write!(out, "\nColored mana symbols in their costs: {}", some(&symbols));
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
mod tests;
