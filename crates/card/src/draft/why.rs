//! Why an event can't be dealt, for the person who wants to play: every
//! reason at once, most important first, each with the numbers and what to
//! do about it ([`blockers`]), and what can be played meanwhile
//! ([`instead`]). [`super::supply`] decides whether a deal works; this only
//! looks for the reasons once it said no, so an event is refused exactly
//! when there is a reason here.
//!
//! No reason names a path, a file's syntax error or a key of a file: a
//! print run or booster file goes by its name, a card by the name its file
//! has. What the app can do about one is [`Fix`]'s to say; Play Mode makes
//! it a button.
use super::supply::{self, ALL_RUNS};
use super::{ARENA_CHOICES, Format, MAX_PACK_SIZE, SEATS};
use crate::print_run::boosters::{self, Class, Slot};
use crate::print_run::content::RunContent;
use crate::print_run::trouble::{self, Trouble};
use crate::print_run::{self, BoosterCount, Folder, Run, SetCard, Template, Warning, collate};
use crate::{Card, CardLayout, card_ids};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// The pack sizes a pile is dealt in, as the Draft Lobby offers them.
pub const PACK_SIZES: [usize; 5] = [9, 12, 14, 15, 16];

/// A print run or booster file, by the name it has in the file tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File {
    pub path: PathBuf,
    pub name: String,
    pub folder: Folder,
}

impl File {
    fn new(root: &Path, folder: Folder, stem: &str) -> Self {
        Self { path: print_run::path(root, folder, stem), name: stem.to_owned(), folder }
    }

    fn kind(&self) -> &'static str {
        if self.folder == Folder::Boosters { "booster file" } else { "print run" }
    }
}

/// The packs an event opens, for its sentences.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Packs {
    pub format: Format,
    pub count: usize,
    pub size: usize,
}

impl Packs {
    fn new(format: Format, size: usize) -> Self {
        let seats = if format == Format::Booster { SEATS } else { 1 };
        Self { format, count: format.packs_per_seat() * seats, size }
    }

    /// "a Booster draft opens 24 packs (3 for each of 8 players)".
    fn opens(self) -> String {
        match self.format {
            Format::Booster => {
                format!("a Booster draft opens {} packs ({} for each of {SEATS} players)", self.count, super::ROUNDS)
            }
            _ => format!("Sealed opens {} packs", self.count),
        }
    }
}

/// A reason an event can't be dealt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Blocker {
    /// The set's folder, or its settings file, isn't there.
    SetGone,
    /// The set's settings (`set.toml`) don't read.
    SetUnreadable { path: PathBuf, trouble: Trouble },
    /// No card to deal: none at all, or only tokens and files that don't
    /// read.
    NoCards { tokens: usize, unreadable: usize },
    /// Neither a booster file nor a print run.
    NoPrintRuns,
    /// The file chosen, or a print run a booster file draws from, is gone.
    FileGone { file: File, used_by: Option<File> },
    /// It is there and can't be read.
    FileUnreadable { file: File, trouble: Trouble },
    /// A print run changed after its copies were generated.
    OutOfDate(File),
    /// Cards on a print run with no file.
    CardsGone { file: File, cards: Vec<String> },
    /// Cards on a print run whose files don't read.
    CardsUnreadable { file: File, cards: Vec<String>, first: PathBuf, trouble: Trouble },
    /// Cards on a print run behind a link out of the set nobody allowed.
    CardsLinked { file: File, cards: Vec<String> },
    /// Names on a print run several cards share.
    CardsShared { file: File, cards: Vec<String> },
    /// A booster file's pack has too many cards.
    PackSize { file: File, size: usize },
    /// No print run feeds a slot. `sizes` here and below: sizing the
    /// file's runs for this many boosters ([`Fix::SizeRuns`]) is enough.
    NoRunForSlot { file: File, slot: Slot, each: usize, packs: Packs, in_set: usize, sizes: Option<usize> },
    /// The runs of a slot hold too few copies of its rarity.
    TooFew {
        file: File,
        slot: Slot,
        runs: String,
        have: usize,
        each: usize,
        packs: Packs,
        in_set: usize,
        sizes: Option<usize>,
    },
    /// Each slot has enough on its own, but slots share the runs.
    RunsOut { file: File, first_short: usize, has: usize, packs: Packs, sizes: Option<usize> },
    /// All the print runs as one pile hold too few cards.
    PileTooSmall { have: usize, packs: Packs },
    /// Arena offers three different cards at a time.
    TooFewDifferent { have: usize },
    /// The deal failed for a reason not looked for here.
    Unknown,
}

/// What the app can do about a [`Blocker`], in the set's editor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fix {
    /// Open the set's own page: its cards, goals and skeleton.
    SetPage,
    /// Open the set's settings, at a line.
    OpenSettings(PathBuf, Option<usize>),
    /// Open this file, at a line.
    Open(File, Option<usize>),
    /// Open this card's file, at a line.
    OpenCard(PathBuf, Option<usize>),
    /// Make a booster file, and the print runs it needs.
    NewBoosters,
    /// Size the print runs of this booster file for this many boosters.
    SizeRuns(File, usize),
    /// Open another set.
    OpenSet,
}

/// "3 commons", "1 common": a slot's cards, counted.
fn of_slot(slot: Slot, n: usize) -> String {
    let (one, many) = match slot {
        Slot::RareOrMythic => ("rare or mythic", "rares and mythics"),
        Slot::Mythic => ("mythic", "mythics"),
        Slot::Uncommon => ("uncommon", "uncommons"),
        Slot::Common => ("common", "commons"),
        Slot::CommonOrGuest => ("common or special card", "commons and special cards"),
        Slot::Special => ("special card", "special cards"),
        Slot::Land => ("basic land", "basic lands"),
        Slot::Wildcard => ("wildcard", "wildcards"),
        Slot::FoilWildcard => ("foil card", "foil cards"),
    };
    format!("{n} {}", if n == 1 { one } else { many })
}

/// [`of_slot`] without its number.
fn plural_of(slot: Slot) -> String {
    of_slot(slot, 2)[2..].to_owned()
}

fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// The first few of `cards`, and how many more.
fn listed(cards: &[String]) -> String {
    const SHOWN: usize = 4;
    let shown = cards.iter().take(SHOWN).cloned().collect::<Vec<_>>().join(", ");
    match cards.len().saturating_sub(SHOWN) {
        0 => shown,
        more => format!("{shown} and {more} more"),
    }
}

fn this_or_these<'a>(cards: &[String], one: &'a str, many: &'a str) -> &'a str {
    if cards.len() == 1 { one } else { many }
}

impl Blocker {
    /// What is wrong, with the numbers.
    pub fn what(&self) -> String {
        match self {
            Blocker::SetGone => {
                "The set's folder isn't there. It was moved, renamed or deleted, or its disk isn't connected.".into()
            }
            Blocker::SetUnreadable { trouble, .. } => format!("The set's settings can't be read: {}.", trouble.says()),
            Blocker::NoCards { tokens: 0, unreadable: 0 } => "The set has no cards yet.".into(),
            Blocker::NoCards { tokens, unreadable: 0 } => {
                format!("The set has no cards to put in packs, only {}.", count(*tokens, "token", "tokens"))
            }
            Blocker::NoCards { unreadable, .. } => {
                format!("None of the set's cards can be read ({}).", count(*unreadable, "file", "files"))
            }
            Blocker::NoPrintRuns => {
                "The set has no boosters or print runs yet, so there are no copies of its cards to make packs from."
                    .into()
            }
            Blocker::FileGone { file, used_by: Some(user) } => {
                format!(
                    "The booster file {} takes cards from the print run {}, which isn't there.",
                    user.name, file.name
                )
            }
            Blocker::FileGone { file, used_by: None } => {
                format!("The {} {} isn't there any more.", file.kind(), file.name)
            }
            Blocker::FileUnreadable { file, trouble } => {
                format!("The {} {} can't be read: {}.", file.kind(), file.name, trouble.says())
            }
            Blocker::OutOfDate(file) => {
                format!("The print run {} is out of date: it changed after its copies were generated.", file.name)
            }
            Blocker::CardsGone { file, cards } => format!(
                "The print run {} has {} that {} in the set any more: {}.",
                file.name,
                count(cards.len(), "card", "cards"),
                this_or_these(cards, "isn't", "aren't"),
                listed(cards)
            ),
            Blocker::CardsUnreadable { file, cards, trouble, .. } if cards.len() == 1 => {
                format!("The card {} on the print run {} can't be read: {}.", cards[0], file.name, trouble.says())
            }
            Blocker::CardsUnreadable { file, cards, trouble, .. } => format!(
                "The print run {} has {} cards that can't be read: {}. In {}, {}.",
                file.name,
                cards.len(),
                listed(cards),
                cards[0],
                trouble.says()
            ),
            Blocker::CardsLinked { file, cards } => format!(
                "The print run {} has {} kept outside the set, behind a link you haven't allowed: {}.",
                file.name,
                count(cards.len(), "card", "cards"),
                listed(cards)
            ),
            Blocker::CardsShared { file, cards } => format!(
                "The print run {} names {} that several cards share, so it isn't clear which is meant: {}.",
                file.name,
                count(cards.len(), "card", "cards"),
                listed(cards)
            ),
            Blocker::PackSize { file, size } => format!(
                "A pack of the booster file {} has {size} cards. A pack can have at most {MAX_PACK_SIZE}.",
                file.name
            ),
            Blocker::NoRunForSlot { file, slot, each, packs, .. } => format!(
                "No print run gives the booster file {} its {}. {} with {} in each, so it needs {}.",
                file.name,
                plural_of(*slot),
                capital(&packs.opens()),
                of_slot(*slot, *each),
                of_slot(*slot, each * packs.count)
            ),
            Blocker::TooFew { slot, runs, have, each, packs, .. } => format!(
                "Too few {}: {} with {} in each, so it needs {} copies. The print {} {}.",
                plural_of(*slot),
                packs.opens(),
                of_slot(*slot, *each),
                each * packs.count,
                if runs.contains(" + ") {
                    format!("runs {} have", runs.replace(" + ", " and "))
                } else {
                    format!("run {runs} has")
                },
                have
            ),
            Blocker::RunsOut { file, first_short, has, packs, .. } => format!(
                "The print runs of the booster file {} run out of cards: {}, and pack {first_short} gets only {has} of \
                 its {}. Several kinds of card in a pack share the same print runs.",
                file.name,
                packs.opens(),
                packs.size
            ),
            Blocker::PileTooSmall { have, packs } => format!(
                "Too few cards: {} of {} cards, so it needs {} copies. The set's print runs have {have}, basic lands \
                 not counted.",
                packs.opens(),
                packs.size,
                packs.count * packs.size
            ),
            Blocker::TooFewDifferent { have } => format!(
                "Too few different cards: Arena offers {ARENA_CHOICES} different cards at a time, and the print runs \
                 have {have}."
            ),
            Blocker::Unknown => "The packs couldn't be made from the set as it is now.".into(),
        }
    }

    /// What to do about it.
    pub fn todo(&self) -> String {
        match self {
            Blocker::SetGone => {
                "Connect the disk or put the folder back, or open the set from where it is now. You can also pick \
                 another set above."
                    .into()
            }
            Blocker::SetUnreadable { .. } => "Open its settings and put that right.".into(),
            Blocker::NoCards { tokens: _, unreadable: 0 } => {
                "Open the set and make some cards. “Fill skeleton gaps” on its page can design the first ones.".into()
            }
            Blocker::NoCards { .. } => "Open the set to see what is wrong with them.".into(),
            Blocker::NoPrintRuns => {
                "Make a booster file: choose New Boosters and then a type. The print runs it needs are made with it."
                    .into()
            }
            Blocker::FileGone { file, used_by: Some(user) } => format!(
                "Open {} and choose another print run under Sources, or bring {} back from the set's Archive.",
                user.name, file.name
            ),
            Blocker::FileGone { file, used_by: None } if file.folder == Folder::Boosters => {
                "Choose other boosters, or make new ones.".into()
            }
            Blocker::FileGone { .. } => "Make new boosters.".into(),
            Blocker::FileUnreadable { .. } => "Open it and put that right.".into(),
            Blocker::PackSize { .. } => "Open it and put fewer cards in a pack.".into(),
            Blocker::OutOfDate(_) => "Open it and click Regenerate.".into(),
            Blocker::CardsGone { file, cards } => format!(
                "Open {} and take {} out, or bring {} back from the set's Archive.",
                file.name,
                this_or_these(cards, "it", "them"),
                this_or_these(cards, "the card", "the cards")
            ),
            Blocker::CardsUnreadable { cards, .. } => {
                this_or_these(cards, "Open the card and put that right.", "Open the first one and put it right, then the rest.")
                    .into()
            }
            Blocker::CardsLinked { .. } => {
                "Open the set and click Allow by the link if you trust where it leads, or copy the cards into the set."
                    .into()
            }
            Blocker::CardsShared { file, .. } => {
                format!("Give the cards file names of their own, or open {} and choose the card meant.", file.name)
            }
            Blocker::NoRunForSlot { slot, in_set: 0, .. } | Blocker::TooFew { slot, in_set: 0, .. }
                if *slot != Slot::Land =>
            {
                format!(
                    "The set has no {} yet, so make some first: “Fill skeleton gaps” on the set's page can design them. \
                     Then size the print runs.",
                    plural_of(*slot)
                )
            }
            Blocker::TooFew { file, slot, runs, have: 1.., sizes: None, .. } => format!(
                "Open {} and choose more print runs with {} under Sources, or print more sheets of {}.",
                file.name,
                plural_of(*slot),
                runs.replace(" + ", " and ")
            ),
            Blocker::NoRunForSlot { file, slot, sizes: None, .. } | Blocker::TooFew { file, slot, sizes: None, .. } => {
                format!("Open {} and choose a print run that has {} under Sources.", file.name, plural_of(*slot))
            }
            Blocker::RunsOut { file, sizes: None, .. } => {
                format!("Open {} and choose more print runs under Sources, or put fewer cards in a pack.", file.name)
            }
            Blocker::NoRunForSlot { sizes: Some(n), .. } => format!(
                "Size the print runs for {} boosters: the app makes the one that is missing and prints enough copies.",
                n
            ),
            Blocker::TooFew { sizes: Some(n), .. } | Blocker::RunsOut { sizes: Some(n), .. } => format!(
                "Size the print runs for {} boosters: the app prints more copies of the cards you have. You don't need \
                 to design more.",
                n
            ),
            Blocker::PileTooSmall { .. } => {
                "Make a booster file: New Boosters prints enough copies of the cards you have. Or play with smaller packs."
                    .into()
            }
            Blocker::TooFewDifferent { .. } => {
                "Make more cards in the set, and put them on a print run.".into()
            }
            Blocker::Unknown => "Open the set and look at its Issues, then come back here.".into(),
        }
    }

    /// What the app can do about it, as a button.
    pub fn fix(&self) -> Fix {
        match self {
            Blocker::SetGone => Fix::OpenSet,
            Blocker::SetUnreadable { path, trouble } => Fix::OpenSettings(path.clone(), trouble.line),
            Blocker::NoCards { .. } | Blocker::CardsLinked { .. } => Fix::SetPage,
            Blocker::TooFewDifferent { .. } | Blocker::Unknown => Fix::SetPage,
            Blocker::NoPrintRuns | Blocker::PileTooSmall { .. } => Fix::NewBoosters,
            Blocker::FileGone { used_by: Some(user), .. } => Fix::Open(user.clone(), None),
            Blocker::FileGone { used_by: None, .. } => Fix::NewBoosters,
            Blocker::FileUnreadable { file, trouble } => Fix::Open(file.clone(), trouble.line),
            Blocker::OutOfDate(file) => Fix::Open(file.clone(), None),
            Blocker::CardsGone { file, .. } | Blocker::CardsShared { file, .. } => Fix::Open(file.clone(), None),
            Blocker::PackSize { file, .. } => Fix::Open(file.clone(), None),
            Blocker::CardsUnreadable { first, trouble, .. } => Fix::OpenCard(first.clone(), trouble.line),
            Blocker::NoRunForSlot { slot, in_set: 0, .. } | Blocker::TooFew { slot, in_set: 0, .. }
                if *slot != Slot::Land =>
            {
                Fix::SetPage
            }
            Blocker::NoRunForSlot { file, sizes: None, .. }
            | Blocker::TooFew { file, sizes: None, .. }
            | Blocker::RunsOut { file, sizes: None, .. } => Fix::Open(file.clone(), None),
            Blocker::NoRunForSlot { file, sizes: Some(n), .. }
            | Blocker::TooFew { file, sizes: Some(n), .. }
            | Blocker::RunsOut { file, sizes: Some(n), .. } => Fix::SizeRuns(file.clone(), *n),
        }
    }

    /// The person's order: the set, then its files, then its numbers.
    fn rank(&self) -> usize {
        match self {
            Blocker::SetGone => 0,
            Blocker::SetUnreadable { .. } => 1,
            Blocker::NoCards { .. } => 2,
            Blocker::NoPrintRuns => 3,
            Blocker::FileGone { .. } => 4,
            Blocker::FileUnreadable { .. } => 5,
            Blocker::CardsUnreadable { .. } => 6,
            Blocker::CardsLinked { .. } => 7,
            Blocker::CardsGone { .. } => 8,
            Blocker::CardsShared { .. } => 9,
            Blocker::OutOfDate(_) => 10,
            Blocker::PackSize { .. } => 11,
            // A rarity the set lacks altogether first: only new cards help.
            Blocker::NoRunForSlot { in_set: 0, .. } | Blocker::TooFew { in_set: 0, .. } => 12,
            Blocker::NoRunForSlot { .. } => 13,
            Blocker::TooFew { .. } => 14,
            _ => 15,
        }
    }
}

/// Reasons with one way out, together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    /// What is wrong, a sentence or two each.
    pub what: Vec<String>,
    pub todo: String,
    pub fix: Fix,
}

/// `reasons` as a person reads them: those put right in the same place
/// together, with what to do there said once for all of them.
pub fn answers(reasons: &[Blocker]) -> Vec<Answer> {
    let mut groups: Vec<(Fix, Vec<&Blocker>)> = Vec::new();
    for reason in reasons {
        let fix = reason.fix();
        match groups.iter_mut().find(|(known, _)| *known == fix) {
            Some((_, same)) => same.push(reason),
            None => groups.push((fix, vec![reason])),
        }
    }
    groups
        .into_iter()
        .map(|(fix, same)| Answer { what: same.iter().map(|b| b.what()).collect(), todo: todo_for(&same), fix })
        .collect()
}

fn todo_for(same: &[&Blocker]) -> String {
    let slots: Option<Vec<Slot>> = same
        .iter()
        .map(|reason| match reason {
            Blocker::NoRunForSlot { slot, .. } | Blocker::TooFew { slot, .. } => Some(*slot),
            _ => None,
        })
        .collect();
    if let (Some(slots), true) = (slots, same.len() > 1) {
        let kind = |slot: Slot| match slot {
            Slot::RareOrMythic => "rares/mythics".to_owned(),
            slot => plural_of(slot),
        };
        let kinds = and(&slots.iter().map(|slot| kind(*slot)).collect::<Vec<_>>());
        match same[0].fix() {
            Fix::Open(file, _) => {
                return format!(
                    "Open {} and choose print runs with enough {kinds} under Sources, or print more sheets of those it \
                     has.",
                    file.name
                );
            }
            Fix::SetPage => {
                return format!(
                    "Make some {kinds} first: “Fill skeleton gaps” on the set's page can design them. Then size the \
                     print runs."
                );
            }
            _ => {}
        }
    }
    let mut todos: Vec<String> = Vec::new();
    for reason in same {
        let todo = reason.todo();
        if !todos.contains(&todo) {
            todos.push(todo);
        }
    }
    todos.join(" ")
}

/// "a, b and c".
fn and(words: &[String]) -> String {
    match words {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

fn capital(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
}

/// Every reason `format` can't be dealt from `source` ([`supply::deal`]'s
/// name and kind; `None` when the set has nothing to deal from), most
/// important first. None exactly when the deal works.
pub fn blockers(
    root: &Path,
    source: Option<(&str, bool)>,
    seed: Option<u64>,
    size: usize,
    format: Format,
) -> Vec<Blocker> {
    let cards = supply::set_cards(root);
    if let Some((name, recipe)) = source
        && supply::deal_from(root, cards.clone(), name, recipe, seed, size, format).is_ok()
    {
        return Vec::new();
    }
    if !root.join(crate::project::SET_FILE).is_file() {
        return vec![Blocker::SetGone];
    }
    let mut found = Vec::new();
    if crate::project::load_set_taking(root, &crate::links::may_take).is_err() {
        let path = root.join(crate::project::SET_FILE);
        let trouble = of_text(&path, |text| crate::SetMeta::from_toml(text).err());
        found.push(Blocker::SetUnreadable { path, trouble });
    }
    let tokens = cards.iter().filter(|c| c.card.card_layout() == CardLayout::Token).count();
    let none = tokens == cards.len();
    if none {
        let unreadable = crate::project::card_files(root).len().saturating_sub(cards.len());
        found.push(Blocker::NoCards { tokens, unreadable });
    }
    match source {
        None => found.push(Blocker::NoPrintRuns),
        // The print runs of a set without cards are empty of themselves.
        Some(_) if none => {}
        Some((name, recipe)) => found.extend(of_source(root, &cards, name, recipe, seed, size, format)),
    }
    if found.is_empty() {
        found.push(Blocker::Unknown);
    }
    found.sort_by_key(Blocker::rank);
    found
}

/// What is wrong with the files of a source, else with its numbers.
fn of_source(
    root: &Path,
    cards: &[SetCard],
    name: &str,
    recipe: bool,
    seed: Option<u64>,
    size: usize,
    format: Format,
) -> Vec<Blocker> {
    let mut found = Vec::new();
    let mut booster = None;
    let stems = if recipe {
        match open(root, Folder::Boosters, name, None) {
            Ok(run) => {
                let file = File::new(root, Folder::Boosters, name);
                let mut run = run;
                // As the deal starts from it: the recipe, without its extras.
                run.generated = None;
                run.recipe.sealed = None;
                run.recipe.extras = Default::default();
                run.recipe.seed = seed.unwrap_or(run.recipe.seed);
                let stems = run.recipe.runs_used();
                booster = Some((file, run));
                stems
            }
            Err(why) => return vec![*why],
        }
    } else if name == ALL_RUNS {
        print_run::runs(root)
    } else {
        vec![name.to_owned()]
    };
    if stems.is_empty() && !recipe {
        return vec![Blocker::NoPrintRuns];
    }
    let mut runs: Vec<(String, Run)> = Vec::new();
    for stem in stems {
        match open(root, Folder::Runs, &stem, booster.as_ref().map(|(file, _)| file)) {
            Ok(run) => runs.push((stem, run)),
            Err(why) => found.push(*why),
        }
    }
    if name == ALL_RUNS && runs.iter().any(|(_, run)| run.recipe.template != Template::BasicLands) {
        runs.retain(|(_, run)| run.recipe.template != Template::BasicLands);
    }
    let by_name = cards.iter().map(|c| (c.name.as_str(), &c.card)).collect();
    let mut contents = Vec::new();
    for (stem, run) in runs {
        let file = File::new(root, Folder::Runs, &stem);
        let lacks = lacking(root, cards, &file, &run);
        if lacks.is_empty()
            && let Ok(content) = supply::supply(&stem, run, cards, &by_name)
        {
            contents.push(content);
        }
        found.extend(lacks);
    }
    // Numbers from half of the runs would mislead.
    if found.is_empty() {
        found = match &booster {
            Some((file, run)) if format != Format::Arena => of_boosters(root, file, run, cards, contents, format),
            _ => of_pile(&contents, size, format),
        };
    }
    found
}

/// The file `stem` of `folder`, as [`supply`] reads it, or why not.
fn open(root: &Path, folder: Folder, stem: &str, used_by: Option<&File>) -> Result<Run, Box<Blocker>> {
    if let Ok(run) = supply::read(root, folder, stem) {
        return Ok(run);
    }
    let file = File::new(root, folder, stem);
    if !file.path.is_file() {
        return Err(Box::new(Blocker::FileGone { file, used_by: used_by.cloned() }));
    }
    let Ok(text) = std::fs::read_to_string(&file.path) else {
        return Err(Box::new(Blocker::FileUnreadable { file, trouble: cant_open() }));
    };
    let unreadable = |file: File| {
        let trouble = trouble::trouble(&text).unwrap_or_else(|| Trouble {
            line: None,
            what: match folder {
                Folder::Boosters => "it is a print run, kept with the booster files".into(),
                Folder::Runs => "it is a booster file, kept with the print runs".into(),
            },
        });
        Blocker::FileUnreadable { file, trouble }
    };
    let Ok((run, problems)) = Run::parse(&text) else { return Err(Box::new(unreadable(file))) };
    let stale = folder == Folder::Runs && problems.is_empty() && !run.recipe.kind.boosters() && run.out_of_date();
    Err(Box::new(if stale { Blocker::OutOfDate(file) } else { unreadable(file) }))
}

fn cant_open() -> Trouble {
    Trouble { line: None, what: "the file can't be opened, or isn't text".into() }
}

/// What is wrong with the file at `path`, a card's or the set's: what
/// stops it from being TOML, else what `read` says of it.
fn of_text(path: &Path, read: impl Fn(&str) -> Option<toml::de::Error>) -> Trouble {
    let Ok(text) = crate::platform::read_text(path) else { return cant_open() };
    if let Some(found) = trouble::syntax(&text) {
        return found;
    }
    let Some(err) = read(&text) else { return cant_open() };
    let line = err.span().map(|span| text[..span.start.min(text.len())].matches('\n').count() + 1);
    let written = line.and_then(|line| text.lines().nth(line - 1)).map(str::trim).unwrap_or_default();
    let message = err.message().lines().next().unwrap_or_default().trim().trim_end_matches('.');
    let what = if written.is_empty() { message.to_owned() } else { format!("“{written}”: {message}") };
    Trouble { line, what }
}

/// The cards `run` names that can't be dealt, by why.
fn lacking(root: &Path, cards: &[SetCard], file: &File, run: &Run) -> Vec<Blocker> {
    let known: BTreeSet<&str> = cards.iter().map(|c| c.name.as_str()).collect();
    let named: BTreeSet<&str> = match &run.generated {
        Some(print) => {
            print.groups.iter().flat_map(|g| &g.cards).filter(|l| l.extra.is_none()).map(|l| l.card.as_str()).collect()
        }
        None => {
            let sheet =
                run.recipe.sheet.cards.iter().filter(|line| line.extra.is_none()).map(|line| line.card.as_str());
            sheet.chain(run.recipe.counts.iter().filter(|(_, n)| *n > 0).map(|(name, _)| name.as_str())).collect()
        }
    };
    let unknown: Vec<&str> = named.into_iter().filter(|name| !known.contains(name)).collect();
    if unknown.is_empty() {
        return Vec::new();
    }
    let ids = card_ids::ids(root);
    let (mut gone, mut unreadable, mut linked, mut shared) = (vec![], vec![], vec![], vec![]);
    let mut first = None;
    for name in unknown {
        let same = ids.iter().filter(|id| id.id == name || id.stem() == name).collect::<Vec<_>>();
        let list = match same.as_slice() {
            [] => &mut gone,
            [one] if !crate::links::may_take(&one.path) => &mut linked,
            [one] => {
                first.get_or_insert_with(|| one.path.clone());
                &mut unreadable
            }
            _ => &mut shared,
        };
        list.push(name.to_owned());
    }
    let mut found = Vec::new();
    if let Some(first) = first {
        let trouble = of_text(&first, |text| Card::from_toml(text).err());
        found.push(Blocker::CardsUnreadable { file: file.clone(), cards: unreadable, first, trouble });
    }
    if !linked.is_empty() {
        found.push(Blocker::CardsLinked { file: file.clone(), cards: linked });
    }
    if !gone.is_empty() {
        found.push(Blocker::CardsGone { file: file.clone(), cards: gone });
    }
    if !shared.is_empty() {
        found.push(Blocker::CardsShared { file: file.clone(), cards: shared });
    }
    found
}

/// What a booster file's print runs lack for `format`'s packs.
fn of_boosters(
    root: &Path,
    file: &File,
    run: &Run,
    cards: &[SetCard],
    runs: Vec<RunContent>,
    format: Format,
) -> Vec<Blocker> {
    let mut run = run.clone();
    let slots = boosters::slots_for(run.recipe.kind, &run.recipe.booster);
    let packs = Packs::new(format, slots.len());
    run.recipe.booster.count = BoosterCount::Count(packs.count as u32);
    // The cards a slot takes; without basic lands, a land slot takes commons.
    let in_set = |slot: Slot| {
        let of = |classes: &[Class]| cards.iter().filter(|c| classes.contains(&Class::of(&c.card))).count();
        of(slot.takes())
    };
    let each = |slot: Slot| slots.iter().filter(|s| **s == slot).count();
    if slots.len() > MAX_PACK_SIZE {
        return vec![Blocker::PackSize { file: file.clone(), size: slots.len() }];
    }
    let sizes = sizing_helps(root, file, cards, packs);
    let mut found = Vec::new();
    for (slot, each) in boosters::slot_counts(&slots) {
        if collate::sources_for(&run.recipe, slot).is_empty() {
            found.push(Blocker::NoRunForSlot { file: file.clone(), slot, each, packs, in_set: in_set(slot), sizes });
        }
    }
    let runs: Vec<_> = runs.into_iter().map(Ok).collect();
    for warning in print_run::check(&run, &[], cards, &runs) {
        let Warning::Shortfall { slot: key, have, .. } = warning else { continue };
        let Some(slot) = slots.iter().copied().find(|slot| slot.key() == key) else { continue };
        let runs = collate::sources_for(&run.recipe, slot).join(" + ");
        let (each, in_set, have) = (each(slot), in_set(slot), have as usize);
        found.push(Blocker::TooFew { file: file.clone(), slot, runs, have, each, packs, in_set, sizes });
    }
    if found.is_empty() {
        let dealt = collate::collate(&run.recipe, cards, &runs);
        if let Some((ix, short)) = dealt.groups.iter().enumerate().find(|(_, g)| g.cards.len() != slots.len()) {
            let has = short.cards.len();
            found.push(Blocker::RunsOut { file: file.clone(), first_short: ix + 1, has, packs, sizes });
        }
    }
    found
}

/// How many boosters to size the print runs of `file` for so that they
/// fill `packs`: tried, nothing written. As many as the packs, or more
/// where a run holding several rarities is cut short before its last
/// ones; none when a run has none of the cards asked of it.
fn sizing_helps(root: &Path, file: &File, cards: &[SetCard], packs: Packs) -> Option<usize> {
    let text = std::fs::read_to_string(&file.path).ok()?;
    [1, 2, 4].into_iter().map(|times| times * packs.count).find(|&n| {
        let Ok(sized) = print_run::sizing::size(root, &text, n as u32, cards) else { return false };
        let Ok((mut run, _)) = Run::parse(&sized.boosters) else { return false };
        run.recipe.booster.count = BoosterCount::Count(packs.count as u32);
        run.recipe.extras = Default::default();
        let texts: Vec<_> = sized.runs.iter().map(|(path, text)| (print_run::stem_of(path), text)).collect();
        let runs: Vec<_> = run
            .recipe
            .runs_used()
            .iter()
            .map(|stem| match texts.iter().find(|(sized, _)| sized == stem) {
                Some((_, text)) => print_run::content::run_content(stem, text, cards),
                None => print_run::content::read_run(root, stem, cards),
            })
            .collect();
        let dealt = collate::collate(&run.recipe, cards, &runs);
        dealt.groups.len() == packs.count && dealt.groups.iter().all(|group| group.cards.len() == packs.size)
    })
}

/// What the print runs as one pile lack for `format`.
fn of_pile(runs: &[RunContent], size: usize, format: Format) -> Vec<Blocker> {
    if format == Format::Arena {
        let have = runs.iter().flat_map(|r| &r.copies).map(|copy| copy.card.as_str()).collect::<BTreeSet<_>>().len();
        return if have < ARENA_CHOICES { vec![Blocker::TooFewDifferent { have }] } else { Vec::new() };
    }
    let packs = Packs::new(format, size);
    let have = runs.iter().map(|r| r.copies.len()).sum::<usize>();
    if have < packs.count * size { vec![Blocker::PileTooSmall { have, packs }] } else { Vec::new() }
}

/// An event the set can deal now, near the one it can't.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Instead {
    pub format: Format,
    /// [`supply::deal`]'s name and kind.
    pub source: (String, bool),
    /// The source's name when it isn't the one asked for.
    pub boosters: Option<String>,
    /// A pile's pack size.
    pub size: usize,
}

/// What can be dealt instead of `format` from `source`, nearest first: the
/// same event from other boosters, or from all the print runs as one pile,
/// in the packs asked for or smaller; then the other formats. At most one of each.
pub fn instead(
    root: &Path,
    source: Option<(&str, bool)>,
    seed: Option<u64>,
    size: usize,
    format: Format,
) -> Vec<Instead> {
    let Some((name, recipe)) = source else { return Vec::new() };
    let cards = supply::set_cards(root);
    let sizes = |recipe: bool| {
        let smaller = PACK_SIZES.into_iter().rev().filter(|&n| n < size);
        std::iter::once(size).chain(smaller.take(if recipe { 0 } else { PACK_SIZES.len() })).collect::<Vec<_>>()
    };
    let deals = |format: Format, name: &str, recipe: bool| {
        let sizes = if format == Format::Arena { vec![size] } else { sizes(recipe) };
        sizes.into_iter().find(|&size| supply::deal_from(root, cards.clone(), name, recipe, seed, size, format).is_ok())
    };
    let mut out = Vec::new();
    let mut offer = |format: Format, name: &str, recipe: bool, boosters: Option<String>| {
        if let Some(size) = deals(format, name, recipe) {
            out.push(Instead { format, source: (name.to_owned(), recipe), boosters, size });
            return true;
        }
        false
    };
    if !recipe {
        offer(format, name, recipe, None);
    }
    let others = print_run::booster_files(root).into_iter().filter(|other| !recipe || other != name);
    for other in others {
        if offer(format, &other, true, Some(other.clone())) {
            break;
        }
    }
    if recipe && !print_run::runs(root).is_empty() {
        offer(format, ALL_RUNS, false, Some("all the print runs".into()));
    }
    for other in [Format::Booster, Format::Sealed, Format::Arena].into_iter().filter(|other| *other != format) {
        offer(other, name, recipe, None);
    }
    out
}

#[cfg(test)]
mod tests;
