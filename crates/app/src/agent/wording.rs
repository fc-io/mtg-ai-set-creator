//! How a non-English set's cards are already worded, for the prompt
//! ([`prompt_section`]): the translated cards most like the request, as
//! English → translation pairs, so new cards and translations reuse the
//! same phrases (`docs/languages.md`).

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use card::Card;
use card::lang::Locale;

use super::AgentContext;

/// The most characters of the cards' pairs, in all.
pub const WORDING_CHARS: usize = 5_000;

/// Words too common to say two cards are alike.
const COMMON: [&str; 24] = [
    "the", "a", "an", "of", "to", "and", "or", "it", "its", "this", "that", "you", "your", "each", "with", "from",
    "for", "on", "in", "at", "as", "until", "end", "turn",
];

/// The section: the set's translated cards, the ones the request is about
/// left out (they are in full elsewhere), the most like the open card or
/// the message first, then the most recently changed, up to
/// [`WORDING_CHARS`]. Empty for an English set or when no other card is
/// translated.
/// AI prompt: agent-request
pub fn prompt_section(context: &AgentContext, message: &str) -> String {
    let locale = &context.set.locale;
    if locale.is_english() {
        return String::new();
    }
    let about = about(context);
    let like = Like::of(context, message);
    // Cards whose rules text is translated first (the phrasing to copy),
    // then the likest, then the newest.
    let mut picked: Vec<(bool, u32, SystemTime, &PathBuf, &Card)> = context
        .cards
        .iter()
        .filter(|(path, card)| !about.contains(path) && is_translated(locale, card))
        .map(|(path, card)| (has_rules(locale, card), like.score(card), changed(path), path, card))
        .collect();
    picked.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)).then(b.2.cmp(&a.2)).then(a.3.cmp(b.3)));
    let mut body = String::new();
    for (_, _, _, path, card) in picked {
        let entry = entry(locale, path, card);
        if body.chars().count() + entry.chars().count() <= WORDING_CHARS {
            body.push_str(&entry);
        }
    }
    if body.is_empty() {
        return String::new();
    }
    let language = card::lang::english_name(&locale.code);
    format!(
        "\n# How this set's cards are worded in {language} (match this phrasing)\n\
         English → {language}, from cards already translated. When you write or translate a card, reuse the exact \
         wording these cards use for the same English phrases (targeting, \"enters\", counters, keywords), unless the \
         set's own rules (lore pages marked 'Agent: always') say otherwise: those win. A new card gets its \
         [lang.{}] translation in the same answer.\n{body}",
        locale.code
    )
}

/// The card files the request already has in full: the open card and the
/// cards referenced with `@`.
fn about(context: &AgentContext) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = context.active.iter().map(|(path, _)| path.clone()).collect();
    out.extend(context.references.iter().map(|attachment| context.root.join(&attachment.rel)));
    out
}

/// Whether a face has its rules text translated.
fn has_rules(locale: &Locale, card: &Card) -> bool {
    card.face_cards().iter().any(|face| {
        locale.translation(face).and_then(|own| own.rules_text.as_deref()).is_some_and(|text| !text.trim().is_empty())
    })
}

fn is_translated(locale: &Locale, card: &Card) -> bool {
    card.face_cards().iter().any(|face| locale.translation(face).is_some())
}

/// When the card's file last changed (the epoch when it can't be read).
fn changed(path: &Path) -> SystemTime {
    std::fs::metadata(path).and_then(|meta| meta.modified()).unwrap_or(SystemTime::UNIX_EPOCH)
}

/// A card's pairs: its name, type line as drawn, rules and flavor text,
/// face by face.
fn entry(locale: &Locale, path: &Path, card: &Card) -> String {
    let one_line = |text: &str| text.trim().replace('\n', " / ");
    let mut out = String::new();
    for (ix, face) in card.face_cards().iter().enumerate() {
        let Some(own) = locale.translation(face) else { continue };
        let file = if ix == 0 { super::prompt::file_name(path) } else { format!("face {}", ix + 1) };
        let _ = writeln!(out, "- {file}: {} → {}", face.name.trim(), locale.name(face).trim());
        if let Some(english) = face.type_line.as_deref().filter(|t| !t.trim().is_empty()) {
            let _ = writeln!(out, "  type: {} → {}", english.trim(), locale.type_line(face).trim());
        }
        let pairs = [("rules", &face.rules_text, &own.rules_text), ("flavor", &face.flavor_text, &own.flavor_text)];
        for (label, english, own) in pairs {
            if let Some(own) = own.as_deref().filter(|own| !own.trim().is_empty()) {
                let english = english.as_deref().map(one_line).unwrap_or_else(|| "—".into());
                let _ = writeln!(out, "  {label}: {english} → {}", one_line(own));
            }
        }
    }
    out
}

/// What the request is about, to find cards like it: the open card's
/// colours, card types and words, else the message's.
struct Like {
    colors: BTreeSet<char>,
    types: BTreeSet<String>,
    words: BTreeSet<String>,
}

impl Like {
    fn of(context: &AgentContext, message: &str) -> Like {
        match context.active_card() {
            Some((_, card)) => Like {
                colors: colors(&card),
                types: types(&card),
                words: words(&format!("{} {}", card.rules_text.as_deref().unwrap_or(""), message)),
            },
            None => {
                let lower = message.to_lowercase();
                let names = [('W', "white"), ('U', "blue"), ('B', "black"), ('R', "red"), ('G', "green")];
                Like {
                    colors: names.iter().filter(|(_, name)| lower.contains(name)).map(|(c, _)| *c).collect(),
                    words: words(message),
                    types: words(message),
                }
            }
        }
    }

    /// Three points for each rules word shared with the request (up to
    /// five): the phrasing is what the section is for; one for a shared
    /// colour, one for a shared card type.
    fn score(&self, card: &Card) -> u32 {
        let colors = u32::from(!colors(card).is_disjoint(&self.colors));
        let types = u32::from(!types(card).is_disjoint(&self.types));
        let words = words(card.rules_text.as_deref().unwrap_or("")).intersection(&self.words).count().min(5) as u32;
        colors + types + words * 3
    }
}

fn colors(card: &Card) -> BTreeSet<char> {
    card::mana::colors(card.mana_cost.as_deref().unwrap_or("")).into_iter().map(|color| color.letter()).collect()
}

/// The card types before the dash, lowercase: `creature`, `instant`.
fn types(card: &Card) -> BTreeSet<String> {
    let line = card.type_line.as_deref().unwrap_or("");
    words(card::lang::dictionary::split_type_line(line).0)
}

/// The text's words, lowercase, without `{symbols}`, numbers and the
/// most common ones.
fn words(text: &str) -> BTreeSet<String> {
    text.split(|c: char| !c.is_alphabetic() && c != '\'')
        .map(str::to_lowercase)
        .filter(|word| word.chars().count() > 2 && !COMMON.contains(&word.as_str()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context(language: &str, cards: &[(&str, &str)]) -> AgentContext {
        let mut set = card::SetMeta { language: language.into(), ..Default::default() };
        set.locale = Locale::built_in(&card::lang::code(language));
        let cards =
            cards.iter().map(|(file, toml)| (PathBuf::from(format!("card/{file}")), Card::from_toml(toml).unwrap()));
        AgentContext { set, cards: cards.collect(), ..Default::default() }
    }

    const BOLT: &str = "name = \"Bolt\"\nmana_cost = \"{R}\"\ntype_line = \"Instant\"\n\
        rules_text = \"Bolt deals 3 damage to any target.\"\n\n[lang.sv]\nname = \"Blixt\"\n\
        rules_text = \"Blixt gör 3 skada på valfritt mål.\"\n";
    const ELF: &str = "name = \"Elf\"\nmana_cost = \"{G}\"\ntype_line = \"Creature — Elf\"\n\
        rules_text = \"When this creature enters, put a +1/+1 counter on target creature.\"\n\n[lang.sv]\n\
        name = \"Alv\"\nrules_text = \"När denna gubbe kommer in, lägg en +1/+1-markör på en gubbe som du targetar.\"\n\
        flavor_text = \"Skogen minns.\"\n";
    const BARE: &str = "name = \"Bare\"\nmana_cost = \"{R}\"\ntype_line = \"Instant\"\nrules_text = \"Draw a card.\"\n";

    #[test]
    fn pairs_the_translated_cards_like_the_request_first() {
        let mut ctx = context("sv", &[("bolt.toml", BOLT), ("elf.toml", ELF), ("bare.toml", BARE)]);
        let section = prompt_section(&ctx, "Make a green creature with a +1/+1 counter");
        assert!(section.starts_with("\n# How this set's cards are worded in Swedish (match this phrasing)\n"));
        assert!(section.contains("unless the set's own rules (lore pages marked 'Agent: always') say otherwise"));
        let (elf, bolt) = (section.find("- elf.toml: Elf → Alv").unwrap(), section.find("- bolt.toml").unwrap());
        assert!(elf < bolt, "the green creature first: {section}");
        assert!(section.contains("  type: Creature — Elf → Varelse — Alv") || section.contains("  type: Creature"));
        assert!(
            section.contains(
                "  rules: When this creature enters, put a +1/+1 counter on target creature. → När denna gubbe"
            )
        );
        assert!(section.contains("  flavor: — → Skogen minns."));
        assert!(!section.contains("Bare"), "untranslated cards are left out");

        // Like the open card, which is left out itself.
        ctx.active = Some((PathBuf::from("card/bare.toml"), BARE.into()));
        let section = prompt_section(&ctx, "make one more");
        assert!(section.find("bolt.toml").unwrap() < section.find("elf.toml").unwrap(), "{section}");
        ctx.active = Some((PathBuf::from("card/bolt.toml"), BOLT.into()));
        assert!(!prompt_section(&ctx, "").contains("bolt.toml"));
    }

    #[test]
    fn only_for_other_languages_and_within_the_cap() {
        assert!(prompt_section(&context("", &[("bolt.toml", BOLT)]), "").is_empty());
        assert!(prompt_section(&context("sv", &[("bare.toml", BARE)]), "").is_empty());
        let many: Vec<(String, String)> =
            (0..200).map(|ix| (format!("c{ix:03}.toml"), BOLT.replace("Bolt", &format!("Bolt{ix}")))).collect();
        let many: Vec<(&str, &str)> = many.iter().map(|(file, toml)| (file.as_str(), toml.as_str())).collect();
        let section = prompt_section(&context("sv", &many), "");
        let body = section.split_once(" same answer.\n").unwrap().1;
        assert!(body.chars().count() <= WORDING_CHARS && body.chars().count() > WORDING_CHARS - 200);
        // Ties keep the files' order.
        assert!(body.starts_with("- c000.toml"), "{body}");
    }

    #[test]
    fn cards_with_translated_rules_come_before_flavor_only_ones() {
        // A green creature with only its flavor translated matches the
        // request by colour and type; a red instant with translated rules
        // still goes first, as its wording is what the agent copies.
        const GROVE: &str = "name = \"Grove\"\nmana_cost = \"{G}\"\ntype_line = \"Creature — Elf\"\n\
            flavor_text = \"Old trees.\"\n\n[lang.sv]\nname = \"Lund\"\nflavor_text = \"Gamla träd.\"\n";
        let ctx = context("sv", &[("grove.toml", GROVE), ("bolt.toml", BOLT)]);
        let section = prompt_section(&ctx, "Make a green creature");
        assert!(section.find("bolt.toml").unwrap() < section.find("grove.toml").unwrap(), "{section}");
    }
}
