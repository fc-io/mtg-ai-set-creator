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
    } else if card.face_count() > wanted && !(layout == CardLayout::Battle && card.face_count() == 2) {
        let what = if wanted == 1 {
            format!(
                "A {} card has one face; set layout (transform, modal_dfc, split, adventure) for more.",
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
    let battle = card.type_line.as_deref().unwrap_or("").to_ascii_lowercase().contains("battle");
    if battle && card.defense.is_none() {
        lints.push(Lint { severity: Severity::Error, ..warn("defense-missing", "A battle needs a defense.".into()) });
    } else if !battle && card.defense.is_some() && card.type_line.is_some() {
        lints.push(warn("defense-non-battle", "Only battles have defense.".into()));
    }
    lints
}
