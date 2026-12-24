use super::*;
use crate::agent::actions::parse_reply;

fn context(dir: &Path) -> AgentContext {
    AgentContext { root: dir.to_path_buf(), ..Default::default() }
}

fn answer(actions: &str) -> String {
    format!("Done.\n```actions\n{{\"actions\": [{actions}]}}\n```")
}

fn written(reply: &crate::agent::AgentReply) -> (String, Vec<String>) {
    let [AgentAction::PrintFiles(change)] = reply.actions.as_slice() else { panic!("{:?}", reply.actions) };
    assert!(change.title.starts_with(TITLE), "{}", change.title);
    (change.writes[0].1.clone().unwrap(), change.summary.clone())
}

const HEXPROOF: &str = r#"{"type": "set_check", "id": "no-hexproof-at-common", "severity": "warning", "message": "No hexproof at common", "fix": "Use ward {1}.", "rarity": "common", "forbid_words": ["hexproof", "shroud"], "max_rules_length": 200}"#;

#[test]
fn set_check_makes_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let reply = parse_reply(&context(dir.path()), &answer(HEXPROOF));
    assert!(reply.errors.is_empty(), "{:?}", reply.errors);
    let (text, summary) = written(&reply);
    assert!(text.starts_with("# The set's own checks"), "{text}");
    assert!(text.contains("[[check]]\nid = \"no-hexproof-at-common\"\nseverity = \"warning\""), "{text}");
    assert!(text.contains("forbid_words = [\"hexproof\", \"shroud\"]"), "{text}");
    assert_eq!(summary, ["checks.toml", "Add no-hexproof-at-common: No hexproof at common"]);
    let checks = card::checks::parse(&text);
    assert_eq!(checks.error, None);
    assert_eq!(checks.checks[0].id, "no-hexproof-at-common");
}

#[test]
fn a_second_action_builds_on_the_first_and_an_id_replaces() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(CHECKS_FILE);
    std::fs::write(
        &path,
        "# Ours.\n\n# Keep commons simple.\n[[check]]\nid = \"short\"\nmessage = \"Short\"\nmax_rules_length = 100\n\n\
         [[check]]\nid = \"old\"\nmessage = \"Old\"\nforbid_words = \"x\"\n",
    )
    .unwrap();
    let actions = [
        HEXPROOF,
        r#"{"type": "set_check", "id": "short", "message": "Shorter", "rarity": "common", "max_rules_length": 80}"#,
        r#"{"type": "remove_check", "id": "old"}"#,
    ]
    .join(",\n");
    let reply = parse_reply(&context(dir.path()), &answer(&actions));
    assert!(reply.errors.is_empty(), "{:?}", reply.errors);
    let (text, summary) = written(&reply);
    assert!(
        text.starts_with("# Ours.\n\n# Keep commons simple.\n[[check]]\nid = \"short\"\nmessage = \"Shorter\""),
        "{text}"
    );
    assert!(!text.contains("\"old\""), "{text}");
    assert_eq!(card::checks::parse(&text).checks.len(), 2);
    assert_eq!(
        summary[1..],
        ["Add no-hexproof-at-common: No hexproof at common", "Change short: Shorter", "Remove old"]
    );
}

#[test]
fn a_wrong_check_is_an_error_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let wrong = [
        r#"{"type": "set_check", "id": "x", "message": "X", "matches": "("}"#,
        r#"{"type": "set_check", "id": "y", "message": "Y", "forbid_word": "z"}"#,
        r#"{"type": "set_check", "message": "No id", "max_rules_length": 3}"#,
        r#"{"type": "remove_check", "id": "nope"}"#,
    ]
    .join(",\n");
    let reply = parse_reply(&context(dir.path()), &answer(&wrong));
    assert!(reply.actions.is_empty(), "{:?}", reply.actions);
    assert_eq!(reply.errors.len(), 4, "{:?}", reply.errors);
    assert!(reply.errors[0].starts_with("set_check x: check x: the pattern"), "{}", reply.errors[0]);
    assert!(reply.errors[1].contains("unknown field `forbid_word`"), "{}", reply.errors[1]);
    assert_eq!(reply.errors[2], "set_check without an id");
    assert_eq!(reply.errors[3], "remove_check: the set has no check nope");
}

#[test]
fn the_prompt_lists_the_checks_and_a_mistake() {
    let dir = tempfile::tempdir().unwrap();
    let mut context = context(dir.path());
    assert!(prompt_section(&context).contains("The set has none yet."));
    context.set.checks = card::checks::parse(
        "[[check]]\nid = \"short\"\nseverity = \"error\"\nmessage = \"Short\"\nmax_rules_length = 3\n\n\
         [[check]]\nid = \"bad\"\nmessage = \"B\"\n",
    );
    let section = prompt_section(&context);
    assert!(section.contains("set_check"), "{section}");
    assert!(section.contains("- short (error): Short"), "{section}");
    assert!(section.contains("checks.toml has a mistake (the others run): check bad: nothing to check"), "{section}");
}
