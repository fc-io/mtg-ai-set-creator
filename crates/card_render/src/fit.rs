//! Whether a card's text fits its frame, without drawing a pixel: the
//! same shaping and fitting the renderer does ([`crate::text`]), for the
//! name, the type line and the rules and flavor text of each face drawn
//! on a frame of its own. The agent checks its changes with it
//! (`docs/agent.md`, "Checking the agent's changes"): text that only fits
//! below a readable size ([`readable`]) is too long, though the renderer
//! still squeezes it in down to the layout's `min_size` (a third of the
//! rules text's size, about 3 pt in print) and lets it run off below that.
//!
//! Split, flip, class and leveler cards and basic lands lay their text
//! out in their own ways; they aren't checked.

use std::path::Path;

use card::{Card, CardLayout, SetMeta};

use crate::Template;
use crate::layout::Layout;
use crate::text::{Face, Fonts, fonts, paragraphs};

/// Which text of a face doesn't fit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Name,
    TypeLine,
    /// The rules and flavor text, in the text box.
    Text,
}

impl Part {
    /// The card field to shorten.
    pub fn field(self) -> &'static str {
        match self {
            Part::Name => "name",
            Part::TypeLine => "type_line",
            Part::Text => "rules_text",
        }
    }
}

/// The share of a text's normal size it may shrink to and stay readable:
/// 0.6 makes the rules text's 38 px (about 9 pt in print) 23 px (5.5 pt).
pub const READABLE_SHARE: f32 = 0.6;

/// The smallest readable size of a text whose layout gives `size` and
/// `min_size`: [`READABLE_SHARE`] of `size`, and never below `min_size`.
pub fn readable(size: f32, min_size: f32) -> f32 {
    (size * READABLE_SHARE).max(min_size)
}

/// Text that doesn't fit at a readable size.
#[derive(Clone, Debug, PartialEq)]
pub struct Overflow {
    /// 0 the front, 1 the first `[[faces]]` table, …
    pub face: usize,
    /// The face's name, for a message.
    pub face_name: String,
    pub part: Part,
    /// The smallest readable size ([`readable`]), in canonical pixels.
    pub readable: f32,
}

impl Overflow {
    /// "The rules and flavor text don't fit the text box at a readable
    /// size", the face named for a later face.
    pub fn message(&self) -> String {
        let text = match self.part {
            Part::Name => "The name doesn't fit the title bar at a readable size",
            Part::TypeLine => "The type line doesn't fit at a readable size",
            Part::Text => "The rules and flavor text don't fit the text box at a readable size",
        };
        match self.face {
            0 => format!("{text}."),
            _ => format!("{}: {text}.", self.face_name.trim()),
        }
    }
}

/// What of `card` (of `set`, at `root`, drawn with the set's template)
/// doesn't fit at a readable size, in the set's language: nothing when it
/// all fits.
pub fn overflows(card: &Card, set: &SetMeta, root: &Path) -> Vec<Overflow> {
    overflows_with(card, set, &Template::for_set(root))
}

/// [`overflows`] with `template`.
pub fn overflows_with(card: &Card, set: &SetMeta, template: &Template) -> Vec<Overflow> {
    let card = &*set.bind(card);
    if card.card_image.is_some() {
        return Vec::new();
    }
    let card = &*card::lang::shown::with_shown_rules(card, set);
    let card = &*card::keywords::with_reminders(card, &set.keywords);
    let kind = card.card_layout();
    if matches!(kind, CardLayout::Split | CardLayout::Flip) {
        return Vec::new();
    }
    let mut fonts = fonts();
    fonts.use_template(template);
    let mut out = Vec::new();
    let faces = match kind {
        CardLayout::Transform | CardLayout::ModalDfc => card.face_count().max(1),
        _ => 1,
    };
    for ix in 0..faces {
        let Some(face) = card.face(ix).or_else(|| (ix == 0).then(|| card.clone())) else { continue };
        let layout = template.layout_for(&face);
        let overflow = |part, readable| Overflow { face: ix, face_name: face.name.clone(), part, readable };
        let title = readable(layout.title.size, layout.title.min_size);
        if !name_fits(&mut fonts, &face, set, layout, title) {
            out.push(overflow(Part::Name, title));
        }
        let type_line = readable(layout.type_line.size, layout.type_line.min_size);
        if !type_line_fits(&mut fonts, &face, set, layout, type_line) {
            out.push(overflow(Part::TypeLine, type_line));
        }
        let text = readable(layout.rules.size, layout.rules.min_size);
        if !text_fits(&mut fonts, &face, set, layout, text) {
            out.push(overflow(Part::Text, text));
        }
    }
    out
}

/// The name beside the mana cost, at `min` or larger.
fn name_fits(fonts: &mut Fonts, card: &Card, set: &SetMeta, layout: &Layout, min: f32) -> bool {
    let spec = &layout.cost;
    let n = card::mana::symbols(card.mana_cost.as_deref().unwrap_or("")).len() as f32;
    let title = &layout.title;
    let room = match n {
        0. => title.text.w,
        _ => spec.right - (n * spec.diameter + (n - 1.) * spec.gap) - 12. - title.text.x,
    };
    let name = crate::text::typographic(set.locale.name(card));
    let face = if title.small_caps { Face::TitleSc } else { Face::Title };
    fonts.fit_line(&name, face, title.size, min, room).width() <= room + 0.5
}

/// The type line left of the set symbol (at its widest), at `min` or larger.
fn type_line_fits(fonts: &mut Fonts, card: &Card, set: &SetMeta, layout: &Layout, min: f32) -> bool {
    let spec = &layout.type_line;
    let symbol = &layout.set_symbol;
    let room = symbol.right - symbol.max_width - 10. - spec.text.x;
    let shown = set.locale.type_line(card);
    let types = crate::text::typographic(&shown.replace(" - ", " — "));
    fonts.fit_line(&types, Face::Type, spec.size, min, room).width() <= room + 0.5
}

/// The rules and flavor text in the text box at `min` (fitting only gets
/// easier as the size goes down), as [`crate::render`] lays them out.
fn text_fits(fonts: &mut Fonts, card: &Card, set: &SetMeta, layout: &Layout, min: f32) -> bool {
    if crate::render::basic_land_symbol(card).is_some() || layout.class.is_some() || layout.leveler.is_some() {
        return true;
    }
    let rules = set.locale.rules(card);
    let mut paras = paragraphs(rules, set.locale.flavor(card));
    if layout.saga.is_some() {
        crate::faces::chapters(&mut paras, rules);
    }
    if paras.is_empty() {
        return true;
    }
    let spec = &layout.rules;
    let area = spec.text.inset(spec.padding);
    let avoid = crate::render::rules_avoid(card, layout);
    fonts.layout_rules(&paras, area, avoid, spec, min, Face::Rules).fits
}

#[cfg(test)]
mod tests {
    use card::{Card, SetMeta};

    use super::{Part, overflows_with};
    use crate::Template;

    fn card(toml: &str) -> Card {
        Card::from_toml(toml).unwrap()
    }

    #[test]
    fn text_that_needs_less_than_a_readable_size_overflows() {
        let template = Template::builtin();
        let set = SetMeta::default();
        let check = |card: &Card| overflows_with(card, &set, &template);
        let bear = card(
            "name = 'Bear'\nmana_cost = '{1}{G}'\ntype_line = 'Creature — Bear'\npower = '2'\ntoughness = '2'\nrules_text = 'Trample'\nflavor_text = 'It hugs.'",
        );
        assert!(check(&bear).is_empty(), "{:?}", check(&bear));

        // Text that shrinks (to 25.5 px of 38) but stays readable isn't a problem.
        let mut long = bear.clone();
        long.rules_text = Some("When this creature enters, draw two cards, then discard a card. ".repeat(10));
        assert!(check(&long).is_empty(), "{:?}", check(&long));

        // Too much to read: it would need 17.5 px, under 60% of the size
        // (the renderer would still draw it, down to 12 px).
        let mut wall = bear.clone();
        wall.rules_text = Some("When this creature enters, draw two cards, then discard a card. ".repeat(20));
        let found = check(&wall);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].part, Part::Text);
        assert_eq!(found[0].part.field(), "rules_text");
        assert!(found[0].readable > 20. && found[0].readable < 38., "{}", found[0].readable);
        assert!(
            found[0].message().starts_with("The rules and flavor text don't fit the text box at a readable size"),
            "{}",
            found[0].message()
        );

        // A name too long for the title bar beside its cost.
        let mut named = bear.clone();
        named.name = "Asmoranomardicadaistinaculdacar, the Unpronounceable Scion of the Endless Night".into();
        named.mana_cost = Some("{4}{G}{G}{W}{U}".into());
        assert_eq!(check(&named).iter().map(|o| o.part).collect::<Vec<_>>(), [Part::Name]);
    }

    #[test]
    fn a_back_face_is_checked_and_named() {
        let template = Template::builtin();
        let wall = "Whenever a creature you control attacks, draw a card, then discard a card. ".repeat(20);
        let toml = format!(
            "name = 'Day'\nlayout = 'transform'\ntype_line = 'Creature — Human'\npower = '1'\ntoughness = '1'\n\n\
             [[faces]]\nname = 'Night'\ntype_line = 'Creature — Werewolf'\npower = '3'\ntoughness = '3'\nrules_text = '{wall}'\n"
        );
        let found = overflows_with(&card(&toml), &SetMeta::default(), &template);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!((found[0].face, found[0].part), (1, Part::Text));
        assert!(found[0].message().starts_with("Night: "), "{}", found[0].message());
    }
}
