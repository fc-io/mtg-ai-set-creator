use super::super::scryfall::{CardFace, ScryCard};
use super::Catalog;
use crate::{deck_list::matching::normal, lang::Translation};
use anyhow::{Result, ensure};
use std::collections::{BTreeMap, BTreeSet};

fn printed(face: &CardFace) -> Translation {
    let field = |value: &Option<String>| value.clone().filter(|s| !s.trim().is_empty());
    Translation {
        name: field(&face.printed_name),
        type_line: field(&face.printed_type_line),
        rules_text: field(&face.printed_text),
        flavor_text: field(&face.flavor_text),
        ..Default::default()
    }
}

fn add_translation(base: &mut CardFace, localized: &CardFace, lang: &str) {
    if base.name != localized.name {
        return;
    }
    let entry = printed(localized);
    if entry != Translation::default() {
        base.translations.insert(lang.to_owned(), entry);
    }
}

// Prefer the ordinary English printing, independent of input order or display
// language. Never use printed text to fill an English Oracle field.
fn priority(card: &ScryCard) -> (bool, u32, &str, &str, &str) {
    let digits: String = card.collector_number.chars().filter(char::is_ascii_digit).take(8).collect();
    (card.lang != "en", digits.parse().unwrap_or(u32::MAX), &card.collector_number, &card.lang, &card.id)
}

impl Catalog {
    /// Set coverage uses only paper printings. Include translated names
    /// and individual faces without reading any full set.
    pub fn printings(&self, names: &[String]) -> Result<Vec<ScryCard>> {
        let mut query = self.0.prepare("SELECT DISTINCT code FROM names WHERE name=?")?;
        let mut out = Vec::new();
        for name in names {
            for code in query.query_map([normal(name)], |r| r.get(0))? {
                out.push(ScryCard {
                    set: code?,
                    whole: CardFace { name: name.clone(), ..Default::default() },
                    ..Default::default()
                });
            }
        }
        Ok(out)
    }

    /// The English card, local printings of its faces, and optional
    /// reference material. The latter is not part of gameplay identity.
    pub fn cards(&self, code: &str) -> Result<Vec<ScryCard>> {
        let mut query = self.0.prepare("SELECT data FROM cards WHERE code=?")?;
        let mut rows = query.query([code.to_ascii_lowercase()])?;
        let mut grouped: BTreeMap<String, Vec<ScryCard>> = BTreeMap::new();
        while let Some(row) = rows.next()? {
            let card: ScryCard = serde_json::from_slice(row.get_ref(0)?.as_blob()?)?;
            ensure!(card.set.eq_ignore_ascii_case(code), "Mismatched set in local catalog");
            grouped.entry(card.whole.name.clone()).or_default().push(card);
        }
        ensure!(!grouped.is_empty(), "{} isn't in the local catalog. Check for a catalog update.", code.to_uppercase());
        let mut refs = self.0.prepare("SELECT value FROM refs WHERE kind=? AND id=? ORDER BY value")?;
        let mut out = Vec::new();
        for (_, mut variants) in grouped {
            variants.sort_by(|a, b| priority(a).cmp(&priority(b)));
            let mut card = variants[0].clone();
            let mut seen = BTreeSet::new();
            // The same collector number first; otherwise another printing
            // of the same Oracle card in this set can supply its text.
            variants.sort_by_key(|v| v.collector_number != card.collector_number);
            for v in &variants {
                if v.lang == "en"
                    || v.oracle_id != card.oracle_id
                    || (v.oracle_id.is_none() && v.collector_number != card.collector_number)
                    || !seen.insert(&v.lang)
                {
                    continue;
                }
                add_translation(&mut card.whole, &v.whole, &v.lang);
                for (face, local) in card.card_faces.iter_mut().zip(&v.card_faces) {
                    add_translation(face, local, &v.lang);
                }
            }
            let mut illustrations = BTreeSet::new();
            for face in std::iter::once(&card.whole).chain(&card.card_faces) {
                if let Some(id) = &face.illustration_id {
                    illustrations.insert(id);
                }
            }
            for kind in ["rulings", "oracle_tags", "art_tags"] {
                let ids = if kind == "art_tags" { illustrations.clone() } else { card.oracle_id.iter().collect() };
                let mut values = BTreeSet::<String>::new();
                for id in ids {
                    for row in refs.query_map([kind, id.as_str()], |r| r.get(0))? {
                        values.insert(row?);
                    }
                }
                if !values.is_empty() {
                    card.references.insert(
                        format!("scryfall_{kind}"),
                        toml::Value::Array(values.into_iter().map(toml::Value::String).collect()),
                    );
                }
            }
            out.push(card);
        }
        out.sort_by(|a, b| priority(a).1.cmp(&priority(b).1).then(a.collector_number.cmp(&b.collector_number)));
        Ok(out)
    }
}
