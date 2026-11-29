//! MSE's tagged text both ways. MSE keeps markup in its text values:
//! `<sym>` (or `<sym-auto>`) around mana symbols, `<kw-a>` around
//! keywords, `<atom-cardname>` around the card's name, `<i-flavor>`
//! around flavor text, `<word-list-type>` around types, and spell-check,
//! reminder and separator tags (`<nospellcheck>`, `<soft>`, `<atom-sep>`,
//! `<error-spelling:…>`). A literal `<` is the byte `\x01`.
//!
//! Reading keeps the text and drops the tags; the symbols in a `<sym>`
//! become braces (`<sym-auto>2R</sym-auto>` → `{2}{R}`), and in rules text
//! `<i>` stays `<i>` (the card format's italics, [`card::rules_markup`]).
//! MSE sometimes saves `<sym>` tags the wrong way round (`cost </sym>0<sym>.
//! Then mint`): a `<sym>` ends at the first character that isn't part of a
//! symbol, at a word, or at another tag, and the rest stays text; a stray
//! `</sym>` is ignored.
//! Writing puts symbols in `<sym>`, italics in `<i>` and the card's name
//! (and `CARDNAME`, `~`) in `<atom-cardname>`; MSE finds keywords itself.

use crate::mana;

/// Plain text with braces for symbols: `<sym-auto>T</sym-auto>: Add
/// <sym>G</sym>.` → `{T}: Add {G}.`; every other tag dropped, its text kept.
pub fn from_mse(text: &str) -> String {
    read(text, false)
}

/// [`from_mse`] for rules text: MSE's `<i>` kept as the card format's
/// `<i>`. `<i-auto>` (the reminder text MSE adds itself, in parentheses,
/// which are italic anyway) and `<i-flavor>` are dropped like other tags.
pub fn rules_from_mse(text: &str) -> String {
    read(text, true)
}

fn read(text: &str, italics: bool) -> String {
    let mut out = String::new();
    let mut rest = text;
    let mut symbols: Option<String> = None;
    while let Some(open) = rest.find('<') {
        push(&mut out, &mut symbols, &rest[..open]);
        let Some(close) = rest[open..].find('>') else {
            push(&mut out, &mut symbols, &rest[open..]);
            rest = "";
            break;
        };
        let tag = &rest[open + 1..open + close];
        rest = &rest[open + close + 1..];
        let name = tag.trim_start_matches('/');
        let sym = name == "sym" || name.starts_with("sym-");
        if !sym && let Some(symbols) = symbols.take() {
            out.push_str(&mana::from_mse(&symbols));
        }
        if italics && name == "i" && symbols.is_none() {
            out.push_str(if tag.starts_with('/') { card::rules_markup::CLOSE } else { card::rules_markup::OPEN });
        }
        if sym {
            if tag.starts_with('/') {
                if let Some(symbols) = symbols.take() {
                    out.push_str(&mana::from_mse(&symbols));
                }
            } else {
                symbols = Some(String::new());
            }
        }
    }
    push(&mut out, &mut symbols, rest);
    if let Some(symbols) = symbols {
        out.push_str(&mana::from_mse(&symbols));
    }
    if italics {
        // A literal `<i>` in MSE's text isn't italics here.
        out = out.replace("\u{1}i>", "\\<i>").replace("\u{1}/i>", "\\</i>");
    }
    out.replace('\u{1}', "<")
}

/// Adds text read to the open `<sym>`, if there is one, else to `out`.
/// The `<sym>` ends where `text` stops being symbols ([`symbol_run`]).
fn push(out: &mut String, symbols: &mut Option<String>, text: &str) {
    let Some(open) = symbols else {
        out.push_str(text);
        return;
    };
    let run = symbol_run(text);
    open.push_str(&text[..run]);
    if run < text.len() {
        out.push_str(&mana::from_mse(open));
        out.push_str(&text[run..]);
        *symbols = None;
    }
}

/// The length of the symbols `text` starts with, as MSE's mana font has
/// them: digits, `WUBRG`, `C`, `S`, `X`, `Y`, `Z`, `T`, `Q`, `E`, `H` (a
/// Phyrexian `H/W`), `/` between them, `.5`, `½` and `∞`. A letter that
/// starts a word (`Then`, `X is`) or anything else ends it.
fn symbol_run(text: &str) -> usize {
    let symbol = |c: char| c.is_ascii_digit() || "WUBRGCSXYZTQEH/½∞".contains(c.to_ascii_uppercase());
    let mut end = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        let half = c == '.' && chars.peek().is_some_and(|&(_, next)| next == '5');
        if !symbol(c) && !half {
            if c.is_alphanumeric() {
                // Not the start of the word it's in.
                end = text[..at].trim_end_matches(|c: char| c.is_alphanumeric()).len();
            }
            return end;
        }
        end = at + c.len_utf8();
    }
    end
}

/// [`from_mse`] for a one-line field (types, names): runs of spaces as one,
/// trimmed.
pub fn plain(text: &str) -> String {
    from_mse(text).split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Rules text for MSE: symbols in `<sym>` (a run of them in one tag
/// unless two numbers would run together), italics in `<i>`, the card's
/// name, `CARDNAME` and `~` as `<atom-cardname>` (none with no
/// `card_name`), a literal `<` as `\x01`.
pub fn to_mse(text: &str, card_name: &str) -> String {
    let text: String = card::rules_markup::italic_runs(text)
        .into_iter()
        .map(|(run, italic)| {
            let run = run.replace('<', "\u{1}");
            if italic { format!("<i>{run}</i>") } else { run }
        })
        .collect();
    let mut out = String::new();
    let mut rest = text.as_str();
    while !rest.is_empty() {
        if rest.starts_with('{')
            && let Some(close) = rest.find('}')
        {
            let mut run: Vec<String> = Vec::new();
            let mut tail = rest;
            while tail.starts_with('{')
                && let Some(close) = tail.find('}')
            {
                let symbol = mana::symbol_to_mse(&tail[1..close]);
                let joins_numbers = run.last().is_some_and(|last| last.ends_with(|c: char| c.is_ascii_digit()))
                    && symbol.starts_with(|c: char| c.is_ascii_digit());
                if joins_numbers {
                    break;
                }
                run.push(symbol);
                tail = &tail[close + 1..];
            }
            if run.is_empty() {
                out.push_str(&rest[..=close]);
                rest = &rest[close + 1..];
            } else {
                out.push_str(&format!("<sym>{}</sym>", run.concat()));
                rest = tail;
            }
            continue;
        }
        let name = [card_name, "CARDNAME", "~"]
            .into_iter()
            .filter(|_| !card_name.is_empty())
            .find(|name| rest.starts_with(name) && (*name != card_name || at_word_end(&rest[name.len()..])));
        if let Some(name) = name {
            out.push_str(&cardname(card_name));
            rest = &rest[name.len()..];
            continue;
        }
        let ch = rest.chars().next().unwrap_or_default();
        out.push(ch);
        rest = &rest[ch.len_utf8()..];
    }
    out
}

fn at_word_end(rest: &str) -> bool {
    !rest.starts_with(|c: char| c.is_alphanumeric())
}

/// The card's name as MSE tags it in rules text.
pub fn cardname(name: &str) -> String {
    format!("<atom-cardname><nospellcheck>{name}</nospellcheck></atom-cardname>")
}

/// Flavor text for MSE: in `<i-flavor>`, as MSE keeps it.
pub fn flavor_to_mse(text: &str) -> String {
    format!("<i-flavor>{}</i-flavor>", text.replace('<', "\u{1}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_tags() {
        assert_eq!(from_mse("<sym-auto>T</sym-auto>: Add <sym-auto>R</sym-auto>"), "{T}: Add {R}");
        assert_eq!(
            from_mse(
                "<sym-auto>2R</sym-auto>: Create a <kw-a><nospellcheck><key>Treasure toke<param-*s>n</param-*s></key></nospellcheck></kw-a>."
            ),
            "{2}{R}: Create a Treasure token."
        );
        assert_eq!(
            from_mse(
                "If you control another pirate, <atom-cardname><nospellcheck>cw01</nospellcheck></atom-cardname> gets +1/+1."
            ),
            "If you control another pirate, cw01 gets +1/+1."
        );
        assert_eq!(
            from_mse(
                "<atom-cardname><nospellcheck><error-spelling:en_us:/magic.mse-game/magic-words>cg01</nospellcheck></atom-cardname>’s</error-spelling:en_us:/magic.mse-game/magic-words> power"
            ),
            "cg01’s power"
        );
        assert_eq!(from_mse("<i-flavor>The sea takes.</i-flavor>"), "The sea takes.");
        assert_eq!(from_mse("a \u{1}b> c"), "a <b> c");
        assert_eq!(from_mse("<sym>H/W</sym>"), "{W/P}");
    }

    #[test]
    fn reads_broken_sym_tags() {
        // Stray `</sym>`, then a `<sym>` around text: ends at the comma.
        assert_eq!(
            from_mse("cost </sym>0<sym>. Then mint </sym>X<sym>, where X is"),
            "cost 0. Then mint X, where X is"
        );
        // Never closed: ends at the next tag, or at a word.
        assert_eq!(from_mse("Toxic </sym>2<sym>, <kw-1>Pack 1</kw-1>"), "Toxic 2, Pack 1");
        assert_eq!(from_mse("Pay <sym>2R<i>now"), "Pay {2}{R}now");
        assert_eq!(from_mse("<sym>Then draw"), "Then draw");
        assert_eq!(from_mse("<sym>WU"), "{W}{U}");
        // A symbol run before the text that ends it still is symbols.
        assert_eq!(from_mse("<sym>T: Add G</sym>."), "{T}: Add G.");
        assert_eq!(from_mse("<sym>1H/W.5</sym>"), "{1}{W/P}{½}");
    }

    #[test]
    fn plain_collapses_spaces() {
        assert_eq!(
            plain(
                "<word-list-race>Human</word-list-race> <word-list-class>Spellshaper</word-list-class><soft> </soft><word-list-class></word-list-class>"
            ),
            "Human Spellshaper"
        );
    }

    #[test]
    fn writes_tags() {
        assert_eq!(to_mse("{T}: Add {G}{G}.", "Elf"), "<sym>T</sym>: Add <sym>GG</sym>.");
        assert_eq!(to_mse("{1}{1}", "x"), "<sym>1</sym><sym>1</sym>");
        assert_eq!(
            to_mse("When Serra Angel enters, ~ and CARDNAME gain flying.", "Serra Angel"),
            format!("When {0} enters, {0} and {0} gain flying.", cardname("Serra Angel"))
        );
        assert_eq!(to_mse("Bolts deal 3", "Bolt"), "Bolts deal 3");
        assert_eq!(to_mse("a <b>", "x"), "a \u{1}b>");
    }

    #[test]
    fn round_trips_rules_text() {
        for text in ["{T}: Add {G}.", "Flying\nWhen Angel enters, draw a card.", "{2}{W/P}, {Q}: Scry 2."] {
            assert_eq!(from_mse(&to_mse(text, "Angel")), text);
        }
        for text in ["<i>Landfall</i> — Whenever a land enters, {G}.", "a \\<i> b < c"] {
            assert_eq!(rules_from_mse(&to_mse(text, "Angel")), text);
        }
    }

    #[test]
    fn keeps_italics_in_rules_text() {
        assert_eq!(
            rules_from_mse("<i>Raid</i> — Draw. <kw-a>Flying</kw-a> <i-auto>(It flies.)</i-auto>"),
            "<i>Raid</i> — Draw. Flying (It flies.)"
        );
        assert_eq!(from_mse("<i>Raid</i> — Draw."), "Raid — Draw.");
        assert_eq!(to_mse("<i>Raid</i> — Pay {R}.", "x"), "<i>Raid</i> — Pay <sym>R</sym>.");
        assert_eq!(rules_from_mse("a \u{1}i> b"), "a \\<i> b");
    }
}
