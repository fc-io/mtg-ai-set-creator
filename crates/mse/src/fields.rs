//! What MSE's Magic fields mean in a card file, shared by import and
//! export: rarities, the stylesheets that lay out multi-face cards,
//! faces' field suffixes and type lines.

use card::{Card, CardLayout, Rarity, SplitKind};

/// Face `ix`'s suffix on MSE's field names: the first face has none, the
/// second `_2` (`name_2`, `casting_cost_2`), then `_3`, `_4`.
pub fn suffix(ix: usize) -> String {
    if ix == 0 { String::new() } else { format!("_{}", ix + 1) }
}

/// MSE's rarities (`magic.mse-game/card_fields`): basic land, common,
/// uncommon, rare, mythic rare, special and masterpiece. Ours, and
/// whether the conversion lost something (basic land and masterpiece
/// have no rarity of their own here).
pub fn rarity_from_mse(rarity: &str) -> (Rarity, bool) {
    match rarity.trim().to_ascii_lowercase().as_str() {
        "" | "common" => (Rarity::Common, false),
        "uncommon" => (Rarity::Uncommon, false),
        "rare" => (Rarity::Rare, false),
        "mythic rare" | "mythic" => (Rarity::Mythic, false),
        "special" => (Rarity::Special, false),
        "basic land" => (Rarity::Common, true),
        "masterpiece" => (Rarity::Special, true),
        other => (Rarity::parse(other).unwrap_or(Rarity::Common), true),
    }
}

/// Our rarity's word in a card file.
pub fn rarity_name(rarity: Rarity) -> &'static str {
    match rarity {
        Rarity::Common => "common",
        Rarity::Uncommon => "uncommon",
        Rarity::Rare => "rare",
        Rarity::Mythic => "mythic",
        Rarity::Special => "special",
    }
}

/// Our rarity as MSE's choice.
pub fn rarity_to_mse(rarity: Rarity) -> &'static str {
    match rarity {
        Rarity::Mythic => "mythic rare",
        other => rarity_name(other),
    }
}

/// The layout a card's stylesheet (`m15-mainframe-dfc`, `m15-split-fusable`,
/// `new-flip`) gives it, with the split kind; `dfc_type` is the
/// stylesheet's option (`transforming`, `modal with standard flags`).
pub fn layout_of_stylesheet(stylesheet: &str, dfc_type: &str) -> Option<(CardLayout, Option<SplitKind>)> {
    let style = stylesheet.to_ascii_lowercase();
    let has = |word: &str| style.contains(word);
    Some(if has("leveler") {
        (CardLayout::Leveler, None)
    } else if has("aftermath") {
        (CardLayout::Split, Some(SplitKind::Aftermath))
    } else if has("fuse") || has("fusable") {
        // m15-split-fusable draws plain split cards too; the text says fuse.
        (CardLayout::Split, None)
    } else if has("split") {
        (CardLayout::Split, None)
    } else if has("adventure") {
        (CardLayout::Adventure, None)
    } else if has("flip") {
        (CardLayout::Flip, None)
    } else if has("battle") {
        (CardLayout::Battle, None)
    } else if has("dfc") || has("transform") || has("double") || has("modal") {
        let modal = dfc_type.to_ascii_lowercase().contains("modal") || has("modal");
        (if modal { CardLayout::ModalDfc } else { CardLayout::Transform }, None)
    } else if has("saga") {
        (CardLayout::Saga, None)
    } else if has("token") {
        (CardLayout::Token, None)
    } else {
        return None;
    })
}

/// The stylesheet a card needs in MSE to show its faces, and the
/// `dfc_type` option for double-faced cards; `None` for a card the set's
/// stylesheet draws. Meld and class cards have no stylesheet in MSE's
/// Magic pack: they go out with the set's.
pub fn stylesheet_for(card: &Card) -> Option<(&'static str, Option<&'static str>)> {
    let types = card.type_line.as_deref().unwrap_or("").to_ascii_lowercase();
    Some(match card.card_layout() {
        CardLayout::Transform => ("m15-mainframe-dfc", Some("transforming")),
        CardLayout::ModalDfc => ("m15-mainframe-dfc", Some("modal with standard flags")),
        CardLayout::Split if card.split_kind() == SplitKind::Aftermath => ("m15-aftermath", None),
        CardLayout::Split => ("m15-split-fusable", None),
        CardLayout::Adventure => ("m15-adventure", None),
        CardLayout::Flip => ("m15-flip", None),
        CardLayout::Battle => ("m15-mainframe-battles", None),
        CardLayout::Saga => ("m15-saga", None),
        CardLayout::Token => ("m15-token", None),
        CardLayout::Leveler => ("m15-leveler", None),
        _ if types.contains("planeswalker") => ("m15-planeswalker", None),
        _ => return None,
    })
}

/// `Legendary Creature — Human Wizard` → (`Legendary Creature`, `Human
/// Wizard`): MSE's super type and sub type.
pub fn split_type_line(type_line: &str) -> (String, String) {
    let line = type_line.trim();
    for dash in [" — ", " – ", " - ", "—", "–"] {
        if let Some((left, right)) = line.split_once(dash) {
            return (left.trim().to_string(), right.trim().to_string());
        }
    }
    (line.to_string(), String::new())
}

/// MSE's super and sub type joined: `Creature — Human`.
pub fn join_type_line(super_type: &str, sub_type: &str) -> String {
    match (super_type.is_empty(), sub_type.is_empty()) {
        (_, true) => super_type.to_string(),
        (true, false) => format!("— {sub_type}"),
        (false, false) => format!("{super_type} — {sub_type}"),
    }
}

/// A loyalty ability's cost at the start of a line (`+2: Draw.`, `−1:`,
/// `0:`, `-X:`), and the rest of the line.
pub fn loyalty_cost(line: &str) -> Option<(&str, &str)> {
    let (cost, rest) = line.split_once(':')?;
    let digits = cost.trim_start_matches(['+', '-', '−', '–']);
    let ok = !digits.is_empty() && (digits.chars().all(|c| c.is_ascii_digit()) || digits == "X") && cost == cost.trim();
    ok.then(|| (cost, rest.trim_start()))
}

/// The chapter numerals of a saga line: `I — …`, `II, III — …`.
pub fn saga_chapter(line: &str) -> Option<(&str, &str)> {
    let (head, rest) = line.split_once('—')?;
    let numerals = head.trim();
    let ok = !numerals.is_empty() && numerals.chars().all(|c| matches!(c, 'I' | 'V' | 'X' | ',' | ' '));
    ok.then(|| (numerals, rest.trim_start()))
}

/// `1` → `I` … for saga chapters MSE keeps in `level_N_text`.
pub fn roman(n: usize) -> &'static str {
    ["I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X"].get(n.wrapping_sub(1)).copied().unwrap_or("X")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_rarities() {
        assert_eq!(rarity_from_mse("mythic rare"), (Rarity::Mythic, false));
        assert_eq!(rarity_from_mse(""), (Rarity::Common, false));
        assert_eq!(rarity_from_mse("masterpiece"), (Rarity::Special, true));
        assert_eq!(rarity_from_mse("basic land"), (Rarity::Common, true));
        assert_eq!(rarity_to_mse(Rarity::Mythic), "mythic rare");
    }

    #[test]
    fn reads_stylesheets() {
        assert_eq!(layout_of_stylesheet("m15-mainframe-dfc", "transforming"), Some((CardLayout::Transform, None)));
        assert_eq!(
            layout_of_stylesheet("m15-mainframe-dfc", "modal with standard flags"),
            Some((CardLayout::ModalDfc, None))
        );
        assert_eq!(layout_of_stylesheet("m15-aftermath", ""), Some((CardLayout::Split, Some(SplitKind::Aftermath))));
        assert_eq!(layout_of_stylesheet("new-flip", ""), Some((CardLayout::Flip, None)));
        assert_eq!(layout_of_stylesheet("m15-leveler", ""), Some((CardLayout::Leveler, None)));
        assert_eq!(layout_of_stylesheet("m15-altered", ""), None);
    }

    #[test]
    fn splits_type_lines_and_costs() {
        assert_eq!(
            split_type_line("Legendary Creature — Human Wizard"),
            ("Legendary Creature".into(), "Human Wizard".into())
        );
        assert_eq!(split_type_line("Instant"), ("Instant".into(), String::new()));
        assert_eq!(join_type_line("Creature", "Elf"), "Creature — Elf");
        assert_eq!(loyalty_cost("+2: Draw a card."), Some(("+2", "Draw a card.")));
        assert_eq!(loyalty_cost("−X: Destroy it."), Some(("−X", "Destroy it.")));
        assert_eq!(loyalty_cost("Flying: no"), None);
        assert_eq!(saga_chapter("II, III — Draw."), Some(("II, III", "Draw.")));
        assert_eq!(saga_chapter("Flying — no"), None);
    }
}
