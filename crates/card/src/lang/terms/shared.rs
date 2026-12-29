//! Group a shared warning by its source, not by the number of copies
//! the card renderer makes of the text.
use super::{Card, Keyword, Lint, Locale, keyword_fields};
use crate::{SetMeta, keywords};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct Source {
    pub path: PathBuf,
    pub name: String,
    pub lint: Lint,
    keyword: Keyword,
    reminder: bool,
}

impl Source {
    pub fn from_keyword(path: &Path, keyword: &Keyword, locale: &Locale) -> Vec<Self> {
        let Some(own) = keyword.localized(&locale.code) else { return vec![] };
        keyword_fields(keyword, locale)
            .into_iter()
            .map(|(field, lint)| Self {
                path: path.to_owned(),
                name: own.name.clone(),
                lint,
                keyword: keyword.clone(),
                reminder: field == "reminder",
            })
            .collect()
    }
}

pub fn sources(root: &Path, locale: &Locale) -> Vec<Source> {
    if locale.is_english() {
        return vec![];
    }
    keywords::files::list(root)
        .into_iter()
        .filter(|entry| entry.error.is_none())
        .flat_map(|entry| Source::from_keyword(&entry.path, &entry.keyword, locale))
        .collect()
}

/// Only claim a reminder affected a card when the same expansion used by
/// the renderer inserted it. Both translated and English heads can match.
pub fn affected(card: &Card, set: &SetMeta, sources: &[Source]) -> Vec<(PathBuf, bool)> {
    if sources.is_empty() {
        return vec![];
    }
    let mut found = Vec::new();
    if card.auto_reminder != Some(false) && sources.iter().any(|s| s.reminder) {
        let _ = super::super::shown::with_sources(card, set, &mut |inserted| {
            for source in sources.iter().filter(|s| s.reminder) {
                let Some(own) = source.keyword.localized(&set.locale.code) else { continue };
                if (own.name == inserted.name || source.keyword.name == inserted.name)
                    && own.reminder == inserted.reminder
                {
                    found.push((source.path.clone(), true));
                }
            }
        });
    }
    for source in sources.iter().filter(|s| !s.reminder) {
        if keywords::preview::uses(card, &source.keyword) {
            found.push((source.path.clone(), false));
        }
    }
    found
}

impl Source {
    pub fn affects(&self, references: &[(PathBuf, bool)]) -> bool {
        references.iter().any(|(path, reminder)| path == &self.path && *reminder == self.reminder)
    }

    pub fn described(&self, names: &[String]) -> Lint {
        let mut lint = self.lint.clone();
        if !names.is_empty() {
            lint.message.push_str(" Affects: ");
            lint.message.push_str(&names[..names.len().min(5)].join(", "));
            if names.len() > 5 {
                lint.message.push_str(&format!(" and {} more", names.len() - 5));
            }
            lint.message.push('.');
        }
        lint
    }
}
