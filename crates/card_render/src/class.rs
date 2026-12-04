//! A class's text box: the first level's text at the top, then each
//! level after it under a bar with its cost and number, the lines
//! `{2}{G}: Level 2` in the rules text. The text is fitted at one size
//! for every level and the room left over shared between them.

use card::Card;
use resvg::tiny_skia::PathBuilder;

use crate::canvas::rgba;
use crate::layout::{Box2, Class};
use crate::render::Draw;
use crate::text::{Face, Para, RulesLayout, paragraphs};

/// `{2}{G}: Level 2` → (`{2}{G}`, `Level 2`).
pub fn level_line(line: &str) -> Option<(&str, &str)> {
    level_line_with(line, "Level")
}

/// [`level_line`] with `word` for Level as well (another language's:
/// `{2}{G}: Nivå 2`).
pub fn level_line_with<'a>(line: &'a str, word: &str) -> Option<(&'a str, &'a str)> {
    let (cost, level) = line.trim().split_once(':')?;
    let (cost, level) = (cost.trim(), level.trim());
    let word = word.trim();
    let number = level.strip_prefix("Level").or_else(|| level.strip_prefix(word).filter(|_| !word.is_empty()))?.trim();
    let is_cost = cost.starts_with('{') && cost.ends_with('}') && !card::mana::symbols(cost).is_empty();
    (is_cost && !number.is_empty() && number.chars().all(|ch| ch.is_ascii_digit())).then_some((cost, level))
}

/// The levels: the first's text, then each bar's cost and label with the
/// text under it.
fn levels(rules: &str, word: &str) -> Vec<(Option<(String, String)>, String)> {
    let mut levels = vec![(None, String::new())];
    for line in rules.lines() {
        if let Some((cost, label)) = level_line_with(line, word) {
            levels.push((Some((cost.to_string(), label.to_string())), String::new()));
        } else if let Some((_, text)) = levels.last_mut() {
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(line);
        }
    }
    levels
}

impl Draw<'_> {
    /// The class's levels in the text box, the flavor text after the last.
    pub(crate) fn class_rules(&mut self, card: &Card, spec: &Class) {
        let rules = self.layout.rules.clone();
        let area = rules.text.inset(rules.padding);
        let levels = levels(self.locale.rules(card), self.locale.text("class_level", "Level"));
        let last = levels.len() - 1;
        let flavor = self.locale.flavor(card);
        let paras: Vec<Vec<Para>> = levels
            .iter()
            .enumerate()
            .map(|(i, (_, text))| paragraphs(text, if i == last { flavor } else { "" }))
            .collect();
        let bars = levels.iter().filter(|(bar, _)| bar.is_some()).count() as f32;
        let room = area.h - bars * (spec.bar + 2. * spec.gap);
        let mut size = rules.size;
        let heights = loop {
            let heights: Vec<f32> = paras.iter().map(|p| self.height(p, area, &rules, size)).collect();
            if heights.iter().sum::<f32>() <= room || size <= rules.min_size {
                break heights;
            }
            size -= 0.5;
        };
        let extra = ((room - heights.iter().sum::<f32>()) / levels.len() as f32).max(0.);
        let panel = rules.panel;
        let mut y = area.y;
        for (((bar, _), paras), h) in levels.iter().zip(&paras).zip(&heights) {
            if let Some((cost, label)) = bar {
                let b = Box2 { x: panel.x, y: y + spec.gap, w: panel.w, h: spec.bar };
                self.level_bar(b, cost, label, spec);
                y += spec.bar + 2. * spec.gap;
            }
            let band = Box2 { y, h: h + extra, ..area };
            let laid = self.fonts.layout_rules(paras, band, None, &rules, size, Face::Rules);
            self.draw_laid(&laid, band);
            y += h + extra;
        }
    }

    /// How tall `paras` are at `size` in `area`'s width.
    pub(crate) fn height(&mut self, paras: &[Para], area: Box2, rules: &crate::layout::Rules, size: f32) -> f32 {
        if paras.is_empty() {
            return 0.;
        }
        let laid = self.fonts.layout_rules(paras, Box2 { h: 0., ..area }, None, rules, size, Face::Rules);
        laid.paras.iter().map(|(text, _, _, y)| y + text.height() - area.y).fold(0., f32::max)
    }

    pub(crate) fn draw_laid(&mut self, laid: &RulesLayout, band: Box2) {
        for (shaped, _, x, y) in &laid.paras {
            self.rich(shaped, *x, *y);
        }
        if let Some(y) = laid.rule_y {
            let mut p = PathBuilder::new();
            p.move_to(band.x + 24., y);
            p.line_to(band.right() - 24., y);
            if let Some(path) = p.finish() {
                self.canvas.stroke(&path, rgba(0x000000, 0.45), 1.5);
            }
        }
    }

    /// A level bar: the template's bar image, the cost at the left and
    /// `Level 2` at the right.
    fn level_bar(&mut self, b: Box2, cost: &str, label: &str, spec: &Class) {
        let rel = self.template.manifest.faces.level.clone();
        match self.template.place(&rel, b, [22.; 4], self.canvas.s) {
            Some(placed) => crate::compose::blit(self.canvas, &placed, 1.),
            None => self.template.warn(format!("no {rel}")),
        }
        // The cost with its colon, as printed, and `Level 2` in bold.
        let spans = crate::text::rich(&format!("{cost}:"));
        let shaped = self.fonts.shape_scaled(&spans, Face::Rules, spec.text, spec.text, None, 1.0);
        let top = b.center_y() + 3. - shaped.height() / 2.;
        self.rich(&shaped, b.x + 10., top);
        let x = b.x + 10. + shaped.width();
        let room = b.right() - 10. - x - 10.;
        let text = self.fonts.fit_line(label, Face::Type, spec.text, 12., room);
        self.line(Face::Type, &text, b.right() - 10. - text.width(), Box2 { y: b.y + 3., ..b });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_level_lines() {
        assert_eq!(level_line("{2}{G}: Level 2"), Some(("{2}{G}", "Level 2")));
        assert_eq!(level_line("{T}: Add {G}."), None);
        assert_eq!(level_line("Level up {2}"), None);
        assert_eq!(level_line_with("{2}{G}: Nivå 2", "Nivå"), Some(("{2}{G}", "Nivå 2")));
        let levels = levels("(Reminder.)\nGain 1 life.\n{2}{G}: Level 2\nDraw.\n{4}{G}: Level 3\nWin.", "Level");
        assert_eq!(levels.len(), 3);
        assert_eq!(levels[0].1, "(Reminder.)\nGain 1 life.");
        assert_eq!(levels[2].0.as_ref().unwrap().1, "Level 3");
    }
}
