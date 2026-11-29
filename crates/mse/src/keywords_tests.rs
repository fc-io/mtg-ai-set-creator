use super::*;
use crate::tree;

fn block(text: &str) -> Entry {
    tree::parse(text).into_iter().next().unwrap()
}

#[test]
fn reads_keywords_with_parameters() {
    let (pack, warnings) = from_mse(&block(
        "keyword:\n\tkeyword: Pack\n\tmatch: Pack <atom-param>number</atom-param>\n\treminder: When you cast this creature, you may search your library for {param1} of this creature.\n\trules: \n\tmode: custom\n",
    ));
    assert!(warnings.is_empty());
    assert_eq!(pack.pattern, "Pack {N}");
    assert_eq!(pack.reminder, "When you cast this creature, you may search your library for {N} of this creature.");
    assert!(pack.auto_reminder && pack.extra.is_empty());
    let (dormant, _) = from_mse(&block(
        "keyword:\n\tkeyword: Dormant\n\tmatch: Dormant <atom-param>number</atom-param>—<atom-param>mana</atom-param>\n\treminder: If you cast this for its dormant cost, it enters tapped with {english_number_a(param1)} stun counters on it.\n\tmode: custom\n",
    ));
    assert_eq!(dormant.pattern, "Dormant {N}—{mana}");
    assert!(dormant.reminder.contains("with {N:a} stun counters"));
    let (final_form, _) = from_mse(&block(
        "keyword:\n\tkeyword: Final form\n\tmatch: Final form<atom-param>cost</atom-param>\n\treminder: Whenever this attacks, add a level counter. {for_mana_costs(add:\"Pay \", param1)} as a sorcery: Skip to max level.\n",
    ));
    assert_eq!(final_form.pattern, "Final form{cost}");
    assert!(final_form.reminder.contains("level counter. {cost:+Pay } as a sorcery"), "{}", final_form.reminder);
    let (odd, warnings) =
        from_mse(&block("keyword:\n\tkeyword: Odd\n\tmatch: Odd\n\treminder: {if x then \"a\" else \"b\"}\n"));
    assert!(!odd.auto_reminder && warnings.len() == 1);
    assert_eq!(odd.extra["mse"]["reminder"].as_str(), Some("{if x then \"a\" else \"b\"}"));
}

#[test]
fn drops_reminders_the_app_draws() {
    let pack = Keyword {
        name: "Pack".into(),
        pattern: "Pack {N}".into(),
        reminder: "Find {N}.".into(),
        auto_reminder: true,
        ..Default::default()
    };
    let text = "<kw-a><nospellcheck>Pack <param-number>2</param-number></nospellcheck></kw-a> <i-auto>(Find 2.)</i-auto>\nDraw. <kw-a>Pack 1</kw-a> <i-auto>(Find 1.)</i-auto> More.";
    assert_eq!(
        strip_auto_reminders(text, std::slice::from_ref(&pack)),
        "<kw-a><nospellcheck>Pack <param-number>2</param-number></nospellcheck></kw-a>\nDraw. <kw-a>Pack 1</kw-a> <i-auto>(Find 1.)</i-auto> More."
    );
    let mse2 = "<kw-A><nospellcheck><key>Pack <param-number>1</param-number></key></nospellcheck><atom-reminder-custom> <i-auto>(Find 1.)</i-auto></atom-reminder-custom></kw-A>";
    assert_eq!(tags::plain(&strip_auto_reminders(mse2, std::slice::from_ref(&pack))), "Pack 1");
    let quiet = Keyword { auto_reminder: false, ..pack };
    assert_eq!(strip_auto_reminders(text, &[quiet]), text);
}

#[test]
fn writes_keywords_back() {
    let keyword = Keyword {
        name: "Pack".into(),
        pattern: "Pack {N}".into(),
        reminder: "Search for {N:words} copies. {T}: nothing.".into(),
        auto_reminder: true,
        ..Default::default()
    };
    let entry = to_mse(&keyword);
    assert_eq!(entry.str("match"), "Pack <atom-param>number</atom-param>");
    assert_eq!(entry.str("reminder"), "Search for {english_number(param1)} copies. <sym>T</sym>: nothing.");
    assert_eq!(entry.str("mode"), "custom");
    let (again, _) = from_mse(&entry);
    assert_eq!((again.pattern, again.reminder), (keyword.pattern, keyword.reminder));
}

/// Keyword blocks in the style of the Full Magic Pack's `keywords_en`
/// (MagicSetEditorPacks/Full-Magic-Pack, `data/magic.mse-game`; the pack
/// has no license, so these are written for the test, with the same
/// scripts and Magic's reminder texts), each with what it reads as and how
/// it fills in on a creature.
#[test]
fn translates_the_scripts_real_keyword_packs_use() {
    use card::keywords::Subject;
    let cases = [
        (
            "Flying",
            "Flying",
            "{this_or_that(\"creature\", upper:true)} can’t be blocked except by creatures with flying or reach.",
            "{This:creature|that} can’t be blocked except by creatures with flying or reach.",
            "Flying",
            "(This creature can’t be blocked except by creatures with flying or reach.)",
        ),
        (
            "Fading",
            "Fading <atom-param>number</atom-param>",
            "{this_or_that(\"type\", upper:true)} enters with {english_number_a(param1)} fade counter(s) on it.",
            "{This:type} enters with {N:a} fade counter{N:s} on it.",
            "Fading 1",
            "(This creature enters with a fade counter on it.)",
        ),
        (
            "Kicker",
            "Kicker <atom-param>cost</atom-param>",
            "You may {for_mana_costs(add:\"pay an additional \", param1)} as you cast this spell.",
            "You may {cost:+pay an additional } as you cast this spell.",
            "Kicker Sacrifice a creature",
            "(You may sacrifice a creature as you cast this spell.)",
        ),
        (
            "Ripple",
            "Ripple <atom-param>number</atom-param>",
            "You may reveal the top {english_number_multiple(param1)} card(s) of your library.",
            "You may reveal the top {N:multiple} card{N:s} of your library.",
            "Ripple 4",
            "(You may reveal the top four cards of your library.)",
        ),
        (
            "Support",
            "Support <atom-param>number</atom-param>",
            "Put a +1/+1 counter on {if param1.value!=1 then \"each of \"}up to {english_number(param1)} other target creature(s).",
            "Put a +1/+1 counter on {N:|each of }up to {N:words} other target creature{N:s}.",
            "Support 2",
            "(Put a +1/+1 counter on each of up to two other target creatures.)",
        ),
        (
            "Swarm",
            "Swarm <atom-param>number</atom-param>",
            "Create {english_number_a(param1)} {if param1.value == \"1\" then \"Insect\" else \"Insects\"}, or {english_number(param1)} <singular>mouse</singular><plural>mice</plural>.",
            "Create {N:a} {N:Insect|Insects}, or {N:words} {N:mouse|mice}.",
            "Swarm 3",
            "(Create three Insects, or three mice.)",
        ),
        (
            "Landwalk",
            "<atom-param>name</atom-param>walk",
            "{this_or_that(\"creature\", upper:true)} can’t be blocked as long as defending player controls a {to_lower(param1)}.",
            "{This:creature|that} can’t be blocked as long as defending player controls a {text:lower}.",
            "Islandwalk",
            "(This creature can’t be blocked as long as defending player controls an island.)",
        ),
    ];
    for (name, matched, script, reminder, ability, drawn) in cases {
        let (keyword, warnings) = from_mse(&block(&format!(
            "keyword:\n\tkeyword: {name}\n\tmatch: {matched}\n\treminder: {script}\n\tmode: custom\n"
        )));
        assert!(warnings.is_empty() && keyword.auto_reminder, "{name}: {warnings:?}");
        assert_eq!(keyword.reminder, reminder, "{name}");
        let values = keyword.matches(ability).unwrap_or_else(|| panic!("{name}: {ability}"));
        assert_eq!(keyword.reminder_for(&values, Subject { name: "Wolf", type_line: "Creature — Wolf" }), drawn);
        // And back: MSE's script, read again, is the same reminder.
        let fresh = card::keywords::Keyword { extra: toml::Table::new(), ..keyword.clone() };
        let (again, _) = from_mse(&to_mse(&fresh));
        assert_eq!(again.reminder, keyword.reminder, "{name}: {}", to_mse(&fresh).str("reminder"));
        if script.contains("this_or_that(\"creature\"") {
            assert_eq!(to_mse(&fresh).str("reminder"), script, "{name}");
        }
        if name == "Flying" {
            // As MSE writes it on a card that isn't a creature.
            for type_line in ["Land", "Artifact", "Enchantment — Aura", "Instant"] {
                assert_eq!(
                    keyword.reminder_for(&values, Subject { name: "Wolf", type_line }),
                    "(That creature can’t be blocked except by creatures with flying or reach.)",
                    "{type_line}"
                );
            }
        }
    }
    // Our own {this:creature} goes to MSE as a script that writes the
    // same ("this land"), and comes back.
    let own = card::keywords::Keyword {
        name: "Sneak".into(),
        reminder: "{This:creature} can’t be blocked.".into(),
        ..Default::default()
    };
    let script = to_mse(&own).str("reminder").to_string();
    assert!(script.starts_with("{if is_creaturish(card.type)") && script.ends_with("} can’t be blocked."), "{script}");
    assert!(script.contains("this_or_that(\"type\", upper:true)"), "{script}");
    let fresh = to_mse(&own);
    assert_eq!(from_mse(&fresh).0.reminder, own.reminder);
}

#[test]
fn keeps_scripts_it_cannot_translate() {
    let (keyword, warnings) = from_mse(&block(
        "keyword:\n\tkeyword: Persist\n\tmatch: Persist\n\treminder: When it dies, return it{if has_pt() then \" with a -1/-1 counter\"}.\n",
    ));
    assert!(!keyword.auto_reminder && warnings[0].contains("has_pt()"), "{warnings:?}");
    assert!(keyword.reminder.contains("{if has_pt()"));
}
