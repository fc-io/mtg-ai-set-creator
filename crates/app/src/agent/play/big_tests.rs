//! What a request does with a big format or reprints: the pool read once and
//! taken while it is as read ([`super::pools`]), a reprint once in the card
//! list and the ranking ([`super::index`]), a summary for a format too big
//! to list, the lookup tools over the same cards, the names an answer gives
//! them and the repair check.

use std::fs;
use std::sync::Arc;

use card::decks::DeckFile;
use card::play::{Candidate, Collection, Library, Pool};
use serde_json::json;

use super::*;
use crate::agent::AgentContext;
use crate::agent::tools::calls::{Scope, call_in};

fn card(name: &str, cost: &str, types: &str, rules: &str, rarity: &str) -> String {
    format!(
        "name = \"{name}\"\nmana_cost = \"{cost}\"\ntype_line = \"{types}\"\nrules_text = \"{rules}\"\nrarity = \"{rarity}\"\n[lang.de]\nname = \"{name} (de)\"\n"
    )
}

/// Alpha and Beta both print Shock (Beta's uncommon) and each has a Bolt of
/// its own; a collection of both, "Both", with the deck Burn.
fn reprints() -> (tempfile::TempDir, Library) {
    let dir = tempfile::tempdir().unwrap();
    let shock = |rarity| card("Shock", "{R}", "Instant", "Shock deals 2 damage to any target.", rarity);
    let sets = [
        (
            "Alpha",
            "ALP",
            vec![
                ("shock", shock("common")),
                ("bolt", card("Bolt", "{R}", "Instant", "Bolt deals 3 damage to any target.", "common")),
                ("bear", card("Runeclaw Bear", "{1}{G}", "Creature — Bear", "", "common")),
            ],
        ),
        (
            "Beta",
            "BET",
            vec![
                ("shock", shock("uncommon")),
                ("bolt", card("Bolt", "{1}{R}", "Sorcery", "Bolt deals 4 damage to target creature.", "common")),
            ],
        ),
    ];
    let candidates = sets.map(|(name, code, cards)| {
        let root = dir.path().join(name);
        fs::create_dir_all(root.join("card")).unwrap();
        fs::write(root.join("set.toml"), format!("name = '{name}'\ncode = '{code}'\n")).unwrap();
        for (id, text) in cards {
            fs::write(root.join(format!("card/{id}.toml")), text).unwrap();
        }
        Candidate { path: root, name: name.into(), code: code.into() }
    });
    let library = Library::open(&dir.path().join("play")).unwrap();
    library.register(&candidates).unwrap();
    library.new_collection(&["ALP".into(), "BET".into()], Some("Both")).unwrap();
    let mut deck = DeckFile::named("Burn");
    deck.main = vec!["4 ALP:bear".into()];
    library.new_deck_from("Both", "Burn", &deck).unwrap();
    (dir, library)
}

fn loaded(library: &Library) -> PlayContext {
    PlayContext::of_library(library, Some("Both/Burn")).unwrap()
}

fn text(play: PlayContext, message: &str) -> String {
    let context = AgentContext { root: play.root.clone(), play: Some(Box::new(play)), ..Default::default() };
    crate::agent::prompt::user_prompt(&context, &[], message)
}

#[test]
fn a_reprint_is_one_line_of_the_list_with_its_other_sets() {
    let (_dir, library) = reprints();
    let text = text(loaded(&library), "Is Shock any good here?");
    assert!(text.contains("# The format's cards (4) (5 printings: a card several sets print is one line"), "{text}");
    assert!(
        text.contains(
            "ALP:shock | Shock {R} · Instant · Shock deals 2 damage to any target. | common, uncommon | also BET\n"
        ),
        "{text}"
    );
    assert!(!text.contains("BET:shock |"), "{text}");
    // Two cards of one name that aren't the same card stay two.
    assert!(text.contains("ALP:bolt | Bolt {R}") && text.contains("BET:bolt | Bolt {1}{R}"), "{text}");
    // The card the message names goes in whole once.
    let relevant = text.split("this request is most about").nth(1).unwrap_or_default();
    assert_eq!(relevant.matches("Shock {R}").count(), 1, "{relevant}");
}

#[test]
fn a_request_takes_the_pool_a_view_read_while_it_is_as_read() {
    let (dir, library) = reprints();
    let mut play = loaded(&library);
    let sets = play.sets.clone();
    let codes = vec!["ALP".to_owned(), "BET".to_owned()];
    let read = Arc::new(Pool::load(&sets, &codes));
    play.pool = read.clone();
    play.pool_sets = Some(sets.clone());
    play.load();
    assert!(Arc::ptr_eq(&play.pool, &read), "taken as it is");
    let index = play.index();
    assert!(Arc::ptr_eq(&index, &play.index()), "its index made once");
    // A card written since: read again.
    fs::write(
        dir.path().join("Beta/card/owl.toml"),
        card("Night Owl", "{1}{U}", "Creature — Bird", "Flying", "common"),
    )
    .unwrap();
    let offered = Some((read.clone(), sets.clone()));
    let now = pools::current(&sets, &codes, offered);
    assert!(!Arc::ptr_eq(&now, &read) && now.get("BET:owl").is_some());
    // One without a stamp tells nothing, so it is read again.
    let unstamped = Arc::new(Pool::load_unstamped(&sets, &codes));
    let again = pools::current(&sets, &codes, Some((unstamped.clone(), sets.clone())));
    assert!(!Arc::ptr_eq(&again, &unstamped));
}

#[test]
fn a_format_too_big_to_list_is_summed_up_and_the_tools_pointed_at() {
    let rules = "Whenever this creature attacks, draw a card, then discard a card. ".repeat(3);
    let mut cards = std::collections::BTreeMap::new();
    for set in 0..4 {
        for n in 0..5_000 {
            let text = format!(
                "name = \"Card {set} {n} Of A Long Name\"\nmana_cost = \"{{2}}{{R}}\"\ntype_line = \"Creature — Elemental\"\nrules_text = \"{rules}\"\nrarity = \"common\"\n"
            );
            cards.insert(format!("SET{set}:a_long_card_number_{n}"), Card::from_toml(&text).unwrap());
        }
    }
    let codes: Vec<String> = (0..4).map(|n| format!("SET{n}")).collect();
    let collection = Collection {
        name: "Huge".into(),
        folder: "Huge".into(),
        format: card::play::Format::of(&codes),
        ..Default::default()
    };
    let play = PlayContext {
        collections: vec![collection],
        collection: Some("Huge".into()),
        pool: Pool::of(cards).into(),
        ..Default::default()
    };
    let forms = play.index().forms(crate::agent::prompt_parts::BUDGET_MAX, true);
    assert_eq!(forms.len(), 1, "none of the lists can fit, so none is made");
    let context = AgentContext { play: Some(Box::new(play)), ..Default::default() };
    let plan = crate::agent::prompt::plan(&context, &[], "Find me a red creature");
    let list = plan.sections.iter().find(|section| section.key == "cards").unwrap();
    assert!(list.trimmed.is_none(), "{}", plan.summary());
    for part in ["20000 cards (20000 printings) in 4 sets", "search_cards", "By card type: 20000 creature", "5000 SET3"]
    {
        assert!(list.text.contains(part), "{part} in {}", list.text);
    }
}

#[test]
fn the_tools_find_a_reprint_once_and_page_through_the_rest() {
    let (_dir, library) = reprints();
    let scope = Scope::Collection { library: library.root().into(), folder: Some("Both".into()) };
    let found = call_in(&scope, "search_cards", &json!({"text": "damage"})).unwrap();
    assert!(found.starts_with("3 of 4 cards match"), "{found}");
    assert!(
        found.contains("\nALP:shock | Shock | {R} (1) | Instant | common | ") && found.contains(" | also BET\n"),
        "{found}"
    );
    let beta = call_in(&scope, "search_cards", &json!({"text": "shock", "set": "bet"})).unwrap();
    assert!(
        beta.contains("\nBET:shock | Shock | {R} (1) | Instant | uncommon |") && beta.contains(" | also ALP"),
        "{beta}"
    );
    let uncommon = call_in(&scope, "search_cards", &json!({"rarity": "uncommon"})).unwrap();
    assert!(
        uncommon.starts_with("1 of 4 cards match") && uncommon.contains("ALP:shock"),
        "a printing's rarity: {uncommon}"
    );
    let first = call_in(&scope, "search_cards", &json!({"limit": 2})).unwrap();
    assert!(
        first.contains("4 of 4 cards match (page 1 of 2)") && first.contains("2 more: page 2 has the next"),
        "{first}"
    );
    let second = call_in(&scope, "search_cards", &json!({"limit": 2, "page": 2})).unwrap();
    let lines = |text: &str| text.lines().skip(1).map(str::to_owned).collect::<Vec<_>>();
    assert!(lines(&second).iter().all(|line| !lines(&first).contains(line)), "{first}\n{second}");
    assert!(call_in(&scope, "search_cards", &json!({"page": 9})).unwrap().contains("Page 9 is past the last (1)"));
    let read = call_in(&scope, "read_card", &json!({"file": "bet:Shock"})).unwrap();
    assert!(read.starts_with("# BET:shock\n```toml\n") && read.contains("rarity = \"uncommon\""), "{read}");
    let by_name = call_in(&scope, "read_card", &json!({"name": "shock"})).unwrap();
    assert!(by_name.starts_with("# ALP:shock"), "{by_name}");
    assert!(call_in(&scope, "read_card", &json!({"file": "ALP:nothing"})).is_err());
}

#[test]
fn names_are_found_among_the_pools_and_a_close_one_offered_once() {
    let (_dir, library) = reprints();
    let reply = crate::agent::actions::parse_reply(
        &AgentContext { root: library.root().into(), play: Some(Box::new(loaded(&library))), ..Default::default() },
        "Done.\n```actions\n{\"actions\": [{\"type\": \"add_cards\", \"cards\": [\"1 ALP:SHOCK\", \"1 Bet:Shock\", \"1 Shokc\", \"1 Shock\"]}]}\n```",
    );
    let edit = reply.actions.iter().find_map(|action| match action {
        crate::agent::AgentAction::Play(edit) => Some(edit),
        _ => None,
    });
    let refused = edit.map(|edit| edit.refused.join("\n")).unwrap_or_default();
    assert!(refused.contains("Did you mean Shock (ALP:shock)?") && !refused.contains(" or Shock"), "{refused}");
    assert!(refused.contains("2 cards are called Shock: say which (ALP:shock, BET:shock)"), "{refused}");
    assert_eq!(refused.lines().count(), 2, "{refused}");
}

#[test]
fn the_repair_check_reads_the_formats_cards_once_for_every_deck() {
    let (_dir, library) = reprints();
    let decks = (0..3).map(|n| format!("{{\"type\": \"create_deck\", \"name\": \"Made {n}\", \"collection\": \"Both\", \"main\": [\"4 ALP:shock\", \"4 BET:shock\", \"5 ALP:bear\"]}}"));
    let text = format!("Done.\n```actions\n{{\"actions\": [{}]}}\n```", decks.collect::<Vec<_>>().join(", "));
    let context =
        AgentContext { root: library.root().into(), play: Some(Box::new(loaded(&library))), ..Default::default() };
    let out =
        crate::agent::apply_files::apply(library.root(), crate::agent::actions::parse_reply(&context, &text).actions);
    assert!(out.failed.is_empty(), "{:?}", out.failed);
    let reads = pools::READS.with(|reads| reads.get());
    let found = crate::agent::check::check(library.root(), &out.applied);
    assert!(pools::READS.with(|reads| reads.get()) - reads <= 1);
    assert_eq!(found.len(), 3, "{found:?}");
    assert!(
        found
            .iter()
            .all(|file| file.problems.iter().any(|problem| problem.message.contains("5 copies of Runeclaw Bear")))
    );
}

#[test]
fn the_library_is_listed_from_its_deck_files_alone() {
    let (_dir, library) = reprints();
    library.new_deck_in("Both", "Aggro", "Red").unwrap();
    fs::write(library.collection_dir("Both").join("decks/Broken.toml"), "main = 3").unwrap();
    let listed = Listed::of_library(&library, &library.collections().0.list);
    let (sets, _) = library.sets();
    let all: Vec<Listed> = (library.all_decks(&sets).into_iter())
        .map(|(_, deck)| Listed { key: deck.stem, name: deck.name, main: deck.main, flagged: deck.flagged })
        .collect();
    assert_eq!(listed, all);
    assert_eq!(listed.len(), 3);
}
