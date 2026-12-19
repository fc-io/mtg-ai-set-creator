//! `template.toml`: the template's manifest, as data. Documented in the
//! default's own `template.toml` and in `docs/templates.md`.

use serde::{Deserialize, Deserializer};

#[derive(Clone, Debug, Deserialize)]
pub struct Manifest {
    pub name: String,
    #[serde(default)]
    pub version: u32,
    /// The size a whole card's images are drawn for: 2× the layouts'.
    pub size: [u32; 2],
    pub layouts: Layouts,
    pub frames: Frames,
    pub layers: Vec<LayerSpec>,
    /// Frames drawn otherwise, by effect (`nyx`, `snow`, `devoid`:
    /// [`card::FrameEffect`]).
    #[serde(default)]
    pub effects: std::collections::BTreeMap<String, EffectSpec>,
    pub loyalty: LoyaltySpec,
    /// Marks and badges of cards with more faces.
    pub faces: FacesSpec,
    pub symbols: SymbolsSpec,
    pub set_symbol: SetSymbolSpec,
    pub text: TextStyles,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Layouts {
    pub regular: String,
    pub planeswalker: String,
    /// The shorter planeswalker frame, for planeswalkers whose text fits
    /// it ([`super::Template::layout_for`]).
    #[serde(default = "planeswalker_short")]
    pub planeswalker_short: String,
    pub token: String,
    pub saga: String,
    pub adventure: String,
    pub split: String,
    pub battle: String,
    pub transform: String,
    pub modal_dfc: String,
    pub flip: String,
    pub class: String,
    pub leveler: String,
    pub aftermath: String,
    pub aftermath_turned: String,
}

/// A manifest written before the shorter planeswalker frame: the default's.
fn planeswalker_short() -> String {
    "layouts/planeswalker_short.toml".into()
}

impl Layouts {
    /// The file of the layout of kind `name`.
    pub fn file(&self, name: &str) -> &str {
        match name {
            "planeswalker" => &self.planeswalker,
            "planeswalker_short" => &self.planeswalker_short,
            "token" => &self.token,
            "saga" => &self.saga,
            "adventure" => &self.adventure,
            "split" => &self.split,
            "battle" => &self.battle,
            "transform" => &self.transform,
            "modal_dfc" => &self.modal_dfc,
            "flip" => &self.flip,
            "class" => &self.class,
            "leveler" => &self.leveler,
            "aftermath" => &self.aftermath,
            "aftermath_turned" => &self.aftermath_turned,
            _ => &self.regular,
        }
    }
}

/// The manifest version this app writes: 2 added the layers of cards with
/// more faces, 3 a leveler's level bands and badges, 4 the M15 P/T box
/// (one colour on a hybrid, no pinline) and a leveler's level shade, 5
/// the frames as printed: the crown's border, the back's P/T notch, the
/// colour indicator and the holo stamp ([`Manifest::upgrade`]).
pub const VERSION: u32 = 5;

impl Manifest {
    /// Brings a set's manifest written for an older default up to
    /// [`VERSION`], since a set's `[[layers]]` replace the default's
    /// whole: from version 1, the default's `adventure`, `hint` and
    /// `defense` layers are added where the default has them (if the set
    /// has no layer of that name), the text box is left out on textless
    /// tokens (`when = "text"`), and the frame and border are nine-sliced
    /// as the default's are, for battles; from version 1 or 2, the
    /// default's `level_band` and `level_badge` layers are added the same
    /// way; from any older version, the `level_shade` layer, and the
    /// `pt` and `level_badge` layers drawn from the default's images (the
    /// set has no copy of its own, `own` says) take the default's whole:
    /// the new images' placing, one colour on a hybrid and no pinline;
    /// from any older version, the `crown_border`, `back_pt_notch`,
    /// `indicator`, `stamp_notch` and `stamp` layers are added. (Layers
    /// the set kept as an old default had them are the default's now:
    /// [`super::stock::strip`].)
    pub fn upgrade(&mut self, default: &Manifest, own: impl Fn(&str) -> bool) {
        if self.version >= VERSION {
            return;
        }
        let older: &[&str] = match self.version {
            ..2 => &["adventure", "hint", "defense", "level_band", "level_badge", "level_shade"],
            2 => &["level_band", "level_badge", "level_shade"],
            3 => &["level_shade"],
            _ => &[],
        };
        let printed = ["crown_border", "back_pt_notch", "indicator", "stamp_notch", "stamp"];
        for &name in older.iter().chain(&printed) {
            if self.layers.iter().any(|layer| layer.name == name) {
                continue;
            }
            let Some(at) = default.layers.iter().position(|layer| layer.name == name) else { continue };
            // After the layer the default has before it, else at the end.
            let after = default.layers[..at]
                .iter()
                .rev()
                .find_map(|before| self.layers.iter().position(|layer| layer.name == before.name));
            let ix = after.map_or(self.layers.len(), |ix| ix + 1);
            self.layers.insert(ix, default.layers[at].clone());
        }
        let older = self.version < 2;
        for layer in self.layers.iter_mut() {
            let Some(theirs) = default.layers.iter().find(|d| d.name == layer.name) else { continue };
            match layer.name.as_str() {
                "textbox" if older && layer.when == When::Always => layer.when = theirs.when,
                "frame" | "border" if older && layer.slice == [0.; 4] => layer.slice = theirs.slice,
                // The old default's P/T box and badge: the new images, so
                // their placing and colouring too.
                "pt" | "level_badge" if layer.file == theirs.file && !owns_any(layer, &own) => *layer = theirs.clone(),
                _ => {}
            }
        }
        self.version = VERSION;
    }
}

/// Whether a set has its own copy of `layer`'s image for any frame.
fn owns_any(layer: &LayerSpec, own: &impl Fn(&str) -> bool) -> bool {
    let Some(file) = layer.file.as_deref() else { return false };
    card::Frame::ALL.iter().any(|&frame| own(&file.replace("{frame}", crate::template::frame_key(frame))))
}

/// The images of the marks double-faced cards show by their name, and a
/// saga's chapter badge.
#[derive(Clone, Debug, Deserialize)]
pub struct FacesSpec {
    /// A transform card's front and back.
    pub sun: String,
    pub moon: String,
    /// A modal double-faced card's front and back.
    pub mdfc_front: String,
    pub mdfc_back: String,
    pub chapter: String,
    /// A class's level bar, nine-sliced.
    pub level: String,
    /// A saga's spine behind its chapter badges, nine-sliced down them.
    #[serde(default = "saga_spine")]
    pub saga_spine: String,
    /// A fuse card's fuse bar, nine-sliced.
    pub fuse: String,
    /// The brush before the artist's name in the collector line.
    #[serde(default = "brush")]
    pub brush: String,
    /// The bar between rules and flavor text, stretched across the text.
    #[serde(default = "flavor_bar")]
    pub flavor_bar: String,
    /// A transform or meld card's back, as real ones are: darker.
    pub night: NightSpec,
}

/// How a double-faced card's back is drawn: the layers drawn from other
/// images (`files`: the night-coloured plates, P/T box and text box, the
/// light hint banner; `mdfc`: a modal double-faced card's back's own),
/// any layer's brightness (1 as it is; older
/// templates darkened the back this way), and the title, type line and
/// P/T text's colour on the back's plates.
#[derive(Clone, Debug, Deserialize)]
pub struct NightSpec {
    pub text: Rgba,
    #[serde(default)]
    pub files: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    pub layers: std::collections::BTreeMap<String, f32>,
    /// A modal double-faced card's back's own images, over `files` (its
    /// text box lighter than a transform back's, as printed).
    #[serde(default)]
    pub mdfc: std::collections::BTreeMap<String, String>,
}

/// A frame effect: the layers drawn from other images (`files`, as a
/// back's are) or see-through (`opacity`, 0 to 1), and whether the art
/// fills the card under the frame.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct EffectSpec {
    #[serde(default)]
    pub files: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    pub opacity: std::collections::BTreeMap<String, f32>,
    #[serde(default)]
    pub full_art: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Frames {
    pub split_mask: String,
    /// Two colours one above the other (`vertical`); without it they meet
    /// across the middle eighth.
    #[serde(default = "vertical_mask")]
    pub vertical_mask: String,
}

fn saga_spine() -> String {
    "faces/saga-spine.png".into()
}

fn brush() -> String {
    "faces/brush.svg".into()
}

fn flavor_bar() -> String {
    "faces/flavor-bar.png".into()
}

fn land_symbol() -> String {
    "symbols/land/{color}.svg".into()
}

fn vertical_mask() -> String {
    "masks/vertical.png".into()
}

/// When a layer is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum When {
    #[default]
    Always,
    Bordered,
    Borderless,
    Legendary,
    /// Power and toughness, and no loyalty.
    Pt,
    Loyalty,
    /// A battle's defense.
    Defense,
    /// The layout has an adventure page.
    Adventure,
    /// The layout has a modal double-faced card's hint strip.
    Hint,
    /// The card has rules or flavor text, or its layout doesn't change
    /// without (all but tokens).
    Text,
    /// A rare or mythic card (its holo stamp), where the layout has a
    /// `stamp` box.
    Rare,
    /// A double-faced card's back with no mana cost (its colour
    /// indicator), where the layout has an `indicator` box.
    Indicator,
    /// A double-faced card's front whose back has power and toughness
    /// (the notch beside the back's P/T), where the layout has a
    /// `back_pt_notch` box.
    Backpt,
    /// A leveler: drawn on each level's band (`level_band`) or badge
    /// (`level_badge`) box, or over each band's badge and P/T box
    /// (`level_shade`).
    Leveler,
}

#[derive(Clone, Debug, Deserialize)]
pub struct LayerSpec {
    #[serde(default)]
    pub name: String,
    /// The image, with `{frame}` and `{border}` filled in per card.
    #[serde(default)]
    pub file: Option<String>,
    /// The card's art instead of a file.
    #[serde(default)]
    pub art: bool,
    /// The layout box the image is placed on; the whole card if none.
    #[serde(default, rename = "box")]
    pub area: Option<String>,
    /// How far the image reaches past the box: left, top, right, bottom.
    #[serde(default)]
    pub margin: [f32; 4],
    /// The image's edges that keep their size when it is stretched.
    #[serde(default)]
    pub slice: [f32; 4],
    #[serde(default)]
    pub when: When,
    /// Where the pinline is in the image (its alpha).
    #[serde(default)]
    pub pinline_mask: Option<String>,
    /// How strongly a land's colour shows over the land frame.
    #[serde(default)]
    pub land_tint: f32,
    /// On a coloured artifact, drawn from the artifact frame with the
    /// colours in its pinline. Left out: the `frame` and `window` layers.
    #[serde(default)]
    pub trim: Option<bool>,
    /// On a hybrid card, drawn in its last (right) colour alone, as
    /// printed hybrids draw their P/T box.
    #[serde(default)]
    pub one_color: bool,
    /// A plate: on a hybrid card (or a land of two colours) drawn from the
    /// `neutral` frame (the land's) with the colours in its pinline, as
    /// printed.
    #[serde(default)]
    pub neutral: bool,
    /// On a two-colour gold card, the colours' own images blended (not
    /// gold with their pinlines), as printed text boxes and crowns are.
    #[serde(default)]
    pub gold_split: bool,
    /// The colours' images when a gold card's are blended (`{frame}`),
    /// else `file`'s: a two-colour gold card's halves are lighter than one
    /// colour's text box, as printed (a hybrid's aren't).
    #[serde(default)]
    pub split_file: Option<String>,
}

impl LayerSpec {
    /// Whether a coloured artifact draws this layer as artifact trim.
    pub fn is_trim(&self) -> bool {
        self.trim.unwrap_or(matches!(self.name.as_str(), "frame" | "window"))
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct LoyaltySpec {
    pub plus: String,
    pub minus: String,
    pub zero: String,
    #[serde(default)]
    pub badge_margin: [f32; 4],
}

#[derive(Clone, Debug, Deserialize)]
pub struct SymbolsSpec {
    pub dir: String,
    /// A basic land's big symbol, `{color}` its letter in lower case.
    #[serde(default = "land_symbol")]
    pub land: String,
    #[serde(default)]
    pub small_below: f32,
    pub cost_shadow: Option<Shadow>,
    pub text_rim: Option<Rim>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Shadow {
    pub color: Rgba,
    pub offset: [f32; 2],
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Rim {
    pub color: Rgba,
    /// A share of the symbol's size.
    pub width: f32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct SetSymbolSpec {
    pub symbol: String,
    pub gem: String,
    pub rarity: RarityColors,
}

#[derive(Clone, Debug, Deserialize)]
pub struct RarityColors {
    pub common: RarityPaint,
    pub uncommon: RarityPaint,
    pub rare: RarityPaint,
    pub mythic: RarityPaint,
    pub special: RarityPaint,
}

/// A rarity's fill, a gradient from the symbol's top left to its bottom
/// right, and its outline.
#[derive(Clone, Debug, Deserialize)]
pub struct RarityPaint {
    pub fill: Vec<Rgba>,
    /// Where each fill colour is, 0 to 1; evenly spread if left out.
    #[serde(default)]
    pub stops: Vec<f32>,
    pub outline: Rgba,
}

#[derive(Clone, Debug, Deserialize)]
pub struct TextStyles {
    pub title: TextStyle,
    #[serde(rename = "type")]
    pub type_line: TextStyle,
    pub pt: TextStyle,
    pub loyalty: TextStyle,
    pub rules: TextStyle,
    pub rules_italic: TextStyle,
    pub collector: TextStyle,
    pub artist: TextStyle,
    pub prompt: TextStyle,
    pub back_pt: TextStyle,
    pub legal: TextStyle,
    pub hint: TextStyle,
    pub title_sc: TextStyle,
}

#[derive(Clone, Debug, Deserialize)]
pub struct TextStyle {
    pub font: String,
    #[serde(default = "normal_weight")]
    pub weight: u16,
    pub color: Rgba,
    #[serde(default)]
    pub on_light: Option<Rgba>,
    /// The colour on a dark plate (a black token's name).
    #[serde(default)]
    pub on_dark: Option<Rgba>,
    #[serde(default)]
    pub shadow: Option<Shadow>,
    /// Extra space after each letter, in ems; negative sets it tighter
    /// (to match a printed font's width).
    #[serde(default)]
    pub tracking: f32,
}

fn normal_weight() -> u16 {
    400
}

/// A colour: `#rrggbb` or `#rrggbbaa`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgba {
    pub rgb: u32,
    pub alpha: f32,
}

impl Rgba {
    pub fn parse(text: &str) -> Option<Rgba> {
        let hex = text.trim().strip_prefix('#')?;
        let value = u32::from_str_radix(hex, 16).ok()?;
        match hex.len() {
            6 => Some(Rgba { rgb: value, alpha: 1. }),
            8 => Some(Rgba { rgb: value >> 8, alpha: (value & 0xff) as f32 / 255. }),
            _ => None,
        }
    }
}

impl<'de> Deserialize<'de> for Rgba {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Rgba::parse(&text).ok_or_else(|| serde::de::Error::custom(format!("{text:?} isn't #rrggbb or #rrggbbaa")))
    }
}

/// `over` merged into `base`: tables key by key, anything else replaced.
pub fn merge(base: &mut toml::Table, over: toml::Table) {
    for (key, value) in over {
        match (base.get_mut(&key), value) {
            (Some(toml::Value::Table(base)), toml::Value::Table(over)) => merge(base, over),
            (_, value) => {
                base.insert(key, value);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_parse() {
        assert_eq!(Rgba::parse("#ff8000").unwrap().rgb, 0xff8000);
        let half = Rgba::parse("#00000080").unwrap();
        assert_eq!(half.rgb, 0);
        assert!((half.alpha - 0.5).abs() < 0.01);
        assert!(Rgba::parse("red").is_none());
    }

    #[test]
    fn merging_keeps_what_isnt_overridden() {
        let mut base: toml::Table = toml::from_str("a = 1\n[t]\nx = 1\ny = 2\n[[l]]\nn = 1\n[[l]]\nn = 2").unwrap();
        let over: toml::Table = toml::from_str("[t]\ny = 3\n[[l]]\nn = 9").unwrap();
        merge(&mut base, over);
        assert_eq!(base["a"].as_integer(), Some(1));
        assert_eq!(base["t"]["x"].as_integer(), Some(1));
        assert_eq!(base["t"]["y"].as_integer(), Some(3));
        assert_eq!(base["l"].as_array().unwrap().len(), 1);
    }
}
