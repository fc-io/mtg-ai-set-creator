//! Reading an answer's actions in Limited, on a pool of a few cards: what
//! they become, and what is refused. What a request holds is tested in the
//! workspace (`workspace/limited/agent_tests.rs`).

use card::Card;
use card::draft::layout::Sort;
use card::draft::{Deal, Draft, Format};
use serde_json::{Value, json};

use super::steps::DeckStep;
use super::{LimitedContext, OpenEvent, desk, sections};
use crate::agent::{AgentAction, AgentReply};

/// A Sealed pool: Shock twice, Owl, a Bear, a drafted Island; the first
/// three in the main deck with two added Islands.
fn context() -> LimitedContext {
    let mut deal = Deal { format: Format::Sealed, ..Deal::default() };
    let card = |name: &str, cost: &str, types: &str| Card {
        name: name.into(),
        mana_cost: Some(cost.into()),
        type_line: Some(types.into()),
        ..Card::default()
    };
    for (stem, card) in [
        ("shock", card("Shock", "{R}", "Instant")),
        ("red/owl", card("Owl", "{1}{U}", "Creature — Bird")),
        ("bear", card("Bear", "{1}{G}", "Creature — Bear")),
        ("island", card("Island", "", "Basic Land — Island")),
    ] {
        deal.cards.insert(stem.into(), card);
    }
    deal.copies = ["shock", "shock", "red/owl", "bear", "island"].map(String::from).into();
    deal.packs = vec![vec![0, 1, 2, 3, 4], vec![], vec![], vec![], vec![], vec![]];
    let mut draft = Draft { id: "1-a".into(), deal, ..Draft::default() };
    draft.working.main = vec![0, 1, 2];
    draft.working.basics = [0, 2, 0, 0, 0];
    draft.repair_layout();
    let event = OpenEvent {
        draft,
        title: "Sealed · 16:51".into(),
        deal: "Sealed · Night".into(),
        facts: vec!["A pool.".into()],
        view: "Deck",
        pack: None,
        guide: None,
        suggested: None,
    };
    LimitedContext { root: "/sets/alpha".into(), event: Some(event), ..LimitedContext::default() }
}

fn read(actions: Value) -> AgentReply {
    let mut reply = AgentReply::text("Done.");
    desk::read(&context(), actions.as_array().unwrap(), &mut reply);
    reply
}

fn steps(reply: &AgentReply) -> Vec<DeckStep> {
    match reply.actions.as_slice() {
        [] => Vec::new(),
        [AgentAction::Limited(edit)] => edit.steps.clone(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn cards_move_by_file_or_name_with_their_counts() {
    let to_side =
        |cards: Value| read(json!([{"type": "move_cards", "from": "main", "to": "sideboard", "cards": cards}]));
    let moved = |cards: &[usize], island| {
        vec![DeckStep::Move { cards: cards.to_vec(), basics: [0, island, 0, 0, 0], main: false }]
    };
    for (cards, step) in [
        (json!(["2 shock"]), moved(&[0, 1], 0)),
        (json!(["Shock"]), moved(&[0], 0)),
        (json!(["all SHOCK", "red/owl"]), moved(&[0, 1, 2], 0)),
        (json!(["1 ALP:shock", "1 shock"]), moved(&[0, 1], 0)),
        (json!(["Owl", "2 Island"]), moved(&[2], 2)),
    ] {
        let reply = to_side(cards);
        assert_eq!((steps(&reply), reply.errors), (step, vec![]));
    }
    // To the main deck, from where they are; a drafted land by its name.
    let reply = read(json!([{"type": "move_cards", "to": "main", "cards": ["bear", "island"]}]));
    assert_eq!(steps(&reply), [DeckStep::Move { cards: vec![3, 4], basics: [0; 5], main: true }]);
    let AgentAction::Limited(edit) = &reply.actions[0] else { panic!() };
    assert_eq!(edit.file, std::path::Path::new("/sets/alpha").join("drafts").join("1-a.json"));
    let changes: Vec<String> = edit
        .changes
        .iter()
        .map(|c| format!("{}: {} > {}", c.field, c.before.as_deref().unwrap(), c.after.as_deref().unwrap()))
        .collect();
    assert_eq!(
        changes,
        [
            "Main Deck: 5 cards > 7 cards",
            "Sideboard: 2 cards > 0 cards",
            "Bear: sideboard > main deck",
            "Island: sideboard > main deck"
        ]
    );
    // One bad line is said, and the rest go on.
    let reply = to_side(json!(["3 shock", "bear", "dragon", "1 owl"]));
    assert_eq!(steps(&reply), moved(&[2], 0));
    assert_eq!(
        reply.errors,
        ["Your main deck has 2 shock, not 3.", "Your main deck has no bear.", "Your main deck has no dragon."]
    );
}

#[test]
fn sorts_and_lands_build_on_each_other() {
    let reply = read(json!([
        {"type": "sort_deck", "section": "all", "sort": "color"},
        {"type": "set_basics", "basics": {"mountain": 3}},
        {"type": "suggest_lands"},
    ]));
    assert_eq!(reply.errors, Vec::<String>::new());
    let made = steps(&reply);
    assert_eq!(
        made,
        [
            DeckStep::Sort { main: true, color: true },
            DeckStep::Sort { main: false, color: true },
            DeckStep::Basics { main: true, counts: [0, 2, 0, 3, 0] },
            DeckStep::Lands
        ]
    );
    let mut d = context().event.unwrap().draft;
    made.iter().for_each(|step| step.make(&mut d, None).unwrap());
    assert_eq!(d.working.main.len() + d.working.basics.iter().sum::<usize>(), 40);
    assert!(d.working.basics[1] > 0 && d.working.basics[3] > d.working.basics[1], "{:?}", d.working.basics);
    assert_eq!(d.layout.area(true).sort, Sort::Color);
    // So already: said, nothing to undo.
    let reply = read(json!([{"type": "sort_deck", "sort": "mana value"}]));
    assert!(reply.actions.is_empty() && reply.errors.is_empty());
    assert_eq!(reply.text, "Done.\n\nThe main deck is already sorted by mana value.");
}

#[test]
fn only_your_deck_is_ever_changed() {
    for kind in ["pick_card", "pick", "draft_card", "take_card"] {
        let reply = read(json!([{"type": kind, "card": "shock"}]));
        assert_eq!((reply.actions.len(), reply.errors.len()), (0, 0), "{kind}");
        assert_eq!(reply.text, format!("Done.\n\n{}", desk::NO_PICK));
    }
    let others = ["swap_pack", "change_seat", "reveal_table", "close_event", "start_event", "save_build"];
    for kind in others.into_iter().chain(["create_card", "update_card", "create_deck", "archive_deck", "add_cards", ""])
    {
        let reply = read(json!([{"type": kind, "seat": 3, "cards": ["shock"]}]));
        assert_eq!((reply.actions.len(), reply.errors.len()), (0, 0), "{kind}");
        assert_eq!(reply.text, format!("Done.\n\n{}", desk::ONLY_YOUR_DECK));
    }
    // Suggest Deck waits for the last pick, and a section must be one.
    let reply = read(json!([{"type": "suggest_deck"}, {"type": "sort_deck", "section": "interest", "sort": "color"}]));
    assert!(reply.actions.is_empty() && reply.errors.len() == 2, "{:?}", reply.errors);
    // With no event open there is no deck.
    let mut reply = AgentReply::default();
    let none = LimitedContext::default();
    desk::read(&none, &[json!({"type": "suggest_lands"}), json!({"type": "pick_card"})], &mut reply);
    assert!(reply.actions.is_empty() && reply.text.starts_with("Open an event first"));
    assert!(reply.text.ends_with(desk::NO_PICK));
    assert!(sections(&none).iter().any(|section| section.text.contains("No event is open")));
}
