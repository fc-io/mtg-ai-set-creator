//! Cards in other languages: English is the card (its type line decides
//! the frame, its rules text the lints, keywords and layout), and a
//! translation layer on top is what's drawn and shown when the set's
//! `language` is another (`language = "sv"` in `set.toml`).
//!
//! - Each card (and each `[[faces]]` entry) can have a [`Translation`]
//!   per language: `[lang.sv]` with `name`, `type_line`, `rules_text` and
//!   `flavor_text`, each optional.
//! - A [`Dictionary`] per language ([`Locale`]): the app's built-in one
//!   (`crates/card/locales/sv.toml`) with the set's own
//!   `locales/<code>.toml` merged over it key by key. It translates type
//!   lines word by word, lines of Magic's keywords, the renderer's fixed
//!   text (the collector line's `SV`, a leveler's `NIVÅ`) and reminder
//!   text's numbers.
//! - What's missing falls back: a type line to the dictionary's
//!   translation, the rest to English ([`Locale::name`] and the others;
//!   rules text resolved for drawing by [`shown::with_shown_rules`]).
//! - The app lists cards by the same names the cards show
//!   ([`Locale::full_name`], [`Locale::face_name`], [`Locale::type_line`])
//!   through [`listed`]: the set's locale, or English when the person
//!   asked for English names.
//!
//! Documented in `docs/languages.md`.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use crate::Card;

pub mod dictionary;
pub mod edit;
pub mod extra;
pub mod keyword_lint;
pub mod missing;
pub mod shown;
pub mod terms;

pub use dictionary::Dictionary;

/// English: the cards themselves, no translation.
pub const ENGLISH: &str = "en";

/// A set's own dictionaries: `locales/sv.toml` in the set's folder.
pub const LOCALES_DIR: &str = "locales";

/// The languages the app knows by name, for the set page's dropdown:
/// code and the language's own name. Any other code works too (its
/// dictionary is only the set's `locales/<code>.toml`).
pub const LANGUAGES: &[(&str, &str)] = &[("en", "English"), ("sv", "Svenska")];

/// The built-in dictionaries, by code.
const BUILT_IN: &[(&str, &str)] = &[("sv", include_str!("../../locales/sv.toml"))];

/// The fields a translation has, as in a card file's `[lang.sv]`.
pub const FIELDS: [&str; 4] = ["name", "type_line", "rules_text", "flavor_text"];

/// A card's (or face's) text in one language: `[lang.sv]`. Every field
/// may be left out; unknown ones are kept.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Translation {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Left out, the English type line translated word by word through
    /// the dictionary ([`Dictionary::type_line`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub type_line: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rules_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flavor_text: Option<String>,
    /// Fields this version doesn't know, kept as they were (a table, no
    /// room while it is empty: [`extra::Extra`]).
    #[serde(flatten)]
    pub extra: extra::Extra,
}

impl Translation {
    /// The field `key` of [`FIELDS`], when given and not blank.
    pub fn field(&self, key: &str) -> Option<&str> {
        let value = match key {
            "name" => &self.name,
            "type_line" => &self.type_line,
            "rules_text" => &self.rules_text,
            "flavor_text" => &self.flavor_text,
            _ => return None,
        };
        value.as_deref().filter(|text| !text.trim().is_empty())
    }
}

/// `language` (set.toml's, any case; `EN`, `sv`) as a code: lower case,
/// English when blank.
pub fn code(language: &str) -> String {
    let code = language.trim().to_ascii_lowercase();
    if code.is_empty() { ENGLISH.to_string() } else { code }
}

/// Whether `language` is English (or blank).
pub fn is_english(language: &str) -> bool {
    code(language) == ENGLISH
}

/// The language's name for menus: "Svenska", else its code in capitals.
pub fn display_name(language: &str) -> String {
    let code = code(language);
    LANGUAGES.iter().find(|(c, _)| *c == code).map(|(_, name)| name.to_string()).unwrap_or(code.to_uppercase())
}

/// The language name in English, for prompts and messages: "Swedish".
pub fn english_name(language: &str) -> String {
    match code(language).as_str() {
        "en" => "English".into(),
        "sv" => "Swedish".into(),
        "da" => "Danish".into(),
        "nb" | "no" => "Norwegian".into(),
        "fi" => "Finnish".into(),
        "de" => "German".into(),
        "fr" => "French".into(),
        "es" => "Spanish".into(),
        "it" => "Italian".into(),
        "pt" | "pt-br" => "Portuguese".into(),
        "ja" => "Japanese".into(),
        other => other.to_uppercase(),
    }
}

/// The translation into `code` in `lang` (a card's or face's), if any;
/// the code compared without case.
pub fn translation<'a>(lang: &'a BTreeMap<String, Translation>, code: &str) -> Option<&'a Translation> {
    lang.get(code).or_else(|| lang.iter().find(|(key, _)| key.eq_ignore_ascii_case(code)).map(|(_, t)| t))
}

/// English as a locale to lend out ([`listed`]).
static ENGLISH_LOCALE: LazyLock<Locale> = LazyLock::new(Locale::english);

/// The locale the app lists a set's cards in (tab titles, Issues,
/// overviews, pickers): the set's own `locale`, or English when `english`
/// (the person chose English names). A set in English lists in English
/// either way.
pub fn listed(locale: &Locale, english: bool) -> &Locale {
    if english && !locale.is_english() { &ENGLISH_LOCALE } else { locale }
}

/// A set's language: its code and dictionary, what cards are drawn and
/// shown in ([`crate::SetMeta::locale`]). The default is English.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Locale {
    /// `sv`; `en` (or empty) for English.
    pub code: String,
    pub dict: Dictionary,
    /// The merged dictionary as text, for the render cache's key.
    pub fingerprint: String,
}

impl Locale {
    pub fn add_types(&mut self, types: &crate::card_types::Catalog) {
        self.dict.custom_types.clear();
        for def in types.definitions() {
            if let Some(name) = def.lang.get(&self.code).and_then(|entry| entry.name.as_ref()) {
                self.dict.custom_types.insert(def.name.to_lowercase(), name.clone());
            }
        }
    }

    /// English: the cards as they are.
    pub fn english() -> Locale {
        Locale { code: ENGLISH.into(), ..Default::default() }
    }

    pub fn is_english(&self) -> bool {
        is_english(&self.code)
    }

    /// The locale for the set at `root` in `language`: the built-in
    /// dictionary, if the app has one, with `<root>/locales/<code>.toml`
    /// over it. A set file that doesn't parse is skipped with a warning.
    pub fn load(root: &Path, language: &str) -> Locale {
        Self::load_taking(root, language, &|_| true)
    }

    /// [`Self::load`], the set's own words only when `take` takes its file
    /// (else the built-in ones): see [`crate::project::load_set_taking`].
    pub fn load_taking(root: &Path, language: &str, take: &dyn Fn(&Path) -> bool) -> Locale {
        let code = code(language);
        if code == ENGLISH {
            return Locale::english();
        }
        let path = root.join(LOCALES_DIR).join(format!("{code}.toml"));
        let own = take(&path).then(|| std::fs::read_to_string(&path).ok()).flatten();
        Locale::from_texts(&code, own.as_deref()).unwrap_or_else(|err| {
            eprintln!("{}: {err}; using the built-in words", path.display());
            Locale::from_texts(&code, None).unwrap_or_else(|_| Locale { code, ..Default::default() })
        })
    }

    /// The locale for `code` with only the built-in dictionary.
    pub fn built_in(code: &str) -> Locale {
        Locale::from_texts(&self::code(code), None)
            .unwrap_or_else(|_| Locale { code: code.into(), ..Default::default() })
    }

    /// The locale for `code`: its built-in dictionary with `own` (a set's
    /// `locales/<code>.toml`) merged over it.
    pub fn from_texts(code: &str, own: Option<&str>) -> anyhow::Result<Locale> {
        let mut table = toml::Table::new();
        if let Some((_, text)) = BUILT_IN.iter().find(|(c, _)| *c == code) {
            table = text.parse::<toml::Table>()?;
        }
        let common_glossary = table
            .get("glossary")
            .and_then(toml::Value::as_table)
            .into_iter()
            .flat_map(|t| t.keys().map(|key| key.to_lowercase()))
            .collect();
        if let Some(own) = own {
            dictionary::merge(&mut table, own.parse::<toml::Table>()?);
        }
        let fingerprint = toml::to_string(&table)?;
        let mut dict = Dictionary::from_table(table)?;
        dict.common_glossary = common_glossary;
        Ok(Locale { code: code.to_string(), dict, fingerprint })
    }

    /// The card's (or face's) translation into this language.
    pub fn translation<'a>(&self, card: &'a Card) -> Option<&'a Translation> {
        if self.is_english() {
            return None;
        }
        translation(&card.lang, &self.code)
    }

    fn field<'a>(&self, card: &'a Card, key: &str) -> Option<&'a str> {
        self.translation(card).and_then(|t| t.field(key))
    }

    /// The name drawn: the translation's, else the card's.
    pub fn name<'a>(&self, card: &'a Card) -> &'a str {
        self.field(card, "name").unwrap_or(&card.name)
    }

    /// The card's full name as the app lists it: each face's name as
    /// drawn ([`Locale::name`]: the translation's, else the English),
    /// joined with ` // ` (`Eld // Is`); a one-face card's name.
    pub fn full_name(&self, card: &Card) -> String {
        full_name_in(card, &self.code)
    }

    /// Face `ix`'s name (0 the front) as drawn, for a face's button or
    /// label; "Face 2" when it has none ([`crate::face_edit::label`]).
    pub fn face_name(&self, card: &Card, ix: usize) -> String {
        let lang = match ix {
            0 => Some(&card.lang),
            ix => card.faces.get(ix - 1).map(|face| &face.lang),
        };
        let own = lang.filter(|_| !self.is_english()).and_then(|lang| translation(lang, &self.code)?.field("name"));
        match own {
            Some(own) => own.trim().to_string(),
            None => crate::face_edit::label(card, ix),
        }
    }

    /// The type line drawn: the translation's, else the card's
    /// translated through the dictionary.
    pub fn type_line(&self, card: &Card) -> String {
        let english = card.type_line.as_deref().unwrap_or("");
        match self.field(card, "type_line") {
            Some(own) => own.to_string(),
            None if self.is_english() => english.to_string(),
            None => self.dict.type_line(english),
        }
    }

    /// The rules text drawn: the translation's (with its reminders once
    /// [`shown::with_shown_rules`] has filled it in), else the card's.
    pub fn rules<'a>(&self, card: &'a Card) -> &'a str {
        self.field(card, "rules_text").unwrap_or(card.rules_text.as_deref().unwrap_or(""))
    }

    /// The flavor text drawn: the translation's, else the card's.
    pub fn flavor<'a>(&self, card: &'a Card) -> &'a str {
        self.field(card, "flavor_text").unwrap_or(card.flavor_text.as_deref().unwrap_or(""))
    }

    /// A fixed text the renderer writes (`level`, `fuse`): the
    /// dictionary's `[text]` entry, else `english`.
    pub fn text<'a>(&'a self, key: &str, english: &'a str) -> &'a str {
        if self.is_english() {
            return english;
        }
        self.dict.text.get(key).map(String::as_str).filter(|t| !t.trim().is_empty()).unwrap_or(english)
    }

    /// The code after the set code on the collector line: the
    /// dictionary's `language_code`, else set.toml's `language` in
    /// capitals, else `EN`.
    pub fn collector_code(&self, language: &str) -> String {
        let written = language.trim();
        if self.is_english() {
            return if written.is_empty() { "EN".into() } else { written.to_string() };
        }
        self.dict.text.get("language_code").cloned().unwrap_or_else(|| written.to_uppercase())
    }
}

/// The names `card` goes by: its faces' English names and, in `code`,
/// their translations (for search and filters).
pub fn names_in(card: &Card, code: &str) -> Vec<String> {
    let mut names: Vec<String> = card.face_names().iter().map(|name| name.to_string()).collect();
    if !is_english(code) {
        let langs = std::iter::once(&card.lang).chain(card.faces.iter().map(|face| &face.lang));
        names.extend(langs.filter_map(|lang| translation(lang, code)?.field("name").map(str::to_string)));
    }
    names
}

/// The card's full name in `code`: its faces' translated names (or
/// English ones) joined with ` // `.
pub fn full_name_in(card: &Card, code: &str) -> String {
    let face = |name: &str, lang: &BTreeMap<String, Translation>| -> String {
        match translation(lang, code).and_then(|t| t.field("name")).filter(|_| !is_english(code)) {
            Some(own) => own.to_string(),
            None => name.to_string(),
        }
    };
    std::iter::once(face(&card.name, &card.lang))
        .chain(card.faces.iter().map(|f| face(&f.name, &f.lang)))
        .collect::<Vec<_>>()
        .join(" // ")
}

#[cfg(test)]
mod tests;
