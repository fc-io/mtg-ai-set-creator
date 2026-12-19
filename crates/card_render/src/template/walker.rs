//! Which of the two planeswalker frames a card gets, as printed: the
//! shorter one (`planeswalker_short`, more art) when its text fits there,
//! else the tall one (`planeswalker`).

use card::Card;

use super::Template;
use crate::layout::Layout;
use crate::text::{Face, fonts, paragraphs};

/// The most loyalty abilities the shorter frame is printed with: a
/// planeswalker with four gets the tall frame, whatever their length.
pub const SHORT_MAX_ABILITIES: usize = 3;

impl Template {
    /// The planeswalker frame for `card`: the shorter one when the card
    /// has at most [`SHORT_MAX_ABILITIES`] loyalty abilities and its rules
    /// and flavor text fit the shorter frame's box at that layout's
    /// `rules.min_size` or larger, in English and in every language the
    /// card has a translation for (so the frame doesn't change with the
    /// language drawn); else the tall one.
    pub(super) fn walker_layout(&self, card: &Card) -> &Layout {
        let short = self.layout_named("planeswalker_short");
        // A set's short layout with nowhere for the badges isn't one.
        if short.loyalty.is_some() && self.fits_short(card, short) { short } else { &self.planeswalker }
    }

    fn fits_short(&self, card: &Card, short: &Layout) -> bool {
        let english = (card.rules_text.as_deref().unwrap_or(""), card.flavor_text.as_deref().unwrap_or(""));
        let mut texts = vec![english];
        for translation in card.lang.values() {
            texts.push((
                translation.field("rules_text").unwrap_or(english.0),
                translation.field("flavor_text").unwrap_or(english.1),
            ));
        }
        let avoid = crate::render::rules_avoid(card, short);
        let mut key = blake3::Hasher::new();
        key.update(&[u8::from(avoid.is_some())]);
        for (rules, flavor) in &texts {
            key.update(rules.as_bytes()).update(&[0]).update(flavor.as_bytes()).update(&[0]);
        }
        let key = key.finalize();
        if let Some(&fits) = self.walker_fits.lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
            return fits;
        }
        let spec = &short.rules;
        let area = spec.text.inset(spec.padding);
        let mut fonts = fonts();
        fonts.use_template(self);
        let fits = texts.iter().all(|(rules, flavor)| {
            let paras = paragraphs(rules, flavor);
            paras.iter().filter(|para| para.loyalty.is_some()).count() <= SHORT_MAX_ABILITIES
                && fonts.layout_rules(&paras, area, avoid, spec, spec.min_size, Face::Rules).fits
        });
        self.walker_fits.lock().unwrap_or_else(|e| e.into_inner()).insert(key, fits);
        fits
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use card::{Card, SetMeta};

    use crate::{Layout, RenderOptions, Template, render};

    const JACE: &str = "+2: Look at the top card of target player's library. You may put that card on the bottom of that player's library.\n0: Draw three cards, then put two cards from your hand on top of your library in any order.\n−1: Return target creature to its owner's hand.\n−12: Exile all cards from target player's library, then that player shuffles their hand into their library.";
    const TEZZERET: &str = "+1: Untap up to two target artifacts.\n−X: Search your library for an artifact card with mana value X or less, put it onto the battlefield, then shuffle.\n−5: Artifacts you control become artifact creatures with base power and toughness 5/5 until end of turn.";

    fn walker(rules: &str) -> Card {
        let mut card =
            Card::from_toml("name='Walker'\ntype_line='Legendary Planeswalker — Walker'\nloyalty='4'").unwrap();
        card.rules_text = Some(rules.into());
        card
    }

    fn rune(rules: &str) -> Card {
        let mut card =
            Card::from_toml("name='Stone'\ntype_line='Rune'\nmana_cost='{R}'\ngalder=3\nlayout='planeswalker'")
                .unwrap();
        card.rules_text = Some(rules.into());
        card
    }

    #[test]
    fn short_text_gets_the_short_frame_and_long_or_four_abilities_the_tall_one() {
        let template = Template::builtin();
        let name = |card: &Card| template.layout_for(card).name.clone();
        assert_eq!(name(&walker(TEZZERET)), "planeswalker_short");
        assert_eq!(name(&walker("+1: Scry 1.\n−2: Draw a card.")), "planeswalker_short");
        // Four abilities: tall, as printed, even when short.
        assert_eq!(name(&walker(JACE)), "planeswalker");
        assert_eq!(name(&walker("+1: Scry 1.\n0: Draw.\n−1: Shock.\n−7: Win.")), "planeswalker");
        // Three abilities too long for the short box at its smallest size.
        let long = "This ability has a great deal of text that goes on and on about what it does. ".repeat(3);
        let wordy = format!("+1: {long}\n−2: {long}\n−8: {long}");
        assert_eq!(name(&walker(&wordy)), "planeswalker");
        // A rune with a layout = "planeswalker" frame: the same choice.
        let stone = rune(
            "Whenever a player removes a Galder counter from this Rune, they may exile the top card of their library and play it until the beginning of their next end step.\n−1: Whenever a source deals damage to this Rune, that source’s controller removes a Galder counter from this Rune.",
        );
        assert_eq!(name(&stone), "planeswalker_short");
        // A translation that doesn't fit makes every language tall, so the
        // frame doesn't change with the language drawn.
        let mut translated = stone.clone();
        translated.lang.entry("sv".into()).or_default().rules_text = Some(wordy.clone());
        assert_eq!(name(&translated), "planeswalker");
        // A card that isn't a planeswalker keeps its frame.
        assert_eq!(
            name(&Card::from_toml("name='Bear'\ntype_line='Creature'\npower='2'\ntoughness='2'").unwrap()),
            "m15"
        );
    }

    #[test]
    fn the_short_frame_sits_where_m15_has_its_type_line_and_keeps_the_tall_ones_bottom() {
        let (short, tall, m15) =
            (crate::layout::builtin_layout("planeswalker_short").unwrap(), Layout::planeswalker(), Layout::m15());
        let gained = short.type_line.plate.y - tall.type_line.plate.y;
        assert_eq!(gained, 72.);
        assert!((short.type_line.plate.y - m15.type_line.plate.y).abs() <= 4.);
        assert_eq!(short.set_symbol.center_y - tall.set_symbol.center_y, gained);
        assert_eq!(short.rules.panel.bottom(), tall.rules.panel.bottom());
        assert_eq!(short.frame_tab.unwrap().bottom(), tall.frame_tab.unwrap().bottom());
        assert_eq!(
            (short.art.window, short.loyalty.as_ref(), short.pt.plate),
            (tall.art.window, tall.loyalty.as_ref(), tall.pt.plate)
        );
        assert!(short.type_line.plate.bottom() <= short.rules.panel.y && short.rules.rows);
    }

    /// The set at `root` with art one flat colour and, with `tall`, a
    /// template whose shorter planeswalker frame is the tall one.
    fn set_with_art(root: &Path, tall: bool) -> Card {
        let art = image::RgbaImage::from_pixel(64, 64, image::Rgba([20, 220, 40, 255]));
        art.save(root.join("green.png")).unwrap();
        if tall {
            std::fs::create_dir_all(root.join("template")).unwrap();
            let manifest = "[layouts]\nplaneswalker_short = \"layouts/planeswalker.toml\"\n";
            std::fs::write(root.join("template/template.toml"), manifest).unwrap();
        }
        let mut card = rune("Whenever this Rune is dealt damage, scry 1.\n−1: Draw a card.");
        card.art = Some("green.png".into());
        card
    }

    #[test]
    fn the_short_frame_shows_art_where_the_tall_one_has_its_type_line() {
        let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (card, same) = (set_with_art(a.path(), false), set_with_art(b.path(), true));
        let (template_a, template_b) = (Template::for_set(a.path()), Template::for_set(b.path()));
        assert_eq!(template_a.layout_for(&card).name, "planeswalker_short");
        assert_eq!(template_b.layout_for(&same).name, "planeswalker");
        let draw =
            |card: &Card, root: &Path| render(card, &SetMeta::default(), root, &RenderOptions::default()).unwrap();
        let (short, tall) = (draw(&card, a.path()), draw(&same, b.path()));
        let green = |p: &image::Rgba<u8>| p[1] > 180 && p[0] < 80 && p[2] < 90;
        let tall_type = Layout::planeswalker().type_line.plate;
        let short_layout = template_a.layout_for(&card);
        let short_type = short_layout.type_line.plate;
        // Across the tall frame's type line: art on the short frame.
        for y in [tall_type.y + 8., tall_type.center_y(), tall_type.bottom() - 4.] {
            for x in [150., 372., 600.] {
                assert!(green(short.get_pixel(x as u32, y as u32)), "art at {x}, {y}");
                assert!(!green(tall.get_pixel(x as u32, y as u32)), "type plate at {x}, {y}");
            }
        }
        // The short frame's own type plate isn't art.
        assert!(!green(short.get_pixel(372, short_type.center_y() as u32)));
        // Above the tall type line the cards are the same, and so is the
        // loyalty shield at the bottom right.
        for (x, y, p) in short.enumerate_pixels() {
            if (y as f32) < tall_type.y - 12. {
                assert_eq!(p, tall.get_pixel(x, y), "at {x}, {y}");
            }
        }
        let shield = short_layout.shield().inset(10.);
        for y in shield.y as u32..shield.bottom() as u32 {
            for x in shield.x as u32..shield.right() as u32 {
                assert_eq!(short.get_pixel(x, y), tall.get_pixel(x, y), "shield at {x}, {y}");
            }
        }
        // The −1 badge on the frame's left edge, in the short box's last row.
        let badge_x = short_layout.loyalty.as_ref().unwrap().badge_x as u32;
        let dark = |y: u32| {
            let p = short.get_pixel(badge_x, y);
            p[0] < 70 && p[1] < 70 && p[2] < 70
        };
        let panel = short_layout.rules.panel;
        let lower = (panel.center_y() as u32..panel.bottom() as u32).filter(|&y| dark(y)).count();
        let upper = (panel.y as u32..panel.center_y() as u32).filter(|&y| dark(y)).count();
        assert!(lower > 30 && upper < 5, "badge rows: upper {upper}, lower {lower}");
    }
}
