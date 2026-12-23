//! The layout spec: where every part of a frame goes, in canonical pixels
//! (744 × 1039). Layouts are data, `layouts/<name>.toml` in a template.

use std::sync::LazyLock;

use serde::Deserialize;

/// `[x, y, width, height]` in canonical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(from = "[f32; 4]")]
pub struct Box2 {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl From<[f32; 4]> for Box2 {
    fn from([x, y, w, h]: [f32; 4]) -> Self {
        Box2 { x, y, w, h }
    }
}

impl Box2 {
    pub fn right(&self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    pub fn center_y(&self) -> f32 {
        self.y + self.h / 2.
    }

    /// The box shrunk by `by` on every side.
    pub fn inset(&self, by: f32) -> Box2 {
        Box2 { x: self.x + by, y: self.y + by, w: self.w - 2. * by, h: self.h - 2. * by }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Layout {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub corner_radius: f32,
    pub frame: Box2,
    pub frame_radius: f32,
    /// The frame's corners, top left, top right, bottom right and bottom
    /// left, where they aren't all `frame_radius`.
    #[serde(default)]
    pub frame_corners: Option<[f32; 4]>,
    /// A box joined to the frame below it: the text box with its edge,
    /// standing on the border where the frame's bottom corners curve in,
    /// as on printed M15 cards.
    #[serde(default)]
    pub frame_tab: Option<Box2>,
    /// This layout's own images for template layers, by layer name (a
    /// battle's border, with its hole the battle's frame).
    #[serde(default)]
    pub layer_files: std::collections::BTreeMap<String, String>,
    pub title: Line,
    pub cost: Cost,
    pub art: Art,
    pub type_line: Line,
    pub set_symbol: SetSymbol,
    pub rules: Rules,
    pub pt: Pt,
    /// Planeswalkers: where the loyalty badges and shield go.
    #[serde(default)]
    pub loyalty: Option<Loyalty>,
    pub collector: Collector,
    /// Double-faced cards: the mark by the name (the front's, and the
    /// back's where `face_icon_back` doesn't move it).
    #[serde(default)]
    pub face_icon: Option<Box2>,
    /// The back's mark, at the title plate's right end (the title then
    /// starts where a regular card's does).
    #[serde(default)]
    pub face_icon_back: Option<Box2>,
    /// A costless back's color indicator, left of the type line (which
    /// then starts after it).
    #[serde(default)]
    pub indicator: Option<Box2>,
    /// The notch in the text box's band beside the back's P/T.
    #[serde(default)]
    pub back_pt_notch: Option<Box2>,
    /// Modal double-faced cards: the strip naming the other side.
    #[serde(default)]
    pub hint: Option<Hint>,
    /// Sagas: the chapter badges down the left.
    #[serde(default)]
    pub saga: Option<Saga>,
    /// Adventurers: the adventure's book page in the text box.
    #[serde(default)]
    pub adventure: Option<Adventure>,
    /// Battles: the defense shield.
    #[serde(default)]
    pub defense: Option<Box2>,
    /// Rares and mythics: the holo stamp at the bottom of the text box.
    #[serde(default)]
    pub stamp: Option<Box2>,
    /// Double-faced cards' fronts: the back's P/T, right-aligned in the
    /// box's text.
    #[serde(default)]
    pub back_pt: Option<BackPt>,
    /// Tokens with no rules text: the art runs down to the type line.
    #[serde(default)]
    pub textless: Option<Textless>,
    /// Classes: the level bars in the text box.
    #[serde(default)]
    pub class: Option<Class>,
    /// Levelers: the level badges and per-band P/T boxes.
    #[serde(default)]
    pub leveler: Option<Leveler>,
    /// Split and aftermath cards: where the halves go on the whole card,
    /// which shares one border and collector line.
    #[serde(default)]
    pub halves: Option<Halves>,
}

/// A class's level bar: `{2}{G}` at the left, `Level 2` at the right.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Class {
    /// The bar's height.
    pub bar: f32,
    pub cost_diameter: f32,
    /// The `Level 2` text's size.
    pub text: f32,
    /// Space above and below a bar.
    pub gap: f32,
}

/// A leveler's level bands: the badge at the left (its box's left edge
/// and size, centered in the band), `LEVEL` and `2-6` on it, where a level
/// band's text starts, the space before each band's P/T box and how tall
/// the bands are.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Leveler {
    pub badge_x: f32,
    pub badge_size: [f32; 2],
    /// The `LEVEL` text's size, and the `2-6` text's.
    pub badge_label: f32,
    pub badge_text: f32,
    /// Where `LEVEL` and `2-6` are centered across, and their baselines
    /// below the band's middle (above it if negative).
    #[serde(default = "badge_text_x")]
    pub badge_text_x: f32,
    #[serde(default = "label_baseline")]
    pub label_baseline: f32,
    #[serde(default = "text_baseline")]
    pub text_baseline: f32,
    pub text_x: f32,
    pub pt_gap: f32,
    /// The bands' heights on a card with two levels: the card's own text,
    /// a level and the last level. Other cards share the text box in the
    /// same proportions (each level as the first of two, the last as the
    /// last); a band whose text doesn't fit gets more.
    #[serde(default = "band_heights")]
    pub bands: [f32; 3],
    /// The smallest text size the bands keep those proportions down to;
    /// a card whose text needs smaller shares the text box by need.
    #[serde(default = "fixed_min")]
    pub fixed_min: f32,
}

fn fixed_min() -> f32 {
    30.
}

fn badge_text_x() -> f32 {
    83.
}

fn label_baseline() -> f32 {
    -9.5
}

fn text_baseline() -> f32 {
    19.5
}

fn band_heights() -> [f32; 3] {
    [95., 100., 109.]
}

impl Leveler {
    /// The badge on `band`: at `badge_x`, centered in it.
    pub fn badge(&self, band: Box2) -> Box2 {
        let [w, h] = self.badge_size;
        Box2 { x: self.badge_x, y: band.center_y() - h / 2., w, h }
    }

    /// The shading over the P/T box and badge on `band`: the band across
    /// the whole frame, `frame` (the badge and P/T box reach past the text
    /// box).
    pub fn shade(&self, band: Box2, frame: Box2) -> Box2 {
        Box2 { x: frame.x, w: frame.w, ..band }
    }
}

/// The whole card a split or aftermath card's halves are put on (a split
/// card's sideways, 1039 × 744; an aftermath's upright): each half's
/// frame (inside its border, drawn on its own layout) fitted into
/// `first` and `second`, one collector line, and a fuse card's fuse bar.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Halves {
    pub width: u32,
    pub height: u32,
    pub first: Box2,
    pub second: Box2,
    /// The second half turned a quarter to the right, so it's read by
    /// turning the card to the left (an aftermath).
    #[serde(default)]
    pub turned: bool,
    /// On the upright (portrait) card.
    pub collector: Collector,
    /// A fuse card's bar; the halves end above it.
    #[serde(default)]
    pub fuse: Option<Line>,
}

/// A one-line text on a plate: the title and the type line.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Line {
    pub plate: Box2,
    pub text: Box2,
    pub size: f32,
    pub min_size: f32,
    /// Centered in `text`, not from its left (a token's name).
    #[serde(default)]
    pub center: bool,
    /// In the `title_sc` text style's small caps (a token's name).
    #[serde(default)]
    pub small_caps: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Cost {
    /// Where the last symbol ends.
    pub right: f32,
    pub center_y: f32,
    pub diameter: f32,
    pub gap: f32,
    /// The drop shadow's offset.
    pub shadow: [f32; 2],
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Art {
    pub window: Box2,
    pub borderless: Box2,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct SetSymbol {
    pub right: f32,
    pub center_y: f32,
    pub height: f32,
    pub max_width: f32,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Rules {
    /// The light panel the text sits on.
    pub panel: Box2,
    pub text: Box2,
    pub padding: f32,
    pub size: f32,
    pub min_size: f32,
    /// Line height, in ems.
    pub line_height: f32,
    /// Space between paragraphs, in ems.
    pub paragraph_gap: f32,
    /// Space between the rules and the flavor text (with the rule in its
    /// middle), in ems.
    pub flavor_gap: f32,
    pub loyalty_indent: f32,
    /// One row per paragraph, the rows sharing the box's height (and
    /// shaded in turn), instead of the text centered as a block.
    #[serde(default)]
    pub rows: bool,
    /// Each line centered (a token's text, as printed).
    #[serde(default)]
    pub center: bool,
    /// The reminder text before abilities with a badge (a saga's): how
    /// far left of the text it starts (negative: over the badges' column)
    /// and the space above and below it, as printed.
    #[serde(default)]
    pub lead_indent: f32,
    #[serde(default)]
    pub lead_pad: f32,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Pt {
    pub plate: Box2,
    pub text: Box2,
    pub size: f32,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct BackPt {
    pub text: Box2,
    pub size: f32,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Loyalty {
    /// The center x of the ability cost badges.
    pub badge_x: f32,
    pub badge_size: [f32; 2],
    /// The cost's text size.
    pub badge_text: f32,
    /// The starting loyalty's shield.
    pub shield: Box2,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Collector {
    #[serde(rename = "box")]
    pub area: Box2,
    pub size: f32,
    /// On a landscape layout (a battle): the box is on the card turned
    /// upright, and the line is drawn after turning it, along the
    /// portrait card's bottom as printed.
    #[serde(default)]
    pub upright: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Hint {
    pub plate: Box2,
    pub text: Box2,
    pub size: f32,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Saga {
    /// The center x of the chapter badges.
    pub badge_x: f32,
    pub badge_size: [f32; 2],
    pub badge_text: f32,
    /// Between the badges of a chapter with several (`I, II —`).
    #[serde(default = "badge_gap")]
    pub badge_gap: f32,
}

fn badge_gap() -> f32 {
    4.
}

/// The adventure's half of the text box: a page with its own title (and
/// cost), type line and text.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Adventure {
    pub page: Box2,
    pub title: Line,
    pub cost: Cost,
    pub type_line: Line,
    pub rules: Rules,
}

/// What changes on a token with no rules text.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Textless {
    pub art: Box2,
    pub type_line: Line,
    pub set_symbol_center_y: f32,
    /// The empty text box left under the type line, if one is drawn (a
    /// printed token's strip of see-through box beside its P/T).
    #[serde(default)]
    pub panel: Option<Box2>,
}

fn builtin(rel: &str) -> Layout {
    let bytes = crate::template::builtin_file(rel).expect("the default template has its layouts");
    let text = std::str::from_utf8(bytes).expect("layouts are text");
    toml::from_str(text).unwrap_or_else(|err| panic!("{rel} parses: {err}"))
}

static M15: LazyLock<Layout> = LazyLock::new(|| builtin("layouts/m15.toml"));
static PLANESWALKER: LazyLock<Layout> = LazyLock::new(|| builtin("layouts/planeswalker.toml"));

/// The default template's layout `name` (`m15`, `token`, `battle`, …):
/// `layouts/<name>.toml`.
pub fn builtin_layout(name: &str) -> Option<Layout> {
    let bytes = crate::template::builtin_file(&format!("layouts/{name}.toml"))?;
    toml::from_str(std::str::from_utf8(bytes).ok()?).ok()
}

impl Layout {
    /// The frame's corner radii: top left, top right, bottom right,
    /// bottom left.
    pub fn corners(&self) -> [f32; 4] {
        self.frame_corners.unwrap_or([self.frame_radius; 4])
    }

    /// The box round the frame and its tab.
    pub fn frame_bounds(&self) -> Box2 {
        let Some(tab) = self.frame_tab else { return self.frame };
        let f = self.frame;
        let (x, y) = (f.x.min(tab.x), f.y.min(tab.y));
        Box2 { x, y, w: f.right().max(tab.right()) - x, h: f.bottom().max(tab.bottom()) - y }
    }

    /// Whether the card is drawn sideways (a battle).
    pub fn landscape(&self) -> bool {
        self.width > self.height
    }

    /// This layout as it is for a card with no rules text, if it changes
    /// then (a token's).
    pub fn without_text(&self) -> Option<Layout> {
        let t = self.textless.as_ref()?;
        let mut layout = self.clone();
        layout.art.window = t.art;
        layout.type_line = t.type_line.clone();
        layout.set_symbol.center_y = t.set_symbol_center_y;
        if let Some(panel) = t.panel {
            layout.rules.panel = panel;
        }
        // Kept, so the text box layer (`when = "text"`) is left out
        // unless it has a panel.
        Some(layout)
    }
}

impl Layout {
    /// The default template's M15 regular frame. A set's template can
    /// change it: [`crate::Template::layout_for`].
    pub fn m15() -> &'static Layout {
        &M15
    }

    /// The default template's M15 planeswalker frame.
    pub fn planeswalker() -> &'static Layout {
        &PLANESWALKER
    }

    /// The default template's layout to draw `card` with when `self` was
    /// asked for: the planeswalker frame for planeswalkers drawn with the
    /// M15 frame. A set's own: [`crate::Template::layout_for`].
    pub fn for_card(&'static self, card: &card::Card) -> &'static Layout {
        if self.name == "m15"
            && (card.card_layout() == card::CardLayout::Planeswalker || Self::defaults_to_planeswalker(card))
        {
            Layout::planeswalker()
        } else {
            self
        }
    }

    pub(crate) fn defaults_to_planeswalker(card: &card::Card) -> bool {
        card.type_line.as_deref().unwrap_or("").to_ascii_lowercase().contains("planeswalker")
            || card.definition(0).is_some_and(|d| d.layout == card::card_types::Layout::Planeswalker)
    }

    /// The box a template layer names: `card`, `art`, `title`, `type`,
    /// `rules`, `pt`, `shield`, and where the layout has them `face_icon`,
    /// `hint`, `defense`, `adventure` and a leveler's `level_band`,
    /// `level_badge` and `level_shade`.
    pub fn named_box(&self, name: &str) -> Option<Box2> {
        let card = Box2 { x: 0., y: 0., w: self.width as f32, h: self.height as f32 };
        Some(match name {
            "card" => card,
            "art" => self.art.window,
            "title" => self.title.plate,
            "type" => self.type_line.plate,
            "rules" => self.rules.panel,
            "pt" => self.pt.plate,
            "shield" => self.shield(),
            "face_icon" => self.face_icon?,
            "hint" => self.hint.as_ref()?.plate,
            "defense" => self.defense?,
            "stamp" => self.stamp?,
            "indicator" => self.indicator?,
            "back_pt_notch" => self.back_pt_notch?,
            "adventure" => self.adventure.as_ref()?.page,
            // A leveler's: the text box, and the badge centered in it at
            // its left; drawn on each level's band in its place.
            "level_band" => self.leveler.as_ref().map(|_| self.rules.panel)?,
            "level_badge" => self.leveler.as_ref()?.badge(self.rules.panel),
            "level_shade" => self.leveler.as_ref()?.shade(self.rules.panel, self.frame),
            _ => return None,
        })
    }

    /// Where the loyalty shield goes: the layout's, or over the P/T box.
    pub fn shield(&self) -> Box2 {
        match &self.loyalty {
            Some(loyalty) => loyalty.shield,
            None => Box2 { x: self.pt.plate.x + self.pt.plate.w / 2. - 42., y: self.pt.plate.y, w: 96., h: 80. },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn m15_parses_and_fits_the_card() {
        let m15 = Layout::m15();
        assert_eq!((m15.width, m15.height), (744, 1039));
        assert!((m15.corner_radius - 0.05 * 744.).abs() < 0.01);
        for b in [m15.title.text, m15.art.window, m15.type_line.text, m15.rules.text, m15.pt.plate] {
            assert!(b.x >= 0. && b.right() <= 744. && b.bottom() <= 1039., "{b:?}");
        }
        // Top to bottom: title, art, type line, rules.
        assert!(m15.title.text.bottom() <= m15.art.window.y);
        assert!(m15.art.window.bottom() <= m15.type_line.text.y);
        assert!(m15.type_line.text.bottom() <= m15.rules.text.y);
    }

    #[test]
    fn planeswalkers_get_their_own_layout() {
        let pw = Layout::planeswalker();
        assert!(pw.loyalty.is_some() && pw.rules.rows);
        // The art runs down behind the see-through ability box.
        assert!(pw.art.window.bottom() >= pw.rules.panel.bottom() - 20.);
        assert!(pw.type_line.plate.bottom() <= pw.rules.panel.y);
        assert!(pw.rules.panel.h > Layout::m15().rules.panel.h + 50.);
        assert_eq!(pw.named_box("shield"), Some(pw.loyalty.as_ref().unwrap().shield));
        assert_eq!(Layout::m15().named_box("rules"), Some(Layout::m15().rules.panel));
    }
}
