//! An answer's comments on cards, read, written and turned.
use card::reviews::{Kind, thread_of};
use serde_json::json;

use super::*;
use crate::agent::actions::parse_reply;

/// Alpha (open, flagged, two comments) and Beta.
pub(crate) fn set() -> (tempfile::TempDir, AgentContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("card")).unwrap();
    std::fs::write(root.join("set.toml"), "name = 'Test'\ncode = 'TST'\n").unwrap();
    let alpha = "name = \"Alpha\"\nmana_cost = \"{2}{W}\"\ntype_line = \"Creature\"\nflag = true\n";
    std::fs::write(root.join("card/alpha.toml"), alpha).unwrap();
    std::fs::write(root.join("card/beta.toml"), "name = \"Beta\"\n").unwrap();
    let anna = Author { login: Some("anna".into()), name: None };
    let path = root.join("card/alpha.toml");
    for (n, text) in ["Too strong at {2}{W}?", "Or a 2/2."].into_iter().enumerate() {
        reviews::write(root, &path, &anna, text, 1_796_558_400 + n as i64, Kind::Comment).unwrap();
    }
    let set = card::project::load_set(root).unwrap();
    let cards = crate::workspace::Workspace::agent_cards(root, &set);
    let context =
        AgentContext { root: root.to_path_buf(), set, cards, active: Some((path, alpha.into())), ..Default::default() };
    (dir, context)
}

fn answer(context: &AgentContext, action: Value) -> crate::agent::AgentReply {
    parse_reply(context, &format!("Done.\n```actions\n{}\n```", json!({ "actions": [action] })))
}

#[test]
fn a_reply_leaves_the_flag_and_goes_back_and_forth() {
    let (_dir, context) = set();
    let path = context.root.join("card/alpha.toml");
    let before = std::fs::read_to_string(&path).unwrap();
    let reply = answer(&context, json!({"type": "reply_to_review", "filename": "alpha.toml", "text": " Agreed. "}));
    assert_eq!((reply.errors.len(), reply.text.as_str()), (0, "Done."), "{:?}", reply.errors);
    let out = crate::agent::apply_files::apply(&context.root, reply.actions);
    assert!(out.failed.is_empty(), "{:?}", out.failed);
    let [chip] = out.applied.as_slice() else { panic!("{:?}", out.applied) };
    assert_eq!((chip.verb, &chip.path), ("Commented on", &path));
    let says = || thread_of(&context.root, &path).iter().map(|c| (c.author(), c.text.clone())).collect::<Vec<_>>();
    assert_eq!(says()[2], ("Agent".to_owned(), "Agreed.".to_owned()));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), before, "its flag as it was");
    for _ in 0..2 {
        turn_comment(&context.root, chip, false).unwrap();
        assert_eq!(says().len(), 2);
        turn_comment(&context.root, chip, true).unwrap();
        assert_eq!(says().len(), 3);
    }
    assert!(turn_comment(&context.root, chip, true).is_err(), "never twice");
}

#[test]
fn what_cant_be_commented_is_said_and_only_comments_are_turned() {
    let (_dir, context) = set();
    for action in [
        json!({"type": "reply_to_review", "filename": "alpha.toml", "text": " "}),
        json!({"type": "reply_to_review", "filename": "nope.toml", "text": "Hi"}),
        json!({"type": "reply_to_review", "filename": "../set.toml", "text": "Hi"}),
    ] {
        let reply = answer(&context, action);
        assert!(reply.actions.is_empty() && reply.errors.len() == 1, "{:?}", reply.errors);
    }
    let card = context.root.join("card/beta.toml");
    let chip = Applied { moved: vec![(card.clone(), card.clone())], ..Applied::new("Commented on", card.clone()) };
    assert!(turn_comment(&context.root, &chip, false).is_err());
    assert!(card.is_file());
}

/// In a set others share the answer says that they see it.
#[test]
fn a_shared_sets_answer_says_that_the_others_see_it() {
    let (_dir, context) = set();
    let action = || json!({"type": "reply_to_review", "filename": "alpha.toml", "text": "Agreed."});
    assert_eq!(answer(&context, action()).text, "Done.");
    std::fs::create_dir(context.root.join(".git")).unwrap();
    std::fs::write(context.root.join(".git/config"), "[mtg]\n\tsync = true\n").unwrap();
    let reply = answer(&context, action());
    assert_eq!(reply.text, "Done.\n\nThe set is shared, so the others see the comment once it syncs.");
}
