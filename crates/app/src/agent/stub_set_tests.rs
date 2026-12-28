//! The stub's phrasings in a set.
use super::*;
use crate::agent::AgentAction;
use crate::agent::set_step::SetStep;

#[test]
fn a_reply_is_the_open_cards_comment_in_both_languages() {
    let (dir, context) = crate::agent::set_step::tests::set();
    for message in ["Reply: Agreed, {3}{W} then.", "svara i granskningen: Agreed, {3}{W} then."] {
        let reply = answer(&context, message).unwrap();
        let [AgentAction::Step(edit)] = reply.actions.as_slice() else { panic!("{:?}", reply.actions) };
        let step = SetStep::Comment { file: "card/alpha.toml".into(), text: "Agreed, {3}{W} then.".into() };
        assert_eq!((&edit.step, edit.title.as_str()), (&step, "Alpha"));
    }
    let thread = answer(&context, "Show the comments").unwrap().text;
    assert!(thread.contains("# The review of Alpha (alpha.toml) (flagged for review)"), "{thread}");
    assert!(thread.contains("- @anna at 2026-12-06T12:00:00Z: Too strong at {2}{W}?"), "{thread}");
    let all = answer(&context, "vilka kort har kommentarer?").unwrap().text;
    assert!(all.starts_with("- Alpha (alpha.toml): FLAGGED, 2 comments. Last: ") && !all.contains("Beta"), "{all}");
    assert!(answer(&context, "make it blue").is_none());
    drop(dir);
}

#[test]
fn lints_are_counted_and_fixed_in_the_stubs_words() {
    let (dir, context) = crate::agent::set_lints::tests::set();
    let all = answer(&context, "list the lints").unwrap().text;
    assert!(all.contains("| etb-wording | warn | 2 | 2 | Bolt, Drake |"), "{all}");
    let one = answer(&context, "list etb-wording").unwrap().text;
    assert!(one.contains("- drake.toml: etb-wording ") && !one.contains("type-line-hyphen"), "{one}");
    for (message, cards) in [("Fix the lints.", 2), ("rätta alla lintfel", 2), ("fix etb-wording on this card", 1)] {
        let reply = answer(&context, message).unwrap();
        let [AgentAction::Step(edit)] = reply.actions.as_slice() else { panic!("{message}: {:?}", reply.actions) };
        assert_eq!(edit.changes.len(), cards, "{message}");
    }
    let none = answer(&context, "fix no-such-lint").unwrap();
    assert!(none.actions.is_empty() && none.text.starts_with("The app has nothing to fix there"), "{}", none.text);
    assert!(answer(&context, "fix the flavor text").is_none());
    drop(dir);
}

#[test]
fn the_set_is_compared_in_both_languages() {
    let (dir, context) = crate::agent::set_lints::tests::set();
    for message in ["Compare the set with Zendikar and Bloomburrow.", "jämför med Zendikar och Bloomburrow"] {
        let text = answer(&context, message).unwrap().text;
        assert!(text.contains("|  | Test | Zendikar (ZEN) | Bloomburrow (BLB) |\n| --- |"), "{text}");
        assert!(text.contains("| Cards | 3 | 229 | "), "{text}");
    }
    drop(dir);
}

#[test]
fn goals_and_settings_change_in_the_stubs_words() {
    let (dir, context) = crate::agent::set_lints::tests::set();
    for (message, line) in [
        ("Aim for 101 commons.", "common: "),
        ("sikta på 250 kort", "size: "),
        ("aim for 130 creatures", "creature: "),
        ("base the goals on Bloomburrow", "based on Bloomburrow"),
        ("set the description to Gothic tales", "description: none → Gothic tales"),
        ("add the archetype UR Spells", "archetype UR added"),
    ] {
        let reply = answer(&context, message).unwrap_or_else(|| panic!("{message}"));
        let [AgentAction::PrintFiles(change)] = reply.actions.as_slice() else { panic!("{message}: {reply:?}") };
        assert!(change.summary[0].starts_with(line), "{message}: {:?}", change.summary);
    }
    assert!(answer(&context, "aim for the stars").is_none());
    drop(dir);
}
