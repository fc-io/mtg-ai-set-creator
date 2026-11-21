//! Mana symbols in braces, as in `{2}{W}{U}` and rules text such as
//! `{T}: Add {G}.`

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ManaColor {
    White,
    Blue,
    Black,
    Red,
    Green,
}

impl ManaColor {
    fn of_letter(letter: char) -> Option<ManaColor> {
        Some(match letter.to_ascii_uppercase() {
            'W' => ManaColor::White,
            'U' => ManaColor::Blue,
            'B' => ManaColor::Black,
            'R' => ManaColor::Red,
            'G' => ManaColor::Green,
            _ => return None,
        })
    }
}

/// One symbol, the text between its braces: `2`, `W`, `G/W`, `T`, `X`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Symbol(pub String);

impl Symbol {
    /// The colours the symbol is, in WUBRG order: none for generic, `{C}`,
    /// `{T}` and the like, two for hybrids.
    pub fn colors(&self) -> Vec<ManaColor> {
        let mut colors: Vec<_> = self
            .0
            .split('/')
            .filter_map(|part| {
                let mut chars = part.chars();
                match (chars.next(), chars.next()) {
                    (Some(letter), None) => ManaColor::of_letter(letter),
                    _ => None,
                }
            })
            .collect();
        colors.sort();
        colors.dedup();
        colors
    }

    /// `{T}`, the tap symbol.
    pub fn is_tap(&self) -> bool {
        self.0.eq_ignore_ascii_case("T")
    }

    /// `{Q}`, the untap symbol.
    pub fn is_untap(&self) -> bool {
        self.0.eq_ignore_ascii_case("Q")
    }
}

/// A piece of text with mana symbols.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Piece {
    Text(String),
    Symbol(Symbol),
}

/// Splits `text` into text and the symbols in braces. A brace that isn't
/// closed stays text.
pub fn pieces(text: &str) -> Vec<Piece> {
    let mut pieces = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        let Some(close) = rest[open..].find('}') else {
            break;
        };
        if open > 0 {
            pieces.push(Piece::Text(rest[..open].to_string()));
        }
        let inner = rest[open + 1..open + close].trim();
        pieces.push(Piece::Symbol(Symbol(inner.to_ascii_uppercase())));
        rest = &rest[open + close + 1..];
    }
    if !rest.is_empty() {
        pieces.push(Piece::Text(rest.to_string()));
    }
    pieces
}

/// The symbols of a mana cost; text outside braces is ignored.
pub fn symbols(cost: &str) -> Vec<Symbol> {
    pieces(cost)
        .into_iter()
        .filter_map(|piece| match piece {
            Piece::Symbol(symbol) => Some(symbol),
            Piece::Text(_) => None,
        })
        .collect()
}

/// The colours of a mana cost, in WUBRG order.
pub fn colors(cost: &str) -> Vec<ManaColor> {
    let mut colors: Vec<_> = symbols(cost).iter().flat_map(Symbol::colors).collect();
    colors.sort();
    colors.dedup();
    colors
}

/// The converted mana cost (mana value): numbers count as themselves, `X`
/// as zero, every other symbol as one.
pub fn mana_value(cost: &str) -> u32 {
    symbols(cost)
        .iter()
        .map(|symbol| match symbol.0.parse::<u32>() {
            Ok(number) => number,
            Err(_) if symbol.0 == "X" => 0,
            Err(_) => 1,
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_costs_and_text() {
        assert_eq!(
            symbols("{2}{W}{U}"),
            vec![Symbol("2".into()), Symbol("W".into()), Symbol("U".into())]
        );
        assert_eq!(
            pieces("{T}: Add {g}."),
            vec![
                Piece::Symbol(Symbol("T".into())),
                Piece::Text(": Add ".into()),
                Piece::Symbol(Symbol("G".into())),
                Piece::Text(".".into()),
            ]
        );
        assert_eq!(pieces("open {brace"), vec![Piece::Text("open {brace".into())]);
    }

    #[test]
    fn colours_and_mana_value() {
        assert_eq!(colors("{1}{G/W}{W}"), vec![ManaColor::White, ManaColor::Green]);
        assert_eq!(mana_value("{X}{4}{R}{R}"), 6);
        assert!(Symbol("T".into()).is_tap());
    }
}
