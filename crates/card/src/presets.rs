//! Goal presets: real sets' numbers, counted from Scryfall by
//! `script/presets-from-scryfall.py` into `crates/card/presets/*.toml`
//! and built in. `preset = "zendikar"` in `[targets]` scales one to the
//! set's size and fills in every goal not given (`crate::targets`).

use std::sync::OnceLock;

use serde::Deserialize;

use crate::stats::{CURVE_MAX, CardType, ColorGroup};

/// One preset file. Counts are the real set's, without its basic lands.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Preset {
    /// What `preset =` names it by: `"time-spiral"`.
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub code: String,
    #[serde(default)]
    pub year: u32,
    /// Cards, basics left out.
    pub size: u32,
    /// Basic land arts, counted apart.
    #[serde(default)]
    pub basics: u32,
    pub creature_share: f32,
    pub rarities: Rarities,
    pub colors: Colors,
    /// Nonland cards by mana value 0 to 7+.
    pub curve: [u32; CURVE_MAX + 1],
    pub types: Types,
    /// Each mono colour's nonland commons by mana value 0 to 7+.
    pub common_curve: CommonCurve,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Rarities {
    pub common: u32,
    pub uncommon: u32,
    pub rare: u32,
    pub mythic: u32,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Colors {
    pub w: u32,
    pub u: u32,
    pub b: u32,
    pub r: u32,
    pub g: u32,
    pub multicolor: u32,
    pub colorless: u32,
    pub land: u32,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Types {
    pub creature: u32,
    pub instant: u32,
    pub sorcery: u32,
    pub enchantment: u32,
    pub artifact: u32,
    pub planeswalker: u32,
    pub land: u32,
    pub other: u32,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct CommonCurve {
    pub w: [u32; CURVE_MAX + 1],
    pub u: [u32; CURVE_MAX + 1],
    pub b: [u32; CURVE_MAX + 1],
    pub r: [u32; CURVE_MAX + 1],
    pub g: [u32; CURVE_MAX + 1],
}

impl Preset {
    /// Common, uncommon, rare, mythic.
    pub fn rarities(&self) -> [u32; 4] {
        let r = &self.rarities;
        [r.common, r.uncommon, r.rare, r.mythic]
    }

    /// Per [`ColorGroup::ALL`].
    pub fn colors(&self) -> [u32; 8] {
        let c = &self.colors;
        [c.w, c.u, c.b, c.r, c.g, c.multicolor, c.colorless, c.land]
    }

    /// Per [`CardType::ALL`].
    pub fn types(&self) -> [u32; 8] {
        let t = &self.types;
        [t.creature, t.instant, t.sorcery, t.enchantment, t.artifact, t.planeswalker, t.land, t.other]
    }

    /// A mono colour's commons by mana value (WUBRG index).
    pub fn common_curve(&self, color: usize) -> [u32; CURVE_MAX + 1] {
        let c = &self.common_curve;
        [c.w, c.u, c.b, c.r, c.g][color.min(4)]
    }

    /// `"Zendikar (ZEN, 2009)"`; the default is only its name.
    pub fn label(&self) -> String {
        if self.code.is_empty() { self.name.clone() } else { format!("{} ({}, {})", self.name, self.code, self.year) }
    }
}

const FILES: [&str; 5] = [
    include_str!("../presets/default.toml"),
    include_str!("../presets/inv.toml"),
    include_str!("../presets/tsp.toml"),
    include_str!("../presets/zen.toml"),
    include_str!("../presets/blb.toml"),
];

/// Every preset, the default first, then by year.
pub fn all() -> &'static [Preset] {
    static ALL: OnceLock<Vec<Preset>> = OnceLock::new();
    ALL.get_or_init(|| {
        FILES
            .iter()
            .map(|text| toml::from_str(text).expect("built-in presets parse"))
            .collect()
    })
}

/// The default preset (`presets/default.toml`).
pub fn default_preset() -> &'static Preset {
    &all()[0]
}

/// The preset `name` names: its id, name or code, any case, spaces or
/// hyphens alike (`"Time Spiral"`, `"time-spiral"`, `"TSP"`).
pub fn find(name: &str) -> Option<&'static Preset> {
    let key = |s: &str| s.trim().to_lowercase().replace([' ', '_'], "-");
    let want = key(name);
    all().iter().find(|p| key(&p.id) == want || key(&p.name) == want || (!p.code.is_empty() && key(&p.code) == want))
}

// Keep the arrays above in the order of the groups they're indexed by.
const _: () = assert!(ColorGroup::ALL.len() == 8 && CardType::ALL.len() == 8);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_parse_and_add_up() {
        for preset in all() {
            let size = preset.size;
            assert_eq!(preset.rarities().iter().sum::<u32>(), size, "{} rarities", preset.id);
            assert_eq!(preset.colors().iter().sum::<u32>(), size, "{} colours", preset.id);
            assert_eq!(preset.types().iter().sum::<u32>(), size, "{} types", preset.id);
            let nonland = size - preset.colors.land;
            assert_eq!(preset.curve.iter().sum::<u32>(), nonland, "{} curve", preset.id);
        }
    }

    #[test]
    fn known_numbers() {
        let zen = find("zendikar").unwrap();
        assert_eq!((zen.size, zen.basics), (229, 20));
        assert_eq!(zen.rarities(), [101, 60, 53, 15]);
        assert_eq!(zen.colors.multicolor, 0);
        let inv = find("INV").unwrap();
        assert_eq!(inv.rarities(), [110, 110, 110, 0]);
        assert_eq!(inv.colors.multicolor, 71);
        assert_eq!(find("Time Spiral").unwrap().size, 281);
        assert_eq!(find("bloomburrow").unwrap().rarities(), [81, 100, 60, 20]);
        assert_eq!(find("default").unwrap().size, 261);
        assert!(find("alara").is_none());
    }
}
