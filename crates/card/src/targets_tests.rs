use super::*;

fn parse(text: &str) -> Targets {
    toml::from_str(text).unwrap()
}

#[test]
fn defaults_scale_the_play_booster_split() {
    let resolved = Targets::default().resolve(261);
    assert_eq!(resolved.rarities, [101, 80, 60, 20]);
    assert_eq!(resolved.preset.id, "default");
    assert!(!resolved.custom);
    let small = Targets { size: Some(60), ..Default::default() }.resolve(10);
    assert_eq!(small.size, 60);
    assert_eq!(small.rarities, [23, 18, 14, 5]);
    assert_eq!(small.colors.iter().sum::<u32>(), 60);
    assert_eq!(small.types.iter().sum::<u32>(), 60);
    assert_eq!(small.curve.iter().sum::<u32>(), 60 - small.colors[7]);
    assert!((small.creature_share - 0.6).abs() < 1e-6);
}

#[test]
fn a_preset_is_its_real_set_unscaled() {
    // Without a size, Zendikar's own 229 and its real numbers.
    let zen = parse("preset = \"zendikar\"").resolve(3);
    assert_eq!((zen.size, zen.scaled), (229, false));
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
    // A size equal to the preset's is no scaling either.
    assert!(!parse("preset = \"zendikar\"\nsize = 229").resolve(3).scaled);
    assert_eq!(parse("preset = \"INV\"").resolve(3).size, 330);
    assert_eq!(parse("preset = \"Invasion\"").resolve(3).colors[5], 71);
}

#[test]
fn a_preset_scales_only_to_an_explicit_size() {
    // Zendikar: 229 cards, 101 / 60 / 53 / 15, no gold, 20 lands.
    let zen = parse("preset = \"zendikar\"\nsize = 60").resolve(3);
    assert_eq!(zen.preset.name, "Zendikar");
    assert_eq!((zen.size, zen.scaled), (60, true));
    // 60 × 101/229 = 26.46, 15.72, 13.89, 3.93 → 26 + 16 + 14 + 4.
    assert_eq!(zen.rarities, [26, 16, 14, 4]);
    assert_eq!(zen.colors.iter().sum::<u32>(), 60);
    assert_eq!(zen.colors[5], 0, "Zendikar has no gold cards");
    // 20 of 229 are lands: 5.24, whose remainder beats the colours' .22.
    assert_eq!(zen.colors[7], 6);
    assert_eq!(zen.types.iter().sum::<u32>(), 60);
    assert_eq!(zen.curve.iter().sum::<u32>(), 54);
    assert!((zen.creature_share - 0.545).abs() < 1e-3);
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
    let resolved = targets.resolve(0);
    assert!(resolved.custom);
    assert_eq!(resolved.rarities, [26, 16, 14, 2]);
    assert_eq!(resolved.colors[0], 12);
    assert_eq!(resolved.colors[5], 3);
    // The rest stay the preset's, so the colours no longer add up to 60.
    assert_eq!(resolved.colors[1], 10);
    assert_eq!(resolved.color_total(), 60 + 2 + 3);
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
    let resolved = parse(text).resolve(0);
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
    let resolved = targets.resolve(0);
    let blue = resolved.common_curve[1];
    assert!(blue[1].abs_diff(blue[2]) <= 1 && blue[1] + blue[2] > 0);
    assert_eq!(resolved.common_curve[1][3], 0);
    // The overall curve is still the (default) preset's.
    assert_eq!(resolved.curve.iter().sum::<u32>(), 100 - resolved.colors[7]);
}

#[test]
fn size_from_rarities_without_a_size() {
    let resolved = parse("rarities = { common = 10, uncommon = 5, rare = 3, mythic = 1 }").resolve(4);
    assert_eq!(resolved.size, 19);
    assert_eq!(parse("rarities = { common = 10 }").resolve(4).size, 4);
}

#[test]
fn unknown_presets_fall_back_to_the_default() {
    let targets = parse("preset = \"alara\"\nsize = 30");
    assert_eq!(targets.unknown_preset(), Some("alara"));
    assert_eq!(targets.resolve(0).preset.id, "default");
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
fn the_older_presets_scale_to_60() {
    for (name, id) in [("mrd", "mirrodin"), ("rav", "ravnica"), ("roe", "rise-of-the-eldrazi")] {
        let r = parse(&format!("preset = \"{name}\"\nsize = 60")).resolve(3);
        assert_eq!(r.preset.id, id);
        assert_eq!(r.rarities.iter().sum::<u32>(), 60, "{id} rarities");
        assert_eq!(r.colors.iter().sum::<u32>(), 60, "{id} colours");
        assert_eq!(r.types.iter().sum::<u32>(), 60, "{id} types");
        assert_eq!(r.curve.iter().sum::<u32>(), 60 - r.colors[7], "{id} curve");
    }
    // Mirrodin: 137 of 286 colourless is 28.74 of 60, but the colours' 5.87s
    // and the lands' 1.89 have the bigger remainders. Ravnica's 64 gold, 13.4.
    assert_eq!(parse("preset = \"mirrodin\"\nsize = 60").resolve(3).colors[6], 28);
    assert_eq!(parse("preset = \"ravnica\"\nsize = 60").resolve(3).colors[5], 13);
    // Rise of the Eldrazi keeps its mythics: 15 of 228 is 3.9.
    assert_eq!(parse("preset = \"roe\"\nsize = 60").resolve(3).rarities[3], 4);
}

#[test]
fn scale_adds_up() {
    let parts: [u32; 3] = scale(&[1., 1., 1.], 10);
    assert_eq!(parts.iter().sum::<u32>(), 10);
    let zero: [u32; 2] = scale(&[0., 0.], 5);
    assert_eq!(zero, [0, 0]);
    for size in [1, 15, 45, 60, 100, 229, 300] {
        for preset in crate::presets::all() {
            let colors = scale_counts(&preset.colors(), size);
            assert_eq!(colors.iter().sum::<u32>(), size);
        }
    }
}
