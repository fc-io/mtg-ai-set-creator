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
