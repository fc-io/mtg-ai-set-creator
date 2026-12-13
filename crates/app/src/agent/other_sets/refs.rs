//! `@` on other sets' cards: the picker lists them below the open set's
//! files ([`candidates`]), as `@SWE:card/giant_of_hesterslid.toml` (the
//! set's code, else its name, then the card's file); typed out,
//! `@SWE:giant_of_hesterslid` works too. A referenced card goes with the
//! request as its whole TOML, read-only ([`attach`]).

use std::path::Path;

use super::OtherSet;
use crate::agent::refs::{Attachment, Body, Candidate, RefKind};

/// A reference `SWE:card/x.toml` as `("SWE", "card/x.toml")`; `None` for
/// the open set's own files.
pub fn split(reference: &str) -> Option<(&str, &str)> {
    let (set, rel) = reference.split_once(':')?;
    (!set.is_empty() && !set.contains('/') && !rel.is_empty()).then_some((set, rel))
}

/// The other sets' cards as the picker offers them: each set's in its
/// order, labelled by the card's name (its translation in a set in another
/// language), its set and type beside it; found by `SWE:<file>` and
/// "<set name>/<card name>" too.
pub fn candidates(sets: &[OtherSet]) -> Vec<Candidate> {
    let mut out = Vec::new();
    for set in sets {
        let cards_dir = card::folders::cards_dir_name(&set.root);
        for (file, card) in super::cards(set) {
            let translated = card.lang.get(&set.language).and_then(|lang| lang.name.clone());
            let label = translated.clone().filter(|name| !name.trim().is_empty()).unwrap_or_else(|| card.name.clone());
            let stem = file.strip_suffix(".toml").unwrap_or(&file).to_string();
            let mut also = vec![format!("{}:{stem}", set.key()), format!("{}/{}", set.name, card.name)];
            also.extend([card.name.clone()].into_iter().chain(translated).filter(|name| *name != label));
            out.push(Candidate {
                rel: format!("{}:{cards_dir}/{file}", set.key()),
                detail: format!("{} · {}", set.key(), card.type_line.clone().unwrap_or_default()),
                label,
                kind: RefKind::Card,
                also,
                set: Some(set.key().to_string()),
            });
        }
    }
    out
}

/// The files `refs` (the open set's, relative to `root`, and other sets'
/// cards, `SWE:card/x.toml`) as the request carries them, in order: the
/// open set's as [`crate::agent::refs::attach`] reads them, another set's
/// card as its whole TOML, read inside that set only
/// ([`super::safe_path`]).
pub fn attach(root: &Path, sets: &[OtherSet], refs: &[String]) -> Vec<Attachment> {
    fn other<'a>(sets: &'a [OtherSet], rel: &'a str) -> Option<(&'a OtherSet, &'a str)> {
        let (key, file) = split(rel)?;
        Some((sets.iter().find(|set| set.is(key))?, file))
    }
    let own: Vec<String> = refs.iter().filter(|rel| other(sets, rel).is_none()).cloned().collect();
    let mut own = crate::agent::refs::attach(root, &own).into_iter();
    refs.iter()
        .take(crate::agent::refs::MAX_FILES)
        .filter_map(|rel| match other(sets, rel) {
            None => own.next(),
            Some((set, file)) => {
                let text = super::safe_path(&set.root, file).ok().and_then(|path| std::fs::read_to_string(path).ok());
                let body = match text {
                    Some(text) => Body::Text { text, cut_from: None },
                    None => Body::Missing,
                };
                Some(Attachment { rel: rel.clone(), body })
            }
        })
        .collect()
}
