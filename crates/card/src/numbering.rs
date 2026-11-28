//! Collector numbers: the order a set's cards are numbered in
//! ([`Section`], [`assign`]) and what renumbering a set would change
//! ([`plan`]). The app keeps every set numbered: the rules are in
//! `docs/set-format.md`, "Collector numbers".
//!
//! Numbers are a function of the cards alone (their names, costs, type
//! lines, `color` and layout, and file names to break ties), so everyone
//! sharing a set computes the same numbers.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::project as files;
use crate::{Card, CardLayout, Frame, mana};

/// How long the set must be still after a change before it is renumbered.
pub const DELAY: Duration = Duration::from_millis(1500);

/// When the set has been still for [`DELAY`]: every change starts the wait
/// again, so typing (each pause autosaves) never renumbers mid-edit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stillness {
    last_change: Option<Instant>,
}

impl Stillness {
    pub fn changed(&mut self, at: Instant) {
        self.last_change = Some(self.last_change.map_or(at, |last| last.max(at)));
    }

    /// How long until it is time to renumber (zero: now); `None` with no
    /// change pending.
    pub fn wait(&self, now: Instant) -> Option<Duration> {
        Some((self.last_change? + DELAY).saturating_duration_since(now))
    }

    /// Whether it is time to renumber; if so, the change is taken.
    pub fn take_due(&mut self, now: Instant) -> bool {
        let due = self.wait(now).is_some_and(|wait| wait.is_zero());
        if due {
            self.last_change = None;
        }
        due
    }
}

/// Where a card is numbered, in order. Tokens are numbered on their own
/// ([`is_token`]), in the same order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Section {
    White,
    Blue,
    Black,
    Red,
    Green,
    /// Two or more colours: gold and hybrid cards.
    Multicolor,
    /// Colourless cards that aren't artifacts (Eldrazi, colourless spells).
    Colorless,
    /// Colourless artifacts; a coloured artifact goes with its colour.
    Artifact,
    /// Lands that aren't basic.
    Land,
    BasicLand,
}

impl Section {
    /// A basic land is [`Section::BasicLand`]. Otherwise an explicit
    /// `color` that names a frame decides; else lands are lands, and any
    /// other card goes by the colours of its front's mana cost (a split
    /// card's halves count together, so Fire // Ice is multicolour),
    /// hybrid symbols counting every colour in them.
    pub fn of(card: &Card) -> Section {
        let types = card.type_line.as_deref().unwrap_or("").to_ascii_lowercase();
        let land = types.contains("land");
        if land && types.contains("basic") {
            return Section::BasicLand;
        }
        if let Some((crate::frame_color::FrameColor { frame, colors, .. }, _)) =
            card.color.as_deref().and_then(crate::frame_color::FrameColor::parse_lenient)
        {
            // A coloured artifact goes with its colours.
            let frame = match colors.as_slice() {
                [one] if frame == Frame::Artifact => crate::frame_color::frame_of(*one),
                [_, _, ..] if frame == Frame::Artifact => Frame::Multicolor,
                _ => frame,
            };
            return match frame {
                Frame::White => Section::White,
                Frame::Blue => Section::Blue,
                Frame::Black => Section::Black,
                Frame::Red => Section::Red,
                Frame::Green => Section::Green,
                Frame::Multicolor => Section::Multicolor,
                Frame::Colorless => Section::Colorless,
                Frame::Artifact => Section::Artifact,
                Frame::Land => Section::Land,
            };
        }
        if land {
            return Section::Land;
        }
        let cost = match card.card_layout() {
            CardLayout::Split => card.colour_costs(),
            _ => card.mana_cost.clone().unwrap_or_default(),
        };
        match mana::colors(&cost).as_slice() {
            [] if types.contains("artifact") => Section::Artifact,
            [] => Section::Colorless,
            [one] => match one {
                mana::ManaColor::White => Section::White,
                mana::ManaColor::Blue => Section::Blue,
                mana::ManaColor::Black => Section::Black,
                mana::ManaColor::Red => Section::Red,
                mana::ManaColor::Green => Section::Green,
            },
            _ => Section::Multicolor,
        }
    }
}

/// A token: numbered `T1`, `T2`, … apart from the set's cards.
pub fn is_token(card: &Card) -> bool {
    card.card_layout() == CardLayout::Token
}

/// The collector numbers of `cards` (each with its file name), in their
/// order. Cards are numbered from `001` (more digits past 999 cards) by
/// [`Section`], then name (ignoring case, then exactly), then file name;
/// tokens `T1`, `T2`, … in the same order. A card's other faces (a back,
/// a melded card, an adventure) share its one number.
pub fn assign(cards: &[(&str, &Card)]) -> Vec<String> {
    let key = |ix: &usize| {
        let (file, card) = cards[*ix];
        (Section::of(card), card.name.to_lowercase(), card.name.clone(), file.to_string())
    };
    let (mut tokens, mut rest): (Vec<usize>, Vec<usize>) = (0..cards.len()).partition(|&ix| is_token(cards[ix].1));
    tokens.sort_by_cached_key(key);
    rest.sort_by_cached_key(key);
    let width = rest.len().to_string().len().max(3);
    let mut numbers = vec![String::new(); cards.len()];
    for (n, ix) in rest.into_iter().enumerate() {
        numbers[ix] = format!("{:0width$}", n + 1);
    }
    for (n, ix) in tokens.into_iter().enumerate() {
        numbers[ix] = format!("T{}", n + 1);
    }
    numbers
}

/// A card file's new text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rewrite {
    pub path: PathBuf,
    pub text: String,
}

/// What renumbering a set would do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Plan {
    /// A card file doesn't parse (it is being edited): wait for it.
    Unparsable(PathBuf),
    /// Every card already has its number.
    InOrder,
    /// These files' `collector_number` lines change; nothing else does.
    Rewrite(Vec<Rewrite>),
}

/// What renumbering the card files `texts` (path and text) would change.
pub fn plan_texts(texts: &[(PathBuf, String)]) -> Plan {
    let mut cards = Vec::with_capacity(texts.len());
    for (path, text) in texts {
        match Card::from_toml(text) {
            Ok(card) => cards.push(card),
            Err(_) => return Plan::Unparsable(path.clone()),
        }
    }
    let names: Vec<String> =
        texts.iter().map(|(path, _)| path.file_name().unwrap_or_default().to_string_lossy().into_owned()).collect();
    let keyed: Vec<(&str, &Card)> = names.iter().map(String::as_str).zip(&cards).collect();
    let rewrites: Vec<Rewrite> = assign(&keyed)
        .into_iter()
        .zip(texts.iter().zip(&cards))
        .filter(|(number, (_, card))| card.collector_number.as_deref() != Some(number.as_str()))
        .map(|(number, ((path, text), _))| Rewrite {
            path: path.clone(),
            text: files::set_string_field(text, "collector_number", &number),
        })
        .collect();
    if rewrites.is_empty() { Plan::InOrder } else { Plan::Rewrite(rewrites) }
}

/// [`plan_texts`] for the set at `root`, read from disk. A file that can't
/// be read counts as unparsable.
pub fn plan(root: &Path) -> Plan {
    match card_texts(root) {
        Ok(texts) => plan_texts(&texts),
        Err(path) => Plan::Unparsable(path),
    }
}

/// The set's card files with their texts, for [`plan_texts`] and
/// [`write`]; `Err` names a file that can't be read.
pub fn card_texts(root: &Path) -> Result<Vec<(PathBuf, String)>, PathBuf> {
    files::card_files(root)
        .into_iter()
        .map(|path| match std::fs::read_to_string(&path) {
            Ok(text) => Ok((path, text)),
            Err(_) => Err(path),
        })
        .collect()
}

/// What [`write`] did, by file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Written {
    pub written: Vec<PathBuf>,
    /// Changed since the plan was made: left as they are.
    pub skipped: Vec<PathBuf>,
    pub failed: Vec<(PathBuf, String)>,
}

/// Writes `rewrites`, planned from `texts` ([`plan_texts`]), each only if
/// its file still has the text it was planned from: a file written since
/// (an edit that came while the plan was made) keeps its edit, and is
/// skipped for the next renumbering to number.
pub fn write(rewrites: &[Rewrite], texts: &[(PathBuf, String)]) -> Written {
    let mut done = Written::default();
    for rewrite in rewrites {
        let planned = texts.iter().find(|(path, _)| *path == rewrite.path).map(|(_, text)| text);
        if std::fs::read_to_string(&rewrite.path).ok().as_ref() != planned {
            done.skipped.push(rewrite.path.clone());
            continue;
        }
        match files::atomic_write(&rewrite.path, &rewrite.text) {
            Ok(()) => done.written.push(rewrite.path.clone()),
            Err(err) => done.failed.push((rewrite.path.clone(), err.to_string())),
        }
    }
    done
}

/// Whether a change to `paths` can change the set's numbers: a card file
/// came, went or changed (or the card folder, or a subfolder of it, did).
pub fn is_relevant(root: &Path, paths: &[PathBuf]) -> bool {
    let cards_dir = crate::folders::cards_dir(root);
    paths.iter().any(|path| {
        *path == cards_dir || files::is_card_file(path) || (path.starts_with(&cards_dir) && path.extension().is_none())
    })
}

#[cfg(test)]
#[path = "numbering_tests.rs"]
mod tests;
