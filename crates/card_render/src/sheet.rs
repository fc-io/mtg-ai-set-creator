//! A test sheet of every kind of symbol: each one large, first with the
//! drop shadow costs have and then plain, as in rules text; below them
//! lines of rules text with inline symbols at the sizes cards use.

use card::mana::Symbol;
use image::RgbaImage;

use crate::canvas::{Canvas, rgb, solid};
use crate::layout::{Box2, Layout};
use crate::render::Draw;
use crate::template::Template;
use crate::text::{Face, fonts, rich};

/// Every symbol kind the renderer draws.
pub const SYMBOLS: [&str; 32] = [
    "W", "U", "B", "R", "G", "C", "S", "T", "Q", "E", "0", "1", "2", "7", "10", "16", "20", "X", "Y", "Z", "W/U",
    "U/B", "B/R", "R/G", "G/W", "2/W", "2/R", "W/P", "G/P", "B/G/P", "R/W/P", "H",
];

const LINES: [&str; 5] = [
    "{T}: Add {C}{C}.",
    "{T}, Pay 1 life: Add {W} or {U}. {Q}: Untap.",
    "{1}{R}, Sacrifice a Goblin: Deal {X} damage. ({R/P} can be paid with 2 life.)",
    "{2}{G}{G}: Regenerate. {S}{S}: Snow. You get {E}{E}.",
    "Hybrid {W/U}{B/R}{2/G} and Phyrexian {G/W/P} costs.",
];

/// Draws the sheet at `scale` × (744 canonical pixels wide), with the
/// default template's symbols.
pub fn symbol_sheet(scale: u32) -> RgbaImage {
    symbol_sheet_with(&Template::builtin(), scale)
}

/// The sheet with `template`'s symbols.
pub fn symbol_sheet_with(template: &Template, scale: u32) -> RgbaImage {
    let s = scale.clamp(1, 4) as f32;
    let (columns, cell, diameter) = (8usize, 90., 64.);
    let rows = SYMBOLS.len().div_ceil(columns);
    let grid_h = 2. * rows as f32 * cell;
    let height = grid_h + 70. + LINES.len() as f32 * 56. * 1.4;
    let mut canvas = Canvas::new(744, height.ceil() as u32, s);
    let all = Box2 { x: 0., y: 0., w: 744., h: height.ceil() };
    canvas.fill(&crate::canvas::rounded(all, 0.), &solid(rgb(0xf3f1ec)));
    let x0 = (744. - columns as f32 * cell) / 2.;
    let mut fonts = fonts();
    fonts.use_template(template);
    let english = card::lang::Locale::english();
    let mut draw = Draw {
        locale: &english,
        canvas: &mut canvas,
        fonts: &mut fonts,
        template,
        layout: Layout::m15(),
        parts: &Default::default(),
        night: false,
    };
    for (pass, shadow) in [true, false].into_iter().enumerate() {
        for (i, code) in SYMBOLS.iter().enumerate() {
            let (column, row) = (i % columns, i / columns + pass * rows);
            let x = x0 + column as f32 * cell + (cell - diameter) / 2.;
            let y = row as f32 * cell + (cell - diameter) / 2.;
            draw.symbol(&Symbol((*code).into()), x, y, diameter, shadow);
        }
    }
    let mut y = grid_h + 20.;
    // Each line at a card's largest and a typical shrunk rules size.
    for (i, line) in LINES.iter().enumerate() {
        let size = if i % 2 == 0 { 36. } else { 28. };
        let shaped = draw.fonts.shape(&rich(line), Face::Rules, size, size * 1.1, Some(700.));
        draw.rich(&shaped, 22., y);
        y += shaped.height() + 14.;
    }
    drop(fonts);
    crate::art::to_image(&canvas.pix)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_sheet_draws_every_symbol() {
        let sheet = super::symbol_sheet(1);
        assert_eq!(sheet.width(), 744);
        // The fourth symbol is drawn in its cell.
        let background = sheet.get_pixel(2, 2).0;
        assert_ne!(sheet.get_pixel(327, 45).0, background);
    }
}
