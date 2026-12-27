//! Sorting a deck's sections as the Sort dropdown over each does: what the
//! words of an answer (or of a person, for the stub) mean, what a request
//! tells of the sorts as they are, and what is said of them.

use anyhow::{Context as _, ensure};
use card::decks::{DeckFile, Part, Sort};
use serde_json::{Value, json};

use super::desk::part_named;

/// The words of `text`, in lower case.
fn words(text: &str) -> impl Iterator<Item = String> {
    text.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).map(str::to_lowercase)
}

/// The sort `text` asks for in everyday words, English or Swedish: "mana
/// value", "CMC", "by color", "efter mana", "columns", "free".
pub fn sort_of(text: &str) -> Option<Sort> {
    let has = |starts: &[&str]| words(text).any(|word| starts.iter().any(|start| word.starts_with(start)));
    let is = |all: &[&str]| words(text).any(|word| all.contains(&word.as_str()));
    match () {
        // Either spelling.
        _ if has(&["colo", "färg"]) => Some(Sort::Color),
        _ if has(&["custom", "column", "kolumn", "manual"]) || is(&["hand"]) => Some(Sort::Custom),
        _ if is(&["free", "freely", "freeform", "fri", "fritt"]) => Some(Sort::Free),
        _ if has(&["mana", "cost", "kostnad"]) || is(&["cmc", "mv", "value", "curve"]) => Some(Sort::Cost),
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

/// The sort an action asks for.
pub fn asked(action: &Value) -> anyhow::Result<Sort> {
    let text = action.get("sort").and_then(Value::as_str).map(str::trim).unwrap_or_default();
    ensure!(!text.is_empty(), "no sort given (mana value, color, custom or free)");
    Sort::from_key(&text.to_lowercase())
        .or_else(|| sort_of(text))
        .with_context(|| format!("there is no sort {text} (mana value, color, custom or free)"))
}

/// How a section with `sort` is laid out, in words: "sorted by color".
pub fn laid_out(sort: Sort) -> &'static str {
    match sort {
        Sort::Cost => "sorted by mana value",
        Sort::Color => "sorted by color",
        Sort::Custom => "in columns arranged by hand (custom)",
        Sort::Free => "arranged freely (free)",
    }
}

/// How each section of `deck` is laid out, for a request: the main deck,
/// and those with cards.
pub fn facts(deck: &DeckFile) -> String {
    let parts = Part::ALL.into_iter().filter(|&part| part == Part::Main || deck.part_count(part) > 0);
    let parts: Vec<String> =
        parts.map(|part| format!("{} {}", part.title(), laid_out(deck.layout.area(part).sort))).collect();
    format!("How its sections are laid out now: {}", parts.join("; "))
}

/// For the stub: a message that asks to sort a deck ("sort the sideboard by
/// color", "sortera efter mana"), as the action a model would give.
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
    let (what, how) = rest.split_at(by.unwrap_or(rest.len()));
    let sort = sort_of(&how.join(" "))?;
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
    Some(json!({"type": "sort_deck", "deck": deck, "section": sections, "sort": sort.key()}))
}
