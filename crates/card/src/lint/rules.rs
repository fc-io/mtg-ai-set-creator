//! The lint rules, one function each. They read a [`Card`] and push
//! [`Lint`]s; none reads files.

use super::{Fix, Lint, Severity};
use crate::Card;
use crate::Rarity;
use crate::mana::{self, Piece, SymbolKind};

const SUPERTYPES: [&str; 5] = ["legendary", "basic", "snow", "world", "ongoing"];
const CARD_TYPES: [&str; 11] = [
    "artifact",
    "battle",
    "creature",
    "enchantment",
    "instant",
    "land",
    "planeswalker",
    "sorcery",
    "kindred",
    "tribal",
    "token",
];

/// Evergreen keywords that share a line, in the order Oracle text lists
/// them ("Flying, vigilance"; "Flying, deathtouch, lifelink").
pub(crate) const KEYWORD_ORDER: [&str; 13] = [
    "defender",
    "flying",
    "menace",
    "first strike",
    "double strike",
    "deathtouch",
    "vigilance",
    "lifelink",
    "reach",
    "trample",
    "haste",
    "hexproof",
    "indestructible",
];

/// Keywords outside the evergreen set: at common they want reminder text.
const NON_EVERGREEN: [&str; 47] = [
    "adapt",
    "afflict",
    "afterlife",
    "amass",
    "bargain",
    "blitz",
    "bushido",
    "cascade",
    "connive",
    "convoke",
    "crew",
    "cycling",
    "dash",
    "delve",
    "devour",
    "disguise",
    "embalm",
    "emerge",
    "escape",
    "evoke",
    "evolve",
    "exalted",
    "exploit",
    "explore",
    "extort",
    "fabricate",
    "flashback",
    "foretell",
    "investigate",
    "kicker",
    "mentor",
    "morph",
    "ninjutsu",
    "offspring",
    "outlast",
    "persist",
    "plot",
    "proliferate",
    "prowess",
    "riot",
    "scavenge",
    "skulk",
    "surveil",
    "training",
    "undying",
    "unearth",
    "scry",
];

/// The words a rule writes: English, or a translation's through its
/// language's dictionary ([`crate::lang::Dictionary`]).
#[derive(Clone, Copy)]
pub(super) enum Words<'a> {
    English,
    Dictionary(&'a crate::lang::Dictionary),
}

impl Words<'_> {
    /// "this creature" (or "This creature" at a sentence's start) in
    /// this language: the dictionary's `[reminder.this]`; `None` when it
    /// has no words for it.
    fn this(self, noun: &str, capital: bool) -> Option<String> {
        match self {
            Words::English => Some(this(noun, capital)),
            Words::Dictionary(dict) => {
                let words = dict.reminder.this_phrase(&format!("this {}", noun.to_lowercase()))?;
                Some(if capital { capitalise(words) } else { words.to_string() })
            }
        }
    }

    /// The words before a card's name that make it another card's
    /// ("named Bolt"), where `self-name` leaves it.
    fn named(self) -> &'static [&'static str] {
        match self {
            Words::English => &["named "],
            Words::Dictionary(_) => &["named ", "heter ", "namnet "],
        }
    }

    /// The evergreen keyword `word` (as written in this language) in
    /// English, lower case: `flygande` → `flying`.
    fn evergreen(self, word: &str) -> Option<String> {
        let lower = word.trim().to_lowercase();
        match self {
            Words::English => KEYWORD_ORDER.contains(&lower.as_str()).then_some(lower),
            Words::Dictionary(dict) => dict
                .keywords
                .iter()
                .find(|(english, own)| {
                    own.to_lowercase() == lower && KEYWORD_ORDER.contains(&english.to_lowercase().as_str())
                })
                .map(|(english, _)| english.to_lowercase()),
        }
    }

    /// The English evergreen keyword `english` (lower case) in this
    /// language, lower case.
    fn keyword(self, english: &str) -> String {
        match self {
            Words::English => english.to_string(),
            Words::Dictionary(dict) => dict.keyword(english).unwrap_or_else(|| english.to_string()).to_lowercase(),
        }
    }

    /// Whether `word` is a keyword ability in this language (which isn't
    /// an ability word, though written `Word — …`).
    fn is_keyword(self, word: &str) -> bool {
        let lower = word.to_lowercase();
        let english = KEYWORD_ORDER.contains(&lower.as_str()) || NON_EVERGREEN.contains(&lower.as_str());
        match self {
            Words::English => english,
            Words::Dictionary(dict) => english || dict.keywords.values().any(|own| own.to_lowercase() == lower),
        }
    }
}

pub(super) fn run(card: &Card, keywords: &[crate::keywords::Keyword]) -> Vec<Lint> {
    let mut lints = Vec::new();
    let checks: [fn(&Card, &mut Vec<Lint>); 17] = [
        mana_cost_syntax,
        rules_symbols,
        type_line_dash,
        power_toughness,
        loyalty,
        counter,
        self_name,
        cardname,
        etb_wording,
        hyphens_in_rules,
        keyword_lines,
        super::type_reminder::check,
        ability_words,
        empty_rules,
        missing_art_prompt,
        super::art_prompt::check,
        super::art_prompt_style::check,
    ];
    for check in checks {
        check(card, &mut lints);
    }
    reminder_text(card, keywords, &mut lints);
    lints
}

fn lint(id: &'static str, severity: Severity, message: impl Into<String>, fix: Option<Fix>) -> Lint {
    Lint { id, severity, message: message.into(), fix }
}

fn type_line(card: &Card) -> String {
    card.type_line.as_deref().unwrap_or("").to_lowercase()
}

fn has_type(card: &Card, word: &str) -> bool {
    type_line(card).split(|ch: char| !ch.is_alphanumeric()).any(|part| part == word)
}

fn rules(card: &Card) -> &str {
    card.rules_text.as_deref().unwrap_or("")
}

pub(crate) fn reserved_type(name: &str) -> bool {
    CARD_TYPES.contains(&name) || SUPERTYPES.contains(&name)
}

/// What the card calls itself in modern templating.
fn self_noun(card: &Card) -> &str {
    if let Some(def) = card.definition(0) {
        return &def.name;
    }
    for (word, noun) in [
        ("creature", "creature"),
        ("planeswalker", "planeswalker"),
        ("battle", "battle"),
        ("land", "land"),
        ("artifact", "artifact"),
        ("enchantment", "enchantment"),
        ("instant", "spell"),
        ("sorcery", "spell"),
    ] {
        if has_type(card, word) {
            return noun;
        }
    }
    "permanent"
}

/// A legendary card's short name: `Niv-Mizzet` for `Niv-Mizzet, Parun`.
fn short_name(card: &Card) -> &str {
    card.name.split(',').next().unwrap_or(&card.name).trim()
}

/// Whether `text[..at]` ends where a sentence starts: the start of a
/// paragraph, or after `. `, `: `, `"` or a bullet.
fn starts_sentence(text: &str, at: usize) -> bool {
    let before = text[..at].trim_end_matches(' ');
    before.is_empty() || before.ends_with(['\n', '.', ':', '"', '•', '(']) || before.ends_with('—')
}

/// `text` with every whole-word `word` replaced by `with(start_of_sentence)`;
/// `None` when there was none.
fn replace_word(text: &str, word: &str, skip_after: &[&str], with: impl Fn(bool) -> String) -> Option<String> {
    let mut out = String::new();
    let mut last = 0;
    let mut found = false;
    for (at, _) in text.match_indices(word) {
        let end = at + word.len();
        let before_ok = text[..at].chars().next_back().is_none_or(|ch| !ch.is_alphanumeric());
        let after_ok = text[end..].chars().next().is_none_or(|ch| !ch.is_alphanumeric());
        let skipped = skip_after.iter().any(|prefix| text[..at].ends_with(prefix));
        if at < last || !before_ok || !after_ok || skipped {
            continue;
        }
        out.push_str(&text[last..at]);
        out.push_str(&with(starts_sentence(text, at)));
        last = end;
        found = true;
    }
    out.push_str(&text[last..]);
    found.then_some(out)
}

fn this(noun: &str, capital: bool) -> String {
    format!("{} {noun}", if capital { "This" } else { "this" })
}

fn mana_cost_syntax(card: &Card, lints: &mut Vec<Lint>) {
    let Some(cost) = card.mana_cost.as_deref().map(str::trim).filter(|c| !c.is_empty()) else {
        return;
    };
    let mut problems = Vec::new();
    for piece in mana::pieces(cost) {
        match piece {
            Piece::Text(text) if !text.trim().is_empty() => {
                problems.push(format!("\"{}\" outside braces", text.trim()))
            }
            Piece::Symbol(symbol) => match symbol.kind() {
                SymbolKind::Other => problems.push(format!("{{{}}} isn't a mana symbol", symbol.0)),
                SymbolKind::Tap | SymbolKind::Untap | SymbolKind::Energy => {
                    problems.push(format!("{{{}}} can't be in a mana cost", symbol.0))
                }
                _ => {}
            },
            _ => {}
        }
    }
    if problems.is_empty() {
        return;
    }
    // `2WW` → `{2}{W}{W}`: digits as one generic symbol, then letters.
    let fix = (!cost.contains(['{', '}'])
        && cost.chars().all(|ch| ch.is_ascii_digit() || "WUBRGCXSwubrgcxs".contains(ch)))
    .then(|| {
        let digits: String = cost.chars().take_while(char::is_ascii_digit).collect();
        let rest = &cost[digits.len()..];
        if rest.contains(|ch: char| ch.is_ascii_digit()) {
            return None;
        }
        let mut braced = if digits.is_empty() { String::new() } else { format!("{{{digits}}}") };
        for ch in rest.chars() {
            braced.push_str(&format!("{{{}}}", ch.to_ascii_uppercase()));
        }
        Some(Fix::set(format!("Use {braced}"), "mana_cost", braced))
    })
    .flatten();
    lints.push(lint("mana-cost-syntax", Severity::Error, format!("Mana cost {cost}: {}.", problems.join("; ")), fix));
}

pub(super) fn rules_symbols(card: &Card, lints: &mut Vec<Lint>) {
    let bad: Vec<String> = mana::pieces(rules(card))
        .into_iter()
        .filter_map(|piece| match piece {
            Piece::Symbol(symbol) if symbol.kind() == SymbolKind::Other => Some(format!("{{{}}}", symbol.0)),
            _ => None,
        })
        .collect();
    if !bad.is_empty() {
        lints.push(lint(
            "rules-symbol",
            Severity::Warn,
            format!("Unknown symbol in rules text: {}.", bad.join(", ")),
            None,
        ));
    }
}

pub(super) fn type_line_dash(card: &Card, lints: &mut Vec<Lint>) {
    let Some(types) = card.type_line.as_deref() else { return };
    if types.contains('—') || type_line_hyphen(types, lints) {
        return;
    }
    let words: Vec<&str> = types.split_whitespace().collect();
    let first_subtype = words.iter().position(|word| {
        let word = word.to_lowercase();
        !SUPERTYPES.contains(&word.as_str()) && !CARD_TYPES.contains(&word.as_str()) && card.types.get(&word).is_none()
    });
    if let Some(at) = first_subtype.filter(|&at| at > 0) {
        let fixed = format!("{} — {}", words[..at].join(" "), words[at..].join(" "));
        lints.push(lint(
            "type-line-dash",
            Severity::Error,
            format!("The type line needs an em dash before the subtypes: \"{fixed}\"."),
            Some(Fix::set("Add the em dash", "type_line", fixed)),
        ));
    }
}

/// `type-line-hyphen` on `types` (a type line in any language): a
/// hyphen where the em dash goes; whether it found one.
pub(super) fn type_line_hyphen(types: &str, lints: &mut Vec<Lint>) -> bool {
    if types.contains('—') {
        return false;
    }
    for hyphen in [" -- ", " – ", " - "] {
        if types.contains(hyphen) {
            let fixed = types.replacen(hyphen, " — ", 1);
            lints.push(lint(
                "type-line-hyphen",
                Severity::Warn,
                "The type line uses a hyphen where an em dash (—) goes before the subtypes.",
                Some(Fix::set("Use an em dash", "type_line", fixed)),
            ));
            return true;
        }
    }
    false
}

/// `type-line-dash` for a translation's type line `own`, whose face's
/// English type line has subtypes: when `own` has no em dash, the
/// dictionary's translation of the English (`expected`) when it has the
/// same words, else a lint without a fix.
pub(super) fn translated_type_dash(own: &str, expected: &str, lints: &mut Vec<Lint>) {
    if own.contains('—') || [" -- ", " – ", " - "].iter().any(|hyphen| own.contains(hyphen)) {
        return;
    }
    let words = |line: &str| line.split_whitespace().filter(|w| *w != "—").map(str::to_lowercase).collect::<Vec<_>>();
    let fix = (words(own) == words(expected)).then(|| Fix::set("Add the em dash", "type_line", expected));
    let message = match fix {
        Some(_) => format!("The type line needs an em dash before the subtypes: \"{expected}\"."),
        None => "The type line needs an em dash before the subtypes, as the English has; add it by hand.".to_string(),
    };
    lints.push(lint("type-line-dash", Severity::Error, message, fix));
}

fn power_toughness(card: &Card, lints: &mut Vec<Lint>) {
    let creature = has_type(card, "creature");
    let vehicle = has_type(card, "vehicle") || has_type(card, "spacecraft");
    if card.has_power_toughness() && !creature && !vehicle && card.type_line.is_some() {
        lints.push(lint(
            "pt-non-creature",
            Severity::Error,
            "Only creatures (and Vehicles) have power and toughness.",
            Some(Fix::remove("Remove power/toughness", &["power", "toughness"])),
        ));
    } else if creature && (card.power.is_none() || card.toughness.is_none()) {
        lints.push(lint("pt-missing", Severity::Error, "A creature needs both power and toughness.", None));
    }
}

fn loyalty(card: &Card, lints: &mut Vec<Lint>) {
    let planeswalker = has_type(card, "planeswalker");
    if planeswalker && card.loyalty.is_none() {
        lints.push(lint("loyalty-missing", Severity::Error, "A planeswalker needs a starting loyalty.", None));
    } else if !planeswalker && card.loyalty.is_some() && card.type_line.is_some() {
        lints.push(lint(
            "loyalty-non-planeswalker",
            Severity::Warn,
            "Only planeswalkers have loyalty.",
            Some(Fix::remove("Remove loyalty", &["loyalty"])),
        ));
    }
}

fn counter(card: &Card, lints: &mut Vec<Lint>) {
    let Some(line) = card.type_line.as_deref() else { return };
    let mut matches = card.types.matches(line);
    let definition = matches.next();
    if matches.next().is_some() {
        lints.push(lint("counter-ambiguous", Severity::Error, "Use only one set-defined card type per face.", None));
        return;
    }
    let counter = card.counter(0);
    if let (Some(def), Some(c)) = (definition, counter) {
        let value = c.value(&card.extra);
        if card.extra.contains_key(&c.field)
            && let Some(old) = &c.legacy_field
            && card.extra.contains_key(old)
        {
            lints.push(lint(
                "counter-ambiguous",
                Severity::Error,
                format!("Use {} or {old}, not both.", c.field),
                None,
            ));
        } else if !card.extra.contains_key(c.key(&card.extra)) || value.as_deref() == Some("") {
            lints.push(lint(
                "counter-missing",
                Severity::Error,
                format!("{} needs starting {} ({}).", def.name, c.name.to_lowercase(), c.field),
                None,
            ));
        } else if !value.is_some_and(|s| c.valid(&s)) {
            lints.push(lint(
                "counter-invalid",
                Severity::Error,
                format!("{} must be a whole number of at least {}.", c.field, c.minimum),
                None,
            ));
        }
    }
    for key in card.extra.keys() {
        if card.types.has_field(key) && counter.is_none_or(|c| !c.accepts(key)) {
            lints.push(lint("counter-wrong-type", Severity::Warn, format!("This card type does not use {key}."), None));
        }
    }
}

fn self_name(card: &Card, lints: &mut Vec<Lint>) {
    self_name_in(card, Words::English, lints);
}

/// What the dictionary lacks for a fix in another language.
fn no_words(words: Words, noun: &str) -> String {
    match words {
        Words::English => String::new(),
        Words::Dictionary(_) => format!(
            " The dictionary has no words for \"this {noun}\" ([reminder.this]): rewrite it by hand, or add them \
             to the set's dictionary."
        ),
    }
}

/// `self-name` in `words`' language: `card` is the face with its name
/// and rules text in that language (its type line English).
pub(super) fn self_name_in(card: &Card, words: Words, lints: &mut Vec<Lint>) {
    if has_type(card, "legendary") || card.name.trim().is_empty() {
        return;
    }
    let noun = self_noun(card);
    let phrase = words.this(noun, false);
    let with = |capital| words.this(noun, capital).unwrap_or_default();
    let Some(fixed) = replace_word(rules(card), card.name.trim(), words.named(), with) else {
        return;
    };
    // Modern Oracle text still names some instants and sorceries; only a
    // suggestion for those.
    let severity = if noun == "spell" { Severity::Info } else { Severity::Warn };
    let shown = phrase.clone().unwrap_or_else(|| format!("this {noun}"));
    let message = format!(
        "Modern templating calls the card \"{shown}\", not \"{}\".{}",
        card.name.trim(),
        if phrase.is_none() { no_words(words, noun) } else { String::new() }
    );
    let fix = phrase.map(|phrase| Fix::set(format!("Use \"{phrase}\""), "rules_text", fixed));
    lints.push(lint("self-name", severity, message, fix));
}

fn cardname(card: &Card, lints: &mut Vec<Lint>) {
    cardname_in(card, Words::English, lints);
}

/// `cardname` in `words`' language, as [`self_name_in`].
pub(super) fn cardname_in(card: &Card, words: Words, lints: &mut Vec<Lint>) {
    let text = rules(card);
    let legendary = has_type(card, "legendary");
    let noun = self_noun(card);
    let phrase = if legendary { Some(short_name(card).to_string()) } else { words.this(noun, false) };
    let mut fixed = text.to_string();
    for placeholder in ["CARDNAME", "~"] {
        let with = |capital: bool| {
            if legendary { short_name(card).to_string() } else { words.this(noun, capital).unwrap_or_default() }
        };
        if let Some(next) = replace_word(&fixed, placeholder, &[], with) {
            fixed = next;
        }
    }
    if fixed != text {
        let message = match &phrase {
            Some(_) => "The rules text has a CARDNAME placeholder.".to_string(),
            None => format!("The rules text has a CARDNAME placeholder.{}", no_words(words, noun)),
        };
        let fix = phrase.map(|name| Fix::set(format!("Use \"{name}\""), "rules_text", fixed));
        lints.push(lint("cardname", Severity::Error, message, fix));
    }
}

fn etb_wording(card: &Card, lints: &mut Vec<Lint>) {
    let text = rules(card);
    if !text.contains("the battlefield") {
        return;
    }
    let fixed = text.replace("enters the battlefield", "enters").replace("enter the battlefield", "enter");
    if fixed != text {
        lints.push(lint(
            "etb-wording",
            Severity::Warn,
            "Modern templating says \"enters\", not \"enters the battlefield\".",
            Some(Fix::set("Use \"enters\"", "rules_text", fixed)),
        ));
    }
}

pub(super) fn hyphens_in_rules(card: &Card, lints: &mut Vec<Lint>) {
    let text = rules(card);
    let mut loyalty = false;
    let lines: Vec<String> = text
        .split('\n')
        .map(|line| {
            let trimmed = line.trim_start();
            let rest = trimmed.strip_prefix('-');
            match rest {
                Some(rest)
                    if rest
                        .split(':')
                        .next()
                        .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit() || c == 'X'))
                        && rest.contains(':') =>
                {
                    loyalty = true;
                    format!("−{rest}")
                }
                _ => line.to_string(),
            }
        })
        .collect();
    if loyalty {
        lints.push(lint(
            "loyalty-hyphen",
            Severity::Warn,
            "A loyalty cost uses a hyphen (-); it takes a minus sign (−).",
            Some(Fix::set("Use a minus sign", "rules_text", lines.join("\n"))),
        ));
    }
    if text.contains(" - ") || text.contains(" -- ") {
        let fixed = text.replace(" -- ", " — ").replace(" - ", " — ");
        lints.push(lint(
            "rules-hyphen",
            Severity::Warn,
            "The rules text uses a hyphen where an em dash (—) goes, as after an ability word.",
            Some(Fix::set("Use an em dash", "rules_text", fixed)),
        ));
    }
}

/// The evergreen keywords of a paragraph that is only keywords, in
/// English: `words`' language's keywords looked up.
fn keyword_line(line: &str, words: Words) -> Option<Vec<String>> {
    line.split(',').map(|w| words.evergreen(w)).collect()
}

fn capitalise(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

fn keyword_lines(card: &Card, lints: &mut Vec<Lint>) {
    keyword_lines_in(card, Words::English, lints);
}

/// `keywords-one-line` and `keyword-order` on rules text in `words`'
/// language: the keywords ordered as Oracle orders them in English.
pub(super) fn keyword_lines_in(card: &Card, words: Words, lints: &mut Vec<Lint>) {
    let text = rules(card);
    let lines: Vec<&str> = text.split('\n').collect();
    // Keyword paragraphs at the top, as one line in order.
    let leading: Vec<Vec<String>> = lines.iter().map_while(|line| keyword_line(line, words)).collect();
    if leading.is_empty() {
        return;
    }
    let mut ordered: Vec<String> = leading.concat();
    ordered.sort_by_key(|w| KEYWORD_ORDER.iter().position(|k| k == w));
    ordered.dedup();
    let own: Vec<String> = ordered.iter().map(|w| words.keyword(w)).collect();
    let joined = capitalise(&own.join(", "));
    let rest = &lines[leading.len()..];
    let fixed = std::iter::once(joined.as_str()).chain(rest.iter().copied()).collect::<Vec<_>>().join("\n");
    if fixed == text {
        return;
    }
    let (id, message) = if leading.len() > 1 {
        ("keywords-one-line", "Evergreen keywords share one line: \"Flying, vigilance\".")
    } else {
        ("keyword-order", "Keywords go in Oracle order (flying, first strike, deathtouch, vigilance, lifelink, …).")
    };
    lints.push(lint(id, Severity::Info, message, Some(Fix::set(format!("Write \"{joined}\""), "rules_text", fixed))));
}

/// Only complete keyword lines with a known meaning. Never append a
/// reminder to a sentence, a list, or an ability with extra parameters.
fn creature_reminder(keyword: &str) -> Option<&'static str> {
    match keyword {
        "persist" => Some(
            "When this creature dies, if it had no -1/-1 counters on it, return it to the battlefield under its owner's control with a -1/-1 counter on it.",
        ),
        "undying" => Some(
            "When this creature dies, if it had no +1/+1 counters on it, return it to the battlefield under its owner's control with a +1/+1 counter on it.",
        ),
        "prowess" => Some("Whenever you cast a noncreature spell, this creature gets +1/+1 until end of turn."),
        _ => None,
    }
}

fn reminder_text(card: &Card, keywords: &[crate::keywords::Keyword], lints: &mut Vec<Lint>) {
    if card.rarity() != Rarity::Common {
        return;
    }
    let mut missing: Vec<&str> = Vec::new();
    let mut changes = Vec::new();
    let mut safe = has_type(card, "creature");
    let mut offset = 0;
    for line in rules(card).split_inclusive('\n') {
        let end = offset + line.trim_end().len();
        offset += line.len();
        if line.contains('(') {
            continue;
        }
        let lower = line.trim().to_lowercase();
        for keyword in NON_EVERGREEN {
            let at_start =
                lower.starts_with(keyword) && lower[keyword.len()..].chars().next().is_none_or(|c| !c.is_alphabetic());
            if at_start {
                if !missing.contains(&keyword) {
                    missing.push(keyword);
                }
                match creature_reminder(&lower) {
                    Some(reminder) if !keywords.iter().any(|k| k.head().eq_ignore_ascii_case(keyword)) => {
                        changes.push((end, reminder));
                    }
                    _ => safe = false,
                }
                break;
            }
        }
    }
    if !missing.is_empty() {
        lints.push(lint(
            "reminder-text",
            Severity::Info,
            format!("At common, give {} reminder text in parentheses.", missing.join(", ")),
            safe.then(|| {
                let mut fixed = rules(card).to_owned();
                for (end, reminder) in changes.into_iter().rev() {
                    fixed.insert_str(end, &format!(" ({reminder})"));
                }
                Fix::set("Add reminder text", "rules_text", fixed)
            }),
        ));
    }
}

/// An ability word (`Landfall — …`) is printed in italics: `<i>Landfall</i>`.
fn ability_words(card: &Card, lints: &mut Vec<Lint>) {
    ability_words_in(card, Words::English, lints);
}

/// `ability-word` on rules text in `words`' language.
pub(super) fn ability_words_in(card: &Card, language: Words, lints: &mut Vec<Lint>) {
    let text = rules(card);
    let mut words = Vec::new();
    let lines: Vec<String> = text
        .split('\n')
        .map(|line| {
            let found = crate::rules_markup::bare_ability_word(line)
                .filter(|(word, _)| !word.to_lowercase().starts_with("choose") && !language.is_keyword(word));
            match found {
                Some((word, rest)) => {
                    words.push(word.to_string());
                    format!("{} — {rest}", crate::rules_markup::italic(word))
                }
                None => line.to_string(),
            }
        })
        .collect();
    if words.is_empty() {
        return;
    }
    lints.push(lint(
        "ability-word",
        Severity::Info,
        format!("Ability words are printed in italics: write <i>{}</i>.", words.join("</i>, <i>")),
        Some(Fix::set("Italicize", "rules_text", lines.join("\n"))),
    ));
}

fn empty_rules(card: &Card, lints: &mut Vec<Lint>) {
    if !rules(card).trim().is_empty() || card.type_line.is_none() {
        return;
    }
    let needs_text = card.definition(0).is_some()
        || ["instant", "sorcery", "enchantment", "planeswalker", "battle"].iter().any(|t| has_type(card, t))
        || (has_type(card, "artifact") && !has_type(card, "creature"))
        || (has_type(card, "land") && !has_type(card, "basic"));
    if needs_text {
        lints.push(lint(
            "empty-rules",
            Severity::Warn,
            format!("A {} with no rules text does nothing.", self_noun(card)),
            None,
        ));
    }
}

/// No art prompt, or (of several) a blank one, which "Generate art" would
/// draw from the card's name.
fn missing_art_prompt(card: &Card, lints: &mut Vec<Lint>) {
    if card.card_image.is_some() {
        return;
    }
    let prompts = card.art_prompt.as_ref().map(|prompts| prompts.all()).unwrap_or_default();
    if prompts.iter().all(|p| p.trim().is_empty()) {
        lints.push(lint("missing-art-prompt", Severity::Warn, "No art_prompt: say what the art should show.", None));
        return;
    }
    for (ix, _) in prompts.iter().enumerate().filter(|(_, p)| p.trim().is_empty()) {
        let message = format!("Art prompt {} is empty: say what the art should show, or remove it.", ix + 1);
        lints.push(lint("missing-art-prompt", Severity::Warn, message, None));
    }
}
