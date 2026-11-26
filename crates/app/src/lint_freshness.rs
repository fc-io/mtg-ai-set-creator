//! Whether lints shown are those of the file as it is now: the card
//! sidebar's LINTS header (`card_tab::lints`) and the overview's lint list
//! (`set_overview::panels`) say "checked just now", "checking…" while a
//! check is on its way, or that they are out of date because a file
//! doesn't parse (they are then the last ones that did). Lints run on
//! every change, so "checked 2 min ago" is also when the file last
//! changed.

use gpui_kit::*;

use crate::theme;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Freshness {
    /// A check is on its way (or none has come in yet).
    Checking,
    /// Checked at this time (Unix seconds), after the last change.
    Checked(i64),
    /// The lints are older than the file: why, and what to do.
    Stale(String),
}

impl Freshness {
    /// A card tab's: stale while its TOML doesn't parse.
    pub fn of_card(parse_error: bool, pending: bool, checked: Option<i64>) -> Freshness {
        match (parse_error, pending, checked) {
            (true, _, _) => Freshness::Stale("out of date — fix the TOML error to re-check".into()),
            (false, true, _) | (false, false, None) => Freshness::Checking,
            (false, false, Some(at)) => Freshness::Checked(at),
        }
    }

    /// The overview's: stale while card files (`unparsed`, their names)
    /// don't parse.
    pub fn of_set(pending: bool, unparsed: &[String], checked: Option<i64>) -> Freshness {
        match unparsed {
            [] if pending || checked.is_none() => Freshness::Checking,
            [] => Freshness::Checked(checked.unwrap_or_default()),
            [one] => Freshness::Stale(format!("{one} is out of date — fix its TOML to re-check")),
            [a, b] => Freshness::Stale(format!("{a} and {b} are out of date — fix their TOML to re-check")),
            [a, b, rest @ ..] => Freshness::Stale(format!(
                "{a}, {b} and {} more are out of date — fix their TOML to re-check",
                rest.len()
            )),
        }
    }

    pub fn label(&self, now: i64) -> String {
        match self {
            Freshness::Checking => "checking…".into(),
            Freshness::Checked(at) => format!("checked {}", crate::card_tab::ago(*at, now)),
            Freshness::Stale(why) => why.clone(),
        }
    }

    /// The label, small: muted while fresh, in the warning colour when stale.
    pub fn element(&self, cx: &App) -> Div {
        let colors = theme::colors(cx);
        let color = match self {
            Freshness::Stale(_) => rgb(0xe5c07b).into(),
            _ => colors.text_placeholder,
        };
        div()
            .text_size(theme::TEXT_UI_SM_SIZE)
            .font_weight(FontWeight::NORMAL)
            .text_color(color)
            .child(self.label(card::archive::now()))
    }
}

#[cfg(test)]
mod tests {
    use super::Freshness;

    #[test]
    fn a_card_tab_is_stale_while_its_toml_doesnt_parse() {
        assert_eq!(Freshness::of_card(false, false, Some(100)).label(130), "checked just now");
        assert_eq!(Freshness::of_card(false, false, Some(100)).label(400), "checked 5 min ago");
        assert_eq!(Freshness::of_card(false, true, Some(100)), Freshness::Checking);
        assert_eq!(Freshness::of_card(false, false, None).label(0), "checking…");
        let stale = Freshness::of_card(true, false, Some(100));
        assert_eq!(stale.label(130), "out of date — fix the TOML error to re-check");
    }

    #[test]
    fn the_set_is_stale_while_any_card_doesnt_parse() {
        assert_eq!(Freshness::of_set(false, &[], Some(10)), Freshness::Checked(10));
        assert_eq!(Freshness::of_set(true, &[], Some(10)), Freshness::Checking);
        assert_eq!(Freshness::of_set(false, &[], None), Freshness::Checking);
        let names = |n: usize| (0..n).map(|i| format!("Card {i}")).collect::<Vec<_>>();
        assert_eq!(
            Freshness::of_set(true, &names(1), Some(10)).label(0),
            "Card 0 is out of date — fix its TOML to re-check"
        );
        assert_eq!(
            Freshness::of_set(false, &names(2), None).label(0),
            "Card 0 and Card 1 are out of date — fix their TOML to re-check"
        );
        assert_eq!(
            Freshness::of_set(false, &names(5), None).label(0),
            "Card 0, Card 1 and 3 more are out of date — fix their TOML to re-check"
        );
    }
}
