use super::*;

fn card(text: &str) -> Card {
    Card::from_toml(text).unwrap()
}

fn ids(card: &Card) -> Vec<&'static str> {
    lint(card).iter().map(|lint| lint.id).collect()
}

fn find(card: &Card, id: &str) -> Lint {
    lint(card).into_iter().find(|lint| lint.id == id).unwrap_or_else(|| panic!("no {id} in {:?}", ids(card)))
}

fn fixed(card: &Card, id: &str, field: &str) -> Option<String> {
    let fix = find(card, id).fix.expect("a fix");
    fix.edits.into_iter().find(|edit| edit.field == field)?.value
}

const BEAR: &str = r#"name = "Grizzly Bears"
mana_cost = "{1}{G}"
type_line = "Creature — Bear"
art_prompt = "A bear"
power = "2"
toughness = "2"
"#;

#[test]
fn a_clean_vanilla_creature_has_no_lints() {
    assert!(lint(&card(BEAR)).is_empty(), "{:?}", ids(&card(BEAR)));
}

#[test]
fn self_name_becomes_this_creature() {
    let mut bear = card(BEAR);
    bear.rules_text = Some("When Grizzly Bears enters, draw a card.\n{T}: Grizzly Bears gets +1/+1.".into());
    assert_eq!(find(&bear, "self-name").severity, Severity::Warn);
    assert_eq!(
        fixed(&bear, "self-name", "rules_text").unwrap(),
        "When this creature enters, draw a card.\n{T}: This creature gets +1/+1."
    );
    // Legendary cards keep their name.
    bear.type_line = Some("Legendary Creature — Bear".into());
    assert!(!ids(&bear).contains(&"self-name"));
}

#[test]
fn self_name_skips_named_and_suggests_this_spell() {
    let bolt = card(
        "name = \"Bolt\"\ntype_line = \"Instant\"\nart_prompt = \"x\"\nrules_text = \"Bolt deals 3 damage to any target. Search for a card named Bolt.\"\n",
    );
    let lint = find(&bolt, "self-name");
    assert_eq!(lint.severity, Severity::Info);
    assert_eq!(
        fixed(&bolt, "self-name", "rules_text").unwrap(),
        "This spell deals 3 damage to any target. Search for a card named Bolt."
    );
}

#[test]
fn cardname_and_etb() {
    let mut bear = card(BEAR);
    bear.rules_text = Some("When CARDNAME enters the battlefield, ~ fights up to one target creature.".into());
    assert_eq!(
        fixed(&bear, "cardname", "rules_text").unwrap(),
        "When this creature enters the battlefield, this creature fights up to one target creature."
    );
    assert_eq!(
        fixed(&bear, "etb-wording", "rules_text").unwrap(),
        "When CARDNAME enters, ~ fights up to one target creature."
    );
    bear.name = "Ursa, the Old".into();
    bear.type_line = Some("Legendary Creature — Bear".into());
    assert!(fixed(&bear, "cardname", "rules_text").unwrap().starts_with("When Ursa enters"));
}

#[test]
fn hyphens_and_dashes() {
    let mut walker = card(
        "name = \"J\"\ntype_line = \"Legendary Planeswalker - Jace\"\nloyalty = 3\nart_prompt = \"x\"\nrules_text = \"+1: Draw a card.\\n-2: Return target creature.\\nLandfall - Scry 1.\"\n",
    );
    assert_eq!(fixed(&walker, "type-line-hyphen", "type_line").unwrap(), "Legendary Planeswalker — Jace");
    assert_eq!(
        fixed(&walker, "loyalty-hyphen", "rules_text").unwrap(),
        "+1: Draw a card.\n−2: Return target creature.\nLandfall - Scry 1."
    );
    assert!(fixed(&walker, "rules-hyphen", "rules_text").unwrap().ends_with("Landfall — Scry 1."));
    walker.type_line = Some("Legendary Planeswalker Jace".into());
    assert_eq!(find(&walker, "type-line-dash").severity, Severity::Error);
    assert_eq!(fixed(&walker, "type-line-dash", "type_line").unwrap(), "Legendary Planeswalker — Jace");
    walker.loyalty = None;
    assert!(ids(&walker).contains(&"loyalty-missing"));
}

#[test]
fn power_toughness_checks() {
    let mut bear = card(BEAR);
    bear.toughness = None;
    assert!(ids(&bear).contains(&"pt-missing"));
    let mut sorcery = card(BEAR);
    sorcery.type_line = Some("Sorcery".into());
    sorcery.rules_text = Some("Draw a card.".into());
    let fix = find(&sorcery, "pt-non-creature").fix.unwrap();
    assert_eq!(fix.edits.len(), 2);
    assert!(fix.edits.iter().all(|edit| edit.value.is_none()));
    let mut vehicle = sorcery.clone();
    vehicle.type_line = Some("Artifact — Vehicle".into());
    assert!(!ids(&vehicle).contains(&"pt-non-creature"));
}

#[test]
fn keywords_join_and_order() {
    let mut angel = card(BEAR);
    angel.rules_text = Some("Flying\nVigilance".into());
    assert_eq!(fixed(&angel, "keywords-one-line", "rules_text").unwrap(), "Flying, vigilance");
    angel.rules_text = Some("Lifelink, flying, deathtouch\nWhen this creature enters, scry 1.".into());
    assert_eq!(
        fixed(&angel, "keyword-order", "rules_text").unwrap(),
        "Flying, deathtouch, lifelink\nWhen this creature enters, scry 1."
    );
    angel.rules_text = Some("Flash\nFlying, vigilance".into());
    assert!(lint(&angel).is_empty(), "{:?}", ids(&angel));
}

#[test]
fn reminder_text_at_common_only() {
    let mut bear = card(BEAR);
    bear.rules_text = Some("Prowess\nWard {2}".into());
    assert!(find(&bear, "reminder-text").message.contains("prowess"));
    bear.rules_text =
        Some("Prowess (Whenever you cast a noncreature spell, this creature gets +1/+1 until end of turn.)".into());
    assert!(!ids(&bear).contains(&"reminder-text"));
    bear.rules_text = Some("Prowess".into());
    bear.rarity = Some("rare".into());
    assert!(!ids(&bear).contains(&"reminder-text"));
}

#[test]
fn reminder_fix_preserves_other_lines_and_the_file() {
    let source = format!(
        "{BEAR}rules_text = \"Flying\\nPersist  \\nProwess\\nUndying\\n\" # keep\n[lang.sv]\nrules_text = 'Envishet'\n"
    );
    let fix = find(&card(&source), "reminder-text").fix.unwrap();
    let after = apply_fix(&source, &fix).unwrap();
    let updated = card(&after);
    let text = updated.rules_text.as_deref().unwrap();
    assert!(text.starts_with("Flying\nPersist (When this creature dies, if it had no -1/-1 counters"));
    assert!(text.contains("with a -1/-1 counter on it.)  \nProwess (Whenever"));
    assert!(text.ends_with("with a +1/+1 counter on it.)\n"));
    assert!(after.ends_with("# keep\n[lang.sv]\nrules_text = 'Envishet'\n"));
    assert!(!ids(&updated).contains(&"reminder-text"));
}

#[test]
fn reminder_fix_never_guesses_or_partly_fixes_a_face() {
    let mut bear = card(BEAR);
    for text in ["Persist, flying", "Persist — Something else", "Persist\nKicker {2}", "Scry 2"] {
        bear.rules_text = Some(text.into());
        assert!(find(&bear, "reminder-text").fix.is_none(), "{text}");
    }
    bear.type_line = Some("Enchantment".into());
    bear.rules_text = Some("Persist".into());
    assert!(find(&bear, "reminder-text").fix.is_none());
}

#[test]
fn reminder_fix_targets_the_back_and_respects_set_keywords() {
    let source = format!(
        "{BEAR}layout = 'transform'\n[[faces]]\nname = 'Night'\ntype_line = 'Creature'\nrules_text = 'Persist'\n"
    );
    let card = card(&source);
    let fix = find(&card, "reminder-text").fix.unwrap();
    assert_eq!(fix.face, 1);
    let updated = apply_fix(&source, &fix).unwrap();
    assert_eq!(updated.split_once("[[faces]]").unwrap().0, source.split_once("[[faces]]").unwrap().0);
    assert!(updated.contains("Persist (When this creature dies"));
    let own = crate::keywords::Keyword {
        name: "Persist".into(),
        reminder: "Do something else.".into(),
        ..Default::default()
    };
    assert!(lint_in_set(&card, &[own]).iter().all(|l| l.id != "reminder-text" || l.fix.is_none()));
}

#[test]
fn ability_words_want_italics() {
    let mut bear = card(BEAR);
    bear.rules_text = Some("Landfall — Whenever a land you control enters, draw a card.\nII — Draw.".into());
    assert_eq!(
        fixed(&bear, "ability-word", "rules_text").unwrap(),
        "<i>Landfall</i> — Whenever a land you control enters, draw a card.\nII — Draw."
    );
    bear.rules_text = Some("<i>Landfall</i> — Whenever a land you control enters, draw a card.".into());
    assert!(!ids(&bear).contains(&"ability-word"));
    bear.rules_text = Some("Choose one —\n• Draw a card.".into());
    assert!(!ids(&bear).contains(&"ability-word"));
}

#[test]
fn mana_cost_syntax() {
    let mut bear = card(BEAR);
    bear.mana_cost = Some("1G".into());
    assert_eq!(find(&bear, "mana-cost-syntax").severity, Severity::Error);
    assert_eq!(fixed(&bear, "mana-cost-syntax", "mana_cost").unwrap(), "{1}{G}");
    bear.mana_cost = Some("{1}{Q}{K}".into());
    assert!(find(&bear, "mana-cost-syntax").fix.is_none());
    bear.mana_cost = Some("{X}{G/W}{2/U}{B/P}".into());
    assert!(!ids(&bear).contains(&"mana-cost-syntax"));
}

#[test]
fn empty_rules_and_art_prompt() {
    let enchantment = card("name = \"E\"\ntype_line = \"Enchantment\"\n");
    assert_eq!(ids(&enchantment), ["empty-rules", "missing-art-prompt"]);
    let island = card("name = \"Island\"\ntype_line = \"Basic Land — Island\"\nart_prompt = \"x\"\n");
    assert!(lint(&island).is_empty());
}

#[test]
fn fixes_change_only_their_field() {
    let text = "# Bear\nname = \"Grizzly Bears\" # the name\ntype_line = \"Creature - Bear\" # kept comment\nrules_text = \"\"\"\nFlying\nVigilance\"\"\"\npower = 2\ntoughness = 2\n\n[ai]\nnote = \"x\"\n";
    let bear = card(text);
    let out = apply_fix(text, &find(&bear, "type-line-hyphen").fix.unwrap()).unwrap();
    assert_eq!(out, text.replace("Creature - Bear", "Creature — Bear"));
    let out = apply_fix(text, &find(&bear, "keywords-one-line").fix.unwrap()).unwrap();
    assert_eq!(out, text.replace("\"\"\"\nFlying\nVigilance\"\"\"", "\"Flying, vigilance\""));
    let one_line = "name = \"Shivan\"\ntype_line = \"Creature — Dragon\"\nrules_text = \"Flying\\n{R}: Shivan gets +1/+0 \\\"now\\\".\" # note\npower = 5\ntoughness = 5\n";
    let shivan = card(one_line);
    let out = apply_fix(one_line, &find(&shivan, "self-name").fix.unwrap()).unwrap();
    assert_eq!(out, one_line.replace("{R}: Shivan gets", "{R}: This creature gets"));
    assert_eq!(card(&out).rules_text.as_deref(), Some("Flying\n{R}: This creature gets +1/+0 \"now\"."));
    let mut sorcery = bear.clone();
    sorcery.type_line = Some("Sorcery".into());
    let out = apply_fix(text, &find(&sorcery, "pt-non-creature").fix.unwrap()).unwrap();
    assert!(!out.contains("power") && !out.contains("toughness") && out.contains("[ai]"));
}

#[test]
fn counts_and_summary() {
    let enchantment = card("name = \"E\"\ntype_line = \"Enchantment\"\npower = 1\ntoughness = 1\n");
    let lints = lint(&enchantment);
    assert_eq!(counts(&lints), [1, 2, 0]);
    assert!(summary(&lints).starts_with("error pt-non-creature:"));
}

#[test]
fn faces_are_linted_by_name_and_layouts_checked() {
    let split = card(
        "name = \"Fire\"\nlayout = \"split\"\nmana_cost = \"{1}{R}\"\ntype_line = \"Instant\"\nart_prompt = \"x\"\nrules_text = \"Fire deals 2 damage to any target.\"\n\n[[faces]]\nname = \"Ice\"\nmana_cost = \"{1}{U}\"\ntype_line = \"Instant\"\nart_prompt = \"y\"\npower = \"2\"\n",
    );
    let pt = find(&split, "pt-non-creature");
    assert!(pt.message.starts_with("Ice: "), "{}", pt.message);
    // Its fix edits Ice's `[[faces]]` table only.
    let fix = pt.fix.expect("a fix for the back face");
    assert_eq!(fix.face, 1);
    let text = "name = \"Fire\"\nlayout = \"split\"\nmana_cost = \"{1}{R}\"\ntype_line = \"Instant\"\nart_prompt = \"x\"\nrules_text = \"Fire deals 2 damage to any target.\"\n\n[[faces]]\nname = \"Ice\"\nmana_cost = \"{1}{U}\"\ntype_line = \"Instant\"\nart_prompt = \"y\"\npower = \"2\"\n";
    let out = apply_fix(text, &fix).unwrap();
    assert_eq!(out, text.replace("power = \"2\"\n", ""));
    assert!(ids(&split).contains(&"empty-rules"));
    let lone = card("name = \"Fire\"\nlayout = \"split\"\n");
    assert!(ids(&lone).contains(&"faces-missing"));
    assert!(ids(&card("name = \"x\"\nlayout = \"prototype\"\n")).contains(&"layout-unknown"));
    let meld = ids(&card("name = \"x\"\nlayout = \"meld\"\n"));
    assert!(meld.contains(&"meld-with-missing") && meld.contains(&"melds-into-missing"));
    assert!(ids(&card("name = \"x\"\ntype_line = \"Battle — Siege\"\n")).contains(&"defense-missing"));
    // An adventure shares its creature's art.
    let adventure = card(
        "name = \"Giant\"\nlayout = \"adventure\"\nart_prompt = \"a giant\"\n\n[[faces]]\nname = \"Stomp\"\ntype_line = \"Instant — Adventure\"\nrules_text = \"Stomp deals 2 damage to any target.\"\n",
    );
    assert!(!ids(&adventure).contains(&"missing-art-prompt"), "{:?}", ids(&adventure));
}

#[test]
fn back_face_fixes_edit_that_face_only() {
    let text = "name = \"Day\"\nlayout = \"transform\"\nmana_cost = \"{1}{W}\"\ntype_line = \"Creature — Human\"\npower = \"2\"\ntoughness = \"2\"\nart_prompt = \"x\"\nrules_text = \"When Day enters the battlefield, draw a card.\" # front\n\n[[faces]]\nname = \"Night\"\ntype_line = \"Creature — Werewolf\"\npower = \"4\"\ntoughness = \"4\"\nart_prompt = \"y\"\nrules_text = \"When Night enters the battlefield, it deals 2 damage to any target.\" # back\n";
    let card = card(text);
    let fixes: Vec<Fix> =
        lint(&card).into_iter().filter(|lint| lint.id == "self-name").filter_map(|lint| lint.fix).collect();
    let back = fixes.iter().find(|fix| fix.face == 1).expect("a fix on Night");
    let out = apply_fix(text, back).unwrap();
    let (front, faces) = out.split_once("[[faces]]").unwrap();
    assert!(front.contains("When Day enters the battlefield"), "{out}");
    assert!(faces.contains("When this creature enters the battlefield, it deals"), "{out}");
    assert!(faces.contains("# back"), "{out}");
    // A fix for a face the card hasn't is an error, not a write elsewhere.
    assert!(apply_fix(text, &Fix { face: 3, ..back.clone() }).is_err());
}

#[test]
fn fix_all_of_fixes_every_face_and_only_its_kind() {
    let root = tempfile::tempdir().unwrap();
    let text = "name = \"Day\"\nlayout = \"transform\"\nmana_cost = \"{1}{W}\"\ntype_line = \"Creature — Human\"\npower = \"2\"\ntoughness = \"2\"\nart_prompt = \"x\"\nrules_text = \"When Day enters the battlefield, draw a card.\" # front\n\n[[faces]]\nname = \"Night\"\ntype_line = \"Creature — Werewolf\"\npower = \"4\"\ntoughness = \"4\"\nart_prompt = \"y\"\nrules_text = \"When Night enters the battlefield, it deals 2 damage to any target.\" # back\n";
    let out = fix_all_of(root.path(), text, "self-name", &crate::SetMeta::default()).unwrap().expect("fixed");
    let (front, faces) = out.split_once("[[faces]]").unwrap();
    assert!(front.contains("\"When this creature enters the battlefield, draw a card.\" # front"), "{out}");
    assert!(
        faces.contains("\"When this creature enters the battlefield, it deals 2 damage to any target.\" # back"),
        "{out}"
    );
    // Then etb-wording, on both faces, the rest untouched.
    let out = fix_all_of(root.path(), &out, "etb-wording", &crate::SetMeta::default()).unwrap().expect("fixed");
    assert_eq!(out.matches("enters, ").count(), 2, "{out}");
    assert!(out.contains("power = \"4\""));
    // Nothing left of that kind, or no fix for it: none.
    assert_eq!(fix_all_of(root.path(), &out, "etb-wording", &crate::SetMeta::default()).unwrap(), None);
    assert_eq!(fix_all_of(root.path(), BEAR, "pt-missing", &crate::SetMeta::default()).unwrap(), None);
}

#[test]
fn an_art_prompt_not_in_english_is_flagged() {
    use super::art_prompt::not_english;
    let swedish = "En gammal druid står i en skog av björkar, sett nerifrån, med ljus som faller genom löven";
    assert!(not_english(swedish, &[]));
    let german = "Ein alter Druide steht mit seinem Stab in einem Wald aus Birken und das Licht fällt";
    assert!(not_english(german, &[]));
    let english = "An old druid standing in a birch forest, seen from below, light falling through the leaves";
    assert!(!not_english(english, &[]));
    // Short prompts and names alone aren't judged.
    assert!(!not_english("Äldste av tre björkskogar", &[]));
    assert!(!not_english("En druid i skogen", &[]));
    // An English prompt quoting a Swedish card name, in quotes or as the card's name.
    let quoting = "An old druid standing in a birch forest beneath a banner reading \"Äldste av tre björkskogar\"";
    assert!(!not_english(quoting, &[]));
    let named = "Äldste av tre björkskogar, an old druid in a birch forest at dawn, oil painting";
    assert!(!not_english(named, &["Äldste av tre björkskogar"]));
    // A loan word or two with accents doesn't make it foreign.
    assert!(!not_english("A café on the corner of a rainy street, a tired fiancée waiting by the door", &[]));

    let flagged = card(&BEAR.replace("art_prompt = \"A bear\"", &format!("art_prompt = \"{swedish}\"")));
    let lint = find(&flagged, "art-prompt-language");
    assert_eq!(lint.severity, Severity::Warn);
    assert!(lint.message.starts_with("Art prompt isn't in English"), "{}", lint.message);
    assert!(lint.fix.is_none());
    let translated = format!("{BEAR}\n[lang.sv]\nname = \"Grizzlybjörnar\"\n").replace(
        "art_prompt = \"A bear\"",
        "art_prompt = \"Grizzlybjörnar, two brown bears in a pine forest at dusk\"",
    );
    assert!(!ids(&card(&translated)).contains(&"art-prompt-language"));
}

#[test]
fn an_art_prompt_with_style_words_gets_a_warning() {
    use super::art_prompt_style::style_words;
    // fc-io/swe's Höök of Ekesberget, drawn in Red Ochre and Moonlight.
    let hook = "In fine sepia ink and red-ochre gouache, look east over Höök’s broad, wool-clad shoulder on \
                Ekesberget, spruce tips level with his belt, as he squints along his outstretched tattooed arm to \
                the far side of the blue-gray Klarälven, where his boulder sends Aurén’s felt hat spinning";
    assert_eq!(style_words(hook, &["Höök of Ekesberget"]), ["sepia ink", "gouache"]);
    assert_eq!(
        style_words("A tomte in a red ochre palette, watercolor, in the style of John Bauer, cinematic", &[]),
        ["palette", "watercolor", "in the style of", "john bauer", "cinematic"]
    );
    assert_eq!(style_words("A heron on a moonlit shore, moonlit palette", &[]), ["palette"]);
    assert_eq!(
        style_words("Cel-shaded knight, 3D render, golden hour", &[]),
        ["cel shaded", "3d render", "golden hour"]
    );
    // Content: colors of things, the moon in the scene, painted things, the framing.
    for content in [
        "A giant in a red cloak hurls a boulder across the river",
        "Moonlight on the water as a troll wades out to the ferry",
        "A low view of a shield-maiden with a painted shield, looking up at a burning watchtower",
        "A close-up of a charcoal burner's hands over the warm embers of a kiln",
    ] {
        assert!(style_words(content, &[]).is_empty(), "{content}: {:?}", style_words(content, &[]));
    }
    // Quoted text and the card's names are left out.
    assert!(style_words("A banner reading \"Moody Style\" over a gate", &[]).is_empty());
    assert!(style_words("The Painterly Hermit sweeps her hut", &["The Painterly Hermit"]).is_empty());

    let flagged = card(&BEAR.replace("art_prompt = \"A bear\"", "art_prompt = \"A bear in the woods, oil painting\""));
    let lint = find(&flagged, "art-prompt-style");
    assert_eq!(lint.severity, Severity::Warn);
    assert!(lint.message.starts_with("Art prompt has style words (\"oil painting\")"), "{}", lint.message);
    assert!(lint.message.contains("the card's art style"), "{}", lint.message);
    assert!(lint.fix.is_none());
    assert!(!ids(&card(BEAR)).contains(&"art-prompt-style"));
}

#[test]
fn each_of_several_art_prompts_is_linted_by_number() {
    let swedish = "En gammal druid står i en björkskog och ser mot himlen medan solen går upp över sjön";
    let prompts = format!("art_prompt = [\"A bear\", \"A bear in the woods, oil painting\", \"{swedish}\", \" \"]");
    let flagged = card(&BEAR.replace("art_prompt = \"A bear\"", &prompts));
    let messages = |id| lint(&flagged).into_iter().filter(|l| l.id == id).map(|l| l.message).collect::<Vec<_>>();
    let style = messages("art-prompt-style");
    assert_eq!(style.len(), 1);
    assert!(style[0].starts_with("Art prompt 2 has style words (\"oil painting\")"), "{style:?}");
    let language = messages("art-prompt-language");
    assert!(language.len() == 1 && language[0].starts_with("Art prompt 3 isn't in English"), "{language:?}");
    let missing = messages("missing-art-prompt");
    assert_eq!(missing, ["Art prompt 4 is empty: say what the art should show, or remove it."]);
    // The first alone, clean: nothing.
    assert!(
        ids(&card(&BEAR.replace("art_prompt = \"A bear\"", "art_prompt = [\"A bear\", \"Two bears\"]"))).is_empty()
    );
    // A back face's second prompt names the face too.
    let back = format!("{BEAR}\n[[faces]]\nname = \"Ursa\"\ntype_line = \"Creature — Bear\"\nart_prompt = [\"A bear\", \"Ursa, watercolor\"]\n")
        .replace("name = \"Grizzly Bears\"", "name = \"Grizzly Bears\"\nlayout = \"transform\"");
    let found: Vec<String> =
        lint(&card(&back)).into_iter().filter(|l| l.id == "art-prompt-style").map(|l| l.message).collect();
    assert!(found.len() == 1 && found[0].starts_with("Ursa: Art prompt 2 has style words"), "{found:?}");
}

#[test]
fn sagas_classes_and_runes_want_their_reminder_text() {
    let saga = card(
        "name = \"Tale\"\nmana_cost = \"{1}{W}\"\ntype_line = \"Enchantment — Saga\"\nart_prompt = \"A tale\"\nrules_text = \"I, II — You gain 1 life.\\nIV — Draw a card.\"",
    );
    let found = find(&saga, "type-reminder");
    assert_eq!(found.severity, Severity::Warn);
    let saga_fix = fixed(&saga, "type-reminder", "rules_text").unwrap();
    assert!(
        saga_fix.starts_with(
            "(As this Saga enters and after your draw step, add a lore counter. Sacrifice after IV.)\nI, II"
        ),
        "{saga_fix}"
    );
    let mut class = card(
        "name = \"Druid Class\"\nmana_cost = \"{1}{G}\"\ntype_line = \"Enchantment — Class\"\nart_prompt = \"A druid\"\nrules_text = \"You gain 1 life.\"",
    );
    assert!(fixed(&class, "type-reminder", "rules_text").unwrap().starts_with(super::type_reminder::CLASS_REMINDER));
    class.rules_text = Some(format!("{}\nYou gain 1 life.", super::type_reminder::CLASS_REMINDER));
    assert!(!ids(&class).contains(&"type-reminder"));
    // A Rune (the bundled set card type): a message, no fix.
    let mut rune = card(
        "name = \"Ember Seal\"\nmana_cost = \"{R}\"\ntype_line = \"Rune\"\ngalder = 3\nart_prompt = \"A seal\"\nrules_text = \"Whenever a source deals damage to this Rune, remove that many Galder counters from it.\"",
    );
    let found = find(&rune, "type-reminder");
    assert!(found.message.contains("Rune") && found.fix.is_none(), "{found:?}");
    rune.rules_text =
        Some(format!("(Either player may use or attack this Rune.)\n{}", rune.rules_text.clone().unwrap()));
    assert!(!ids(&rune).contains(&"type-reminder"));
    // An Enchantment — Rune is no Rune; auto_reminder = false turns it off.
    let mut plain = card(
        "name = \"Glyph\"\nmana_cost = \"{R}\"\ntype_line = \"Enchantment — Rune\"\nart_prompt = \"A glyph\"\nrules_text = \"Draw a card.\"",
    );
    assert!(!ids(&plain).contains(&"type-reminder"));
    let mut quiet = saga.clone();
    quiet.auto_reminder = Some(false);
    assert!(!ids(&quiet).contains(&"type-reminder"));
    plain.type_line = Some("Creature — Bear".into());
    assert!(!ids(&plain).contains(&"type-reminder"));
}
