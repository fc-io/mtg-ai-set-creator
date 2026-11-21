//! What a set aims for: its size, rarities, colour balance, mana curve at
//! common and creature share (`[targets]` in `set.toml`), and its draft
//! archetypes (`[[archetypes]]`). [`Targets::resolve`] fills in defaults:
//! a play-booster-ish 101 C / 80 U / 60 R / 20 M split scaled to the size,
//! even colours and a common curve peaking at two and three. See
//! `docs/set-format.md`.

use serde::{Deserialize, Serialize};

use crate::mana::{self, ManaColor};
use crate::stats::{CURVE_MAX, ColorGroup};

/// `[targets]` as `set.toml` holds it. Every field may be left out; fields
/// this version doesn't know are kept.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Targets {
    /// How many cards the set has when done.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u32>,
    /// Cards per rarity; left out, 101 / 80 / 60 / 20 scaled to `size`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rarities: Option<RarityTargets>,
    /// Relative weights per colour group; left out, mono colours 17 each,
    /// multicolor 10, colorless 5.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colors: Option<ColorTargets>,
    /// The share of creatures among commons, 0 to 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub creature_share: Option<f32>,
    /// The mana curve of each colour's commons, as relative weights per
    /// mana value 0 to 6+.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curve: Option<CurveTargets>,
    #[serde(flatten)]
    pub extra: toml::Table,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RarityTargets {
    #[serde(default)]
    pub common: u32,
    #[serde(default)]
    pub uncommon: u32,
    #[serde(default)]
    pub rare: u32,
    #[serde(default)]
    pub mythic: u32,
    #[serde(flatten)]
    pub extra: toml::Table,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ColorTargets {
    #[serde(default)]
    pub white: f32,
    #[serde(default)]
    pub blue: f32,
    #[serde(default)]
    pub black: f32,
    #[serde(default)]
    pub red: f32,
    #[serde(default)]
    pub green: f32,
    #[serde(default)]
    pub multicolor: f32,
    #[serde(default)]
    pub colorless: f32,
    #[serde(flatten)]
    pub extra: toml::Table,
}

/// `[targets.curve]`: `default` for every colour, a colour's own list
/// (`red = [...]`) instead where given.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CurveTargets {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<Vec<f32>>,
    #[serde(flatten)]
    pub colors: toml::Table,
}

/// `[[archetypes]]`: a two-colour draft archetype.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Archetype {
    /// Two colour letters, `WU`.
    pub pair: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(flatten)]
    pub extra: toml::Table,
}

impl Archetype {
    /// The pair's colours in WUBRG order; `None` unless exactly two.
    pub fn colors(&self) -> Option<[ManaColor; 2]> {
        pair_colors(&self.pair)
    }
}

/// `"GW"` → `[White, Green]`; `None` unless two different colours.
pub fn pair_colors(pair: &str) -> Option<[ManaColor; 2]> {
    let braced: String = pair.trim().chars().map(|ch| format!("{{{ch}}}")).collect();
    match mana::colors(&braced).as_slice() {
        [a, b] if pair.trim().chars().count() == 2 => Some([*a, *b]),
        _ => None,
    }
}

/// The ten pairs, allies then enemies, as Wizards lists them.
pub const PAIRS: [&str; 10] = ["WU", "UB", "BR", "RG", "GW", "WB", "UR", "BG", "RW", "GU"];

/// The play-booster split the rarity default scales: C / U / R / M.
pub const DEFAULT_RARITIES: [u32; 4] = [101, 80, 60, 20];
const DEFAULT_COLORS: [f32; 7] = [17., 17., 17., 17., 17., 10., 5.];
const DEFAULT_CURVE: [f32; CURVE_MAX] = [0., 2., 5., 5., 4., 2., 1.];
const DEFAULT_CREATURE_SHARE: f32 = 0.6;

/// The targets with every default filled in, as counts.
#[derive(Clone, Debug, PartialEq)]
pub struct Resolved {
    pub size: u32,
    /// Common, uncommon, rare, mythic.
    pub rarities: [u32; 4],
    /// Cards per [`ColorGroup::ALL`], summing to `size`.
    pub colors: [u32; 7],
    /// Each colour group's share of the set, summing to 1.
    pub color_shares: [f32; 7],
    pub creature_share: f32,
    /// Commons per mana value 0 to 6+, for each mono colour (WUBRG).
    pub common_curve: [[u32; CURVE_MAX]; 5],
}

impl Targets {
    /// The targets as counts; `fallback_size` (the set's card count) when
    /// no size is given.
    pub fn resolve(&self, fallback_size: u32) -> Resolved {
        let rarities = match &self.rarities {
            Some(r) => [r.common, r.uncommon, r.rare, r.mythic],
            None => scale(&DEFAULT_RARITIES.map(|n| n as f32), self.size.unwrap_or(fallback_size)),
        };
        let size = self.size.unwrap_or_else(|| {
            if self.rarities.is_some() { rarities.iter().sum() } else { fallback_size }
        });
        let weights = match &self.colors {
            Some(c) => [c.white, c.blue, c.black, c.red, c.green, c.multicolor, c.colorless],
            None => DEFAULT_COLORS,
        };
        let total: f32 = weights.iter().sum();
        let color_shares = if total > 0. { weights.map(|w| w / total) } else { [0.; 7] };
        let colors = scale(&weights, size);
        let mut common_curve = [[0; CURVE_MAX]; 5];
        for (ix, curve) in common_curve.iter_mut().enumerate() {
            let commons = (rarities[0] as f32 * color_shares[ix]).round() as u32;
            let weights = self.curve_weights(ColorGroup::ALL[ix]);
            *curve = scale(&weights, commons);
        }
        Resolved {
            size,
            rarities,
            colors,
            color_shares,
            creature_share: self.creature_share.unwrap_or(DEFAULT_CREATURE_SHARE).clamp(0., 1.),
            common_curve,
        }
    }

    fn curve_weights(&self, group: ColorGroup) -> Vec<f32> {
        let name = format!("{group:?}").to_lowercase();
        let custom = self.curve.as_ref().and_then(|curve| {
            let own = curve.colors.get(&name).and_then(|value| {
                value
                    .as_array()?
                    .iter()
                    .map(|v| v.as_float().or_else(|| v.as_integer().map(|i| i as f64)).map(|f| f as f32))
                    .collect::<Option<Vec<f32>>>()
            });
            own.or_else(|| curve.default.clone())
        });
        let mut weights = custom.unwrap_or_else(|| DEFAULT_CURVE.to_vec());
        // Longer lists fold into the last column; shorter ones pad with 0.
        let extra: f32 = weights.iter().skip(CURVE_MAX).sum();
        weights.resize(CURVE_MAX, 0.);
        weights[CURVE_MAX - 1] += extra;
        weights
    }
}

/// `total` split by `weights`, rounded so the parts add up to `total`
/// (largest remainders first).
pub fn scale<const N: usize>(weights: &[f32], total: u32) -> [u32; N] {
    let mut out = [0u32; N];
    let sum: f32 = weights.iter().take(N).sum();
    if sum <= 0. {
        return out;
    }
    let exact: Vec<f32> = (0..N)
        .map(|ix| weights.get(ix).copied().unwrap_or(0.) * total as f32 / sum)
        .collect();
    for (ix, value) in exact.iter().enumerate() {
        out[ix] = value.floor() as u32;
    }
    let mut left = total.saturating_sub(out.iter().sum());
    let mut order: Vec<usize> = (0..N).collect();
    order.sort_by(|&a, &b| (exact[b] - exact[b].floor()).total_cmp(&(exact[a] - exact[a].floor())));
    for ix in order.into_iter().cycle().take(N * 2) {
        if left == 0 {
            break;
        }
        if exact[ix] > 0. {
            out[ix] += 1;
            left -= 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_scale_the_play_booster_split() {
        let resolved = Targets::default().resolve(261);
        assert_eq!(resolved.rarities, [101, 80, 60, 20]);
        let small = Targets { size: Some(60), ..Default::default() }.resolve(10);
        assert_eq!(small.size, 60);
        assert_eq!(small.rarities.iter().sum::<u32>(), 60);
        assert_eq!(small.rarities, [23, 18, 14, 5]);
        assert_eq!(small.colors.iter().sum::<u32>(), 60);
        assert!((small.creature_share - 0.6).abs() < 1e-6);
    }

    #[test]
    fn reads_targets_and_curves() {
        let text = r#"
size = 100
creature_share = 0.5
rarities = { common = 40, uncommon = 30, rare = 20, mythic = 10 }
colors = { white = 1, blue = 1, black = 1, red = 1, green = 1, multicolor = 0, colorless = 0 }
[curve]
default = [0, 1, 1]
red = [0, 2, 1, 1, 0, 0, 0, 0, 1]
"#;
        let targets: Targets = toml::from_str(text).unwrap();
        let resolved = targets.resolve(0);
        assert_eq!(resolved.colors, [20, 20, 20, 20, 20, 0, 0]);
        // White commons: 40 × 0.2 = 8, split over 1 and 2.
        assert_eq!(resolved.common_curve[0], [0, 4, 4, 0, 0, 0, 0]);
        // Red: 8 commons over 0,2,1,1,0,0,0+1.
        assert_eq!(resolved.common_curve[3], [0, 3, 2, 2, 0, 0, 1]);
    }

    #[test]
    fn pairs_parse_in_either_order() {
        use ManaColor::*;
        assert_eq!(pair_colors("GW"), Some([White, Green]));
        assert_eq!(pair_colors("wu"), Some([White, Blue]));
        assert_eq!(pair_colors("WW"), None);
        assert_eq!(pair_colors("WUB"), None);
    }

    #[test]
    fn scale_adds_up() {
        let parts: [u32; 3] = scale(&[1., 1., 1.], 10);
        assert_eq!(parts.iter().sum::<u32>(), 10);
        let zero: [u32; 2] = scale(&[0., 0.], 5);
        assert_eq!(zero, [0, 0]);
    }
}
