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
    assert!(thread.contains("**The review of Alpha** (flagged for review)"), "{thread}");
    assert!(thread.contains("- **@anna**, Dec 6, 2026: Too strong at {2}{W}?"), "{thread}");
    let all = answer(&context, "vilka kort har kommentarer?").unwrap().text;
    assert!(all.starts_with("- Alpha: flagged for review, 2 comments. Last: ") && !all.contains("Beta"), "{all}");
    assert!(answer(&context, "make it blue").is_none());
    drop(dir);
}

#[test]
fn lints_are_counted_and_fixed_in_the_stubs_words() {
    let (dir, context) = crate::agent::set_lints::tests::set();
    let all = answer(&context, "list the lints").unwrap().text;
    assert!(all.contains("- **“Enters the battlefield” instead of “enters”** (2): Bolt, Drake"), "{all}");
    let one = answer(&context, "list etb-wording").unwrap().text;
    assert!(one.contains("  - Drake: ") && !one.contains("Hyphen instead"), "{one}");
    for (message, cards) in [("Fix the lints.", 2), ("rätta alla lintfel", 2), ("fix etb-wording on this card", 1)] {
        let reply = answer(&context, message).unwrap();
        let [AgentAction::Step(edit)] = reply.actions.as_slice() else { panic!("{message}: {:?}", reply.actions) };
        assert_eq!(edit.changes.len(), cards, "{message}");
    }
    let none = answer(&context, "fix the loyalty-hyphen").unwrap();
    assert!(none.actions.is_empty() && none.text.starts_with("The app has nothing to fix there"), "{}", none.text);
    let lines = answer(&context, "fix the type lines").unwrap();
    assert!(
        lines.text.contains("Fixed 1 problem on 1 card: Hyphen instead of an em dash in the type line (1)."),
        "{}",
        lines.text
    );
    assert!(answer(&context, "fix the flavor text").is_none());
    drop(dir);
}

#[test]
fn the_set_is_compared_in_both_languages() {
    let (dir, context) = crate::agent::set_lints::tests::set();
    for message in ["Compare the set with Zendikar and Bloomburrow.", "jämför med Zendikar och Bloomburrow"] {
        let text = answer(&context, message).unwrap().text;
        assert!(text.contains("|  | Test | Zendikar (ZEN) | Bloomburrow (BLB) |\n| --- |"), "{text}");
        assert!(text.contains("Cards | 3 | 229 | ") && !text.contains("not known"), "{text}");
        assert!(text.lines().count() < 22, "{text}");
    }
    drop(dir);
}

#[test]
fn goals_and_settings_change_in_the_stubs_words() {
    let (dir, context) = crate::agent::set_lints::tests::set();
    for (message, field, after) in [
        ("Aim for 77 commons.", "common", "77"),
        ("sikta på 333 kort", "size", "333"),
        ("aim for 131 creatures", "creature", "131"),
        ("base the goals on Bloomburrow", "based on", "Bloomburrow ("),
        ("set the description to Gothic tales", "description", "Gothic tales"),
        ("add the archetype UR Spells", "archetype UR", "added"),
    ] {
        let reply = answer(&context, message).unwrap_or_else(|| panic!("{message}"));
        let [AgentAction::Step(edit)] = reply.actions.as_slice() else { panic!("{message}: {reply:?}") };
        let change = &edit.changes[0];
        assert_eq!(change.field, field, "{message}");
        assert!(change.after.as_ref().unwrap().starts_with(after), "{message}: {change:?}");
        assert!(reply.text.starts_with("Done."), "{message}: {}", reply.text);
    }
    assert!(answer(&context, "aim for the stars").is_none());
    drop(dir);
}

/// Nothing a person reads has a file, a key or a version's id in it.
#[test]
fn a_person_reads_names_not_files() {
    let (dir, context) = crate::agent::set_lints::tests::set();
    let history = card::history::History::open(&context.root).unwrap();
    history.commit("Start").unwrap();
    let path = context.root.join("card/bolt.toml");
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, text.replace("{1}{R}", "{R}")).unwrap();
    history.commit("Cheaper").unwrap();
    for message in [
        "list the lints",
        "list etb-wording",
        "fix the lints",
        "compare the set with Zendikar",
        "show the comments",
        "which cards have comments",
        "what changed here",
        "what changed in the set",
        "restore the previous version",
        "restore version 1",
        "aim for 77 commons",
        "archive Bolt",
    ] {
        let reply = answer(&context, message).expect(message);
        assert_eq!(reply.errors, Vec::<String>::new(), "{message}");
        crate::agent::tools::tests::assert_for_a_person(&reply.text);
    }
    let text = answer(&context, "what changed here").unwrap().text;
    assert!(text.starts_with("**Bolt: 2 versions**\n\n- **Version 2**, "), "{text}");
    assert!(text.contains("  - mana cost: {1}{R} → {R}"), "{text}");
    drop(dir);
}

/// An answer whose change is so already, or can't be made, never says "Done",
/// nor names an action or a file.
#[test]
fn what_wasnt_done_isnt_said_to_be() {
    let (dir, mut context) = crate::agent::set_lints::tests::set();
    let spells = "name = 'Test'\ncode = 'TST'\n[[archetypes]]\npair = 'UR'\nname = 'Spells'\n";
    std::fs::write(context.root.join("set.toml"), spells).unwrap();
    context.set = card::project::load_set(&context.root).unwrap();
    for (message, said) in [
        ("add the archetype UR Spells", "The name of the archetype UR is Spells already."),
        ("name the set Test", "Name is Test already."),
        ("add the archetype XY Odd", "Nothing was changed."),
        ("base the goals on Nowhere", "Nothing was changed."),
        ("archive Nobody", "Nothing was changed."),
        ("restore version 9", "Nothing was changed."),
        ("fix the loyalty-hyphen", "The app has nothing to fix there by itself."),
        ("set power to 2", "Nothing was changed: it is that way already."),
        ("make it 2/2", "Nothing was changed: it is that way already."),
        ("rename it to Bolt", "Nothing was changed: it is that way already."),
    ] {
        let reply = crate::agent::stub::answer(&context, message);
        assert!(reply.actions.is_empty(), "{message}: {:?}", reply.actions);
        assert_eq!(reply.text, said, "{message}");
        for error in &reply.errors {
            let shown = crate::agent::plain_words::error(&context.root, error);
            assert!(!shown.contains('_') && !shown.contains(".toml"), "{message}: {shown}");
        }
    }
    drop(dir);
}
