//! The runner, end to end with the scripted backend (no LLM), and the
//! checked-in cases (`evals/cases`).

use std::path::{Path, PathBuf};
use std::time::Duration;

use super::*;

fn evals() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../evals")
}

fn options(evals: &Path, results: &Path) -> Options {
    Options {
        evals: evals.to_path_buf(),
        results: results.to_path_buf(),
        backend: Choice::Scripted,
        model: None,
        effort: None,
        cases: Vec::new(),
        tag: None,
        judge: false,
        memory: true,
        repair: false,
        self_review: false,
        tools: false,
        compare: None,
        timeout: Duration::from_secs(30),
        keep: false,
        without: Vec::new(),
    }
}

const SET: &str = "name = \"Tiny\"\ncode = \"TNY\"\n";
const BEAR: &str = "name = \"Grizzly Bears\"\nmana_cost = \"{1}{G}\"\ntype_line = \"Creature — Bear\"\nrarity = \"common\"\nart_prompt = \"A brown bear in a pine forest\"\npower = \"2\"\ntoughness = \"2\"\n";

/// A red common two-drop, as the case asks; or a blue one, which fails
/// its color check; or an action on a card that isn't there.
fn case(id: &str, cost: &str, extra: &str) -> String {
    format!(
        r###"title = "Make a red two-drop ({id})"
fixture = "fixtures/tiny"
tags = ["test"]
request = "Design a red common two-drop creature."

[[checks]]
kind = "created"
min = 1
max = 1

[[checks]]
kind = "new_cards"
color = "R"
mana_value = 2

[scripted]
answer = '''
Here it is.

```actions
{{"actions": [
  {{"type": "create_card", "filename": "hound.toml", "toml": "name = \"Hound\"\nmana_cost = \"{cost}\"\ntype_line = \"Creature — Dog\"\nrarity = \"common\"\nart_prompt = \"A dog by a fire\"\npower = \"2\"\ntoughness = \"2\"\n"}}{extra}
]}}
```
'''
"###
    )
}

fn tiny_evals() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let fixture = dir.path().join("fixtures/tiny");
    std::fs::create_dir_all(fixture.join("card")).unwrap();
    std::fs::write(fixture.join("set.toml"), SET).unwrap();
    std::fs::write(fixture.join("card/grizzly_bears.toml"), BEAR).unwrap();
    let cases = dir.path().join("cases");
    std::fs::create_dir_all(&cases).unwrap();
    std::fs::write(cases.join("a-pass.toml"), case("pass", "{1}{R}", "")).unwrap();
    let missing = r#",
  {"type": "set_fields", "filename": "nowhere.toml", "fields": {"flavor_text": "Hm."}}"#;
    std::fs::write(cases.join("b-fail.toml"), case("fail", "{1}{U}", missing)).unwrap();
    dir
}

#[test]
fn the_runner_scores_a_passing_and_a_failing_case() {
    let dir = tiny_evals();
    let results = dir.path().join("results");
    let options = options(dir.path(), &results);
    let report = run(&options).unwrap();
    assert_eq!(report.cases.len(), 2);
    let pass = report.case("a-pass").unwrap();
    assert!(pass.passed, "{pass:#?}");
    assert_eq!(pass.score, 100.0);
    assert_eq!(pass.actions, 1);
    assert!(pass.changes.iter().any(|change| change == "Created card/hound.toml"), "{:?}", pass.changes);
    let fail = report.case("b-fail").unwrap();
    assert!(!fail.passed);
    let color = fail.checks.iter().find(|check| check.check.starts_with("new cards")).unwrap();
    assert!(!color.passed && color.detail.contains("color U (want R)"), "{color:?}");
    // The action on a card that isn't there failed, the others were made.
    assert_eq!(fail.failed_actions.len(), 1, "{:?}", fail.failed_actions);
    assert!(fail.score < pass.score);
    assert_eq!((report.overall.passed, report.overall.total), (1, 2));
    // The fixture itself is untouched: each case works on a copy.
    assert!(!dir.path().join("fixtures/tiny/card/hound.toml").exists());

    // Saved, and compared with on the next run.
    let json = save(&report, &options, None).unwrap();
    assert!(json.with_extension("md").is_file());
    let before: Report = serde_json::from_str(&std::fs::read_to_string(&json).unwrap()).unwrap();
    let mut better = before.clone();
    better.cases[1].score += 10.0;
    better.total_up();
    let table = better.table(Some(&before));
    assert!(table.contains("+10.0"), "{table}");
    assert!(table.contains("overall") && table.contains("(+5.0)"), "{table}");
    let markdown = better.markdown(Some((&before, "before.json")));
    assert!(markdown.contains("## b-fail") && markdown.contains("✗ new cards"), "{markdown}");
}

#[test]
fn picks_cases_by_id_and_tag() {
    let dir = tiny_evals();
    let mut options = options(dir.path(), &dir.path().join("results"));
    options.cases = vec!["b-fail".into()];
    assert_eq!(run(&options).unwrap().cases.len(), 1);
    options.cases = vec!["nope".into()];
    assert!(run(&options).is_err());
    options.cases.clear();
    options.tag = Some("other".into());
    assert!(run(&options).is_err(), "no cases");
}

#[test]
fn a_case_without_a_scripted_answer_is_an_error_not_a_crash() {
    let dir = tiny_evals();
    let cases = dir.path().join("cases");
    let text = std::fs::read_to_string(cases.join("a-pass.toml")).unwrap();
    let text = &text[..text.find("[scripted]").unwrap()];
    std::fs::write(cases.join("a-pass.toml"), text).unwrap();
    let report = run(&options(dir.path(), &dir.path().join("results"))).unwrap();
    let case = report.case("a-pass").unwrap();
    assert!(case.error.as_deref().is_some_and(|err| err.contains("no [scripted] answer")), "{case:?}");
    assert_eq!(case.score, 0.0);
}

#[test]
fn parses_the_flags() {
    let args: Vec<String> =
        ["--backend", "codex", "--cases", "a, b", "--judge", "--timeout", "90"].iter().map(|s| s.to_string()).collect();
    let (options, list) = parse_args(&args).unwrap();
    assert_eq!(options.backend, Choice::Codex);
    assert_eq!(options.cases, vec!["a".to_string(), "b".to_string()]);
    assert!(options.judge && !list && !options.keep);
    assert_eq!(options.timeout, Duration::from_secs(90));
    assert!(parse_args(&["--backend".into(), "gpt".into()]).is_err());
    assert!(parse_args(&["--bogus".into()]).is_err());
}

/// Every checked-in case parses, its fixture and open file are there, the
/// lints it wants gone are there to begin with, and a fill-gaps preset
/// has gaps to fill.
#[test]
fn the_checked_in_cases_are_sound() {
    let evals = evals();
    let cases = case::load_all(&evals.join("cases")).unwrap();
    assert!(cases.len() >= 8, "{} cases", cases.len());
    let work = tempfile::tempdir().unwrap();
    for case in &cases {
        let root = work.path().join(&case.id);
        case::copy_set(&case.fixture_dir(&evals), &root).unwrap();
        case::write_history(&root, &case.history).unwrap();
        case::write_files(&root, &case.files).unwrap();
        let before = Snapshot::take(&root).unwrap();
        assert!(before.broken.is_empty(), "{}: {:?}", case.id, before.broken);
        for open in case.open.iter().chain(&case.tabs) {
            assert!(root.join(open).is_file(), "{}: {open}", case.id);
        }
        case.message(&root).unwrap();
        for check in &case.checks {
            match check {
                checks::Check::LintGone { file, lint } => {
                    let lints = &before.cards.get(file).unwrap_or_else(|| panic!("{}: {file}", case.id)).lints;
                    assert!(lints.contains(&lint.as_str()), "{}: {file} has no {lint} to fix: {lints:?}", case.id);
                }
                checks::Check::Fields { files, .. } => {
                    for file in files {
                        assert!(before.cards.contains_key(file), "{}: {file}", case.id);
                    }
                }
                checks::Check::Changed { file, .. }
                | checks::Check::Renamed { from: file }
                | checks::Check::Text { file, .. }
                | checks::Check::ManaValue { file, .. } => {
                    assert!(before.cards.contains_key(file), "{}: {file}", case.id);
                }
                _ => {}
            }
        }
    }
}

/// The checked-in cases' reference answers pass their own checks.
#[test]
fn the_scripted_reference_answers_pass() {
    let results = tempfile::tempdir().unwrap();
    let mut options = options(&evals(), results.path());
    options.cases = case::load_all(&evals().join("cases"))
        .unwrap()
        .into_iter()
        .filter(|case| case.scripted.is_some())
        .map(|case| case.id)
        .collect();
    assert!(!options.cases.is_empty());
    let report = run(&options).unwrap();
    for case in &report.cases {
        assert!(case.passed, "{case:#?}");
    }
}

/// The cases that make a card from a story with a gift of a flute and a
/// gift of a sword, in English and Swedish: what the model is sent has
/// both scenes, what the card does and the rule to go by it.
#[test]
fn a_card_from_the_lore_is_asked_for_by_its_effect() {
    use crate::agent::{prompt, tools};
    let evals = evals();
    let cases = case::load_all(&evals.join("cases")).unwrap();
    let work = tempfile::tempdir().unwrap();
    for (id, flute, sword) in
        [("lore-effect-moment", "a flute", "his own sword"), ("lore-effect-moment-sv", "en flöjt", "sitt eget svärd")]
    {
        let case = cases.iter().find(|case| case.id == id).unwrap();
        let root = work.path().join(id);
        case::copy_set(&case.fixture_dir(&evals), &root).unwrap();
        case::write_files(&root, &case.files).unwrap();
        let context = context(&root, case.open.as_deref(), &case.tabs).unwrap();
        let message = case.message(&root).unwrap();
        let request = prompt::user_prompt(&context, &[], &message);
        assert!(request.contains(flute) && request.contains(sword), "{id}: {request}");
        assert!(request.contains("+2/+0"), "{id}");
        for with_tools in [true, false] {
            assert!(tools::system_prompt(with_tools).contains(prompt::LORE_RULE), "{id}");
        }
    }
}

/// A first answer with an old ETB wording, and a repair round that fixes
/// it: run with and without the repair, the difference is its gain.
#[test]
fn measures_the_repair_round() {
    let dir = tiny_evals();
    let cases = dir.path().join("cases");
    std::fs::remove_file(cases.join("b-fail.toml")).unwrap();
    let text = std::fs::read_to_string(cases.join("a-pass.toml")).unwrap();
    let text = text.replace(
        r#"power = \"2\""#,
        r#"rules_text = \"When Hound enters the battlefield, draw a card.\"\npower = \"2\""#,
    );
    let text = text.trim_end().to_string()
        + r###"
repair = '''
Fixed the wording.

```actions
{"actions": [{"type": "set_fields", "filename": "hound.toml", "fields": {"rules_text": "When this creature enters, draw a card."}}]}
```
'''
"###;
    std::fs::write(cases.join("a-pass.toml"), text).unwrap();
    let mut options = options(dir.path(), &dir.path().join("results"));
    let without = run(&options).unwrap();
    let case = without.case("a-pass").unwrap();
    assert!(case.repair.is_none());
    assert!(case.new_warnings.iter().any(|lint| lint.starts_with("etb-wording")), "{case:#?}");
    options.repair = true;
    let with = run(&options).unwrap();
    let case = with.case("a-pass").unwrap();
    let repair = case.repair.as_ref().unwrap();
    assert!(repair.asked >= 1 && repair.left == 0, "{repair:?}");
    assert!(case.new_warnings.is_empty(), "{case:#?}");
    assert!(with.repair && with.overall.score > without.overall.score);
    assert!(with.table(Some(&without)).contains("→0"), "{}", with.table(Some(&without)));
}

/// The checks for harder cases: `some`, `rules_has`, `layout`, `tagged`,
/// `distinct_names`, `nowhere` and `reminders`, each passing and failing.
#[test]
fn the_newer_checks_pass_and_fail() {
    use checks::Check;
    let file = |text: &str| {
        let card = card::Card::from_toml(text).unwrap();
        let lints = card::lint::lint(&card).iter().map(|lint| lint.id).collect();
        snapshot::CardFile { text: text.to_string(), card, lints, overflows: Vec::new() }
    };
    let mut before = Snapshot::default();
    before.cards.insert("card/kami.toml".into(), file("name = \"Kami\"\ntype_line = \"Creature — Spirit\""));
    let mut after = before.clone();
    after.cards.insert(
        "card/tale.toml".into(),
        file("name = \"Tale\"\nmana_cost = \"{W}\"\ntype_line = \"Enchantment — Saga\"\narchetype = [\"WU\"]\nrules_text = \"I — Draw a card.\\nII — Scry 1.\""),
    );
    after.cards.insert(
        "card/kami_2.toml".into(),
        file("name = \"kami\"\nmana_cost = \"{G}\"\nlayout = \"transform\"\ntype_line = \"Creature — Elf\"\npower = \"1\"\ntoughness = \"1\"\n[[faces]]\nname = \"Beast\"\ntype_line = \"Creature — Beast\""),
    );
    let run = |toml: &str| toml::from_str::<Check>(toml).unwrap().run(&before, &after);
    assert!(run("kind = \"new_cards\"\nsome = 1\ntype_has = [\"Saga\"]\nrules_has = [\"II —\"]").passed);
    assert!(!run("kind = \"new_cards\"\ntype_has = [\"Saga\"]").passed, "every new card, not some");
    assert!(
        run("kind = \"new_cards\"\nsome = 1\nlayout = \"transform\"\nhas = [\"faces.0.name\"]\ntype_has = [\"Beast\"]")
            .passed
    );
    assert!(!run("kind = \"new_cards\"\nsome = 2\nlayout = \"transform\"").passed);
    assert!(run("kind = \"tagged\"\narchetype = \"WU\"\nmin = 1").passed);
    assert!(!run("kind = \"tagged\"\narchetype = \"BR\"\nmin = 1").passed);
    assert!(!run("kind = \"distinct_names\"").passed, "Kami and kami");
    assert!(!run("kind = \"nowhere\"\nfield = \"type_line\"\nabsent = [\"Spirit\"]").passed);
    assert!(!run("kind = \"nowhere\"\nfield = \"type_line\"\nabsent = [\"Spir\", \"Wisp\"]").passed);
    assert!(!run("kind = \"nowhere\"\nfield = \"type_line\"\nabsent = [\"Wisp\", \"Bea\"]").passed);
    assert!(run("kind = \"nowhere\"\nfield = \"type_line\"\nabsent = [\"Wisp\", \"east\"]").passed);
    let reminders = run("kind = \"reminders\"");
    assert!(!reminders.passed && reminders.detail.contains("card/tale.toml"), "{reminders:?}");
}

/// A first answer with an old ETB wording, and a self-review that
/// corrects it before it is written: no repair needed, a better score,
/// and the review in the report.
#[test]
fn measures_the_self_review() {
    let dir = tiny_evals();
    let cases = dir.path().join("cases");
    std::fs::remove_file(cases.join("b-fail.toml")).unwrap();
    let text = std::fs::read_to_string(cases.join("a-pass.toml")).unwrap();
    let sloppy = text.replace(
        r#"power = \"2\""#,
        r#"rules_text = \"When Hound enters the battlefield, draw a card.\"\npower = \"2\""#,
    );
    assert_ne!(sloppy, text);
    // The review answers with the case's own (clean) answer.
    let quotes = "'".repeat(3);
    let answer = text.split(&format!("answer = {quotes}")).nth(1).unwrap().split(&quotes).next().unwrap();
    let corrected = answer.replace("```actions", "Used the modern wording.\n\n```actions");
    let review = format!("{}\nreview = {quotes}{corrected}{quotes}\n", sloppy.trim_end());
    std::fs::write(cases.join("a-pass.toml"), review).unwrap();
    let mut options = options(dir.path(), &dir.path().join("results"));
    let without = run(&options).unwrap();
    let case = without.case("a-pass").unwrap();
    assert!(case.review.is_none() && !without.self_review);
    assert!(case.new_warnings.iter().any(|lint| lint.starts_with("etb-wording")), "{case:#?}");
    options.self_review = true;
    let with = run(&options).unwrap();
    let case = with.case("a-pass").unwrap();
    assert_eq!(case.review.as_ref().map(|review| review.outcome.as_str()), Some("corrected"), "{case:#?}");
    assert!(case.new_warnings.is_empty(), "{case:#?}");
    assert!(with.self_review && with.overall.score > without.overall.score);
    assert!(with.markdown(None).contains("- Self-review: corrected"), "{}", with.markdown(None));
}

/// A case's history is the fixture's first commit, then each step's, as
/// the agent's answer to its prompt or the user's edit.
#[test]
fn a_cases_history_is_committed_step_by_step() {
    let evals = evals();
    let cases = case::load_all(&evals.join("cases")).unwrap();
    let case = cases.iter().find(|case| case.id == "history-keep-my-wording").unwrap();
    let work = tempfile::tempdir().unwrap();
    let root = work.path().join(&case.id);
    case::copy_set(&case.fixture_dir(&evals), &root).unwrap();
    case::write_history(&root, &case.history).unwrap();
    let history = card::history::History::open(&root).unwrap();
    let log = history.log(0, 10).unwrap();
    let messages: Vec<&str> = log.iter().map(|commit| commit.entry.message.as_str()).collect();
    assert_eq!(
        messages,
        ["Edit card/gravecall_acolyte.toml", "Agent: created card/gravecall_acolyte.toml", "Open the set"]
    );
    assert_eq!(log[1].entry.author, card::history::Author::Agent);
    assert_eq!(log[0].entry.author, card::history::Author::You);
    // What the agent is told about it.
    let context = super::context(&root, case.open.as_deref(), &case.tabs).unwrap();
    let memory = crate::agent::memory::collect(&context, &case.request);
    let user = memory.user_fields(&root.join("card/gravecall_acolyte.toml")).unwrap();
    assert!(user.contains(&"name".to_string()) && user.contains(&"flavor_text".to_string()), "{user:?}");
    assert!(memory.recent[1].asked.as_deref() == Some("Make a black common creature for the BR sacrifice deck"));
    // A case without one has no history at all.
    let plain = cases.iter().find(|case| case.history.is_empty()).unwrap();
    let root = work.path().join(&plain.id);
    case::copy_set(&plain.fixture_dir(&evals), &root).unwrap();
    case::write_history(&root, &plain.history).unwrap();
    assert!(!root.join(".mtg").exists());
}

/// A deck case's answer that leaves the deck short, asks for a card the
/// collection doesn't have and is repaired: the checks see the deck, and the
/// set is untouched.
#[test]
fn deck_cases_are_scored_on_the_library() {
    let results = tempfile::tempdir().unwrap();
    let mut options = options(&evals(), results.path());
    options.cases = vec!["deck-fix-mana".into()];
    let mut case =
        case::load_all(&evals().join("cases")).unwrap().into_iter().find(|c| c.id == "deck-fix-mana").unwrap();
    let block = |actions: &str| format!("Done.\n```actions\n[{actions}]\n```");
    let short = r#"{"type": "set_basics", "basics": {"mountain": 17, "forest": 5}}, {"type": "add_cards", "cards": ["1 Ancestral Recall"]}"#;
    let fix = r#"{"type": "set_basics", "basics": {"mountain": 18, "forest": 6}}"#;
    case.scripted = Some(case::Scripted { answer: block(short), repair: Some(block(fix)), review: None });
    let work = tempfile::tempdir().unwrap();
    let report = run_case(&case, &options, None, work.path());
    assert_eq!(report.error, None);
    let failed: Vec<_> = report.checks.iter().filter(|check| !check.passed).collect();
    assert!(failed.iter().any(|check| check.detail.contains("58 cards in the main deck")), "{failed:#?}");
    assert!(report.checks.iter().any(|check| check.check == "the set is untouched" && check.passed));
    options.repair = true;
    let work = tempfile::tempdir().unwrap();
    let report = run_case(&case, &options, None, work.path());
    let repair = report.repair.clone().unwrap();
    assert_eq!((repair.asked, repair.left), (2, 0));
    assert!(report.checks.iter().all(|check| check.passed), "{:#?}", report.checks);
}
