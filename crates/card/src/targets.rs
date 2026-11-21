//! What a set aims for (`[targets]` in `set.toml`): its size and goals
//! for rarities, colours, the mana curve, card types, the common curve
//! of each colour and the creature share at common; and its draft
//! archetypes (`[[archetypes]]`). A `preset` (`crate::presets`, the
//! default when none) fills in every goal not given, at its own size
//! unless `size` asks for another (then scaled to it);
//! [`Targets::resolve`] turns it all into counts. See
//! `docs/set-format.md`.

use serde::{Deserialize, Serialize};

use crate::mana::{self, ManaColor};
use crate::presets::{self, Preset};
use crate::stats::{CURVE_MAX, ColorGroup};

/// `[targets]` as `set.toml` holds it. Every field may be left out; fields
/// this version doesn't know are kept.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Targets {
    /// The preset that fills in goals not given (`"zendikar"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    /// How many cards the set has when done.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u32>,
    /// Cards per rarity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rarities: Option<RarityTargets>,
    /// Cards per colour group.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colors: Option<ColorTargets>,
    /// Relative weights (percentages, say) per colour group, scaled to
    /// the size; `colors` still wins where it gives a count.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_share: Option<ColorTargets>,
    /// The share of creatures among commons, 0 to 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub creature_share: Option<f32>,
    /// Nonland cards per mana value 0 to 7+ (a list of counts). The
    /// older table form (`[targets.curve]` with `default = [...]`) is read
    /// as `common_curve`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curve: Option<CurveGoal>,
    /// Cards per type.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub types: Option<TypeTargets>,
    /// The shape of each colour's common curve, as relative weights per
    /// mana value 0 to 6+.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub common_curve: Option<CurveTargets>,
    #[serde(flatten)]
    pub extra: toml::Table,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RarityTargets {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub common: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uncommon: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rare: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mythic: Option<f32>,
    #[serde(flatten)]
    pub extra: toml::Table,
}

/// Per colour group: `w` (or `white`), `u`, `b`, `r`, `g`, `multicolor`,
/// `colorless`, `land`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ColorTargets {
    #[serde(default, alias = "white", skip_serializing_if = "Option::is_none")]
    pub w: Option<f32>,
    #[serde(default, alias = "blue", skip_serializing_if = "Option::is_none")]
    pub u: Option<f32>,
    #[serde(default, alias = "black", skip_serializing_if = "Option::is_none")]
    pub b: Option<f32>,
    #[serde(default, alias = "red", skip_serializing_if = "Option::is_none")]
    pub r: Option<f32>,
    #[serde(default, alias = "green", skip_serializing_if = "Option::is_none")]
    pub g: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub multicolor: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colorless: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub land: Option<f32>,
    #[serde(flatten)]
    pub extra: toml::Table,
}

/// Per [`crate::stats::CardType`], by its key.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TypeTargets {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub creature: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instant: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sorcery: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enchantment: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artifact: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub planeswalker: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub land: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub other: Option<f32>,
    #[serde(flatten)]
    pub extra: toml::Table,
}

/// `curve`: a list of counts, or the older per-colour common table.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum CurveGoal {
    Counts(Vec<f32>),
    Common(CurveTargets),
}

/// `[targets.common_curve]`: `default` for every colour, a colour's own
/// list (`r = [...]` or `red = [...]`) instead where given.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CurveTargets {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<Vec<f32>>,
    #[serde(flatten)]
    pub colors: toml::Table,
}

impl RarityTargets {
    /// Common, uncommon, rare, mythic.
    pub fn get(&self) -> [Option<f32>; 4] {
        [self.common, self.uncommon, self.rare, self.mythic]
    }
}

impl ColorTargets {
    /// Per [`ColorGroup::ALL`].
    pub fn get(&self) -> [Option<f32>; 8] {
        [self.w, self.u, self.b, self.r, self.g, self.multicolor, self.colorless, self.land]
    }
}

impl TypeTargets {
    /// Per [`crate::stats::CardType::ALL`].
    pub fn get(&self) -> [Option<f32>; 8] {
        [
            self.creature,
            self.instant,
            self.sorcery,
            self.enchantment,
            self.artifact,
            self.planeswalker,
            self.land,
            self.other,
        ]
    }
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

/// A colour group's keys in `colors`, `color_share` and `common_curve`:
/// the short one written, then the long one read too.
pub const COLOR_KEYS: [[&str; 2]; 8] = [
    ["w", "white"],
    ["u", "blue"],
    ["b", "black"],
    ["r", "red"],
    ["g", "green"],
    ["multicolor", "multicolor"],
    ["colorless", "colorless"],
    ["land", "land"],
];

/// The rarity keys of `rarities`, as [`crate::design::TARGET_RARITIES`].
pub const RARITY_KEYS: [&str; 4] = ["common", "uncommon", "rare", "mythic"];

/// The targets with every goal filled in, as counts.
#[derive(Clone, Debug, PartialEq)]
pub struct Resolved {
    /// The preset the goals not given come from.
    pub preset: &'static Preset,
    /// Whether any goal is given explicitly, over the preset.
    pub custom: bool,
    pub size: u32,
    /// Whether the preset's numbers are scaled to a size other than its own.
    pub scaled: bool,
    /// Common, uncommon, rare, mythic.
    pub rarities: [u32; 4],
    /// Cards per [`ColorGroup::ALL`].
    pub colors: [u32; 8],
    /// Each colour group's share of the colour goals, summing to 1.
    pub color_shares: [f32; 8],
    /// Nonland cards per mana value 0 to 7+.
    pub curve: [u32; CURVE_MAX + 1],
    /// Cards per [`crate::stats::CardType::ALL`].
    pub types: [u32; 8],
    pub creature_share: f32,
    /// Commons per mana value 0 to 6+, for each mono colour (WUBRG).
    pub common_curve: [[u32; CURVE_MAX]; 5],
}

impl Resolved {
    /// The colour goals' total, which explicit counts can take off `size`.
    pub fn color_total(&self) -> u32 {
        self.colors.iter().sum()
    }
}

fn count(value: f32) -> u32 {
    value.max(0.).round() as u32
}

/// `base` with each given value in place of its slot.
fn overlay<const N: usize>(base: [u32; N], given: Option<[Option<f32>; N]>) -> [u32; N] {
    let mut out = base;
    for (slot, value) in out.iter_mut().zip(given.into_iter().flatten()) {
        if let Some(value) = value {
            *slot = count(value);
        }
    }
    out
}

impl Targets {
    /// The preset `preset` names; the default when none, or an unknown name.
    pub fn preset(&self) -> &'static Preset {
        self.preset.as_deref().and_then(presets::find).unwrap_or_else(presets::default_preset)
    }

    /// `preset` names no preset this version knows.
    pub fn unknown_preset(&self) -> Option<&str> {
        self.preset.as_deref().filter(|name| presets::find(name).is_none())
    }

    /// Whether any goal is given over the preset.
    pub fn is_custom(&self) -> bool {
        self.rarities.is_some()
            || self.colors.is_some()
            || self.color_share.is_some()
            || self.creature_share.is_some()
            || self.curve.is_some()
            || self.types.is_some()
            || self.common_curve.is_some()
    }

    pub fn explicit_rarity(&self, ix: usize) -> bool {
        self.rarities.as_ref().is_some_and(|r| r.get().get(ix).copied().flatten().is_some())
    }

    pub fn explicit_color(&self, ix: usize) -> bool {
        self.colors.as_ref().is_some_and(|c| c.get().get(ix).copied().flatten().is_some())
    }

    pub fn explicit_type(&self, ix: usize) -> bool {
        self.types.as_ref().is_some_and(|t| t.get().get(ix).copied().flatten().is_some())
    }

    pub fn explicit_curve(&self) -> bool {
        matches!(self.curve, Some(CurveGoal::Counts(_)))
    }

    /// The goals as counts: the preset's own numbers, or scaled to the
    /// size when that's another (largest remainders, so each goal adds
    /// up), explicit values over them. `fallback_size` (the set's card
    /// count) is the size when neither `size`, all four rarities nor a
    /// preset gives one.
    pub fn resolve(&self, fallback_size: u32) -> Resolved {
        let preset = self.preset();
        let all_rarities = self.rarities.as_ref().map(|r| r.get()).filter(|r| r.iter().all(Option::is_some));
        let size = self
            .size
            .or_else(|| all_rarities.map(|r| r.iter().flatten().map(|v| count(*v)).sum()))
            .or_else(|| self.preset.is_some().then_some(preset.size))
            .unwrap_or(fallback_size);
        let rarities = overlay(scale_counts(&preset.rarities(), size), self.rarities.as_ref().map(|r| r.get()));
        let base_colors = match &self.color_share {
            Some(share) => scale(&share.get().map(|v| v.unwrap_or(0.)), size),
            None => scale_counts(&preset.colors(), size),
        };
        let colors = overlay(base_colors, self.colors.as_ref().map(|c| c.get()));
        let total: u32 = colors.iter().sum();
        let color_shares = if total > 0 { colors.map(|n| n as f32 / total as f32) } else { [0.; 8] };
        let types = overlay(scale_counts(&preset.types(), size), self.types.as_ref().map(|t| t.get()));
        let nonland = size.saturating_sub(colors[ColorGroup::Land.index()]);
        let curve = match &self.curve {
            Some(CurveGoal::Counts(list)) => fold(list).map(count),
            _ => scale_counts(&preset.curve, nonland),
        };
        let mut common_curve = [[0; CURVE_MAX]; 5];
        // At the preset's own size with its colours and commons, its real
        // common curves; otherwise each colour's commons split by a shape.
        let real_commons = size == preset.size
            && !self.explicit_rarity(0)
            && self.colors.is_none()
            && self.color_share.is_none();
        for (ix, row) in common_curve.iter_mut().enumerate() {
            let weights = self.common_curve_weights(ix, preset);
            let commons = if real_commons {
                preset.common_curve(ix).iter().sum()
            } else {
                (rarities[0] as f32 * color_shares[ix]).round() as u32
            };
            *row = scale(&weights, commons);
        }
        Resolved {
            preset,
            custom: self.is_custom(),
            size,
            scaled: size != preset.size,
            rarities,
            colors,
            color_shares,
            curve,
            types,
            creature_share: self.creature_share.unwrap_or(preset.creature_share).clamp(0., 1.),
            common_curve,
        }
    }

    /// A mono colour's common curve shape: its own list, `default`, then
    /// the preset's (folded to 0 to 6+).
    fn common_curve_weights(&self, color: usize, preset: &Preset) -> Vec<f32> {
        let table = match (&self.common_curve, &self.curve) {
            (Some(table), _) | (None, Some(CurveGoal::Common(table))) => Some(table),
            _ => None,
        };
        let custom = table.and_then(|table| {
            let own = COLOR_KEYS[color].iter().find_map(|key| {
                table.colors.get(*key)?.as_array()?.iter().map(as_f32).collect::<Option<Vec<f32>>>()
            });
            own.or_else(|| table.default.clone())
        });
        let weights = custom.unwrap_or_else(|| preset.common_curve(color).map(|n| n as f32).to_vec());
        // Longer lists fold into the last column; shorter ones pad with 0.
        let extra: f32 = weights.iter().skip(CURVE_MAX).sum();
        let mut weights = weights;
        weights.resize(CURVE_MAX, 0.);
        weights[CURVE_MAX - 1] += extra;
        weights
    }
}

fn as_f32(value: &toml::Value) -> Option<f32> {
    value.as_float().or_else(|| value.as_integer().map(|i| i as f64)).map(|f| f as f32)
}

/// A list as mana values 0 to 7+: longer lists fold into the last column.
fn fold(list: &[f32]) -> [f32; CURVE_MAX + 1] {
    let mut out = [0.; CURVE_MAX + 1];
    for (ix, value) in list.iter().enumerate() {
        out[ix.min(CURVE_MAX)] += value;
    }
    out
}

/// A preset's counts scaled to `total`, adding up to it.
pub fn scale_counts<const N: usize>(counts: &[u32; N], total: u32) -> [u32; N] {
    scale(&counts.map(|n| n as f32), total)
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
#[path = "targets_tests.rs"]
mod tests;
