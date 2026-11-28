//! The little markup rules text has besides mana symbols: `<i>…</i>`
//! around text drawn in italics (an ability word: `<i>Landfall</i> —
//! Whenever …`). Text in parentheses is italic by itself (reminder text)
//! and needs no tag. Only `<i>` and `</i>` are tags; any other `<` is
//! text, and `\<` is a literal `<` where it would start a tag (`\<i>`
//! shows `<i>`). Documented in `docs/card-format.md`, "Italics".

/// The opening and closing tags.
pub const OPEN: &str = "<i>";
pub const CLOSE: &str = "</i>";

/// `text` in runs, each with whether it's marked italic; tags dropped,
/// escapes undone. An unclosed `<i>` runs to the end.
pub fn italic_runs(text: &str) -> Vec<(String, bool)> {
    let mut runs = Vec::new();
    let mut current = String::new();
    let mut italic = false;
    let mut rest = text;
    while let Some(ch) = rest.chars().next() {
        let toggle = if rest.starts_with(OPEN) {
            Some((true, OPEN.len()))
        } else if rest.starts_with(CLOSE) {
            Some((false, CLOSE.len()))
        } else {
            None
        };
        if let Some((on, len)) = toggle {
            if on != italic && !current.is_empty() {
                runs.push((std::mem::take(&mut current), italic));
            }
            italic = on;
            rest = &rest[len..];
            continue;
        }
        if ch == '\\' && rest[1..].starts_with('<') {
            current.push('<');
            rest = &rest[2..];
            continue;
        }
        current.push(ch);
        rest = &rest[ch.len_utf8()..];
    }
    if !current.is_empty() {
        runs.push((current, italic));
    }
    runs
}

/// `text` without its tags, as printed (for search, exports with no
/// italics).
pub fn plain(text: &str) -> String {
    if !text.contains('<') {
        return text.to_string();
    }
    italic_runs(text).into_iter().map(|(run, _)| run).collect()
}

/// `text` written as rules text: a literal `<i>` or `</i>` in it escaped.
pub fn escape(text: &str) -> String {
    text.replace(OPEN, "\\<i>").replace(CLOSE, "\\</i>")
}

/// `text` in italics: `<i>text</i>`.
pub fn italic(text: &str) -> String {
    format!("{OPEN}{}{CLOSE}", escape(text))
}

/// An ability word at the start of `line` written without italics: the
/// one to three capitalised words before ` — ` (`Landfall — Whenever …`,
/// `Spell mastery — If …`), not a saga's chapter numerals or a keyword
/// with a cost (`Dormant 3—{2}{G}`). The word and the rest of the line.
pub fn bare_ability_word(line: &str) -> Option<(&str, &str)> {
    let (head, rest) = line.split_once(" — ")?;
    let head = head.trim();
    let words: Vec<&str> = head.split_whitespace().collect();
    let ok = (1..=3).contains(&words.len())
        && words[0].chars().next().is_some_and(char::is_uppercase)
        && words.iter().all(|word| word.chars().all(|c| c.is_alphabetic() || c == '\'' || c == '’' || c == '-'))
        && !words.iter().all(|word| word.chars().all(|c| matches!(c, 'I' | 'V' | 'X')));
    ok.then_some((head, rest))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_italic_runs() {
        assert_eq!(
            italic_runs("<i>Landfall</i> — Whenever"),
            vec![("Landfall".into(), true), (" — Whenever".into(), false)]
        );
        assert_eq!(italic_runs("a < b"), vec![("a < b".into(), false)]);
        assert_eq!(italic_runs("\\<i>x"), vec![("<i>x".into(), false)]);
        assert_eq!(italic_runs("<i>open"), vec![("open".into(), true)]);
        assert_eq!(plain("<i>Raid</i> — Draw."), "Raid — Draw.");
        assert_eq!(italic_runs(&italic("<i>")), vec![("<i>".into(), true)]);
    }

    #[test]
    fn finds_bare_ability_words() {
        assert_eq!(
            bare_ability_word("Landfall — Whenever a land enters."),
            Some(("Landfall", "Whenever a land enters."))
        );
        assert_eq!(bare_ability_word("Spell mastery — If there are"), Some(("Spell mastery", "If there are")));
        assert_eq!(bare_ability_word("<i>Raid</i> — Draw."), None);
        assert_eq!(bare_ability_word("II — Draw."), None);
        assert_eq!(bare_ability_word("Dormant 3 — {2}{G}"), None);
        assert_eq!(bare_ability_word("Draw a card."), None);
    }
}
