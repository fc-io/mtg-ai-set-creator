use std::path::Path;

use card::Card;
use card::history::{Author, History};

use super::*;
use crate::agent::refs::{Attachment, Body};

const FANATIC: &str = "name = \"Kilnwick Fanatic\"\nmana_cost = \"{R}\"\ntype_line = \"Creature — Human Cleric\"\n";

fn write(root: &Path, file: &str, text: &str) {
    let path = root.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn flavor(text: &str) -> String {
    format!("{FANATIC}flavor_text = \"{text}\"\n")
}

/// A set whose Kilnwick Fanatic had three flavor texts, the last by the
/// agent, and a Serra Angel never changed.
fn set() -> (tempfile::TempDir, History) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "set.toml", "name = \"Test\"\n");
    write(root, "card/kilnwick_fanatic.toml", &flavor("The kiln remembers every name."));
    write(root, "card/serra_angel.toml", "name = \"Serra Angel\"\n");
    let history = History::open(root).unwrap();
    history.commit("Snapshot on opening").unwrap();
    write(root, "card/kilnwick_fanatic.toml", &flavor("Ash on the tongue."));
    history.commit("Edit card/kilnwick_fanatic.toml").unwrap();
    write(root, "card/kilnwick_fanatic.toml", &flavor("Burn bright, burn brief."));
    history.commit_by("Agent: updated card/kilnwick_fanatic.toml", Author::Agent).unwrap();
    (dir, history)
}

fn context(root: &Path, active: Option<String>) -> AgentContext {
    let cards = ["kilnwick_fanatic", "serra_angel"]
        .iter()
        .map(|file| {
            let path = root.join(format!("card/{file}.toml"));
            let card = Card::from_toml(&std::fs::read_to_string(&path).unwrap()).unwrap();
            (path, card)
        })
        .collect();
    let active = active.map(|text| (root.join("card/kilnwick_fanatic.toml"), text));
    AgentContext { root: root.to_path_buf(), cards, active, ..Default::default() }
}

#[test]
fn the_open_cards_earlier_flavor_texts_are_in_the_request() {
    let (dir, _history) = set();
    let root = dir.path();
    let mut context = context(root, Some(flavor("Burn bright, burn brief.")));
    let versions = collect(&context, "I liked the previous flavor, please bring that back");
    assert_eq!(versions.len(), 1, "only the open card: {versions:?}");
    let card = &versions[0];
    assert_eq!(card.file, "kilnwick_fanatic.toml");
    let authors: Vec<_> = card.changes.iter().map(|change| (change.author, change.first)).collect();
    assert_eq!(authors, [(Author::Agent, false), (Author::You, false), (Author::You, true)]);
    assert_eq!(card.changes[0].fields[0].before.as_deref(), Some("Ash on the tongue."));

    context.versions = versions;
    let prompt = crate::agent::prompt::user_prompt(&context, &[], "bring back the previous flavor");
    let section = prompt.find("# Earlier versions").expect("the section");
    assert!(prompt.find("# The open card").unwrap() < section, "{prompt}");
    assert!(
        prompt.contains(
            "## kilnwick_fanatic.toml\n- just now, your change: flavor_text: \"Ash on the tongue.\" → \"Burn bright, \
             burn brief.\"\n- just now, by the user: flavor_text: \"The kiln remembers every name.\" → \"Ash on the \
             tongue.\"\n- just now, by the user: its first version in the history\n"
        ),
        "{prompt}"
    );
}

#[test]
fn edits_not_yet_in_the_history_come_first() {
    let (dir, _history) = set();
    let root = dir.path();
    // The tab has an edit the history hasn't committed yet.
    let context = context(root, Some(flavor("Typed a moment ago.")));
    let versions = collect(&context, "hi");
    let now = &versions[0].changes[0];
    assert_eq!(now.time, None);
    assert_eq!(now.fields[0].before.as_deref(), Some("Burn bright, burn brief."));
    assert_eq!(now.fields[0].after.as_deref(), Some("Typed a moment ago."));
    assert!(prompt_section(&versions, 0).contains("- now, not yet a version (edits since the last one): flavor_text"));
}

#[test]
fn cards_named_or_referenced_in_the_message_have_their_versions_too() {
    let (dir, history) = set();
    let root = dir.path();
    write(root, "card/serra_angel.toml", "name = \"Serra Angel\"\npower = \"4\"\n");
    history.commit("Edit card/serra_angel.toml").unwrap();
    let named = collect(&context(root, None), "Bring back Kilnwick Fanatic's old flavor");
    assert_eq!(named.iter().map(|card| card.file.as_str()).collect::<Vec<_>>(), ["kilnwick_fanatic.toml"]);
    let mut referenced = context(root, None);
    referenced.references = vec![Attachment {
        rel: "card/serra_angel.toml".into(),
        body: Body::Text { text: String::new(), cut_from: None },
    }];
    let versions = collect(&referenced, "@card/serra_angel.toml undo that");
    assert_eq!(versions.iter().map(|card| card.file.as_str()).collect::<Vec<_>>(), ["serra_angel.toml"]);
    assert!(prompt_section(&versions, 0).contains("power: (none) → \"4\""));
}

#[test]
fn no_history_or_no_card_sends_nothing() {
    assert!(collect(&AgentContext::default(), "hi").is_empty());
    let (dir, _history) = set();
    assert!(collect(&context(dir.path(), None), "make a red common").is_empty());
    assert_eq!(prompt_section(&[], 0), "");
    assert!(!crate::agent::prompt::user_prompt(&AgentContext::default(), &[], "hi").contains("# Earlier versions"));
}

#[test]
fn long_values_and_many_versions_are_cut() {
    let long = "x".repeat(VALUE_CHARS + 50);
    let change = |time| Change {
        time: Some(time),
        author: Author::You,
        first: false,
        fields: vec![FieldChange { field: "rules_text".into(), before: Some(long.clone()), after: None }],
    };
    let card = CardVersions { file: "a.toml".into(), changes: (0..40).map(change).collect() };
    let section = prompt_section(&[card], 100);
    assert!(section.contains(&format!("\"{}…\" → (none)", "x".repeat(VALUE_CHARS))), "{section}");
    assert!(section.contains("older versions left out"), "{section}");
    assert!(section.len() < CARD_CHARS + 600, "{}", section.len());
}
