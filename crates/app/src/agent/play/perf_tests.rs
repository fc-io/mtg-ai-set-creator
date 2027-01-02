//! Timing of the agent in Play Mode's Constructed on a big format, as a
//! request does it off the main thread (`docs/development.md`, "The agent"):
//! reading the format's cards, the request's parts and their plan, the
//! lookup tools, the names an answer gives its cards and the repair round's
//! check. Ignored; run alone in release:
//!
//! `cargo test --release -p app --bins agent::play::perf_tests -- --ignored --nocapture --test-threads 1`
//!
//! The library is `card::fixtures`' (as the importer writes Magic sets):
//! `MTG_PERF_SETS` sets (200) of `MTG_PERF_CARDS` cards each (300), 30% of
//! them reprints, every card with ten `[lang.*]` translations, one
//! collection of them all with the 60-card deck "Pile" and 30 more.

use std::time::{Duration, Instant};

use card::decks::DeckFile;
use card::fixtures::{BigLibrary, Spec, big_library};
use card::play::Library;
use serde_json::json;

use super::PlayContext;
use crate::agent::AgentContext;
use crate::agent::tools::calls::{Scope, call_in};

fn size(var: &str, default: usize) -> usize {
    std::env::var(var).ok().and_then(|value| value.parse().ok()).unwrap_or(default)
}

/// The fixture's library with the decks, and names of cards of the format
/// to ask for.
fn library(sets: usize, per_set: usize) -> (BigLibrary, Vec<String>) {
    let big = big_library(&Spec::of(sets, per_set));
    let folder = big.collection.folder.clone();
    let mut deck = DeckFile::named("Pile");
    let key = |n: usize| format!("{}:{}", big.codes[0], card::project::slug(&big.spec.card(0, n).name));
    deck.main = (0..20).map(|n| format!("2 {}", key(n))).collect();
    deck.basics.forest = 20;
    big.library.new_deck_from(&folder, "Pile", &deck).unwrap();
    for n in 0..30 {
        big.library.new_deck_from(&folder, &format!("Deck {n}"), &deck).unwrap();
    }
    let names = (0..20).map(|n| big.spec.card(n * sets / 20, (n * 7) % per_set).name).collect();
    (big, names)
}

/// `runs` timings of `f`: the first and the best.
fn time<T>(runs: usize, mut f: impl FnMut() -> T) -> (Duration, Duration, T) {
    let mut all = Vec::new();
    let mut last = None;
    for _ in 0..runs {
        let started = Instant::now();
        last = Some(f());
        all.push(started.elapsed());
    }
    let best = all.iter().min().copied().unwrap_or_default();
    (all[0], best, last.unwrap())
}

fn report(what: &str, (first, best): (Duration, Duration)) {
    println!("{what:<48} first {:>9.1} ms, best {:>9.1} ms", ms(first), ms(best));
}

fn ms(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

fn context(library: &Library, pile: &str) -> AgentContext {
    let play = PlayContext::of_library(library, Some(pile)).unwrap();
    AgentContext { root: library.root().to_path_buf(), play: Some(Box::new(play)), ..Default::default() }
}

#[test]
#[ignore = "timing: run alone in release"]
fn a_big_formats_request_is_timed() {
    let (sets, per_set) = (size("MTG_PERF_SETS", 200), size("MTG_PERF_CARDS", 300));
    let started = Instant::now();
    let (big, names) = library(sets, per_set);
    println!("{sets} sets of {per_set} cards made in {:.1} s", started.elapsed().as_secs_f64());
    let library = &big.library;
    let folder = big.collection.folder.clone();
    let pile = format!("{folder}/Pile");
    let message = format!("Build a green deck around {} and {}", names[3], names[7]);

    let (first, best, mut agent) = time(2, || context(library, &pile));
    report("the library read for a tool (of_library)", (first, best));
    let (first, best, _) = time(3, || agent.play.as_mut().unwrap().load());
    report("the format's cards read for a message (load)", (first, best));
    let (first, best, parts) = time(3, || crate::agent::prompt::Parts::of(&agent, &message, true));
    report("the request's parts (sections)", (first, best));
    let (first, best, (prompt, plan)) = time(3, || crate::agent::prompt::prompt_and_plan(&parts, &[], &message));
    report("their plan and the prompt", (first, best));
    println!("  the prompt: {} characters\n{}", prompt.chars().count(), plan.summary());
    let cards = plan.sections.iter().find(|section| section.key == "cards").map(|section| section.text.clone());
    println!("  the card list starts: {}", cards.unwrap_or_default().chars().take(400).collect::<String>());

    let scope = Scope::Collection { library: library.root().to_path_buf(), folder: Some(folder.clone()) };
    for (what, tool, args) in [
        ("search_cards, text", "search_cards", json!({"text": "draw a card"})),
        ("search_cards, a name", "search_cards", json!({"name": names[5]})),
        ("read_card, by name", "read_card", json!({"name": names[9]})),
        ("read_decks, one", "read_decks", json!({"decks": ["Pile"]})),
        ("draw_odds", "draw_odds", json!({"deck": "Pile", "want": [{"type": "land", "at_least": 2}]})),
    ] {
        let (first, best, answer) = time(2, || call_in(&scope, tool, &args));
        report(&format!("tool {what}"), (first, best));
        let answer = answer.unwrap_or_else(|err| format!("error: {err:#}"));
        println!("  {}", answer.lines().next().unwrap_or_default());
    }

    let asked: Vec<String> = names.iter().take(12).map(|name| format!("\"1 {name}\"")).collect();
    let actions = format!("{{\"type\": \"add_cards\", \"cards\": [{}, \"1 Nosuch Cardname\"]}}", asked.join(", "));
    let text = format!("Done.\n```actions\n{{\"actions\": [{actions}]}}\n```");
    let (first, best, reply) = time(2, || crate::agent::actions::parse_reply(&agent, &text));
    report("an answer's 13 card names found", (first, best));
    println!(
        "  errors: {:?}",
        reply.errors.iter().map(|e| e.chars().take(160).collect::<String>()).collect::<Vec<_>>()
    );

    let make = (0..3).map(|n| {
        let main = asked[..4].join(", ");
        format!(
            "{{\"type\": \"create_deck\", \"name\": \"Made {n}\", \"collection\": \"{folder}\", \"main\": [{main}]}}"
        )
    });
    let text = format!("Done.\n```actions\n{{\"actions\": [{}]}}\n```", make.collect::<Vec<_>>().join(", "));
    let reply = crate::agent::actions::parse_reply(&agent, &text);
    let out = crate::agent::apply_files::apply(library.root(), reply.actions);
    assert!(out.failed.is_empty(), "{:?}", out.failed);
    let (first, best, found) = time(2, || crate::agent::check::check(library.root(), &out.applied));
    report("the repair check of 3 decks written", (first, best));
    println!("  {} files with problems", found.len());
}
