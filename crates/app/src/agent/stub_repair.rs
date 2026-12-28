//! The stub's part in checking the agent's changes ([`super::check`]):
//! cards with mistakes on purpose ("make a sloppy card named Ash Hound",
//! "a wordy card"), so the check finds problems, and its answer to a
//! repair round's message, which fixes what it lists, as a model would:
//! each lint with a fix gets it, style words leave the art prompt, and
//! text too long to fit is cut to its first sentence.

use std::path::PathBuf;

use card::Card;

use super::{AgentAction, AgentContext, AgentReply};

/// The rules text of a sloppy card: "enters the battlefield" (the
/// `etb-wording` lint, whose fix says "enters").
pub const SLOPPY_RULES: &str = "When this creature enters the battlefield, draw a card.";
/// What a sloppy card's art prompt ends with: style words.
pub const SLOPPY_STYLE: &str = ", oil painting, sepia ink";
/// A wordy card's rules text: too long to read on the card.
pub fn wordy_rules() -> String {
    "When this creature enters, draw two cards, then discard a card. ".repeat(20).trim().to_string()
}

/// `card`, made sloppy or wordy as `lower` (the request) says.
pub fn with_flaws(card: &mut Card, lower: &str) {
    if lower.contains("sloppy") {
        card.rules_text = Some(SLOPPY_RULES.into());
        let prompt = card.art_prompt.as_ref().and_then(|prompt| prompt.first()).unwrap_or("").to_string();
        card.art_prompt = Some(format!("{prompt}{SLOPPY_STYLE}").into());
    }
    if lower.contains("wordy") {
        let rules = card.rules_text.as_deref().filter(|_| lower.contains("sloppy"));
        card.rules_text = Some(rules.map_or_else(wordy_rules, |rules| format!("{rules} {}", wordy_rules())));
    }
}

/// The card files a repair round's `message` lists ("card/x.toml (X):").
pub fn listed_files(message: &str) -> Vec<String> {
    message
        .lines()
        .filter(|line| !line.starts_with("- ") && line.ends_with(':'))
        .filter_map(|line| {
            let line = line.trim_end_matches(':');
            let file = line.split_once(" (").map_or(line, |(file, _)| file);
            file.ends_with(".toml").then(|| file.to_string())
        })
        .collect()
}

/// The stub's answer to a repair round: each listed card fixed.
pub fn repair(context: &AgentContext, message: &str) -> AgentReply {
    let mut actions = Vec::new();
    let mut fixed = Vec::new();
    for file in listed_files(message) {
        let path: PathBuf = context.root.join(&file);
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        let Some(text) = fix(&context.set, &text, message) else { continue };
        fixed.push(super::archiving::name_of(&context.root, &file).unwrap_or(file));
        actions.push(AgentAction::UpdateCard { path, text });
    }
    match fixed.is_empty() {
        true => AgentReply::text("I'm only a stub: I couldn't fix those."),
        false => AgentReply { text: format!("Fixed {}.", fixed.join(", ")), actions, ..Default::default() },
    }
}

/// `text` (a card file) with what `message` lists fixed; `None` when it
/// doesn't parse.
fn fix(set: &card::SetMeta, text: &str, message: &str) -> Option<String> {
    let mut text = text.to_string();
    // Every lint with a fix, one at a time (a fix changes what is left).
    for _ in 0..8 {
        let card = set.parse_card(&text).ok()?;
        let lints = card::lint::lint_for_set(&card, set);
        let Some(fix) = lints.iter().filter_map(|lint| lint.fix.as_ref()).find(|fix| fix.rename.is_none()) else {
            break;
        };
        match card::lint::apply_fix(&text, fix) {
            Ok(next) if next != text => text = next,
            _ => break,
        }
    }
    let mut card = set.parse_card(&text).ok()?;
    if message.contains("(art-prompt-style)") {
        let prompt = card.art_prompt.as_ref().and_then(|prompt| prompt.first()).unwrap_or("").to_string();
        let names = [card.name.as_str()];
        let mut plain = prompt.clone();
        for word in card::lint::art_prompt_style::style_words(&prompt, &names) {
            plain = plain.replace(&format!(", {word}"), "").replace(word, "");
        }
        card.art_prompt = Some(plain.trim().trim_end_matches(',').trim().to_string().into());
    }
    if message.contains("(text-fit)") {
        let rules = card.rules_text.clone().unwrap_or_default();
        let first = rules.split_inclusive(". ").next().unwrap_or(&rules).trim().to_string();
        card.rules_text = Some(first);
    }
    Some(card.to_toml())
}

#[cfg(test)]
mod tests {
    use super::{listed_files, with_flaws};
    use crate::agent::check;

    #[test]
    fn a_sloppy_card_has_problems_and_the_stubs_repair_fixes_them() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let context = crate::agent::AgentContext { root: root.to_path_buf(), ..Default::default() };
        let reply = crate::agent::stub::answer(&context, "create a sloppy wordy red creature named Ash Hound, 2/2");
        let Some(crate::agent::AgentAction::CreateCard { card, .. }) = reply.actions.first() else { panic!() };
        let path = root.join("card/ash_hound.toml");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, card.to_toml()).unwrap();
        let applied = [crate::agent::Applied::new("Created", path.clone())];
        let found = check::check(root, &applied);
        let ids: Vec<&str> = found[0].problems.iter().map(|problem| problem.id.as_str()).collect();
        assert_eq!(ids, ["etb-wording", "art-prompt-style", "text-fit"], "{found:?}");
        // Wordy only: the stub's own rules text gives way to the long one.
        let mut wordy = card.clone();
        with_flaws(&mut wordy, "wordy");
        assert_eq!(wordy.rules_text, Some(super::wordy_rules()));

        let message = check::repair_request(&found);
        assert_eq!(listed_files(&message), ["card/ash_hound.toml"]);
        let reply = super::repair(&context, &message);
        let Some(crate::agent::AgentAction::UpdateCard { text, .. }) = reply.actions.first() else { panic!() };
        std::fs::write(&path, text).unwrap();
        assert_eq!(check::check(root, &applied), [], "{text}");
    }

    #[test]
    fn the_stubs_own_cards_are_clean() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let context = crate::agent::AgentContext { root: root.to_path_buf(), ..Default::default() };
        for sentence in ["create a red creature named Ember Hound with haste, 3/2", "make a blue instant called Zap"] {
            let reply = crate::agent::stub::answer(&context, sentence);
            let Some(crate::agent::AgentAction::CreateCard { card, .. }) = reply.actions.first() else { panic!() };
            let path = root.join(format!("card/{}.toml", card::project::slug(&card.name)));
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, card.to_toml()).unwrap();
            let found = check::check(root, &[crate::agent::Applied::new("Created", path)]);
            assert_eq!(found, [], "{sentence}");
        }
    }
}
