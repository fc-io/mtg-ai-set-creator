use std::path::Path;

use card::Card;
use card::attribution::AgentMark;
use card::history::{Author, History};

use super::*;
use crate::agent::prompt;

const HOUND: &str =
    "name = \"Ember Hound\"\nmana_cost = \"{1}{R}\"\ntype_line = \"Creature — Dog\"\nrarity = \"common\"\n";

fn write(root: &Path, file: &str, text: &str) {
    let path = root.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn hound(rules: &str, flavor: &str) -> String {
    format!("{HOUND}rules_text = \"{rules}\"\nflavor_text = \"{flavor}\"\npower = \"2\"\ntoughness = \"2\"\n")
}

fn agent(prompt: &str) -> AgentMark {
    AgentMark::new("codex", "gpt-test", "Fredrik <f@example.invalid>").with_prompt(prompt)
}

/// A set whose Ember Hound the user made, then the agent gave haste
/// (asked "Give the red commons haste"), with a Wind Drake the user made.
fn set() -> (tempfile::TempDir, History) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "set.toml", "name = \"Test\"\n");
    write(root, "card/ember_hound.toml", &hound("Trample", "It smells the coast burning."));
    write(root, "card/wind_drake.toml", "name = \"Wind Drake\"\nmana_cost = \"{2}{U}\"\n");
    let history = History::open(root).unwrap();
    history.commit("Snapshot on opening").unwrap();
    write(root, "card/ember_hound.toml", &hound("Haste", "It smells the coast burning."));
    history.commit_as("Agent: updated card/ember_hound.toml", Some(&agent("Give the red commons haste"))).unwrap();
    (dir, history)
}

fn context(root: &Path, active: Option<&str>) -> AgentContext {
    let cards = card::project::card_files(root)
        .into_iter()
        .map(|path| {
            let card = Card::from_toml(&std::fs::read_to_string(&path).unwrap()).unwrap();
            (path, card)
        })
        .collect();
    let active = active.map(|file| {
        let path = root.join(file);
        let text = std::fs::read_to_string(&path).unwrap();
        (path, text)
    });
    AgentContext { root: root.to_path_buf(), cards, active, ..Default::default() }
}

#[test]
fn recent_changes_say_who_asked_what_and_the_fields_it_set() {
    let (dir, history) = set();
    let root = dir.path();
    std::fs::rename(root.join("card/wind_drake.toml"), root.join("card/gale_drake.toml")).unwrap();
    history.commit("Rename card/wind_drake.toml to card/gale_drake.toml").unwrap();
    let commits = recent::collect(&history);
    assert_eq!(commits.len(), 3, "{commits:?}");
    let rename = &commits[0];
    assert!(!rename.agent);
    assert_eq!(rename.files[0].change, card::news::Change::Renamed { from: "card/wind_drake.toml".into() });
    let haste = &commits[1];
    assert!(haste.agent);
    assert_eq!(haste.asked.as_deref(), Some("Give the red commons haste"));
    assert_eq!(haste.files[0].name.as_deref(), Some("Ember Hound"));

    let section = recent::prompt_section(&commits, crate::agent::threads::now() as i64);
    assert!(section.starts_with("\n# Recent changes"), "{section}");
    assert!(section.contains("your answer to \"Give the red commons haste\" (asked by the user)"), "{section}");
    assert!(section.contains("card/ember_hound.toml (Ember Hound): rules_text: \"Trample\" → \"Haste\""), "{section}");
    assert!(section.contains("card/gale_drake.toml (Wind Drake): renamed from card/wind_drake.toml"), "{section}");
    assert!(section.contains("just now, the user:"), "{section}");
    // The session's hash leaves the times out.
    assert!(!recent::prompt_section(&commits, 0).contains("just now"));
}

#[test]
fn an_undo_and_an_archive_say_so() {
    let (dir, history) = set();
    let root = dir.path();
    write(root, "card/ember_hound.toml", &hound("Trample", "It smells the coast burning."));
    history.commit("Undo Agent: updated card/ember_hound.toml").unwrap();
    std::fs::remove_file(root.join("card/wind_drake.toml")).unwrap();
    history.commit("Archive card/wind_drake.toml").unwrap();
    let section = recent::prompt_section(&recent::collect(&history), 0);
    assert!(section.contains("- the user:\n  - card/wind_drake.toml (Wind Drake): archived"), "{section}");
    assert!(section.contains("the user undid your answer (Undo Agent: updated card/ember_hound.toml)"), "{section}");
}

#[test]
fn a_field_belongs_to_whoever_last_changed_it() {
    let user = |text: &str| (Author::You, Some(text.to_string()));
    let agent = |text: &str| (Author::Agent, Some(text.to_string()));
    let first = hound("Trample", "Old.");
    let haste = hound("Haste", "Old.");
    // Newest first: the agent's haste over the user's first version.
    let versions = [agent(&haste), user(&first)];
    let who = authorship::from_versions(&haste, &versions);
    assert_eq!(who.agent, ["rules_text"]);
    assert_eq!(who.user, ["name", "mana_cost", "type_line", "power", "toughness", "flavor_text"]);
    assert!(who.is_mixed());
    // The user's edit not yet committed is theirs.
    let now = hound("Haste", "Mine now.");
    let who = authorship::from_versions(&now, &versions);
    assert!(who.user.contains(&"flavor_text".to_string()) && who.agent == ["rules_text"]);
    // A card the agent made and the user then rewrote the flavor of.
    let made = hound("Haste", "Theirs.");
    let who = authorship::from_versions(&now, &[user(&now), agent(&made)]);
    assert_eq!(who.user, ["flavor_text"]);
    // A card only the user wrote is nothing to mark.
    assert!(!authorship::from_versions(&first, &[user(&first)]).is_mixed());
    // A later face's field by its name.
    let dfc = format!("{haste}\n[[faces]]\nname = \"Back\"\nflavor_text = \"B\"\n");
    let who = authorship::from_versions(&dfc, &[user(&dfc), agent(&haste)]);
    assert!(who.user.contains(&"Back: flavor_text".to_string()) && who.user.contains(&"Back: name".to_string()));
}

#[test]
fn the_open_card_and_the_cards_in_full_say_which_fields_the_user_wrote() {
    let (dir, _history) = set();
    let root = dir.path();
    let mut context = context(root, Some("card/ember_hound.toml"));
    context.memory = collect(&context, "Make it better");
    let user = context.memory.user_fields(&root.join("card/ember_hound.toml")).expect("marked");
    assert!(user.contains(&"flavor_text".to_string()) && !user.contains(&"rules_text".to_string()), "{user:?}");
    assert!(context.memory.user_fields(&root.join("card/wind_drake.toml")).is_none(), "the user's alone");
    let text = prompt::user_prompt(&context, &[], "Make it better");
    let open = text.split("# The open card").nth(1).unwrap();
    assert!(
        open.contains("Written by the user (keep their text unless the request asks to change these fields): name, mana_cost, type_line, power, toughness, flavor_text"),
        "{open}"
    );
}

#[test]
fn rewrites_and_undos_are_recorded_once_with_what_the_user_kept() {
    let (dir, history) = set();
    let root = dir.path();
    // The user rewrites the agent's rules soon after.
    write(root, "card/ember_hound.toml", &hound("Haste, trample", "It smells the coast burning."));
    history.commit("Edit card/ember_hound.toml").unwrap();
    let found = rejected::scan(&history);
    assert_eq!(found.rejected.len(), 1, "{:?}", found.rejected);
    let r = &found.rejected[0];
    assert_eq!((r.field.as_str(), r.kind), ("rules_text", rejected::Kind::Rewritten));
    assert_eq!((r.wrote.as_deref(), r.kept.as_deref()), (Some("Haste"), Some("Haste, trample")));
    assert_eq!(r.asked.as_deref(), Some("Give the red commons haste"));
    // Read once: scanning again adds nothing.
    assert_eq!(rejected::scan(&history).rejected.len(), 1);
    assert!(root.join(rejected::FILE).is_file());

    // An answer undone: the field it set goes back.
    write(root, "card/ember_hound.toml", &hound("Menace", "It smells the coast burning."));
    history.commit_as("Agent: updated card/ember_hound.toml", Some(&agent("Give it menace"))).unwrap();
    write(root, "card/ember_hound.toml", &hound("Haste, trample", "It smells the coast burning."));
    history.commit("Undo Agent: updated card/ember_hound.toml").unwrap();
    let found = rejected::scan(&history).rejected;
    let undo = found.last().unwrap();
    assert_eq!(
        (undo.kind, undo.wrote.as_deref(), undo.kept.as_deref()),
        (rejected::Kind::Undone, Some("Menace"), Some("Haste, trample"))
    );
    // Redone: the answer stands again, and is the agent's text.
    write(root, "card/ember_hound.toml", &hound("Menace", "It smells the coast burning."));
    history.commit("Redo Agent: updated card/ember_hound.toml").unwrap();
    assert_eq!(rejected::scan(&history).rejected.len(), 1, "only the first is left");
    assert_eq!(rejected::load(root).rejected.len(), 1, "in the file too");
    let recent = recent::prompt_section(&recent::collect(&history), 0);
    let line = "the user took that undo back, so your answer stands again (Redo Agent: updated card/ember_hound.toml)";
    assert!(recent.contains(line), "{recent}");
    let now = hound("Menace", "It smells the coast burning.");
    let who = authorship::of_each(&history, &[("card/ember_hound.toml".into(), now)]).remove(0).unwrap();
    assert!(who.agent.contains(&"rules_text".to_string()), "{who:?}");
    // Undone a second time: rejected again, once, with what was asked.
    write(root, "card/ember_hound.toml", &hound("Haste, trample", "It smells the coast burning."));
    history.commit("Undo Agent: updated card/ember_hound.toml").unwrap();
    let found = rejected::scan(&history).rejected;
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!((found[1].kind, found[1].wrote.as_deref()), (rejected::Kind::Undone, Some("Menace")));
    assert_eq!(found[1].asked.as_deref(), Some("Give it menace"));
    // A user's edit after the user's own isn't a rejection.
    write(root, "card/ember_hound.toml", &hound("Haste, trample, reach", "It smells the coast burning."));
    history.commit("Edit card/ember_hound.toml").unwrap();
    assert_eq!(rejected::scan(&history).rejected.len(), 2);
}

fn rejection(field: &str, wrote: &str, kept: Option<&str>, time: i64) -> rejected::Rejection {
    rejected::Rejection {
        id: format!("c{time}"),
        time,
        file: format!("card/c{time}.toml"),
        name: None,
        field: field.into(),
        kind: rejected::Kind::Rewritten,
        wrote: Some(wrote.into()),
        kept: kept.map(str::to_string),
        asked: None,
    }
}

#[test]
fn a_repeated_kind_of_edit_suggests_a_rule_once() {
    let long = "The kiln remembers every name it has ever been given, and it burns them all.";
    let mut record = rejected::Record::default();
    for time in 1..=2 {
        record.rejected.push(rejection("flavor_text", long, Some("Burn bright."), time));
    }
    assert_eq!(rejected::suggest(&record), None, "twice isn't a pattern");
    record.rejected.push(rejection("Back: flavor_text", long, Some("Ash on the tongue."), 3));
    record.rejected.push(rejection("rules_text", "Haste", Some("Haste, trample"), 4));
    let suggestion = rejected::suggest(&record).expect("three shortened flavor texts");
    assert_eq!(suggestion.key, "flavor_text shorter");
    assert_eq!(suggestion.why, "You shortened the agent's flavor text 3 times.");
    assert_eq!(suggestion.rule, "Keep flavor text short: 4 words at most.");
    record.suggested.insert(suggestion.key, "dismissed".into());
    assert_eq!(rejected::suggest(&record), None, "never again");

    let removed: Vec<_> = (10..13).map(|t| rejection("art_prompt", "A scene", None, t)).collect();
    let record = rejected::Record { rejected: removed, ..Default::default() };
    assert_eq!(rejected::suggest(&record).unwrap().rule, "Leave art prompts empty unless asked.");
}

/// Each kind of rule reads as an instruction to the agent that the user
/// understands as it is: never "the user", never a quoted example.
#[test]
fn suggested_rules_read_plainly() {
    let long = "The kiln remembers every name it has ever been given, and it burns them all.";
    let three = |field: &str, wrote: &str, kept: Option<&str>, kind: rejected::Kind| {
        let rejected = (1..=3).map(|t| rejected::Rejection { kind, ..rejection(field, wrote, kept, t) }).collect();
        rejected::suggest(&rejected::Record { rejected, ..Default::default() }).expect(field)
    };
    let cases = [
        (
            three("rules_text", "Haste", Some("Haste, trample"), rejected::Kind::Undone),
            "You undid the agent's changes to rules text 3 times.",
            "Don't change rules text unless asked.",
        ),
        (
            three("art_prompt", "A scene", None, rejected::Kind::Rewritten),
            "You removed the agent's art prompts 3 times.",
            "Leave art prompts empty unless asked.",
        ),
        (
            three("flavor_text", long, Some("Burn bright."), rejected::Kind::Rewritten),
            "You shortened the agent's flavor text 3 times.",
            "Keep flavor text short: 2 words at most.",
        ),
        (
            three("rules_text", "Flying", Some("Flying, vigilance, lifelink"), rejected::Kind::Rewritten),
            "You lengthened the agent's rules text 3 times.",
            "Write fuller rules text: at least 3 words.",
        ),
    ];
    for (suggestion, why, rule) in cases {
        assert_eq!((suggestion.why.as_str(), suggestion.rule.as_str()), (why, rule));
        assert!(!suggestion.rule.to_lowercase().contains("the user"), "{}", suggestion.rule);
    }
}

/// A rewording the app can't put a name to (neither shorter, longer,
/// emptied nor undone) suggests no rule, however often it repeats.
#[test]
fn plain_rewordings_suggest_nothing() {
    let rejected: Vec<_> = (1..=6)
        .map(|t| rejection("rules_text", "Deal 3 damage to any target.", Some("It deals 3 damage to any target."), t))
        .collect();
    assert_eq!(rejected::category(&rejected[0]), "reworded");
    let mut record = rejected::Record { rejected, ..Default::default() };
    assert_eq!(rejected::suggest(&record), None);
    // A concrete kind beside them still is.
    let long = "The kiln remembers every name it has ever been given, and it burns them all.";
    record.rejected.extend((7..=9).map(|t| rejection("flavor_text", long, Some("Burn bright."), t)));
    assert_eq!(rejected::suggest(&record).unwrap().key, "flavor_text shorter");
}

#[test]
fn deciding_a_suggestion_is_recorded() {
    let dir = tempfile::tempdir().unwrap();
    rejected::decide(dir.path(), "flavor_text shorter", true).unwrap();
    assert_eq!(rejected::load(dir.path()).suggested["flavor_text shorter"], "accepted");
}

#[test]
fn the_most_relevant_rejections_go_with_a_request() {
    let now = 1_000_000;
    let old = now - 10 * 86_400;
    let rejected = vec![
        rejection("flavor_text", "Long.", Some("Short."), old),
        rejection("rules_text", "Haste", Some("Trample"), old + 1),
        rejection("name", "Sparky", Some("Ember Hound"), now - 60),
    ];
    let open = vec![format!("card/c{}.toml", old + 1)];
    let shown = rejected::relevant(&rejected, &open, "Write better flavor text", now);
    let fields: Vec<&str> = shown.iter().map(|r| r.field.as_str()).collect();
    // The open card's, then the field the message names, then today's.
    assert_eq!(fields, ["rules_text", "flavor_text", "name"]);
    assert!(rejected::relevant(&rejected, &[], "Make a card", now).iter().all(|r| r.field == "name"));
    let section = rejected::prompt_section(&shown);
    assert!(section.starts_with("\n# Rejected before"), "{section}");
    assert!(
        section.contains("card/c136000.toml flavor_text: you wrote \"Long.\"; the user kept \"Short.\""),
        "{section}"
    );
    assert_eq!(rejected::prompt_section(&[]), "");
}

#[test]
fn renumbering_the_agents_cards_is_never_a_rejection() {
    let (dir, history) = set();
    let root = dir.path();
    // The agent gives each new card the next free number; renumbering
    // moves it to its sorted place soon after.
    for (wrote, kept) in [("206", "086"), ("207", "098"), ("117", "116")] {
        let file = format!("card/drake_{wrote}.toml");
        write(root, &file, &format!("name = \"Drake {wrote}\"\ncollector_number = \"{wrote}\"\n"));
        history.commit_as(&format!("Agent: created {file}"), Some(&agent("Make a blue flier"))).unwrap();
        write(root, &file, &format!("name = \"Drake {wrote}\"\ncollector_number = \"{kept}\"\n"));
        history.commit("Renumber cards").unwrap();
    }
    let found = rejected::scan(&history);
    assert!(found.rejected.is_empty(), "{:?}", found.rejected);
    assert_eq!(found.suggestion, None);

    // In an edit that also rewrites the agent's flavor text, only that counts.
    let numbered = |flavor: &str, number: &str| format!("{}collector_number = \"{number}\"\n", hound("Haste", flavor));
    write(root, "card/ember_hound.toml", &numbered("Smoke on the wind.", "301"));
    history.commit_as("Agent: updated card/ember_hound.toml", Some(&agent("Number it"))).unwrap();
    write(root, "card/ember_hound.toml", &numbered("Ash.", "117"));
    history.commit("Edit card/ember_hound.toml").unwrap();
    let fields: Vec<String> = rejected::scan(&history).rejected.into_iter().map(|r| r.field).collect();
    assert_eq!(fields, ["flavor_text"]);
    assert!(!rejected::counts("Back: art") && !rejected::counts("printed_art"));
    assert!(rejected::counts("Back: flavor_text") && rejected::counts("art_prompt") && rejected::counts("lang"));
}

#[test]
fn twenty_old_collector_number_rejections_suggest_only_the_flavor_text_rule() {
    let mut record = rejected::Record::default();
    for time in 1..=20 {
        let (wrote, kept) = (format!("{}", 200 + time), format!("{:03}", 80 + time));
        record.rejected.push(rejection("collector_number", &wrote, Some(kept.as_str()), time));
    }
    let long = "The kiln remembers every name it has ever been given, and it burns them all.";
    for time in 21..=23 {
        record.rejected.push(rejection("flavor_text", long, Some("Burn bright."), time));
    }
    let suggestion = rejected::suggest(&record).expect("three shortened flavor texts");
    assert_eq!(suggestion.key, "flavor_text shorter");
    let mut decided = record.clone();
    decided.suggested.insert(suggestion.key, "dismissed".into());
    assert_eq!(rejected::suggest(&decided), None, "the collector numbers never suggest one");

    // A file written before they were left out: read without them, and
    // the next save drops them.
    let dir = tempfile::tempdir().unwrap();
    rejected::save(dir.path(), &record).unwrap();
    let loaded = rejected::load(dir.path());
    assert_eq!(loaded.rejected.len(), 3);
    assert!(loaded.rejected.iter().all(|r| r.field == "flavor_text"));
    rejected::decide(dir.path(), "flavor_text shorter", false).unwrap();
    let text = std::fs::read_to_string(dir.path().join(rejected::FILE)).unwrap();
    assert!(!text.contains("collector_number") && text.contains("Burn bright."), "{text}");
}

#[test]
fn collector_numbers_never_go_with_a_request() {
    let now = 1_000_000;
    let mut rejected: Vec<_> = (0..5).map(|t| rejection("collector_number", "206", Some("086"), now - t)).collect();
    rejected.push(rejection("Back: art", "card art/a.png", Some("card art/a-2.png"), now));
    rejected.push(rejection("flavor_text", "Long.", Some("Short."), now - 60));
    // Each the open card's, of a field the message names, and of today.
    let files: Vec<String> = rejected.iter().map(|r| r.file.clone()).collect();
    let shown = rejected::relevant(&rejected, &files, "Fix the collector number and the art", now);
    let fields: Vec<&str> = shown.iter().map(|r| r.field.as_str()).collect();
    assert_eq!(fields, ["flavor_text"]);
    assert!(!rejected::prompt_section(&shown).contains("collector_number"));
}

#[test]
fn notes_lines_are_added_once_and_removed_by_their_text() {
    let top = format!("{}\n\n{}\n\n", notes::HEADING, notes::INTRO);
    assert_eq!(
        top,
        "# Agent Instructions\n\nStanding instructions for the AI agent, sent with every AI request for this set. Edit them freely.\n\n"
    );
    let text = notes::edited("", &["Flavor text stays under 15 words.".into()], &[]);
    assert_eq!(text, format!("{top}- Flavor text stays under 15 words.\n"));
    let text = notes::edited(&text, &["- flavor text stays under 15 words.".into(), "No hybrid mana.".into()], &[]);
    assert_eq!(text, format!("{top}- Flavor text stays under 15 words.\n- No hybrid mana.\n"));
    let text = notes::edited(&text, &[], &["Flavor text stays under 15 words.".into()]);
    assert_eq!(text, format!("{top}- No hybrid mana.\n"));
    // The user's own text stays as it is (an older file's heading too).
    let own = "# Set notes\n\nWe decided on a dark tone.\n";
    assert_eq!(
        notes::edited(own, &["No dragons.".into()], &[]),
        "# Set notes\n\nWe decided on a dark tone.\n\n- No dragons.\n"
    );
}

#[test]
fn update_notes_is_a_file_change_with_its_lines() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "set.toml", "name = \"Test\"\n");
    write(root, "notes.md", "# Set notes\n\n- Old rule.\n");
    let context = AgentContext { root: root.to_path_buf(), ..Default::default() };
    let reply = crate::agent::actions::parse_reply(
        &context,
        "Saved.\n```actions\n{\"actions\": [{\"type\": \"update_notes\", \"add\": [\"No Goblins in red.\"], \"remove\": [\"Old rule.\"]}]}\n```",
    );
    assert!(reply.errors.is_empty(), "{:?}", reply.errors);
    let [AgentAction::PrintFiles(change)] = reply.actions.as_slice() else { panic!("{:?}", reply.actions) };
    assert_eq!(change.title, "Update notes.md");
    assert_eq!(change.summary, ["1 instruction added, 1 removed", "+ - No Goblins in red.", "− - Old rule."]);
    assert_eq!(change.writes, [(root.join("notes.md"), Some("# Set notes\n\n- No Goblins in red.\n".to_string()))]);
    let reply =
        crate::agent::actions::parse_reply(&context, "```actions\n{\"actions\": [{\"type\": \"update_notes\"}]}\n```");
    assert_eq!(reply.errors.len(), 1, "{:?}", reply.errors);
    // Written headless as the eval runner does.
    let outcome = crate::agent::apply_files::apply(root, vec![AgentAction::PrintFiles(change.clone())]);
    assert_eq!(std::fs::read_to_string(root.join("notes.md")).unwrap(), "# Set notes\n\n- No Goblins in red.\n");
    assert_eq!(outcome.applied[0].before.as_deref(), Some("# Set notes\n\n- Old rule.\n"));
}

use crate::agent::AgentAction;

#[test]
fn the_notes_go_in_full_near_the_top_and_the_history_parts_after_the_lore() {
    let (dir, history) = set();
    let root = dir.path();
    write(root, "notes.md", "# Set notes\n\n- Red creatures are Dwarves.\n");
    write(root, "card/ember_hound.toml", &hound("Haste, trample", "It smells the coast burning."));
    history.commit("Edit card/ember_hound.toml").unwrap();
    let mut context = context(root, Some("card/ember_hound.toml"));
    context.memory = collect(&context, "Make the rules text better");
    let sections = prompt::sections(&context, "Make the rules text better", true);
    let keys: Vec<&str> = sections.iter().map(|section| section.key).collect();
    let at = |key: &str| keys.iter().position(|k| *k == key).unwrap_or_else(|| panic!("no {key} in {keys:?}"));
    assert_eq!(at("notes"), at("rules") + 1, "{keys:?}");
    assert!(at("notes") < at("cards") && at("lore") < at("recent") && at("recent") < at("rejected"));
    assert!(at("rejected") < at("relevant"));
    let notes = &sections[at("notes")];
    assert!(notes.text.starts_with("# Agent Instructions (notes.md"), "{}", notes.text);
    assert!(notes.text.contains("- Red creatures are Dwarves."));
    assert!(!notes.per_message && notes.priority == prompt::Priority::LoreAlways);
    let rejected = &sections[at("rejected")];
    assert!(rejected.per_message && rejected.text.contains("you wrote \"Haste\"; the user kept \"Haste, trample\""));
    let recent = &sections[at("recent")];
    assert!(recent.stable.as_ref().is_some_and(|stable| !stable.contains("just now")));
    // Without memory, none of them.
    context.memory = Memory::default();
    let sections = prompt::sections(&context, "Make the rules text better", true);
    for key in ["notes", "recent", "rejected"] {
        assert!(sections.iter().all(|s| s.key != key || s.text.is_empty()), "{key}");
    }
}

#[test]
fn the_repair_round_names_the_users_fields() {
    let (dir, history) = set();
    let root = dir.path();
    // The agent writes a too-long rules text into the user's card.
    write(
        root,
        "card/ember_hound.toml",
        &hound(
            "When this creature enters the battlefield, it deals 1 damage to any target.",
            "It smells the coast burning.",
        ),
    );
    history.commit_as("Agent: updated card/ember_hound.toml", Some(&agent("Give it a ping"))).unwrap();
    let mut chip = crate::agent::Applied::new("Updated", root.join("card/ember_hound.toml"));
    chip.before = Some(hound("Haste", "It smells the coast burning."));
    let found = crate::agent::check::check(root, &[chip]);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].user_written.contains(&"flavor_text".to_string()), "{:?}", found[0].user_written);
    assert!(!found[0].user_written.contains(&"rules_text".to_string()));
    let message = crate::agent::check::repair_request(&found);
    assert!(message.contains("(Written by the user: name, mana_cost, type_line, power, toughness, flavor_text. Leave these as they are unless the problem is in one of them"), "{message}");
}

#[test]
fn the_stub_saves_the_users_decisions_from_the_chat() {
    use crate::agent::Role;
    let dir = tempfile::tempdir().unwrap();
    let context = AgentContext { root: dir.path().to_path_buf(), ..Default::default() };
    let history = vec![
        (Role::User, "Make a red common".to_string()),
        (Role::Agent, "Made one.".to_string()),
        (Role::User, "From now on, red creatures are never Goblins.".to_string()),
    ];
    let reply = notes::stub_answer(&context, &history);
    assert_eq!(reply.text, "I saved a decision to the Agent Instructions.");
    let [AgentAction::PrintFiles(change)] = reply.actions.as_slice() else { panic!("{:?}", reply.actions) };
    let written = notes::edited("", &["Red creatures are never Goblins.".into()], &[]);
    assert_eq!(change.writes[0].1.as_deref(), Some(written.as_str()));
    let none = notes::stub_answer(&context, &history[..2]);
    assert!(none.actions.is_empty());
    assert_eq!(
        none.text,
        "I found no decisions for the whole set in this chat, so the Agent Instructions stay as they are."
    );
}

/// What the user sees of `notes.md` calls it Agent Instructions, never
/// the set notes: the panel's strip and link, the review list, the AI
/// Prompts page, the agent's own words and a new file.
#[test]
fn agent_instructions_are_never_called_set_notes() {
    let sources = [
        include_str!("../panel/memory.rs"),
        include_str!("../panel/review.rs"),
        include_str!("../../ai_prompts/memory.rs"),
        include_str!("notes.rs"),
        include_str!("../../workspace/history.rs"),
        include_str!("../prompt.rs"),
    ];
    for source in sources {
        let lower = source.to_lowercase();
        assert!(!lower.contains("set notes") && !lower.contains("set note"), "{}", &source[..80]);
    }
    for text in [notes::SAVE_DECISIONS, notes::SAVE_DECISIONS_SHOWN, notes::HEADING, notes::INTRO] {
        assert!(text.contains("Agent Instructions") || text.contains("AI agent"), "{text}");
    }
    assert_eq!(notes::SAVE_DECISIONS_SHOWN, "Save this chat's decisions as Agent Instructions");
    // The file keeps its name, so sets made before read the same.
    assert_eq!(notes::NOTES_FILE, "notes.md");
}
