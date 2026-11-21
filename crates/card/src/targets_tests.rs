use super::*;

fn parse(text: &str) -> Targets {
    toml::from_str(text).unwrap()
}

#[test]
fn the_default_is_its_full_play_booster_set() {
    let resolved = Targets::default().resolve();
    assert_eq!((resolved.size, resolved.rarities), (261, [101, 80, 60, 20]));
    assert_eq!(resolved.preset.id, "default");
    assert!(!resolved.custom);
    assert!((resolved.creature_share - 0.6).abs() < 1e-6);
}

#[test]
fn a_preset_is_always_its_real_set() {
    // Without a size, Zendikar's own 229 and its real numbers.
    let zen = parse("preset = \"zendikar\"").resolve();
    assert_eq!(zen.size, 229);
    assert_eq!(zen.rarities, [101, 60, 53, 15]);
    assert_eq!(zen.colors, [39, 39, 39, 38, 39, 0, 15, 20]);
    assert_eq!(zen.curve, zen.preset.curve);
    assert_eq!(zen.types, zen.preset.types());
    // Each colour's common curve is the real one, 0 … 6+.
    for color in 0..5 {
        let real = zen.preset.common_curve(color);
        assert_eq!(zen.common_curve[color][..CURVE_MAX - 1], real[..CURVE_MAX - 1]);
        assert_eq!(zen.common_curve[color].iter().sum::<u32>(), real.iter().sum::<u32>());
    }
    assert_eq!(parse("preset = \"INV\"").resolve().size, 330);
    assert_eq!(parse("preset = \"Invasion\"").resolve().colors[5], 71);
    for preset in crate::presets::all() {
        let r = parse(&format!("preset = \"{}\"", preset.id)).resolve();
        assert_eq!((r.size, r.rarities, r.colors), (preset.size, preset.rarities(), preset.colors()), "{}", preset.id);
    }
}

#[test]
fn an_explicit_size_only_sets_the_total() {
    // Zendikar at 60: the total is 60, every other goal still Zendikar's.
    let zen = parse("preset = \"zendikar\"\nsize = 60").resolve();
    let full = parse("preset = \"zendikar\"").resolve();
    assert_eq!(zen.size, 60);
    assert!(!zen.custom);
    assert_eq!(
        (zen.rarities, zen.colors, zen.types, zen.curve, zen.common_curve),
        (full.rarities, full.colors, full.types, full.curve, full.common_curve)
    );
    assert_eq!(zen.rarities, [101, 60, 53, 15]);
    // An old set with a size and no preset: the default's numbers.
    let old = parse("size = 20").resolve();
    assert_eq!((old.size, old.rarities), (20, [101, 80, 60, 20]));
}

#[test]
fn explicit_goals_override_the_preset() {
    let text = r#"
preset = "zendikar"
size = 60
rarities = { mythic = 2 }
colors = { w = 12, multicolor = 3 }
types = { planeswalker = 0 }
curve = [0, 5, 10, 12, 10, 8, 6, 3, 1]
creature_share = 0.5
"#;
    let targets = parse(text);
    let resolved = targets.resolve();
    assert!(resolved.custom);
    assert_eq!(resolved.rarities, [101, 60, 53, 2]);
    assert_eq!(resolved.colors[0], 12);
    assert_eq!(resolved.colors[5], 3);
    // The rest stay the preset's.
    assert_eq!(resolved.colors[1], 39);
    assert_eq!(resolved.color_total(), 229 - 39 + 12 + 3);
    assert_eq!(resolved.types[5], 0);
    // A ninth value folds into 7+.
    assert_eq!(resolved.curve, [0, 5, 10, 12, 10, 8, 6, 4]);
    assert_eq!(resolved.creature_share, 0.5);
    assert!(targets.explicit_color(0) && !targets.explicit_color(1));
    assert!(targets.explicit_rarity(3) && !targets.explicit_rarity(0));
    assert!(targets.explicit_type(5) && targets.explicit_curve());
}

#[test]
fn color_share_scales_weights() {
    let text = r#"
size = 100
rarities = { common = 40, uncommon = 30, rare = 20, mythic = 10 }
color_share = { white = 1, blue = 1, black = 1, red = 1, green = 1 }
colors = { green = 25 }
[common_curve]
default = [0, 1, 1]
red = [0, 2, 1, 1, 0, 0, 0, 0, 1]
"#;
    let resolved = parse(text).resolve();
    assert_eq!(resolved.colors, [20, 20, 20, 20, 25, 0, 0, 0]);
    // White commons: 40 × 20/105 = 7.6 → 8, split over 1 and 2.
    assert_eq!(resolved.common_curve[0], [0, 4, 4, 0, 0, 0, 0]);
    // Red: 8 commons over 0,2,1,1,0,0,0+1.
    assert_eq!(resolved.common_curve[3], [0, 3, 2, 2, 0, 0, 1]);
}

#[test]
fn reads_the_older_curve_table_as_the_common_curve() {
    let text = r#"
size = 100
rarities = { common = 50, uncommon = 30, rare = 15, mythic = 5 }
[curve]
default = [0, 1, 1]
"#;
    let targets = parse(text);
    assert!(!targets.explicit_curve());
    let resolved = targets.resolve();
    let blue = resolved.common_curve[1];
    assert!(blue[1].abs_diff(blue[2]) <= 1 && blue[1] + blue[2] > 0);
    assert_eq!(resolved.common_curve[1][3], 0);
    // The overall curve is still the (default) preset's.
    assert_eq!(resolved.curve, resolved.preset.curve);
}

#[test]
fn size_from_rarities_without_a_size() {
    let resolved = parse("rarities = { common = 10, uncommon = 5, rare = 3, mythic = 1 }").resolve();
    assert_eq!(resolved.size, 19);
    // Not all four: the preset's size.
    assert_eq!(parse("rarities = { common = 10 }").resolve().size, 261);
}

#[test]
fn unknown_presets_fall_back_to_the_default() {
    let targets = parse("preset = \"alara\"\nsize = 30");
    assert_eq!(targets.unknown_preset(), Some("alara"));
    assert_eq!(targets.resolve().preset.id, "default");
}

#[test]
fn unknown_fields_round_trip() {
    let targets = parse("preset = \"zen\"\nmood = \"dark\"\ncolors = { w = 3, sparkle = 1 }");
    let text = toml::to_string(&targets).unwrap();
    assert!(text.contains("mood"));
    assert!(text.contains("sparkle"));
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
fn split_adds_up() {
    let parts: [u32; 3] = split(&[1., 1., 1.], 10);
    assert_eq!(parts, [4, 3, 3]);
    let zero: [u32; 2] = split(&[0., 0.], 5);
    assert_eq!(zero, [0, 0]);
}
