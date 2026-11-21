//! Lints about a card's layout and faces (`crate::faces`).

use super::{Lint, Severity};
use crate::{Card, CardLayout};

pub(super) fn run(card: &Card) -> Vec<Lint> {
    let mut lints = Vec::new();
    let layout = card.card_layout();
    let warn = |id, message: String| Lint { id, severity: Severity::Warn, message, fix: None };
    if let Some(name) = card.layout.as_deref().filter(|name| CardLayout::parse(name).is_none()) {
        lints.push(warn(
            "layout-unknown",
            format!(
                "Layout \"{}\" isn't one this app draws ({}); the card is drawn as {}.",
                name.trim(),
                CardLayout::ALL.map(CardLayout::name).join(", "),
                layout.name()
            ),
        ));
    }
    let wanted = layout.faces();
    if card.face_count() < wanted {
        lints.push(Lint {
            severity: Severity::Error,
            ..warn("faces-missing", format!("A {} card needs a second face: add a [[faces]] table.", layout.name()))
        });
    } else if card.face_count() > wanted
        && !(matches!(layout, CardLayout::Battle | CardLayout::Meld) && card.face_count() == 2)
    {
        let what = if wanted == 1 {
            format!(
                "A {} card has one face; set layout (transform, modal_dfc, split, adventure, flip) for more.",
                layout.name()
            )
        } else {
            format!("A {} card has two faces; faces past the second aren't drawn.", layout.name())
        };
        lints.push(warn("faces-extra", what));
    }
    for (ix, face) in card.faces.iter().enumerate() {
        if face.name.trim().is_empty() {
            lints.push(Lint {
                severity: Severity::Error,
                ..warn("face-name-missing", format!("Face {} has no name.", ix + 2))
            });
        }
    }
    if layout == CardLayout::Meld {
        let blank = |field: &Option<String>| field.as_deref().is_none_or(|name| name.trim().is_empty());
        if blank(&card.meld_with) {
            lints.push(warn("meld-with-missing", "A meld card names the card it melds with: set meld_with.".into()));
        }
        if card.face_count() == 1 && blank(&card.melds_into) {
            lints.push(warn(
                "melds-into-missing",
                "A meld card without the melded card as its [[faces]] names it: set melds_into.".into(),
            ));
        }
    }
    let battle = card.type_line.as_deref().unwrap_or("").to_ascii_lowercase().contains("battle");
    if battle && card.defense.is_none() {
        lints.push(Lint { severity: Severity::Error, ..warn("defense-missing", "A battle needs a defense.".into()) });
    } else if !battle && card.defense.is_some() && card.type_line.is_some() {
        lints.push(warn("defense-non-battle", "Only battles have defense.".into()));
    }
    lints
}
