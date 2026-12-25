use std::path::{Path, PathBuf};

use super::*;

const SWEDISH: &str = "En riddare i rustning håller porten mot fienden vid gryningen med sitt svärd";

/// A set at a temporary folder with `cards` (file, TOML) in `card/`.
fn set(cards: &[(impl AsRef<str>, String)]) -> (tempfile::TempDir, Vec<PathBuf>) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("set.toml"), "name = \"Test\"\ncode = \"TST\"\n").unwrap();
    std::fs::create_dir_all(dir.path().join("card")).unwrap();
    let paths = cards
        .iter()
        .map(|(file, text)| {
            let path = dir.path().join("card").join(file.as_ref());
            std::fs::write(&path, text).unwrap();
            path
        })
        .collect();
    (dir, paths)
}

fn creature(name: &str, prompt: &str) -> String {
    format!(
        "name = \"{name}\"\ntype_line = \"Creature — Knight\"\nrules_text = \"Vigilance\"\nart_prompt = \"{prompt}\"\n"
    )
}

fn items(paths: &[PathBuf], id: &str) -> Vec<(PathBuf, String, String)> {
    paths.iter().map(|path| (path.clone(), file_stem(path), format!("{id} message"))).collect()
}

fn file_stem(path: &Path) -> String {
    path.file_stem().unwrap().to_string_lossy().into_owned()
}

#[test]
fn fix_lints_requests_carry_each_cards_art_prompt_and_its_faces_own() {
    let dfc = format!(
        "{}layout = \"transform\"\n\n[[faces]]\nname = \"Ghost\"\ntype_line = \"Creature — Spirit\"\nart_prompt = \"Ett spöke över ängen\"\n",
        creature("Night", SWEDISH)
    );
    let (_dir, paths) = set(&[("day.toml", creature("Day", "Solen och månen")), ("night.toml", dfc)]);
    let message = fix_lints_request("art-prompt-language", &items(&paths, "art-prompt-language"));
    assert!(message.starts_with(super::FIX_LINTS), "{message}");
    assert!(message.contains("- day.toml (day): art-prompt-language message"), "{message}");
    assert!(message.contains("Each card's art_prompt, as it is now:"), "{message}");
    assert!(message.contains("--- day.toml (day)\nart_prompt = \"Solen och månen\"\n"), "{message}");
    assert!(message.contains(&format!("--- night.toml (night)\nart_prompt = \"{SWEDISH}\"\n")), "{message}");
    assert!(message.contains("face 2 (Ghost): art_prompt = \"Ett spöke över ängen\""), "{message}");
    // Only the field the lint is about.
    assert!(!message.contains("Vigilance"), "{message}");
}

#[test]
fn fixing_style_words_asks_for_the_content_with_the_prompt_and_the_cards_style() {
    let hook = "In fine sepia ink and red-ochre gouache, a giant hurls a boulder across the river";
    let text = format!("{}art_style = \"ukiyo-e\"\n", creature("Hook", hook));
    let (_dir, paths) = set(&[("hook.toml", text)]);
    let message = fix_lints_request("art-prompt-style", &items(&paths, "art-prompt-style"));
    assert!(message.starts_with(super::FIX_LINTS), "{message}");
    assert!(message.contains("Rewrite each card's art_prompt to describe only the content."), "{message}");
    assert!(message.contains(crate::agent::prompt::ART_PROMPT_CONTENT), "{message}");
    assert!(message.contains(&format!("--- hook.toml (hook)\nart_prompt = \"{hook}\"\n")), "{message}");
    let style = format!("Art style ({}): ", crate::art::prompt::STYLE_CONTEXT);
    let line = message.lines().find(|line| line.starts_with(&style)).unwrap_or_else(|| panic!("{message}"));
    assert!(line.contains("(ukiyo-e) — "), "{line}");
    // Only the field the lint is about, and no style for other lints.
    assert!(!message.contains("Vigilance"), "{message}");
    let other = fix_lints_request("etb-wording", &items(&paths, "etb-wording"));
    assert!(!other.contains("Art style (") && !other.contains("describe only the content"), "{other}");
}

#[test]
fn fixing_a_list_of_prompts_shows_the_list_and_asks_for_it_whole() {
    let text = "name = \"Hook\"\nart_prompt = [\"A giant hurls a boulder\", \"A giant, watercolor\"]\n";
    let (_dir, paths) = set(&[("hook.toml", text.to_string())]);
    let message = fix_lints_request("art-prompt-style", &items(&paths, "art-prompt-style"));
    assert!(message.contains("art_prompt = [\"A giant hurls a boulder\", \"A giant, watercolor\"]"), "{message}");
    assert!(message.contains("fix each prompt the message names (\"Art prompt 2\" is the second)"), "{message}");
    assert!(message.contains("write the whole list back with set_fields"), "{message}");
}

#[test]
fn texts_past_the_budget_wait_for_the_next_round() {
    let long = "word ".repeat(400);
    let cards: Vec<(String, String)> =
        (0..130).map(|n| (format!("card_{n:03}.toml"), creature(&format!("Card {n}"), &long))).collect();
    let (_dir, paths) = set(&cards);
    let message = fix_lints_request("art-prompt-language", &items(&paths, "art-prompt-language"));
    let given = message.matches("--- card_").count();
    assert!(given > 10 && given < 130, "{given}");
    assert!(
        message.contains(&format!(
            "Texts for {given} of 130 cards follow (art_prompt, as it is now); the rest come in the next round:"
        )),
        "{message}"
    );
    // All are listed; the texts are the first ones, in order.
    assert!(message.contains("- card_129.toml"));
    assert!(message.contains("--- card_000.toml"));
    assert!(message.contains(&format!("--- card_{:03}.toml", given - 1)));
    assert!(!message.contains(&format!("--- card_{given:03}.toml")));
    let texts = &message[message.find("--- card_000").unwrap()..];
    assert!(texts.len() <= TEXT_CHARS, "{}", texts.len());
}

#[test]
fn a_follow_up_round_carries_the_texts_of_the_cards_still_linted() {
    let cards: Vec<(String, String)> =
        (0..3).map(|n| (format!("card_{n}.toml"), creature(&format!("Card {n}"), SWEDISH))).collect();
    let (dir, paths) = set(&cards);
    let first = fix_lints_request("art-prompt-language", &items(&paths, "art-prompt-language"));
    // The first card was fixed; the second's prompt changed but is still Swedish.
    let english = "A knight in plate holding the gate against the enemy at dawn with a sword";
    std::fs::write(&paths[0], creature("Card 0", english)).unwrap();
    let changed = "Riddaren och hans häst rider genom skogen mot slottet vid sjön";
    std::fs::write(&paths[1], creature("Card 1", changed)).unwrap();
    let next = fix_lints_follow_up(&first, dir.path()).unwrap();
    assert!(next.contains("Lint art-prompt-language (2 cards):"), "{next}");
    assert!(!next.contains("card_0.toml"), "{next}");
    assert!(next.contains(&format!("--- card_1.toml (Card 1)\nart_prompt = \"{changed}\"")), "{next}");
    assert!(next.contains(&format!("--- card_2.toml (Card 2)\nart_prompt = \"{SWEDISH}\"")), "{next}");
    // The follow-up round's message has it as the request.
    let follow = crate::agent::prompt::follow_up_request(&next, &Default::default());
    assert!(follow.contains(changed), "{follow}");
    // Other requests aren't rebuilt.
    assert!(fix_lints_follow_up("Translate the set", dir.path()).is_none());
    // Once none has it, nothing is left.
    for (n, path) in paths.iter().enumerate() {
        std::fs::write(path, creature(&format!("Card {n}"), english)).unwrap();
    }
    assert!(fix_lints_follow_up(&first, dir.path()).unwrap().contains("nothing is left"));
}

#[test]
fn a_lint_without_a_field_carries_the_whole_file() {
    let text = "name = \"Odd\"\nlayout = \"sideways\"\ntype_line = \"Instant\"\nrules_text = \"Draw a card.\"\n";
    let (_dir, paths) = set(&[("odd.toml", text.to_string())]);
    let message = fix_lints_request("layout-unknown", &items(&paths, "layout-unknown"));
    assert!(message.contains("Each card's whole file, as it is now:"), "{message}");
    assert!(message.contains(&format!("--- odd.toml (odd)\n{text}")), "{message}");
    // A huge file is cut.
    let huge = card_text(&format!("name = \"Big\"\nflavor_text = \"{}\"\n", "x".repeat(5000)), &[]);
    assert!(huge.contains("… (cut at 3000 characters)"), "{}", huge.len());
}

#[test]
fn review_flagged_requests_carry_the_cards_files_and_follow_ups_the_still_flagged() {
    let flagged = |name: &str| {
        format!("name = \"{name}\"\ntype_line = \"Instant\"\nrules_text = \"Draw two cards.\"\nflag = true\n")
    };
    let (dir, paths) = set(&[("a.toml", flagged("A")), ("b.toml", flagged("B"))]);
    let cards: Vec<(PathBuf, Card)> = paths
        .iter()
        .map(|path| (path.clone(), Card::from_toml(&std::fs::read_to_string(path).unwrap()).unwrap()))
        .collect();
    let first = review_flagged_request(dir.path(), &cards);
    assert!(first.contains("--- a.toml (A)\nname = \"A\""), "{first}");
    assert!(first.contains("Draw two cards."), "{first}");
    std::fs::write(&paths[0], "name = \"A\"\ntype_line = \"Instant\"\nrules_text = \"Draw a card.\"\n").unwrap();
    let next = review_flagged_follow_up(&first, dir.path()).unwrap();
    assert!(next.contains("Flagged cards (1):"), "{next}");
    assert!(!next.contains("a.toml"), "{next}");
    assert!(next.contains("--- b.toml (B)"), "{next}");
}

#[test]
fn a_fix_lints_request_carries_each_translation_of_the_lints_fields() {
    let text = "name = \"Day\"\nlayout = \"transform\"\ntype_line = \"Creature — Human\"\nrules_text = \"Day gets +1/+1.\"\nart_prompt = \"x\"\n\n[lang.sv]\nname = \"Dag\"\nrules_text = \"Dag får +1/+1.\"\nflavor_text = \"Ljus.\"\n\n[[faces]]\nname = \"Night\"\nrules_text = \"Night gets +2/+2.\"\n\n[faces.lang.sv]\nrules_text = \"Natt får +2/+2.\"\n";
    let shown = card_text(text, lint_fields("self-name"));
    assert!(shown.contains("rules_text = \"Day gets +1/+1.\""), "{shown}");
    assert!(shown.contains("lang.sv.name = \"Dag\""), "{shown}");
    assert!(shown.contains("lang.sv.rules_text = \"Dag får +1/+1.\""), "{shown}");
    assert!(!shown.contains("Ljus"), "only the lint's fields: {shown}");
    assert!(shown.contains("face 2 (Night): name = \"Night\"; rules_text = \"Night gets +2/+2.\""), "{shown}");
    assert!(shown.contains("face 2 (Night): lang.sv.rules_text = \"Natt får +2/+2.\""), "{shown}");
    // The request says to fix every language.
    let (_dir, paths) = set(&[("day.toml", text.to_string())]);
    let message = fix_lints_request("self-name", &items(&paths, "self-name"));
    assert!(message.contains("Fix every language the card has"), "{message}");
    assert!(message.contains("lang.sv.rules_text = \"Dag får +1/+1.\""), "{message}");
    // An art prompt has one version: no translations shown for it.
    let shown = card_text(text, lint_fields("art-prompt-style"));
    assert!(!shown.contains("lang.sv"), "{shown}");
}
