use super::*;
use crate::Card;
use crate::keywords::Keyword;

fn card(toml: &str) -> Card {
    Card::from_toml(toml).unwrap()
}

fn ids(card: &Card, checks: &Checks) -> Vec<&'static str> {
    lint(card, checks, &[]).into_iter().map(|lint| lint.id).collect()
}

fn one(text: &str) -> Checks {
    let checks = parse(text);
    assert_eq!(checks.error, None, "{text}");
    assert_eq!(checks.checks.len(), 1);
    checks
}

const ELF: &str = r#"
name = "Grove Watcher"
mana_cost = "{1}{G}"
type_line = "Creature — Elf Scout"
rarity = "common"
rules_text = "Hexproof\nWhen this creature enters, scry 1."
power = "2"
toughness = "2"
"#;

#[test]
fn forbidden_words_at_a_rarity() {
    let checks = one(r#"
[[check]]
id = "no-hexproof-at-common"
severity = "warning"
message = "No hexproof at common"
fix = "Use ward {1}, or make it uncommon."
rarity = "common"
forbid_words = ["hexproof", "shroud"]
"#);
    let lints = lint(&card(ELF), &checks, &[]);
    assert_eq!(lints.len(), 1);
    assert_eq!(lints[0].id, "no-hexproof-at-common");
    assert_eq!(lints[0].severity, Severity::Warn);
    assert_eq!(lints[0].message, "No hexproof at common: uses “hexproof”. Fix: Use ward {1}, or make it uncommon.");
    // Not at uncommon; not in reminder text.
    assert!(ids(&card(&ELF.replace("\"common\"", "\"uncommon\"")), &checks).is_empty());
    let reminder = ELF.replace("Hexproof\\n", "Ward {1} (It can't be the target of hexproof spells.)\\n");
    assert!(ids(&card(&reminder), &checks).is_empty());
}

#[test]
fn required_fields() {
    let checks = one("[[check]]\nid = \"flavor\"\nseverity = \"suggestion\"\nmessage = \"Commons have flavor text\"\n\
         rarity = [\"common\"]\nrequire_fields = [\"flavor_text\", \"art_prompt\"]\n");
    let lints = lint(&card(ELF), &checks, &[]);
    assert_eq!(lints[0].severity, Severity::Info);
    assert_eq!(lints[0].message, "Commons have flavor text: no flavor_text, art_prompt.");
    let full = format!("{ELF}flavor_text = \"Quiet.\"\nart_prompt = \"An elf.\"\n");
    assert!(ids(&card(&full), &checks).is_empty());
}

#[test]
fn rules_length_by_rarity_and_type() {
    let checks =
        one("[[check]]\nid = \"short-commons\"\nmessage = \"Common creatures stay short\"\nrarity = \"common\"\n\
         type = \"creature\"\nmax_rules_length = 20\n");
    let lints = lint(&card(ELF), &checks, &[]);
    assert!(lints[0].message.contains("its rules text is 43 characters, over 20"), "{}", lints[0].message);
    let sorcery = ELF.replace("Creature — Elf Scout", "Sorcery");
    assert!(ids(&card(&sorcery), &checks).is_empty());
}

#[test]
fn mana_value_limits_and_colors() {
    let checks =
        one("[[check]]\nid = \"cheap-green\"\nseverity = \"error\"\nmessage = \"Green commons cost 3 to 5\"\n\
         color = \"G\"\nmin_mana_value = 3\nmax_mana_value = 5\n");
    let lints = lint(&card(ELF), &checks, &[]);
    assert_eq!(lints[0].message, "Green commons cost 3 to 5: mana value 2, under 3.");
    assert_eq!(lints[0].severity, Severity::Error);
    assert!(ids(&card(&ELF.replace("{1}{G}", "{2}{G}")), &checks).is_empty());
    assert!(ids(&card(&ELF.replace("{1}{G}", "{U}")), &checks).is_empty(), "not green");
    let multi = one("[[check]]\nid = \"gold\"\nmessage = \"Gold\"\ncolor = \"M\"\nmax_mana_value = 1\n");
    assert!(ids(&card(ELF), &multi).is_empty());
    assert_eq!(ids(&card(&ELF.replace("{1}{G}", "{U}{G}")), &multi), ["gold"]);
}

#[test]
fn reminder_text_written_or_drawn() {
    let checks = one("[[check]]\nid = \"scry-reminder\"\nmessage = \"Explain scry\"\nrequire_reminder = \"scry\"\n");
    let lints = lint(&card(ELF), &checks, &[]);
    assert_eq!(lints[0].message, "Explain scry: “scry” without reminder text.");
    let written = ELF.replace("scry 1.", "scry 1. (Look at the top card of your library.)");
    assert!(ids(&card(&written), &checks).is_empty());
    // A set keyword whose reminder the app draws.
    let scry = Keyword { name: "Scry".into(), reminder: "Look.".into(), auto_reminder: true, ..Default::default() };
    assert!(lint(&card(ELF), &checks, &[scry]).is_empty());
}

#[test]
fn creature_types_from_the_lore() {
    let mut checks =
        one("[[check]]\nid = \"lore-types\"\nmessage = \"Use the set's creature types\"\nlore_creature_type = true\n");
    assert!(checks.uses_lore());
    let lints = lint(&card(ELF), &checks, &[]);
    assert_eq!(lints[0].message, "Use the set's creature types: the lore has no creature-type pages yet.");
    checks.lore_types = vec!["Drake".into(), "Goblin".into()];
    let lints = lint(&card(ELF), &checks, &[]);
    assert_eq!(
        lints[0].message,
        "Use the set's creature types: “Elf Scout” isn't a creature type of the lore's (Drake, Goblin)."
    );
    checks.lore_types.push("Elf".into());
    assert!(ids(&card(ELF), &checks).is_empty());
    assert!(ids(&card(&ELF.replace("Creature — Elf Scout", "Instant")), &checks).is_empty());
}

#[test]
fn creature_types_load_from_the_lore_pages() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("lore/creature types")).unwrap();
    std::fs::write(dir.path().join("lore/creature types/elves.md"), "# Elves\n\nCreature type: Elf\n").unwrap();
    std::fs::write(dir.path().join(CHECKS_FILE), "[[check]]\nid = \"t\"\nmessage = \"T\"\nlore_creature_type = true\n")
        .unwrap();
    let checks = load(dir.path(), &Default::default());
    assert_eq!(checks.lore_types, ["Elf"]);
    let set = crate::project::load_set(dir.path()).unwrap();
    assert_eq!(set.checks, checks);
    assert!(crate::lint::lint_for_set(&card(ELF), &set).iter().all(|lint| lint.id != "t"));
}

#[test]
fn patterns_on_a_field() {
    let checks = parse(
        r#"
[[check]]
id = "quoted-flavor"
message = "Flavor text is a quote"
field = "flavor_text"
matches = '^“.*”'

[[check]]
id = "no-you-may"
message = "Write it plainly"
not_matches = '(?i)you may'
"#,
    );
    assert_eq!(checks.error, None);
    let elf = format!("{ELF}flavor_text = \"Quiet.\"\n");
    let lints = lint(&card(&elf), &checks, &[]);
    assert_eq!(lints.len(), 1);
    assert_eq!(lints[0].message, "Flavor text is a quote: its flavor_text doesn't match /^“.*”/.");
    let may = ELF.replace("scry 1", "you may scry 1");
    let lints: Vec<String> = lint(&card(&may), &checks, &[]).into_iter().map(|l| l.message).collect();
    assert!(
        lints.contains(&"Write it plainly: its rules_text has “you may” (/(?i)you may/).".to_string()),
        "{lints:?}"
    );
    assert_eq!(checks.fields("quoted-flavor"), ["flavor_text"]);
}

#[test]
fn a_later_face_is_named() {
    let checks = one("[[check]]\nid = \"no-flying\"\nmessage = \"No flying\"\nforbid_words = \"flying\"\n");
    let dfc = r#"
name = "Front"
layout = "transform"
type_line = "Creature — Human"
rules_text = "Vigilance"
[[faces]]
name = "Back"
type_line = "Creature — Bat"
rules_text = "Flying"
"#;
    let lints = lint(&card(dfc), &checks, &[]);
    assert_eq!(lints.len(), 1);
    assert_eq!(lints[0].message, "Back: No flying: uses “flying”.");
}

#[test]
fn a_broken_file_is_one_error() {
    let broken = parse("[[check]\nid = 1");
    assert!(broken.checks.is_empty());
    let lint = broken.file_lint().unwrap();
    assert_eq!(lint.id, FILE_LINT);
    assert_eq!(lint.severity, Severity::Error);
    assert!(lint.message.starts_with("checks.toml has a mistake (its checks don't run): "), "{}", lint.message);
    assert!(lint.message.contains("line 1"), "{}", lint.message);
    assert_eq!(parse("").file_lint(), None);
}

#[test]
fn a_wrong_check_leaves_the_others() {
    let checks = parse(
        r#"
[[check]]
id = "good"
message = "Fine"
forbid_words = "shroud"

[[check]]
id = "bad-regex"
message = "Broken"
matches = "("

[[check]]
id = "Bad Id"
message = "x"
max_rules_length = 3

[[check]]
id = "typo"
message = "x"
forbid_word = "x"

[[check]]
id = "nothing"
message = "x"

[[check]]
id = "good"
message = "Again"
max_rules_length = 3

[[check]]
id = "rare"
message = "x"
rarity = "legendary"
max_rules_length = 3
"#,
    );
    assert_eq!(checks.checks.len(), 1);
    let error = checks.error.clone().unwrap();
    for part in [
        "check bad-regex: the pattern \"(\" isn't a valid regular expression",
        "check Bad Id: the id \"Bad Id\" isn't kebab-case",
        "check typo: unknown field `forbid_word`",
        "check nothing: nothing to check",
        "check good: the id is used twice",
        "check rare: rarity \"legendary\"",
    ] {
        assert!(error.contains(part), "{part} in {error}");
    }
    assert!(checks.file_lint().unwrap().message.contains("(the others run)"));
}

#[test]
fn checks_compare_by_their_file() {
    let text = "[[check]]\nid = \"a\"\nmessage = \"A\"\nmax_rules_length = 3\n";
    assert_eq!(parse(text), parse(text));
    assert_ne!(parse(text), parse(&text.replace('3', "4")));
    assert_eq!(parse(text).checks[0].id, parse(text).checks[0].id);
}
