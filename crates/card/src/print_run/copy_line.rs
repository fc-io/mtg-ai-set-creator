//! One line of a generated print (or of `[proxies] cards`): a copy of a
//! card, or with a count in front several copies.
//!
//! ```text
//! shivan_dragon v2           # art version 2
//! delver_of_secrets v1/v2    # front art 1, back art 2
//! counterspell foil          # a foil (printed like any card)
//! island +land               # an extra basic land
//! 4 counterspell             # four copies, art cycling through printed_art
//! ```

use std::fmt;

/// An extra card added at the end of a booster ([`super::Extras`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extra {
    Proxy,
    Land,
}

impl Extra {
    pub fn key(self) -> &'static str {
        match self {
            Extra::Proxy => "+proxy",
            Extra::Land => "+land",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CopyLine {
    /// Copies; 1 unless the line starts with a number.
    pub count: u32,
    /// The card's file name in `card/` without `.toml`.
    pub card: String,
    /// The front's art version (`v2`); `None`: the copies cycle through
    /// the card's printed art ([`crate::art_versions::art_for_copy`]).
    pub art: Option<u32>,
    /// A double-faced card's back's art version (`v1/2`).
    pub back_art: Option<u32>,
    pub foil: bool,
    pub extra: Option<Extra>,
}

/// The most copies one line may ask for.
pub const MAX_COUNT: u32 = 999;

impl CopyLine {
    /// One copy of `card`, its art left to the printed art.
    pub fn new(card: impl Into<String>) -> Self {
        CopyLine { count: 1, card: card.into(), art: None, back_art: None, foil: false, extra: None }
    }

    pub fn times(mut self, count: u32) -> Self {
        self.count = count;
        self
    }

    /// Reads a line: `[<n>] <card>[ v<art>[/<back art>]][ foil][ +proxy | +land]`.
    pub fn parse(line: &str) -> Result<CopyLine, String> {
        let mut words = line.split_whitespace().peekable();
        let first = words.next().ok_or("empty line")?;
        let digits = first.strip_suffix(['x', 'X']).unwrap_or(first);
        let (count, card) = match digits.parse::<u32>() {
            Ok(count) if words.peek().is_some() => {
                if count > MAX_COUNT {
                    return Err(format!("{count} copies is more than {MAX_COUNT}"));
                }
                (count, words.next().expect("peeked"))
            }
            _ => (1, first),
        };
        let card = card.strip_suffix(".toml").unwrap_or(card);
        // A card in a subfolder may go by its path there: `red/bolt`.
        if card.is_empty()
            || card.contains('\\')
            || card.split('/').any(|part| part.is_empty() || part.starts_with('.'))
        {
            return Err(format!("\"{card}\" is not a card file name"));
        }
        let mut copy = CopyLine::new(card).times(count);
        for word in words {
            match word {
                "foil" => copy.foil = true,
                "+proxy" => copy.extra = Some(Extra::Proxy),
                "+land" => copy.extra = Some(Extra::Land),
                word if word.starts_with('v') => {
                    let (front, back) = word[1..].split_once('/').map_or((&word[1..], None), |(f, b)| (f, Some(b)));
                    let number = |text: &str| text.parse::<u32>().ok().filter(|n| *n > 0);
                    copy.art = if front.is_empty() && back.is_some() {
                        None
                    } else {
                        Some(number(front).ok_or_else(|| format!("\"{word}\" is not an art version"))?)
                    };
                    copy.back_art = match back {
                        Some(back) => Some(number(back).ok_or_else(|| format!("\"{word}\" is not an art version"))?),
                        None => None,
                    };
                }
                word => return Err(format!("unknown mark \"{word}\"")),
            }
        }
        Ok(copy)
    }

    /// The same line, one copy: what each copy of a compact line is.
    pub fn single(&self) -> CopyLine {
        CopyLine { count: 1, ..self.clone() }
    }
}

impl fmt::Display for CopyLine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.count != 1 {
            write!(f, "{} ", self.count)?;
        }
        f.write_str(&self.card)?;
        match (self.art, self.back_art) {
            (Some(art), Some(back)) => write!(f, " v{art}/{back}")?,
            (Some(art), None) => write!(f, " v{art}")?,
            (None, Some(back)) => write!(f, " v/{back}")?,
            (None, None) => {}
        }
        if self.foil {
            f.write_str(" foil")?;
        }
        if let Some(extra) = self.extra {
            write!(f, " {}", extra.key())?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_read_and_write_back() {
        for line in [
            "shivan_dragon v2",
            "delver_of_secrets v1/2",
            "delver_of_secrets v/2",
            "counterspell foil",
            "counterspell +proxy",
            "island +land",
            "4 counterspell",
            "2 bolt v3 foil +proxy",
        ] {
            assert_eq!(CopyLine::parse(line).unwrap().to_string(), line);
        }
        let copy = CopyLine::parse("4x bolt.toml").unwrap();
        assert_eq!((copy.count, copy.card.as_str()), (4, "bolt"));
        // A card named with digits alone is a card, not a count.
        assert_eq!(CopyLine::parse("1999").unwrap().card, "1999");
        assert!(CopyLine::parse("bolt shiny").is_err());
        assert!(CopyLine::parse("bolt v0").is_err());
        assert!(CopyLine::parse("1000 bolt").is_err());
        assert!(CopyLine::parse("../bolt").is_err());
        assert!(CopyLine::parse("").is_err());
    }
}
