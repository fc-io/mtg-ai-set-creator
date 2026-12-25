//! What [`super::check`] finds in an answer's files, and what it leaves.

use std::path::{Path, PathBuf};

use super::{REPAIR_REQUEST, changed_fields, check, count, left_note, repair_request};
use crate::agent::Applied;

const BEAR: &str = "name = \"Bear\"\nmana_cost = \"{1}{G}\"\ntype_line = \"Creature — Bear\"\nrarity = \"common\"\n\
                    power = \"2\"\ntoughness = \"2\"\nrules_text = \"Trample\"\nflavor_text = \"It hugs.\"\n\
                    art_prompt = \"A bear hugging a tree in a pine forest\"\n";

fn write(root: &Path, rel: &str, text: &str) -> PathBuf {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, text).unwrap();
    path
}

fn created(path: &Path) -> Applied {
    Applied::new("Created", path.to_path_buf())
}

fn updated(path: &Path, before: &str) -> Applied {
    Applied { before: Some(before.into()), ..Applied::new("Updated", path.to_path_buf()) }
}

fn ids(found: &[super::FileProblems]) -> Vec<String> {
    found.iter().flat_map(|file| file.problems.iter().map(|problem| problem.id.clone())).collect()
}

#[test]
fn a_clean_answer_has_no_problems() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "card/bear.toml", BEAR);
    assert_eq!(check(dir.path(), &[created(&path)]), []);
    let before = BEAR.replace("It hugs.", "It naps.");
    assert_eq!(check(dir.path(), &[updated(&path, &before)]), []);
    // Opened cards and art aren't written by the answer: not checked.
    let mut opened = created(&path);
    opened.verb = "Opened";
    std::fs::write(&path, "name = ").unwrap();
    assert_eq!(check(dir.path(), &[opened]), []);
}

#[test]
fn a_new_cards_lint_error_and_warning_are_problems_with_their_fix() {
    let dir = tempfile::tempdir().unwrap();
    let text =
        BEAR.replace("Creature — Bear", "Sorcery").replace("Trample", "When this enters the battlefield, draw a card.");
    let path = write(dir.path(), "card/bear.toml", &text);
    let found = check(dir.path(), &[created(&path)]);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].file, "card/bear.toml");
    assert_eq!(found[0].name.as_deref(), Some("Bear"));
    let ids = ids(&found);
    assert!(ids.contains(&"pt-non-creature".to_string()), "{ids:?}");
    assert!(ids.contains(&"etb-wording".to_string()), "{ids:?}");
    let etb = found[0].problems.iter().find(|problem| problem.id == "etb-wording").unwrap();
    assert!(!etb.error && etb.fix.as_deref().is_some_and(|fix| fix.contains("enters")), "{etb:?}");
    assert!(found[0].problems.iter().find(|problem| problem.id == "pt-non-creature").unwrap().error);
}

#[test]
fn an_old_lint_counts_only_when_the_answer_changed_its_field() {
    let dir = tempfile::tempdir().unwrap();
    // The card already says "enters the battlefield"; the answer changes its flavor.
    let old = BEAR.replace("Trample", "When this enters the battlefield, draw a card.");
    let path = write(dir.path(), "card/bear.toml", &old.replace("It hugs.", "It naps."));
    assert_eq!(check(dir.path(), &[updated(&path, &old)]), [], "not asked about: no repair");
    // An untouched card the answer didn't write isn't looked at at all.
    write(dir.path(), "card/other.toml", &BEAR.replace("Creature — Bear", "Sorcery"));
    assert_eq!(check(dir.path(), &[updated(&path, &old)]), []);
    // The answer rewrote the rules text and left the old wording.
    std::fs::write(&path, old.replace("draw a card", "draw two cards")).unwrap();
    assert_eq!(ids(&check(dir.path(), &[updated(&path, &old)])), ["etb-wording"]);
    // A new problem on an untouched field still counts.
    std::fs::write(&path, old.replace("{1}{G}", "{1}{Q}")).unwrap();
    assert_eq!(ids(&check(dir.path(), &[updated(&path, &old)])), ["mana-cost-syntax"]);
}

#[test]
fn art_prompts_with_style_words_or_not_in_english_are_problems() {
    let dir = tempfile::tempdir().unwrap();
    let text = BEAR.replace("A bear hugging a tree in a pine forest", "A bear in a forest, oil painting, sepia ink");
    let path = write(dir.path(), "card/bear.toml", &text);
    assert_eq!(ids(&check(dir.path(), &[created(&path)])), ["art-prompt-style"]);
    let text = BEAR.replace("A bear hugging a tree in a pine forest", "En björn som kramar en tall i skogen");
    std::fs::write(&path, text).unwrap();
    assert_eq!(ids(&check(dir.path(), &[created(&path)])), ["art-prompt-language"]);
}

#[test]
fn text_that_doesnt_fit_at_a_readable_size_is_a_problem() {
    let dir = tempfile::tempdir().unwrap();
    let wall = "When this creature enters, draw two cards, then discard a card. ".repeat(20);
    let text = BEAR.replace("Trample", wall.trim());
    let path = write(dir.path(), "card/bear.toml", &text);
    let found = check(dir.path(), &[created(&path)]);
    assert_eq!(ids(&found), ["text-fit"]);
    assert!(found[0].problems[0].message.contains("readable size"));
    // Already too long, and the answer only renamed the card: not its doing.
    std::fs::write(&path, text.replace("\"Bear\"", "\"Big Bear\"")).unwrap();
    assert_eq!(check(dir.path(), &[updated(&path, &text)]), []);
}

#[test]
fn files_that_dont_parse_are_errors() {
    let dir = tempfile::tempdir().unwrap();
    let card = write(dir.path(), "card/bear.toml", "name = \"Bear\"\npower = 2\"\n");
    let keyword = write(dir.path(), "keywords/kindle.toml", "name = \"Kindle\nreminder = 1\n");
    let lore = write(dir.path(), "lore/world.md", "# World\n\"unbalanced");
    let found = check(dir.path(), &[created(&card), created(&keyword), created(&lore)]);
    assert_eq!(
        found.iter().map(|file| file.file.as_str()).collect::<Vec<_>>(),
        ["card/bear.toml", "keywords/kindle.toml"]
    );
    assert!(found.iter().all(|file| file.problems[0].id == "parse" && file.problems[0].error));
    assert!(found[0].problems[0].message.starts_with("The file doesn't parse as a card: "), "{:?}", found[0]);
    assert!(found[1].problems[0].message.starts_with("The file doesn't parse as TOML: "), "{:?}", found[1]);
}

#[test]
fn the_repair_message_lists_each_files_problems_with_their_fixes() {
    let dir = tempfile::tempdir().unwrap();
    let text = BEAR
        .replace("Trample", "When this enters the battlefield, draw a card.")
        .replace("A bear hugging a tree in a pine forest", "A bear, oil painting");
    let path = write(dir.path(), "card/bear.toml", &text);
    let found = check(dir.path(), &[created(&path)]);
    assert_eq!(count(&found), 2);
    let message = repair_request(&found);
    assert!(message.starts_with(REPAIR_REQUEST), "{message}");
    assert!(message.contains("Fix only these problems"), "{message}");
    assert!(message.contains("\ncard/bear.toml (Bear):\n- warning (etb-wording): "), "{message}");
    assert!(message.contains("Fix: Use \"enters\""), "{message}");
    assert!(message.contains("- warning (art-prompt-style): "), "{message}");
    assert!(message.contains("How to fix art-prompt-style: Rewrite each card's art_prompt"), "{message}");
    let note = left_note(&found);
    assert!(note.starts_with("2 problems left:\ncard/bear.toml: "), "{note}");
}

#[test]
fn changed_fields_go_into_faces_and_translations() {
    let before =
        "name = \"A\"\nrules_text = \"x\"\n\n[lang.sv]\nname = \"B\"\n\n[[faces]]\nname = \"C\"\npower = \"1\"\n";
    let after = before.replace("power = \"1\"", "power = \"2\"").replace("name = \"B\"", "name = \"D\"");
    let changed = changed_fields(Some(before), &after);
    let mut changed: Vec<&str> = changed.iter().map(String::as_str).collect();
    changed.sort();
    assert_eq!(changed, ["name", "power"]);
    assert!(changed_fields(None, before).contains("rules_text"), "a new card: every field");
}

#[test]
fn a_repair_fixes_every_language_of_the_card() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "set.toml", "name = \"T\"\ncode = \"TST\"\nlanguage = \"sv\"\n");
    let text = format!(
        "{}\n[lang.sv]\nname = \"Björn\"\nrules_text = \"Trampa\\nNär Björn kommer in drar du ett kort.\"\n",
        BEAR.replace("Trample", "Trample\\nWhen Bear enters, draw a card.")
    );
    let path = write(dir.path(), "card/bear.toml", &text);
    let found = check(dir.path(), &[created(&path)]);
    let problem = found[0].problems.iter().find(|problem| problem.id == "self-name").expect("self-name");
    assert!(problem.message.contains("Swedish rules text too"), "{problem:?}");
    let fix = problem.fix.as_deref().unwrap();
    assert!(fix.contains("lang.sv.rules_text = \"Trampa\\nNär denna varelse kommer in drar du ett kort.\""), "{fix}");
    let message = repair_request(&found);
    assert!(message.contains("Fix every language of a card"), "{message}");
    // A problem in the Swedish only names the language.
    let english_ok = text.replace("When Bear enters", "When this creature enters");
    std::fs::write(&path, &english_ok).unwrap();
    let found = check(dir.path(), &[created(&path)]);
    let problem = found[0].problems.iter().find(|problem| problem.id == "self-name").expect("Swedish self-name");
    assert!(problem.message.starts_with("Swedish: "), "{problem:?}");
}
