//! Level up cards (Rise of the Eldrazi's levelers), written as Oracle
//! text: the card's own text with its `Level up {1}{W}` line, then each
//! level as a `LEVEL 2-6` line, its `3/3` line and its abilities. The
//! card's top-level `power` and `toughness` are its P/T before any level.
//! See `docs/card-format.md`, "Layouts and faces".

/// One level band: `LEVEL 2-6`, `3/3`, `Flying`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Level {
    /// `2-6`, `7+`.
    pub label: String,
    /// The P/T at this level, from the line after the `LEVEL` line.
    pub power: Option<String>,
    pub toughness: Option<String>,
    /// The level's abilities, one per line.
    pub text: String,
}

/// A leveler's rules text split into the card's own text and its levels.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Leveler {
    /// Everything before the first `LEVEL` line (the `Level up` line too).
    pub base: String,
    pub levels: Vec<Level>,
}

/// `LEVEL 2-6` → `2-6`, `Level 7+` → `7+`; else `None`.
pub fn level_line(line: &str) -> Option<&str> {
    level_line_with(line, "LEVEL")
}

/// [`level_line`] with `word` for LEVEL as well (another language's,
/// `NIVÅ 2-6`), compared without case.
pub fn level_line_with<'a>(line: &'a str, word: &str) -> Option<&'a str> {
    let line = line.trim();
    ["LEVEL", word].into_iter().find_map(|word| range_after(line, word))
}

/// The `2-6` of `line` after `word` and a space.
fn range_after<'a>(line: &'a str, word: &str) -> Option<&'a str> {
    let word = word.trim();
    let mut rest = line;
    for want in word.chars() {
        let got = rest.chars().next()?;
        if !got.to_lowercase().eq(want.to_lowercase()) {
            return None;
        }
        rest = &rest[got.len_utf8()..];
    }
    if word.is_empty() || !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let range = rest.trim();
    let digits = |s: &str| !s.is_empty() && s.chars().all(|ch| ch.is_ascii_digit());
    let ok = match range.strip_suffix('+') {
        Some(from) => digits(from),
        None => match range.split_once(['-', '–']) {
            Some((from, to)) => digits(from) && digits(to),
            None => digits(range),
        },
    };
    ok.then_some(range)
}

/// `3/3`, `*/4`, `1+*/2` → the power and toughness; else `None`.
pub fn pt_line(line: &str) -> Option<(&str, &str)> {
    let (power, toughness) = line.trim().split_once('/')?;
    let part = |s: &str| !s.is_empty() && s.chars().all(|ch| ch.is_ascii_digit() || "*+-−Xx".contains(ch));
    (part(power) && part(toughness)).then_some((power, toughness))
}

/// Whether `line` is a `Level up {cost}` line.
fn level_up_line(line: &str) -> bool {
    line.trim_start().get(..8).is_some_and(|head| head.eq_ignore_ascii_case("level up"))
}

/// Whether `rules` is a leveler's: a `Level up` line, then a `LEVEL` line.
pub fn is_leveler(rules: &str) -> bool {
    let mut lines = rules.lines().skip_while(|line| !level_up_line(line));
    lines.next().is_some() && lines.any(|line| level_line(line).is_some())
}

/// `rules` split at its `LEVEL` lines; each level's first line is its
/// P/T if it reads as one. Text with no `LEVEL` line is all `base`.
pub fn parse(rules: &str) -> Leveler {
    parse_with(rules, "LEVEL")
}

/// [`parse`] with `word` for LEVEL as well ([`level_line_with`]).
pub fn parse_with(rules: &str, word: &str) -> Leveler {
    let mut leveler = Leveler::default();
    let push = |text: &mut String, line: &str| {
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(line);
    };
    for line in rules.lines() {
        if let Some(label) = level_line_with(line, word) {
            leveler.levels.push(Level { label: label.to_string(), ..Level::default() });
            continue;
        }
        match leveler.levels.last_mut() {
            None => push(&mut leveler.base, line),
            Some(level) if level.power.is_none() && level.text.is_empty() && pt_line(line).is_some() => {
                let (power, toughness) = pt_line(line).expect("checked");
                level.power = Some(power.trim().to_string());
                level.toughness = Some(toughness.trim().to_string());
            }
            Some(level) => push(&mut level.text, line),
        }
    }
    leveler
}

/// The rules text of `leveler`, as [`parse`] reads it.
pub fn to_rules(leveler: &Leveler) -> String {
    let mut lines: Vec<String> = Vec::new();
    if !leveler.base.is_empty() {
        lines.push(leveler.base.clone());
    }
    for level in &leveler.levels {
        lines.push(format!("LEVEL {}", level.label));
        if level.power.is_some() || level.toughness.is_some() {
            let pt = |s: &Option<String>| s.clone().unwrap_or_default();
            lines.push(format!("{}/{}", pt(&level.power), pt(&level.toughness)));
        }
        if !level.text.is_empty() {
            lines.push(level.text.clone());
        }
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    const STUDENT: &str = "Level up {W} ({W}: Put a level counter on this. Level up only as a sorcery.)\nLEVEL 2-6\n3/3\nFirst strike\nLEVEL 7+\n4/4\nDouble strike";

    #[test]
    fn reads_level_and_pt_lines() {
        assert_eq!(level_line("LEVEL 2-6"), Some("2-6"));
        assert_eq!(level_line("Level 7+"), Some("7+"));
        assert_eq!(level_line("LEVEL 1–4"), Some("1–4"));
        assert_eq!(level_line("Level up {1}"), None);
        assert_eq!(level_line("LEVEL"), None);
        assert_eq!(level_line("Levels 2"), None);
        assert_eq!(level_line_with("NIVÅ 2-6", "Nivå"), Some("2-6"));
        assert_eq!(level_line_with("LEVEL 7+", "Nivå"), Some("7+"));
        assert_eq!(level_line_with("Nivå upp {W}", "Nivå"), None);
        assert_eq!(parse_with("Nivå upp {W}\nNIVÅ 2-6\n3/3\nFörsta slag", "NIVÅ").levels[0].text, "Första slag");
        assert_eq!(pt_line("3/3"), Some(("3", "3")));
        assert_eq!(pt_line("1+*/2"), Some(("1+*", "2")));
        assert_eq!(pt_line("Flying/haste"), None);
    }

    #[test]
    fn splits_a_leveler_into_its_levels() {
        let leveler = parse(STUDENT);
        assert!(leveler.base.starts_with("Level up {W}") && !leveler.base.contains('\n'));
        assert_eq!(leveler.levels.len(), 2);
        assert_eq!(leveler.levels[0].label, "2-6");
        assert_eq!(leveler.levels[0].power.as_deref(), Some("3"));
        assert_eq!(leveler.levels[1].text, "Double strike");
        assert_eq!(to_rules(&leveler), STUDENT);
        // A level with no P/T line keeps its first line as text.
        let leveler = parse("Level up {2}\nLEVEL 1-3\nFlying\nLEVEL 4+\n5/5\nTrample\nHaste");
        assert_eq!((leveler.levels[0].power.as_deref(), leveler.levels[0].text.as_str()), (None, "Flying"));
        assert_eq!(leveler.levels[1].text, "Trample\nHaste");
    }

    #[test]
    fn knows_a_leveler_by_its_text() {
        assert!(is_leveler(STUDENT));
        assert!(!is_leveler("Level up {W}"));
        assert!(!is_leveler("LEVEL 2-6\n3/3\nLevel up {1}"));
        assert!(!is_leveler("{2}{G}: Level 2\nDraw a card."));
    }
}
