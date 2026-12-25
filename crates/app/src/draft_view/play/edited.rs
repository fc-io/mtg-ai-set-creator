//! Which of a draft's cards were edited since the deal, so nobody edits
//! the same card twice: each card the deal froze against the frozen form
//! of its current file (`supply::freeze`, so what a deal never keeps, such
//! as archetypes, lore links, flags and art prompts, never counts).
//! Worked out when a draft opens and when card files change, never while
//! drawing, and never written anywhere.
use card::draft::{Deal, supply};
use std::collections::HashMap;
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Edited {
    /// No card file has its ID any more.
    Gone,
    /// What changed, gameplay first: "rules text", "mana cost", "art".
    Fields(Vec<String>),
}

impl Edited {
    /// The line under the preview.
    pub(crate) fn line(&self) -> String {
        match self {
            Self::Gone => "Archived or renamed since this draft".into(),
            Self::Fields(fields) => format!("Edited since this draft: {}", fields.join(", ")),
        }
    }
}

/// Card stem (the card's ID) to how it changed; unchanged cards, and files
/// that don't parse right now, are left out.
pub(crate) type Edits = HashMap<String, Edited>;

pub(crate) fn edits(root: &Path, deal: &Deal) -> Edits {
    let ids = card::card_ids::ids(root);
    let mut out = Edits::new();
    for (stem, frozen) in &deal.cards {
        let path = match card::card_ids::lookup(&ids, stem) {
            card::card_ids::Lookup::Found(id) => &id.path,
            card::card_ids::Lookup::Missing => {
                out.insert(stem.clone(), Edited::Gone);
                continue;
            }
            _ => continue,
        };
        let Some(current) = std::fs::read_to_string(path).ok().and_then(|text| card::Card::from_toml(&text).ok())
        else {
            continue;
        };
        if let Some(fields) = changed(frozen, current, deal.translations_frozen) {
            out.insert(stem.clone(), Edited::Fields(fields));
        }
    }
    out
}

/// The fields of `current` (a card file) that differ from `frozen`, or
/// `None` when nothing the deal keeps changed. Older deals kept no
/// translations, so those don't count for them.
fn changed(frozen: &card::Card, current: card::Card, translations: bool) -> Option<Vec<String>> {
    let mut now = supply::freeze(current);
    if !translations {
        now.lang.clear();
        for face in &mut now.faces {
            face.lang.clear();
        }
    }
    if now == *frozen {
        return None;
    }
    let mut fields: Vec<(usize, String)> = crate::agent::review::field_diff(&frozen.to_toml(), &now.to_toml())
        .into_iter()
        .map(|change| label(&change.field))
        .collect();
    fields.sort_by_key(|(rank, _)| *rank);
    let mut labels: Vec<String> = Vec::new();
    for (_, label) in fields {
        if !labels.contains(&label) {
            labels.push(label);
        }
    }
    (!labels.is_empty()).then_some(labels)
}

/// A field's place (what plays first) and its name: "mana cost", or
/// "Night: rules text" for a later face's.
fn label(field: &str) -> (usize, String) {
    let (face, bare) = field.rsplit_once(": ").map_or((None, field), |(face, bare)| (Some(face), bare));
    const GAMEPLAY: [&str; 9] =
        ["mana_cost", "type_line", "rules_text", "power", "toughness", "loyalty", "defense", "color", "layout"];
    let rank = GAMEPLAY.iter().position(|f| *f == bare).unwrap_or(GAMEPLAY.len());
    let text = match bare {
        "mana_cost" => "mana cost".to_owned(),
        "type_line" => "type line".to_owned(),
        "power" | "toughness" => "power/toughness".to_owned(),
        "name" => "name".to_owned(),
        "card_image" => "card image".to_owned(),
        other => crate::agent::memory::rejected::label(other),
    };
    (rank, face.map_or(text.clone(), |face| format!("{face}: {text}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(text: &str) -> card::Card {
        card::Card::from_toml(text).unwrap()
    }

    #[test]
    fn edits_name_the_changed_fields_gameplay_first_and_ignore_what_a_deal_drops() {
        let frozen = supply::freeze(card(
            "name='Bolt'\nmana_cost='{R}'\ntype_line='Instant'\nrules_text='Deal 3.'\nflavor_text='Zap.'",
        ));
        let same = card(
            "name='Bolt'\nmana_cost='{R}'\ntype_line='Instant'\nrules_text='Deal 3.'\nflavor_text='Zap.'\n\
             archetype=['burn']\nart_prompt='lightning'\nx_note='mine'",
        );
        assert_eq!(changed(&frozen, same, true), None);
        let edited =
            card("name='Bolt'\nmana_cost='{1}{R}'\ntype_line='Instant'\nrules_text='Deal 4.'\nflavor_text='Zip.'");
        assert_eq!(changed(&frozen, edited, true).unwrap(), ["mana cost", "rules text", "flavor text"]);
        let creature = supply::freeze(card("name='Bear'\ntype_line='Creature'\npower='2'\ntoughness='2'"));
        let bigger = card("name='Bear'\ntype_line='Creature'\npower='3'\ntoughness='3'");
        assert_eq!(changed(&creature, bigger, true).unwrap(), ["power/toughness"]);
    }

    #[test]
    fn an_older_deal_without_translations_ignores_them_and_a_later_face_is_named() {
        let frozen = supply::freeze(card(
            "name='Day'\nlayout='transform'\nrules_text='Draw.'\n[[faces]]\nname='Night'\nrules_text='Discard.'",
        ));
        let translated = "name='Day'\nlayout='transform'\nrules_text='Draw.'\n[lang.sv]\nname='Dag'\n\
                          [[faces]]\nname='Night'\nrules_text='Discard.'";
        assert_eq!(changed(&frozen, card(translated), false), None);
        assert_eq!(changed(&frozen, card(translated), true).unwrap(), ["translations"]);
        let back =
            card("name='Day'\nlayout='transform'\nrules_text='Draw.'\n[[faces]]\nname='Night'\nrules_text='Mill.'");
        assert_eq!(changed(&frozen, back, false).unwrap(), ["Night: rules text"]);
        assert_eq!(
            Edited::Fields(vec!["rules text".into(), "art".into()]).line(),
            "Edited since this draft: rules text, art"
        );
    }
}
