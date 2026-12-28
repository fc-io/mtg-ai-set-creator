//! Swaps in one deck and in many, and what could take a card's place.
use card::decks::DeckFile;
use card::play::Library;

use super::*;
use crate::agent::actions::parse_reply;
use crate::agent::apply_files::apply;
use crate::agent::play::tests::{BURN, context, library};
use crate::agent::{AgentContext, AgentReply};

/// [`library`] with Rush (2 Bolt of Alpha, 3 Bolt of Beta) beside Burn, and
/// Big, a collection of Gamma, with a deck of wyrms.
fn many() -> (tempfile::TempDir, Library) {
    let (dir, library) = library();
    let mut deck = DeckFile::named("Rush");
    deck.main = vec!["2 ALP:bolt".into(), "3 BET:bolt".into()];
    deck.sideboard = vec!["2 ALP:bolt".into()];
    library.new_deck_from("ALP + BET", "Rush", &deck).unwrap();
    library.new_collection(&["GAM".into()], Some("Big")).unwrap();
    let mut deck = DeckFile::named("Wyrms");
    deck.main = vec!["4 GAM:wyrm".into(), "1 ALP:bolt".into()];
    library.new_deck_from("Big", "Wyrms", &deck).unwrap();
    (dir, library)
}

fn answer(context: &AgentContext, action: Value) -> AgentReply {
    parse_reply(context, &format!("Done.\n```actions\n{}\n```", json!({ "actions": [action] })))
}

#[test]
fn in_one_deck_it_is_made_at_once_section_by_section() {
    let (_dir, library) = many();
    let context = context(&library, Some(BURN));
    let reply = answer(&context, json!({"type": "swap_card", "out": "ALP:bolt", "in": "BET:owl", "count": 3}));
    assert!(reply.text.contains("Swapped Bolt of Alpha for Night Owl in 1 deck."), "{}", reply.text);
    apply(library.root(), reply.actions);
    assert_eq!(library.deck(BURN).unwrap().main, ["1 ALP:bolt", "3 BET:owl", "4 ALP:bear"]);
}

#[test]
fn over_many_decks_it_says_what_changes_where_and_waits_for_a_yes() {
    let (_dir, library) = many();
    let mut context = context(&library, Some(BURN));
    let action = json!({"type": "swap_card", "out": "ALP:bolt", "in": "BET:bolt", "decks": "all"});
    let asked = answer(&context, action.clone());
    assert!(asked.actions.is_empty() && asked.errors.is_empty(), "{asked:?}");
    let text = &asked.text;
    assert!(text.contains("Nothing is changed yet. Swapping Bolt of Alpha for Bolt of Beta in 2 decks:\n"), "{text}");
    assert!(text.contains("- Burn in ALP + BET: Main Deck: 4 Bolt of Alpha → 4 Bolt of Beta\n"), "{text}");
    // One more is room for: three are there.
    assert!(
        text.contains("- Rush in ALP + BET: Main Deck: 1 Bolt of Alpha → 1 Bolt of Beta; 3 Bolt of Alpha stay, for 4 Bolt of Beta at the most"),
        "{text}"
    );
    // A deck whose format lacks the card is left, and said.
    assert!(text.contains("Wyrms in Big stays as it is: ") && text.ends_with(YES), "{text}");
    let own = json!({"type": "swap_card", "out": "ALP:bolt", "in": "BET:bolt", "decks": "all", "confirmed": true});
    assert!(answer(&context, own).actions.is_empty(), "only the player says yes");

    let question = Question::in_answer(text).unwrap();
    assert_eq!(question.decks, ["Burn in ALP + BET", "Rush in ALP + BET"]);
    context.play.as_mut().unwrap().swap = Some(question);
    let request = crate::agent::prompt::user_prompt(&context, &[], "yes");
    assert!(request.contains("Whether to swap Bolt of Alpha for Bolt of Beta in 2 decks"), "{request}");
    let yes = answer(&context, json!({"type": "swap_card", "confirmed": true}));
    assert!(yes.text.contains("Swapped Bolt of Alpha for Bolt of Beta in 2 decks."), "{}", yes.text);
    apply(library.root(), yes.actions);
    assert_eq!(library.deck(BURN).unwrap().main, ["4 BET:bolt", "4 ALP:bear"]);
    let rush = library.deck("ALP + BET/Rush").unwrap();
    assert_eq!(
        (rush.main, rush.sideboard),
        (vec!["1 ALP:bolt".to_owned(), "4 BET:bolt".into()], vec!["2 ALP:bolt".to_owned()])
    );
    assert_eq!(library.deck("Big/Wyrms").unwrap().main, ["4 GAM:wyrm", "1 ALP:bolt"]);
    assert_eq!(Question::in_answer("Swapped Bolt for Owl in 1 deck."), None);
}

#[test]
fn what_cant_be_swapped_is_said() {
    let (_dir, library) = many();
    let context = context(&library, Some(BURN));
    let none = answer(&context, json!({"type": "swap_card", "out": "BET:owl", "in": "ALP:bear"}));
    assert!(
        none.actions.is_empty() && none.text.contains("Nothing is swapped: Burn in ALP + BET has no BET:owl."),
        "{}",
        none.text
    );
    let foreign = answer(&context, json!({"type": "swap_card", "out": "ALP:bear", "in": "GAM:wyrm"}));
    assert!(foreign.actions.is_empty() && foreign.text.contains("stays as it is"), "{}", foreign.text);
    let full = answer(&context, json!({"type": "swap_card", "out": "Mountain", "in": "ALP:bear"}));
    assert!(full.text.contains("it already plays 4 Runeclaw Bear"), "{}", full.text);
}

#[test]
fn a_swap_is_suggested_by_role_within_the_format() {
    let (_dir, library) = many();
    let play = context(&library, Some(BURN)).play.unwrap();
    let text = suggestions(&play, "Burn", "ALP:bolt", false, 10, For::Model).unwrap();
    assert!(text.contains("Bolt is removal (") && text.contains("- BET:bolt | Bolt {1}{R}"), "{text}");
    assert!(!text.contains("GAM:wyrm") && !text.contains("- ALP:bear"), "{text}");
    assert!(text.contains("Also in: Rush in ALP + BET, Wyrms in Big."), "{text}");
    let shown = suggestions(&play, "Burn", "ALP:bolt", false, 10, For::Person).unwrap();
    assert!(
        shown.starts_with("Looked in ALP + BET for red cards that do the same as Bolt of Alpha (role: removal)."),
        "{shown}"
    );
    assert!(shown.contains("**These could take its place:**\n\n- **Bolt of Beta** {1}{R}: removal"), "{shown}");
    let none = suggestions(&play, "Wyrms", "Old Wyrm", false, 10, For::Person).unwrap();
    assert!(none.contains("**There are no others.**") && none.starts_with("Looked in Big for green cards"), "{none}");
    crate::agent::tools::tests::assert_for_a_person(&shown);
    let cheaper = suggestions(&play, "Rush", "BET:bolt", true, 10, For::Model).unwrap();
    assert!(cheaper.contains("- ALP:bolt | Bolt {R}") && cheaper.contains("; the deck has 4"), "{cheaper}");
    assert!(suggestions(&play, "Burn", "Mountain", false, 10, For::Model).is_err());
    let words = |text: &str| request(&play, text).unwrap();
    assert_eq!(words("Swap Bolt for Bear in all my decks.")["decks"], "all");
    assert_eq!(words("byt Bolt mot Bear i alla lekar")["in"], "Bear");
    assert_eq!(words("replace Bolt with Bear in Rush")["decks"], json!(["Rush"]));
    assert_eq!(words("swap Bolt for Bear")["decks"], Value::Null);
}
