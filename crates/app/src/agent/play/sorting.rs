//! Sorting a deck's sections, and laying them out in columns or freely, as
//! the Sort and Layout dropdowns over each do: what the
//! words of an answer (or of a person, for the stub) mean, what a request
//! tells of the sorts as they are, and what is said of them.

use anyhow::{Context as _, ensure};
use card::decks::{DeckFile, Part, Sort, Spread};
use serde_json::{Value, json};

use super::desk::part_named;

/// The words of `text`, in lower case.
fn words(text: &str) -> impl Iterator<Item = String> {
    text.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).map(str::to_lowercase)
}

/// Whether a word of `text` starts with one of `starts`, or is one of `all`.
fn has(text: &str, starts: &[&str], all: &[&str]) -> bool {
    words(text).any(|word| starts.iter().any(|start| word.starts_with(start)) || all.contains(&word.as_str()))
}

/// The sort `text` asks for in everyday words, English or Swedish: "mana
/// value", "CMC", "by color", "efter mana", "by hand".
pub fn sort_of(text: &str) -> Option<Sort> {
    match () {
        // Either spelling.
        _ if has(text, &["colo", "färg"], &[]) => Some(Sort::Color),
        _ if has(text, &["custom", "manual"], &["hand"]) => Some(Sort::Custom),
        _ if has(text, &["mana", "cost", "kostnad"], &["cmc", "mv", "value", "curve"]) => Some(Sort::Cost),
        _ => None,
    }
}

/// The layout `text` asks for: "columns", "free", "i fritt läge".
pub fn layout_of(text: &str) -> Option<Spread> {
    match () {
        _ if has(text, &["column", "kolumn"], &[]) => Some(Spread::Columns),
        _ if has(text, &[], &["free", "freely", "freeform", "fri", "fria", "fritt"]) => Some(Spread::Free),
        _ => None,
    }
}

/// The sections an action's `section` names: one, several, or `"all"`; the
/// main deck when it names none.
pub fn parts_of(action: &Value) -> anyhow::Result<Vec<Part>> {
    let names: Vec<&str> = match action.get("section").or_else(|| action.get("part")) {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::String(names)) => names.split(',').collect(),
        Some(Value::Array(names)) => {
            names.iter().map(|name| name.as_str().context("a section isn't a name")).collect::<anyhow::Result<_>>()?
        }
        Some(other) => anyhow::bail!("{other} isn't a section"),
    };
    let mut parts = Vec::new();
    for name in names.into_iter().map(str::trim).filter(|name| !name.is_empty()) {
        match name.eq_ignore_ascii_case("all") {
            true => parts.extend(Part::ALL),
            false => parts.push(part_named(name)?),
        }
    }
    if parts.is_empty() {
        parts.push(Part::Main);
    }
    Ok(Part::ALL.into_iter().filter(|part| parts.contains(part)).collect())
}

/// What a `sort_deck` asks for: a sort, a layout or both.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    pub sort: Option<Sort>,
    pub layout: Option<Spread>,
    /// The layout was said as a sort, as before they were two choices.
    as_sort: bool,
}

/// The sort and the layout an action asks for; the sort may name the layout
/// too ("color, free").
pub fn asked(action: &Value) -> anyhow::Result<Asked> {
    let text = |key| action.get(key).and_then(Value::as_str).map(str::trim).unwrap_or_default();
    let (by, on) = (text("sort"), text("layout"));
    ensure!(!by.is_empty() || !on.is_empty(), "no sort given (mana value, color or custom), nor a layout");
    let (sort, said) = (sort_of(by), layout_of(by));
    ensure!(by.is_empty() || sort.is_some() || said.is_some(), "there is no sort {by} (mana value, color or custom)");
    let layout = match on.is_empty() {
        true => said,
        false => Some(layout_of(on).with_context(|| format!("there is no layout {on} (columns or free)"))?),
    };
    Ok(Asked { sort, layout, as_sort: on.is_empty() })
}

impl Asked {
    /// The sort and layout a section sorted by `sort` on `spread` gets.
    /// Answers from before they were two choices called columns arranged by
    /// hand both "custom" and "columns": where that asks for nothing else, it
    /// is what they mean.
    pub fn of(&self, sort: Sort, spread: Spread) -> (Sort, Spread) {
        let now = (self.sort.unwrap_or(sort), self.layout.unwrap_or(spread));
        match (self.sort, self.layout) {
            (Some(Sort::Custom), None) | (None, Some(Spread::Columns)) if self.as_sort && now == (sort, spread) => {
                (Sort::Custom, Spread::Columns)
            }
            _ => now,
        }
    }

    /// What was asked for, in words: "sorted by color", "laid out freely".
    pub fn words(&self) -> String {
        let words = [self.sort.map(sorted), self.layout.map(lies)];
        words.into_iter().flatten().collect::<Vec<_>>().join(", ")
    }
}

fn sorted(sort: Sort) -> &'static str {
    match sort {
        Sort::Cost => "sorted by mana value",
        Sort::Color => "sorted by color",
        Sort::Custom => "arranged by hand (custom)",
    }
}

fn lies(spread: Spread) -> &'static str {
    match spread {
        Spread::Columns => "in columns",
        Spread::Free => "laid out freely (free)",
    }
}

/// How each section of `deck` is laid out, for a request: the main deck,
/// and those with cards.
pub fn facts(deck: &DeckFile) -> String {
    let parts = Part::ALL.into_iter().filter(|&part| part == Part::Main || deck.part_count(part) > 0);
    let words = |part| {
        let area = deck.layout.area(part);
        format!("{} {}, {}", part.title(), sorted(area.sort), lies(area.spread))
    };
    format!("How its sections are laid out now: {}", parts.map(words).collect::<Vec<_>>().join("; "))
}

/// For the stub: a message that asks to sort a deck ("sort the sideboard by
/// color", "sortera efter färg i fritt läge"), as the action a model would give.
pub fn request(message: &str) -> Option<Value> {
    let polite = ["please", "can", "could", "you", "kan", "du", "snälla"];
    let message = message.trim_end_matches(['.', '?', '!', ' ']);
    // A deck's file, as @ gives it: its name may have spaces.
    let file = message.find("collections/").and_then(|from| {
        let to = message.rfind(".toml")? + ".toml".len();
        (from < to).then_some((from, to))
    });
    let (deck, rest) = match file {
        Some((from, to)) => {
            let before = message[..from].trim_end_matches('@');
            (Some(message[from..to].to_owned()), format!("{before} {}", &message[to..]))
        }
        None => (None, message.to_owned()),
    };
    let mut rest = rest.split_whitespace().skip_while(|word| polite.contains(&word.to_lowercase().as_str()));
    if !matches!(rest.next()?.to_lowercase().as_str(), "sort" | "sortera") {
        return None;
    }
    let rest: Vec<&str> = rest.collect();
    // "… by mana cost", "… efter mana".
    let by = rest.iter().rposition(|word| ["by", "efter", "på", "as", "to"].contains(&word.to_lowercase().as_str()));
    // "… i fritt läge".
    let by = by.or_else(|| rest.iter().position(|word| layout_of(word).is_some()));
    let (what, how) = rest.split_at(by.unwrap_or(rest.len()));
    let how = how.join(" ");
    let (sort, layout) = (sort_of(&how), layout_of(&how));
    if sort.is_none() && layout.is_none() {
        return None;
    }
    let mut sections = Vec::new();
    let mut named: Vec<&str> = Vec::new();
    for word in what {
        match word.trim_matches(',').to_lowercase().as_str() {
            "main" | "maindeck" | "huvudleken" => sections.push("main"),
            "sideboard" | "side" | "sidbrädan" => sections.push("sideboard"),
            "interest" | "intresse" => sections.push("interest"),
            "all" | "everything" | "alla" | "allt" => sections.push("all"),
            "the" | "my" | "this" | "it" | "its" | "cards" | "card" | "in" | "of" | "and" | "deck" | "area"
            | "areas" | "section" | "sections" | "kort" | "korten" | "i" | "av" | "och" | "den" | "min" | "leken"
            | "" => {}
            _ => named.push(word),
        }
    }
    let deck = deck.or_else(|| (!named.is_empty()).then(|| named.join(" ")));
    let (sort, layout) = (sort.map(Sort::key), layout.map(Spread::key));
    Some(json!({"type": "sort_deck", "deck": deck, "section": sections, "sort": sort, "layout": layout}))
}
