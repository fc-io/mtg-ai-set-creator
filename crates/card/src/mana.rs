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
    /// The colour's letter: `W`, `U`, `B`, `R`, `G`.
    pub fn letter(self) -> char {
        match self {
            ManaColor::White => 'W',
            ManaColor::Blue => 'U',
            ManaColor::Black => 'B',
            ManaColor::Red => 'R',
            ManaColor::Green => 'G',
        }
    }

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

/// What a symbol is, for drawing it and counting it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SymbolKind {
    /// `{3}`: generic mana.
    Generic(u32),
    /// `{X}`, `{Y}`, `{Z}`: a variable amount.
    Variable(char),
    /// `{W}`: one coloured mana.
    Color(ManaColor),
    /// `{G/W}`: either of two colours.
    Hybrid(ManaColor, ManaColor),
    /// `{2/W}`: two generic or one coloured.
    TwoHybrid(ManaColor),
    /// `{W/P}` (or `{P/W}`): one coloured or 2 life.
    Phyrexian(ManaColor),
    /// `{G/W/P}`: a Phyrexian hybrid.
    PhyrexianHybrid(ManaColor, ManaColor),
    /// `{C}`: colourless mana.
    Colorless,
    /// `{S}`: snow mana.
    Snow,
    /// `{T}`.
    Tap,
    /// `{Q}`.
    Untap,
    /// `{E}`: energy.
    Energy,
    /// Anything else, drawn as its text.
    Other,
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

    /// What the symbol is.
    pub fn kind(&self) -> SymbolKind {
        let text = self.0.trim().to_ascii_uppercase();
        if let Ok(number) = text.parse::<u32>() {
            return SymbolKind::Generic(number);
        }
        let parts: Vec<&str> = text.split('/').collect();
        let color = |part: &str| {
            let mut chars = part.chars();
            match (chars.next(), chars.next()) {
                (Some(letter), None) => ManaColor::of_letter(letter),
                _ => None,
            }
        };
        match parts.as_slice() {
            ["X"] => SymbolKind::Variable('X'),
            ["Y"] => SymbolKind::Variable('Y'),
            ["Z"] => SymbolKind::Variable('Z'),
            ["C"] => SymbolKind::Colorless,
            ["S"] => SymbolKind::Snow,
            ["T"] => SymbolKind::Tap,
            ["Q"] => SymbolKind::Untap,
            ["E"] => SymbolKind::Energy,
            [one] => color(one).map_or(SymbolKind::Other, SymbolKind::Color),
            ["2", c] => color(c).map_or(SymbolKind::Other, SymbolKind::TwoHybrid),
            [c, "P"] | ["P", c] => color(c).map_or(SymbolKind::Other, SymbolKind::Phyrexian),
            [a, b] => match (color(a), color(b)) {
                (Some(a), Some(b)) => SymbolKind::Hybrid(a, b),
                _ => SymbolKind::Other,
            },
            [a, b, "P"] => match (color(a), color(b)) {
                (Some(a), Some(b)) => SymbolKind::PhyrexianHybrid(a, b),
                _ => SymbolKind::Other,
            },
            _ => SymbolKind::Other,
        }
    }

    /// What the symbol adds to the mana value: generic numbers themselves,
    /// `{X}` nothing, `{2/W}` two, the rest one.
    pub fn mana_value(&self) -> u32 {
        match self.kind() {
            SymbolKind::Generic(number) => number,
            SymbolKind::Variable(_) => 0,
            SymbolKind::TwoHybrid(_) => 2,
            SymbolKind::Tap | SymbolKind::Untap | SymbolKind::Energy => 0,
            _ => 1,
        }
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
/// as zero, `{2/W}` as two, every other symbol as one.
pub fn mana_value(cost: &str) -> u32 {
    symbols(cost).iter().map(Symbol::mana_value).sum()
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
        assert_eq!(mana_value("{2/W}{W/P}{X}{C}{S}"), 5);
    }

    #[test]
    fn symbol_kinds() {
        let kind = |text: &str| Symbol(text.into()).kind();
        assert_eq!(kind("12"), SymbolKind::Generic(12));
        assert_eq!(kind("X"), SymbolKind::Variable('X'));
        assert_eq!(kind("R"), SymbolKind::Color(ManaColor::Red));
        assert_eq!(
            kind("G/W"),
            SymbolKind::Hybrid(ManaColor::Green, ManaColor::White)
        );
        assert_eq!(kind("2/B"), SymbolKind::TwoHybrid(ManaColor::Black));
        assert_eq!(kind("U/P"), SymbolKind::Phyrexian(ManaColor::Blue));
        assert_eq!(kind("P/U"), SymbolKind::Phyrexian(ManaColor::Blue));
        assert_eq!(
            kind("G/U/P"),
            SymbolKind::PhyrexianHybrid(ManaColor::Green, ManaColor::Blue)
        );
        assert_eq!(kind("C"), SymbolKind::Colorless);
        assert_eq!(kind("S"), SymbolKind::Snow);
        assert_eq!(kind("T"), SymbolKind::Tap);
        assert_eq!(kind("HW"), SymbolKind::Other);
    }
}
