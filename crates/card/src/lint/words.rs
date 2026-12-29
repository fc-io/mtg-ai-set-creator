//! What each kind of lint is, in words ("Hyphen instead of an em dash in the
//! type line"), for a person who reads a list of them by kind; and the kinds
//! words mean ("the type lines"), for one who asks for them that way.

/// Each kind (`docs/set-format.md`, "Lints") in words.
const WORDS: &[(&str, &str)] = &[
    ("unknown-field", "Field the app doesn't know"),
    ("mana-cost-syntax", "Mana cost written wrong"),
    ("rules-symbol", "Unknown symbol in the rules text"),
    ("type-line-hyphen", "Hyphen instead of an em dash in the type line"),
    ("type-line-dash", "No em dash in the type line"),
    ("pt-non-creature", "Power and toughness on a card that isn't a creature"),
    ("pt-missing", "Creature without power or toughness"),
    ("counter-missing", "No starting counter"),
    ("counter-invalid", "Starting counter that isn't a number it can be"),
    ("counter-wrong-type", "Starting counter on a card that doesn't use it"),
    ("counter-ambiguous", "Two starting counters"),
    ("loyalty-missing", "Planeswalker without loyalty"),
    ("loyalty-non-planeswalker", "Loyalty on a card that isn't a planeswalker"),
    ("self-name", "The card's own name where the rules text should say “this creature” or “this spell”"),
    ("cardname", "CARDNAME or ~ in the rules text"),
    ("etb-wording", "“Enters the battlefield” instead of “enters”"),
    ("loyalty-hyphen", "Hyphen instead of a minus sign in a loyalty cost"),
    ("rules-hyphen", "Hyphen instead of an em dash in the rules text"),
    ("keywords-one-line", "Keywords on separate lines"),
    ("keyword-order", "Keywords out of order"),
    ("reminder-text", "Keyword without reminder text"),
    ("type-reminder", "Card type without reminder text"),
    ("ability-word", "Ability word not in italics"),
    ("keyword-parameters", "Keyword without its number or cost"),
    ("empty-rules", "No rules text"),
    ("missing-art-prompt", "No art prompt"),
    ("art-prompt-language", "Art prompt not in English"),
    ("art-prompt-style", "Style words in the art prompt"),
    ("no-art", "No art"),
    ("art-missing", "Art whose image is missing"),
    ("art-duplicate-version", "Two images of the same art version"),
    ("printed-art-unknown", "Printed art version that isn't there"),
    ("art-extension-mismatch", "Image whose name says another format"),
    ("art-key-shared", "Two cards that share images"),
    ("keyword-translation", "Keyword the translation leaves out"),
    (crate::lang::terms::OLD, "Outdated terminology"),
    (crate::lang::terms::CHECK, "Check terminology"),
    ("translation-missing", "No translation"),
    ("art-unmatched", "Image without a card"),
];

/// The kind `id` in words; one of the set's own checks by its name.
pub fn of(id: &str) -> String {
    if let Some((_, words)) = WORDS.iter().find(|(own, _)| *own == id) {
        return (*words).to_owned();
    }
    let words = id.replace('-', " ");
    let mut chars = words.chars();
    chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// Every word of `text` that says something, lower case, plurals as one.
fn telling(text: &str) -> Vec<String> {
    let small = ["the", "all", "every", "in", "on", "of", "a", "an", "and", "my", "our", "wrong", "lints", "lint"];
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| word.chars().count() > 1 && !small.contains(word))
        .map(|word| word.strip_suffix('s').filter(|one| one.len() > 2).unwrap_or(word).to_owned())
        .collect()
}

/// The kinds `text` means: one by its id, or each whose words (or id) have
/// all that `text` says ("the type lines", "enters the battlefield").
pub fn kinds(text: &str) -> Vec<&'static str> {
    if let Some((id, _)) = WORDS.iter().find(|(id, _)| id.eq_ignore_ascii_case(text.trim())) {
        return vec![id];
    }
    let asked = telling(text);
    let has = |id: &str, words: &str| {
        let own = telling(&format!("{id} {words}"));
        asked.iter().all(|word| own.contains(word))
    };
    match asked.is_empty() {
        true => Vec::new(),
        false => WORDS.iter().filter(|(id, words)| has(id, words)).map(|(id, _)| *id).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every kind the documentation lists has words, and no other has.
    #[test]
    fn every_documented_lint_has_words() {
        let docs = include_str!("../../../../docs/set-format.md");
        let from = docs.find("| Id | Severity | What | Fix |").unwrap();
        let rows = docs[from..].lines().skip(2).take_while(|line| line.starts_with("| `"));
        let mut listed: Vec<&str> = rows.filter_map(|line| line.split('`').nth(1)).collect();
        listed.sort_unstable();
        listed.dedup();
        let mut known: Vec<&str> = WORDS.iter().map(|(id, _)| *id).collect();
        known.sort_unstable();
        assert_eq!(known, listed);
        assert_eq!(of("no-dragons"), "No dragons");
    }

    #[test]
    fn kinds_are_found_by_everyday_words_and_by_id() {
        assert_eq!(kinds("type-line-hyphen"), ["type-line-hyphen"]);
        assert_eq!(kinds("the type lines"), ["type-line-hyphen", "type-line-dash"]);
        assert_eq!(kinds("enters the battlefield"), ["etb-wording"]);
        assert_eq!(kinds("the hyphens"), ["type-line-hyphen", "loyalty-hyphen", "rules-hyphen"]);
        assert_eq!(kinds("ability words"), ["ability-word"]);
        for nothing in ["the flavor text", "the", "dragons", ""] {
            assert!(kinds(nothing).is_empty(), "{nothing}: {:?}", kinds(nothing));
        }
    }
}
