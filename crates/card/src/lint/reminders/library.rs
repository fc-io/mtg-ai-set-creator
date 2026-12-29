//! Short explanations, not rules definitions. The TSV columns are the
//! Comprehensive Rules section, English head, parameter form, English and
//! Swedish. Keep the index separate from the policy for displaying lints.

use std::{collections::HashMap, sync::LazyLock};

use crate::lang::Dictionary;
use crate::mana::{self, Piece, SymbolKind};

pub(super) struct Entry {
    pub name: &'static str,
    pub section: u16,
    pub action: bool,
    pub(super) form: &'static str,
    en: &'static str,
    sv: &'static str,
}

pub(super) static INDEX: LazyLock<HashMap<&str, Entry>> = LazyLock::new(|| {
    let mut index = HashMap::new();
    for (table, action) in [
        (include_str!("abilities.tsv"), false),
        (include_str!("abilities_later.tsv"), false),
        (include_str!("actions.tsv"), true),
    ] {
        for line in table.lines() {
            let mut fields = line.split('\t');
            let [section, name, form, en, sv] = std::array::from_fn(|_| fields.next().unwrap());
            assert!(fields.next().is_none() && !en.is_empty() && !sv.is_empty(), "{line}");
            let entry = Entry { name, section: section.parse().unwrap(), form, en, sv, action };
            assert!(index.insert(name, entry).is_none(), "{name}");
        }
    }
    index
});

/// Index the *current* dictionary, including changes in the set. Do not
/// guess between two mechanics with the same translated name.
pub(super) fn swedish(dict: &Dictionary) -> HashMap<String, Option<&'static Entry>> {
    let mut names = HashMap::new();
    for (name, value) in dict.keywords.iter().chain(&dict.glossary).chain(&dict.subtypes) {
        let Some(entry) = INDEX.get(name.to_lowercase().as_str()) else { continue };
        let key = value.trim().to_lowercase();
        let slot = names.entry(key).or_insert(Some(entry));
        if slot.is_some_and(|other| other.name != entry.name) {
            *slot = None;
        }
    }
    // Some actions lack a built-in glossary entry. A set's own
    // dictionary always decides the spelling when it has one.
    for (name, head) in [
        ("investigate", "undersök"),
        ("transform", "förvandla"),
        ("proliferate", "föröka"),
        ("mutate", "mutera"),
        ("adapt", "anpassa"),
    ] {
        if !names.values().flatten().any(|entry| entry.name == name) {
            names.entry(head.to_string()).or_insert_with(|| INDEX.get(name));
        }
    }
    names
}

/// Longest complete name first (e.g. "Partner with" before "Partner").
/// Find offsets in the original text, not its Unicode lowercase spelling.
pub(super) fn identify<'a>(
    text: &'a str,
    names: &HashMap<String, Option<&'static Entry>>,
) -> Option<(&'static Entry, &'a str)> {
    let mut best = None;
    for end in text
        .match_indices([' ', '\t', '.', ',', ';', ':', '—', '–', '(', '{'])
        .map(|(i, _)| i)
        .chain([text.len()])
        .take(6)
    {
        let head = text[..end].to_lowercase();
        let name = match head.as_str() {
            "plainswalk" | "islandwalk" | "swampwalk" | "mountainwalk" | "forestwalk" | "nonbasic landwalk"
            | "snow landwalk" => "landwalk",
            "plainscycling" | "islandcycling" | "swampcycling" | "mountaincycling" | "forestcycling"
            | "landcycling" | "basic landcycling" | "slivercycling" | "wizardcycling" => "typecycling",
            "doctor’s companion" => "doctor's companion",
            other => other,
        };
        let entry = names.get(name).copied().unwrap_or_else(|| INDEX.get(name));
        if let Some(entry) = entry {
            best = Some((entry, &text[end..]));
        }
        if !text[end..].starts_with([' ', '\t']) {
            break;
        }
    }
    best
}

fn mana_cost(value: &str) -> bool {
    !value.is_empty() && mana::pieces(value).iter().all(|piece| {
        matches!(piece, Piece::Symbol(s) if !matches!(s.kind(), SymbolKind::Other | SymbolKind::Tap | SymbolKind::Untap | SymbolKind::Energy))
    })
}

fn number(value: &str) -> bool {
    value.eq_ignore_ascii_case("x") || (!value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()))
}

impl Entry {
    pub fn normally_checked(&self) -> bool {
        if self.action {
            // Everyday instructions such as "Destroy target creature"
            // shouldn't produce prompts unless explicitly requested. Nor
            // should "transform Delver of Secrets": Magic prints no
            // reminder for turning a double-faced card over.
            (self.section >= 27 && !matches!(self.name, "transform" | "convert"))
                || matches!(self.name, "investigate" | "scry" | "surveil")
        } else {
            !matches!(self.name, "enchant" | "equip" | "flash" | "menace")
                && !crate::lint::KEYWORD_ORDER.contains(&self.name)
        }
    }

    /// Expand only a complete, supported parameter form. The source
    /// symbols never come from the model or a guessed default cost.
    pub fn render(&self, tail: &str, sv: bool) -> Option<String> {
        let tail = tail.trim().strip_suffix('.').unwrap_or(tail.trim()).trim_end();
        let cost = tail.strip_prefix(['—', '–']).unwrap_or(tail).trim_start();
        if self.name == "ward" && tail.starts_with(['—', '–']) {
            let words = cost.to_lowercase();
            let amount = if sv {
                words.strip_prefix("betala ")?.strip_suffix(" liv")?
            } else {
                words.strip_prefix("pay ")?.strip_suffix(" life")?
            };
            if !number(amount) {
                return None;
            }
            let payment = if sv { format!("{amount} liv") } else { format!("{amount} life") };
            return Some(if sv { self.sv } else { self.en }.replace("{cost}", &payment));
        }
        let (n, cost) = match self.form {
            "plain" | "action" if tail.is_empty() => ("", ""),
            "number" | "count" if number(tail) => (tail, ""),
            "cost" | "payment" if mana_cost(cost) => ("", cost),
            "pair" => {
                let (n, cost) = tail.split_once(['—', '–'])?;
                if !number(n.trim()) || !mana_cost(cost.trim()) {
                    return None;
                }
                (n.trim(), cost.trim())
            }
            "army" => {
                let (kind, n) = tail.rsplit_once(' ')?;
                if !number(n) || !kind.chars().all(|c| c.is_alphabetic() || c == '-') {
                    return None;
                }
                (n, "")
            }
            "words" if self.name == "landwalk" && tail.is_empty() => ("", ""),
            "words" | "verb" if !tail.is_empty() && !tail.contains(['.', ';', ':', '(', ')']) => ("", ""),
            "clause" if tail.starts_with(['—', '–', ':']) && tail.len() > 3 => ("", ""),
            "cost"
                if self.name == "escape"
                    && cost
                        .split_once(',')
                        .is_some_and(|(mana, extra)| mana_cost(mana) && !extra.trim().is_empty()) =>
            {
                ("", "")
            }
            _ => return None,
        };
        let mut text = if sv { self.sv } else { self.en }.replace("{cost}", cost);
        if n == "1" {
            text = text
                .replace("the top {n} cards", "the top card")
                .replace("de {n} översta korten", "det översta kortet")
                .replace("{n} cards", "one card")
                .replace("{n} permanents", "a permanent")
                .replace("{n} poison counters", "one poison counter")
                .replace("{n} giftmarkörer", "en giftmarkör")
                .replace("{n} +1/+1 counters", "a +1/+1 counter")
                .replace("{n} +1/+1-markörer", "en +1/+1-markör")
                .replace("{n} -1/-1 counters", "a -1/-1 counter")
                .replace("{n} -1/-1-markörer", "en -1/-1-markör")
                .replace("{n} time counters", "one time counter")
                .replace("{n} tidsmarkörer", "en tidsmarkör");
        }
        Some(text.replace("{n}", n))
    }
}
