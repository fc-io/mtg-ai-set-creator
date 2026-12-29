//! For the stub: questions about decks that a model answers with the lookup
//! tools ("compare Burn with Elves", "odds of two lands by turn two", "visa
//! tre starthänder"), answered with what the tools give.

use serde_json::{Value, json};

use super::PlayContext;
use crate::agent::tools::For;
use crate::agent::tools::calls::{Scope, told};

/// `word` as a count: "2", "two", "två".
pub(in crate::agent) fn count(word: &str) -> Option<usize> {
    let words = [
        &["one", "a", "an", "en", "ett"][..],
        &["two", "två"],
        &["three", "tre"],
        &["four", "fyra"],
        &["five", "fem"],
        &["six", "sex"],
        &["seven", "sju"],
        &["eight", "åtta"],
        &["nine", "nio"],
        &["ten", "tio"],
    ];
    let word = word.to_lowercase();
    word.parse().ok().or_else(|| words.iter().position(|own| own.contains(&word.as_str())).map(|at| at + 1))
}

/// The deck named at the end of `text` ("… in Elves", "… för Elves"), and
/// the rest; the open deck when none is.
fn deck_at_end<'t>(play: &PlayContext, text: &'t str) -> (&'t str, Option<String>) {
    for between in [" in ", " of ", " for ", " with ", " i ", " av ", " för ", " med "] {
        if let Some((rest, name)) = text.rsplit_once(between) {
            let name = name.trim();
            if play.has_deck(name) {
                return (rest.trim(), Some(name.to_owned()));
            }
        }
    }
    (text, play.open.as_ref().map(|open| open.key.clone()))
}

/// What comes after one of `starts` in `text`, any case.
fn after<'t>(text: &'t str, starts: &[&str]) -> Option<&'t str> {
    starts.iter().find_map(|start| {
        let head = text.get(..start.len())?;
        (head.to_lowercase() == **start).then(|| text[start.len()..].trim())
    })
}

/// The tool a message asks for, with its arguments.
fn request(play: &PlayContext, message: &str) -> Option<(&'static str, Value)> {
    let text = message.trim().trim_end_matches(['.', '?', '!', ' ']);
    let lower = text.to_lowercase();
    if ["which decks need work", "which of my decks need work", "list my decks", "vilka lekar behöver ses över"]
        .contains(&lower.as_str())
    {
        return Some(("read_decks", json!({})));
    }
    if ["show the comments", "read the comments", "visa kommentarerna"].contains(&lower.as_str()) {
        return Some(("read_comments", json!({"of": play.open.as_ref()?.key})));
    }
    if ["which decks have comments", "vilka lekar har kommentarer"].contains(&lower.as_str()) {
        return Some(("read_comments", json!({})));
    }
    if crate::agent::stub_set::HERE.contains(&lower.as_str()) {
        return Some(("read_history", json!({"of": play.open.as_ref()?.key})));
    }
    if ["what changed in the collection", "vad har ändrats i samlingen"].contains(&lower.as_str()) {
        return Some(("read_history", json!({})));
    }
    let swaps = ["what could replace ", "what can replace ", "find a cheaper card than ", "vad kan ersätta "];
    if let Some(rest) = after(text, &swaps) {
        let (card, deck) = deck_at_end(play, rest);
        let cheaper = lower.starts_with("find a cheaper");
        return Some(("suggest_swaps", json!({"deck": deck?, "card": card, "cheaper": cheaper})));
    }
    if let Some(rest) = after(text, &["compare ", "jämför "]) {
        let mut names = vec![rest.to_owned()];
        for between in [" with ", " and ", ", ", " med ", " och "] {
            names = names.iter().flat_map(|name| name.split(between)).map(|name| name.trim().to_owned()).collect();
        }
        let it = |name: &String| super::moving::is_it(name);
        if let (true, Some(open)) = (names.iter().any(it), &play.open) {
            names.iter_mut().filter(|name| it(name)).for_each(|name| name.clone_from(&open.key));
        }
        return (names.len() > 1).then(|| ("read_decks", json!({"decks": names})));
    }
    let hands = ["hand", "hands", "hand?", "starthand", "starthänder", "händer"];
    if let Some(rest) = after(text, &["draw me ", "draw ", "show me ", "show ", "dra ", "visa "]) {
        let (what, deck) = deck_at_end(play, rest);
        let words: Vec<&str> = what.split_whitespace().collect();
        if words.last().is_some_and(|last| hands.contains(&last.to_lowercase().as_str())) {
            let n = words.iter().find_map(|word| count(word)).unwrap_or(1);
            return Some(("sample_hands", json!({"deck": deck?, "hands": n})));
        }
        let name = rest.trim_start_matches("the deck ").trim_start_matches("leken ");
        return play.has_deck(name).then(|| ("read_decks", json!({"decks": [name]})));
    }
    let odds = ["odds of ", "what are the odds of ", "the odds of ", "chance of ", "what is the chance of "];
    let swedish = ["odds för ", "oddsen för ", "chansen för ", "hur stor är chansen för ", "vad är oddsen för "];
    let rest = after(text, &odds).or_else(|| after(text, &swedish))?;
    let (rest, deck) = deck_at_end(play, rest);
    let mut rest = rest.to_owned();
    let mut draws = None;
    for (words, on) in
        [(" on the play", false), (" on the draw", true), (" om jag börjar", false), (" om jag inte börjar", true)]
    {
        if let Some(at) = rest.to_lowercase().find(words) {
            rest.replace_range(at..at + words.len(), "");
            draws = Some(on);
        }
    }
    let split = [" by turn ", " on turn ", " på tur ", " till tur ", " senast tur "];
    let (what, turn) = split.iter().find_map(|between| rest.split_once(between)).unwrap_or((&rest, "0"));
    let turn = count(turn.split_whitespace().next()?).unwrap_or(0);
    let wants: Vec<Value> = [" and ", " och "]
        .iter()
        .fold(vec![what.to_owned()], |parts, between| {
            parts.iter().flat_map(|part| part.split(between)).map(str::to_owned).collect()
        })
        .iter()
        .map(|part| want(part))
        .collect();
    Some(("draw_odds", json!({"deck": deck?, "want": wants, "by_turn": turn, "on_the_draw": draws})))
}

/// "two lands", "a two-drop", "4 Shock".
fn want(text: &str) -> Value {
    let text = text.trim();
    let (first, rest) = text.split_once(' ').unwrap_or(("", text));
    let (n, what) = count(first).map_or((1, text), |n| (n, rest.trim()));
    let kind = what.to_lowercase();
    if let Some(cost) = kind.split_once(['-', ' ']).filter(|(_, drop)| ["drop", "drops", "droppe"].contains(drop)) {
        return json!({"mana_value": count(cost.0), "at_least": n});
    }
    let kinds = [
        ("land", &["land", "lands", "länder"][..]),
        ("creature", &["creature", "creatures", "varelse", "varelser"]),
        ("instant", &["instant", "instants"]),
        ("sorcery", &["sorcery", "sorceries"]),
    ];
    match kinds.iter().find(|(_, words)| words.contains(&kind.as_str())) {
        Some((kind, _)) => json!({"type": kind, "at_least": n}),
        None => json!({"cards": [what], "at_least": n}),
    }
}

/// The answer to `message` when it is such a question.
pub fn answer(play: &PlayContext, message: &str) -> Option<anyhow::Result<String>> {
    let (tool, args) = request(play, message)?;
    let scope = Scope::Collection { library: play.root.clone(), folder: play.collection.clone() };
    Some(told(&scope, tool, &args, For::Person))
}
