use super::*;

fn project() -> (tempfile::TempDir, AgentContext) {
    let dir = tempfile::tempdir().unwrap();
    let cards = dir.path().join("card");
    std::fs::create_dir_all(&cards).unwrap();
    std::fs::write(
        cards.join("ember_hound.toml"),
        "name = \"Ember Hound\"\nmana_cost = \"{1}{R}\"\nart = \"art/hound.png\"\n# a note\nwatermark = \"x\"\n",
    )
    .unwrap();
    let context = AgentContext { root: dir.path().to_path_buf(), ..Default::default() };
    (dir, context)
}

#[test]
fn visible_text_hides_the_actions_block() {
    assert_eq!(visible_text("Done.\n```actions\n{\"actions\": ["), "Done.");
    assert_eq!(visible_text("Done.\n``"), "Done.");
    assert_eq!(visible_text("Just text"), "Just text");
}

#[test]
fn parses_create_update_and_set_fields() {
    let (dir, context) = project();
    let answer = r#"Here you go.
```actions
{"actions": [
  {"type": "create_card", "filename": "sky_kite.toml", "toml": "name = \"Sky Kite\"\nmana_cost = \"{U}\"\ntype_line = \"Artifact Creature — Construct\"\npower = \"1\"\ntoughness = \"1\""},
  {"type": "set_fields", "filename": "ember_hound.toml", "fields": {"art_prompt": "A hound of embers", "mana_cost": ""}},
  {"type": "update_card", "filename": "cards/ember_hound.toml", "toml": "name = \"Ember Hound\"\npower = \"3\""}
]}
```"#;
    let reply = parse_reply(&context, answer);
    assert_eq!(reply.text, "Here you go.");
    assert!(reply.errors.is_empty(), "{:?}", reply.errors);
    // The two changes to ember_hound.toml are one update (`cards/`, the
    // older folder name, is the same folder).
    assert_eq!(reply.actions.len(), 2);
    let AgentAction::CreateCard { card, art, .. } = &reply.actions[0] else { panic!() };
    assert!(art.is_empty());
    assert_eq!(card.name, "Sky Kite");
    assert_eq!(card.art.as_deref(), Some("card art/sky_kite.png"));
    assert!(!dir.path().join("card art/sky_kite.png").exists(), "drawn when written");
    draw_placeholder_art(dir.path(), card);
    assert!(dir.path().join("card art/sky_kite.png").exists());
    let AgentAction::UpdateCard { path, text } = &reply.actions[1] else { panic!() };
    assert!(path.ends_with("card/ember_hound.toml"));
    assert!(text.contains("art_prompt = \"A hound of embers\""));
    assert!(!text.contains("mana_cost"));
    assert!(text.contains("watermark"), "unknown fields are kept: {text}");
    assert!(text.contains("power = \"3\""), "the update builds on the set_fields: {text}");
    assert!(text.contains("art = \"art/hound.png\""), "the art path is kept: {text}");
}

#[test]
fn rejects_bad_toml_and_paths() {
    let (_dir, context) = project();
    let answer = r#"Oops.
```actions
{"actions": [
  {"type": "create_card", "filename": "x.toml", "toml": "name = "},
  {"type": "update_card", "filename": "../set.toml", "toml": "name = \"X\""},
  {"type": "update_card", "filename": "missing.toml", "toml": "name = \"X\""},
  {"type": "open", "filename": "ember_hound"}
]}
```"#;
    let reply = parse_reply(&context, answer);
    assert_eq!(reply.errors.len(), 3, "{:?}", reply.errors);
    assert_eq!(reply.actions.len(), 1);
    assert!(matches!(reply.actions[0], AgentAction::Open(_)));
}

#[test]
fn update_card_keeps_omitted_fields_unless_emptied() {
    let (_dir, context) = project();
    let answer = r#"```actions
{"actions": [{"type": "update_card", "filename": "ember_hound.toml", "toml": "name = \"Ember Hound\"\npower = \"3\"\nwatermark = \"\""}]}
```"#;
    let reply = parse_reply(&context, answer);
    let [AgentAction::UpdateCard { text, .. }] = reply.actions.as_slice() else { panic!("{reply:?}") };
    assert!(text.contains("mana_cost = \"{1}{R}\""), "kept: {text}");
    assert!(text.contains("power = \"3\""));
    assert!(!text.contains("watermark"), "emptied fields go: {text}");
}

/// An update_card with only the fields that change (no `name`), as the
/// agent sent for Barbarian Shields: merged, then checked as a card.
#[test]
fn update_card_takes_only_the_fields_that_change() {
    let (dir, context) = project();
    let answer = r#"```actions
{"actions": [{"type": "update_card", "filename": "ember_hound.toml", "toml": "auto_reminder = true"}]}
```"#;
    let reply = parse_reply(&context, answer);
    assert!(reply.errors.is_empty(), "{:?}", reply.errors);
    let [AgentAction::UpdateCard { text, .. }] = reply.actions.as_slice() else { panic!("{reply:?}") };
    assert!(text.contains("auto_reminder = true") && text.contains("name = \"Ember Hound\""), "{text}");
    // A file that doesn't parse is replaced whole: then it must be a card.
    std::fs::write(dir.path().join("card/broken.toml"), "name = ").unwrap();
    let answer = r#"```actions
{"actions": [{"type": "update_card", "filename": "broken.toml", "toml": "auto_reminder = true"}]}
```"#;
    let reply = parse_reply(&context, answer);
    assert!(reply.errors[0].starts_with("The new text for broken.toml isn't a valid card"), "{:?}", reply.errors);
}

/// set_fields keeps true and false as booleans, not the text "true".
#[test]
fn set_fields_writes_booleans() {
    let (_dir, context) = project();
    let answer = r#"```actions
{"actions": [{"type": "set_fields", "filename": "ember_hound", "fields": {"auto_reminder": false}}]}
```"#;
    let reply = parse_reply(&context, answer);
    assert!(reply.errors.is_empty(), "{:?}", reply.errors);
    let [AgentAction::UpdateCard { text, .. }] = reply.actions.as_slice() else { panic!("{reply:?}") };
    assert!(text.contains("auto_reminder = false"), "{text}");
    assert_eq!(card::Card::from_toml(text).unwrap().auto_reminder, Some(false));
}

#[test]
fn one_art_prompt_replaces_the_whole_list_and_history_keeps_the_old_prompts() {
    let (_dir, context) = project();
    let list = r#"```actions
{"actions": [{"type": "set_fields", "filename": "ember_hound", "fields": {"art_prompt": ["A hound of embers", "Embers in the snow"]}}]}
```"#;
    let reply = parse_reply(&context, list);
    let [AgentAction::UpdateCard { path, text }] = reply.actions.as_slice() else { panic!("{reply:?}") };
    assert!(text.contains("art_prompt = [\"A hound of embers\", \"Embers in the snow\"]"), "{text}");
    std::fs::write(path, text).unwrap();
    let history = card::history::History::open(&context.root).unwrap();
    let revision = history.commit("Original art directions").unwrap().unwrap();
    let original = text.clone();
    for answer in [
        r#"{"type": "set_fields", "filename": "ember_hound", "fields": {"art_prompt": "A hound leaps"}}"#,
        r#"{"type": "update_card", "filename": "ember_hound", "toml": "art_prompt = \"A hound leaps\""}"#,
    ] {
        let reply = parse_reply(&context, &format!("```actions\n{{\"actions\": [{answer}]}}\n```"));
        let [AgentAction::UpdateCard { text, .. }] = reply.actions.as_slice() else { panic!("{reply:?}") };
        let updated = card::Card::from_toml(text).unwrap();
        assert_eq!(updated.art_prompt.unwrap().all(), ["A hound leaps"], "{text}");
        assert_eq!(updated.art.as_deref(), Some("art/hound.png"));
        assert!(text.contains("art_prompt = \"A hound leaps\""));
        std::fs::write(path, text).unwrap();
        history.commit("Replace the art prompt").unwrap();
        let past = history.file_at(&revision, "card/ember_hound.toml").unwrap().unwrap();
        assert_eq!(past, original.as_bytes());
        std::fs::write(path, &original).unwrap();
        history.commit("Restore the original prompts").unwrap();
    }
}

#[test]
fn art_prompt_updates_only_the_requested_face_and_honour_explicit_lists() {
    let (dir, ctx) = delver();
    let body = DELVER
        .replace("layout =", "art_prompt = ['Front one', 'Front two']\nlayout =")
        .replace("power =", "art_prompt = ['Back one', 'Back two']\npower =");
    std::fs::write(dir.path().join("card/delver_of_secrets.toml"), body).unwrap();
    for (edit, expected) in [
        (r#"{"type":"set_fields","fields":{"art_prompt":"New scene"}}"#, vec!["New scene"]),
        (r#"{"type":"update_card","toml":"art_prompt = 'New scene'"}"#, vec!["New scene"]),
        (
            r#"{"type":"set_fields","fields":{"art_prompt":["Back one","Revised two"]}}"#,
            vec!["Back one", "Revised two"],
        ),
        (r#"{"type":"update_card","toml":"art_prompt = ['Back one','Revised two']"}"#, vec!["Back one", "Revised two"]),
        (r#"{"type":"set_fields","fields":{"power":"4"}}"#, vec!["Back one", "Back two"]),
    ] {
        let mut action: serde_json::Value = serde_json::from_str(edit).unwrap();
        action["filename"] = "delver_of_secrets".into();
        action["face"] = "back".into();
        let answer = format!("```actions\n{{\"actions\":[{action}]}}\n```");
        let reply = parse_reply(&ctx, &answer);
        let [AgentAction::UpdateCard { text, .. }] = &reply.actions[..] else { panic!("{reply:?}") };
        let card = Card::from_toml(text).unwrap();
        assert_eq!(card.art_prompt.unwrap().all(), ["Front one", "Front two"]);
        assert_eq!(card.faces[0].art_prompt.as_ref().unwrap().all(), expected, "{edit}");
    }
}

#[test]
fn a_reply_makes_all_its_cards_and_caps_only_images() {
    let (_dir, context) = project();
    let creates: Vec<String> = (0..BATCH_WRITES * 3)
        .map(|i| format!(r#"{{"type": "create_card", "filename": "c{i}.toml", "toml": "name = \"Card {i}\"\nart = \"art/x.png\""}}"#))
        .collect();
    let art = r#"{"type": "generate_art", "filename": "ember_hound", "n": 4}"#;
    let answer = format!(
        "```actions\n{{\"actions\": [{}, {art}, {art}, {art}, {{\"type\": \"generate_art\", \"filename\": \"ember_hound\", \"n\": 9}}]}}\n```",
        creates.join(",")
    );
    let reply = parse_reply(&context, &answer);
    let created = reply.actions.iter().filter(|a| matches!(a, AgentAction::CreateCard { .. })).count();
    let art = reply.actions.iter().filter(|a| matches!(a, AgentAction::GenerateArt { .. })).count();
    // Every card, well over the old cap of 12; images still stop at 8.
    assert_eq!((created, art), (BATCH_WRITES * 3, 2));
    assert_eq!(
        reply.errors,
        [
            "generate_art ember_hound: n must be 1 to 4",
            "The agent asked for more than 8 images in one reply; the other 4 weren't made",
        ]
    );
    assert_eq!((reply.more, reply.remaining), (None, None));
}

#[test]
fn a_reply_stops_at_the_hard_limit() {
    let (_dir, context) = project();
    let creates: Vec<String> = (0..MAX_ACTIONS + 5)
        .map(|i| format!(r#"{{"type": "create_card", "filename": "c{i}.toml", "toml": "name = \"Card {i}\""}}"#))
        .collect();
    let open = r#"{"type": "open", "filename": "ember_hound"}"#;
    let answer = format!("```actions\n{{\"actions\": [{}, {open}]}}\n```", creates.join(","));
    let reply = parse_reply(&context, &answer);
    // Opening a card isn't a change: it is kept after the limit too.
    assert_eq!(reply.actions.len(), MAX_ACTIONS + 1);
    assert!(matches!(reply.actions.last(), Some(AgentAction::Open(_))));
    assert_eq!(reply.errors, ["The agent asked for more than 200 changes in one reply; the other 5 weren't made"]);
    assert_eq!(reply.cut_off, Some(MAX_ACTIONS + 5), "a big job's next round asks for fewer");
}

#[test]
fn a_big_reply_comes_in_batches() {
    let (_dir, context) = project();
    let creates: Vec<String> = (0..BATCH_WRITES * 2 + 5)
        .map(|i| format!(r#"{{"type": "create_card", "filename": "c{i}.toml", "toml": "name = \"Card {i}\""}}"#))
        .collect();
    let open = r#"{"type": "open", "filename": "ember_hound"}"#;
    let answer = format!("```actions\n{{\"actions\": [{}, {open}]}}\n```", creates.join(","));
    let reply = parse_reply(&context, &answer);
    assert!(reply.errors.is_empty(), "{:?}", reply.errors);
    let name = |action: &AgentAction| match action {
        AgentAction::CreateCard { card, .. } => card.name.clone(),
        AgentAction::Open(_) => "open".into(),
        other => panic!("{other:?}"),
    };
    let batches = batches(reply.actions);
    assert_eq!(batches.iter().map(Vec::len).collect::<Vec<_>>(), [BATCH_WRITES + 1, BATCH_WRITES, 5]);
    // Opening a card always fits in the first batch.
    assert_eq!(name(batches[0].last().unwrap()), "open");
    assert_eq!(name(&batches[1][0]), "Card 12");
    assert_eq!(
        batches[2].iter().map(name).collect::<Vec<_>>(),
        ["Card 24", "Card 25", "Card 26", "Card 27", "Card 28"]
    );
}

#[test]
fn each_cap_batches_its_own_kind() {
    let dir = tempfile::tempdir().unwrap();
    let lore = |i: usize| AgentAction::WriteLore { path: dir.path().join(format!("lore/p{i}.md")), text: "# P".into() };
    let art = |n: u32| AgentAction::GenerateArt { path: dir.path().join("card/x.toml"), n };
    let mut actions: Vec<AgentAction> = (0..super::super::lore::BATCH_LORE + 1).map(lore).collect();
    actions.extend([art(4), art(4), art(1), art(1)]);
    actions.push(AgentAction::CreateCard {
        card: Box::new(Card::named("After")),
        art: Vec::new(),
        folder: String::new(),
        from: None,
    });
    let (now, later) = batch(actions);
    let art_now: u32 = now.iter().map(|a| if let AgentAction::GenerateArt { n, .. } = a { *n } else { 0 }).sum();
    assert_eq!(art_now, MAX_ART_IMAGES);
    assert!(matches!(now.last(), Some(AgentAction::CreateCard { .. })), "other kinds still fit");
    // Once the images are over, the smaller request after waits too.
    assert!(
        matches!(
            later.as_slice(),
            [
                AgentAction::WriteLore { .. },
                AgentAction::GenerateArt { n: 1, .. },
                AgentAction::GenerateArt { n: 1, .. }
            ]
        ),
        "{later:?}"
    );
}

#[test]
fn reads_what_is_left_from_more() {
    let (_dir, context) = project();
    let open = r#"{"type": "open", "filename": "ember_hound"}"#;
    let reply = parse_reply(
        &context,
        &format!(
            "Twelve of them.\n```actions\n{{\"actions\": [{open}], \"more\": \" 9 more cards from the notes: A Sip of Lampblack, Wick Moth \"}}\n```"
        ),
    );
    assert_eq!(reply.more.as_deref(), Some("9 more cards from the notes: A Sip of Lampblack, Wick Moth"));
    assert!(reply.errors.is_empty(), "{reply:?}");
    assert_eq!(reply.actions.len(), 1);
    assert_eq!(reply.remaining, None);
    // Absent, empty or not text: nothing is left.
    for actions in [format!("{{\"actions\": [{open}]}}"), format!("[{open}]")] {
        assert_eq!(parse_reply(&context, &format!("```actions\n{actions}\n```")).more, None, "{actions}");
    }
    for more in ["\"\"", "\"  \"", "null", "3"] {
        let answer = format!("```actions\n{{\"actions\": [{open}], \"more\": {more}}}\n```");
        assert_eq!(parse_reply(&context, &answer).more, None, "{more}");
    }
    // A note without actions still counts.
    let reply = parse_reply(&context, "Notes read.\n```actions\n{\"actions\": [], \"more\": \"21 cards\"}\n```");
    assert_eq!(reply.more.as_deref(), Some("21 cards"));
    assert_eq!(parse_reply(&context, "No block.").more, None);
}

#[test]
fn reads_how_many_are_left_from_remaining() {
    let (_dir, context) = project();
    let remaining = |value: &str| {
        let answer = format!("```actions\n{{\"actions\": [], \"remaining\": {value}, \"more\": \"x\"}}\n```");
        parse_reply(&context, &answer).remaining
    };
    assert_eq!(remaining("9"), Some(9));
    assert_eq!(remaining("0"), Some(0));
    assert_eq!(remaining("\" 12 \""), Some(12));
    assert_eq!(remaining("\"some\""), None);
    assert_eq!(remaining("null"), None);
    assert_eq!(parse_reply(&context, "```actions\n{\"actions\": []}\n```").remaining, None);
    // A count with what is left, in one: the count, and the text as "more".
    let reply = parse_reply(
        &context,
        "```actions\n{\"actions\": [], \"remaining\": \"312 cards left: card/m to card/z\"}\n```",
    );
    assert_eq!((reply.remaining, reply.more.as_deref()), (Some(312), Some("312 cards left: card/m to card/z")));
    // "remaining_count" beside "more".
    let answer =
        "```actions\n{\"actions\": [], \"remaining_count\": 40, \"remaining\": \"x\", \"more\": \"the rest\"}\n```";
    let reply = parse_reply(&context, answer);
    assert_eq!((reply.remaining, reply.more.as_deref()), (Some(40), Some("the rest")));
}

const KITE: &str = r#""name = \"Sky Kite\"\nmana_cost = \"{U}\"""#;

#[test]
fn art_for_a_card_the_reply_creates_goes_with_it() {
    let (_dir, context) = project();
    // Named as the create's file, after it; or as the app will name
    // the card's file, before it.
    for (art, create_first) in [
        (r#"{"type": "generate_art", "filename": "kite.toml", "n": 2}"#, true),
        (r#"{"type": "generate_art", "filename": "card/sky_kite", "n": 2}"#, false),
    ] {
        let create = format!(r#"{{"type": "create_card", "filename": "kite.toml", "toml": {KITE}}}"#);
        let open = r#"{"type": "open", "filename": "ember_hound"}"#;
        let list = match create_first {
            true => [create.as_str(), art, open].join(", "),
            false => [art, open, create.as_str()].join(", "),
        };
        let reply = parse_reply(&context, &format!("```actions\n[{list}]\n```"));
        assert!(reply.errors.is_empty(), "{art}: {:?}", reply.errors);
        let created: Vec<_> = reply
            .actions
            .iter()
            .filter_map(|action| match action {
                AgentAction::CreateCard { card, art, .. } => Some((card.name.as_str(), art.clone())),
                _ => None,
            })
            .collect();
        assert_eq!(created, [("Sky Kite", vec![2])], "{art}");
        assert!(!reply.actions.iter().any(|action| matches!(action, AgentAction::GenerateArt { .. })));
    }
}

#[test]
fn art_for_no_card_is_an_error_and_new_card_art_counts() {
    let (_dir, context) = project();
    let answer = format!(
        r#"```actions
[{{"type": "generate_art", "filename": "ember_hound", "n": 4}},
 {{"type": "create_card", "filename": "sky_kite.toml", "toml": {KITE}}},
 {{"type": "generate_art", "filename": "nobody.toml"}},
 {{"type": "generate_art", "filename": "sky_kite", "n": 5}},
 {{"type": "generate_art", "filename": "sky_kite", "n": 4}},
 {{"type": "generate_art", "filename": "sky_kite", "n": 1}},
 {{"type": "create_card", "filename": "broken.toml", "toml": "name = "}},
 {{"type": "generate_art", "filename": "broken"}},
 {{"type": "generate_art", "filename": "sky_kite", "n": 4}}]
```"#
    );
    let reply = parse_reply(&context, &answer);
    // A new card's art is read just after its card, and counts against
    // the reply's images: with Ember Hound's 4, the card's 4 fit and its
    // last 1 doesn't; the card is made all the same.
    let [AgentAction::GenerateArt { n: 4, .. }, AgentAction::CreateCard { card, art, .. }] = reply.actions.as_slice()
    else {
        panic!("{reply:?}")
    };
    assert_eq!((card.name.as_str(), art.as_slice()), ("Sky Kite", &[4][..]));
    assert_eq!(reply.errors.len(), 6, "{:?}", reply.errors);
    assert_eq!(reply.errors[0], "generate_art sky_kite: n must be 1 to 4");
    // One card's art never fits in no batch.
    assert_eq!(
        reply.errors[1],
        "The agent asked for more than 8 images for the new card sky_kite; the rest weren't made"
    );
    assert_eq!(reply.errors[2], "There is no card file nobody.toml");
    assert!(reply.errors[3].starts_with("The new card broken.toml isn't valid TOML"), "{:?}", reply.errors);
    assert_eq!(reply.errors[4], "generate_art broken: its new card wasn't made, so neither is its art");
    assert_eq!(reply.errors[5], "The agent asked for more than 8 images in one reply; the other 1 weren't made");
}

#[test]
fn a_new_cards_art_stays_with_it_in_its_batch() {
    let (_dir, context) = project();
    let cards = |actions: &[AgentAction]| -> Vec<String> {
        actions
            .iter()
            .filter_map(|action| match action {
                AgentAction::CreateCard { card, art, .. } if art.is_empty() => Some(card.name.clone()),
                AgentAction::CreateCard { card, art, .. } => Some(format!("{} {art:?}", card.name)),
                _ => None,
            })
            .collect()
    };
    let names = |range: std::ops::RangeInclusive<usize>| range.map(|i| format!("Card {i}")).collect::<Vec<_>>();
    // Art for Ember Hound first, then 14 new cards, with art for Card 12
    // (by the create's file) and Card 13 (by the file of its name), and
    // for a card neither there nor made.
    let mut list = vec![r#"{"type": "generate_art", "filename": "ember_hound", "n": 2}"#.to_string()];
    list.extend(
        (1..=14)
            .map(|i| format!(r#"{{"type": "create_card", "filename": "c{i}.toml", "toml": "name = \"Card {i}\""}}"#)),
    );
    list.push(r#"{"type": "generate_art", "filename": "c12.toml", "n": 4}"#.into());
    list.push(r#"{"type": "generate_art", "filename": "card/card_13", "n": 2}"#.into());
    list.push(r#"{"type": "generate_art", "filename": "card_15"}"#.into());
    let reply = parse_reply(&context, &format!("```actions\n[{}]\n```", list.join(",\n")));
    assert_eq!(reply.errors, ["There is no card file card_15"]);
    // Only Ember Hound's art is an action of its own.
    let art = reply.actions.iter().filter(|a| matches!(a, AgentAction::GenerateArt { .. }));
    assert_eq!(art.count(), 1);
    // 2 + 4 images fit in the first batch with Card 12; Card 13's 2 would
    // too, but the 12 card writes are up, so it comes next with its art.
    let batches = batches(reply.actions);
    assert_eq!(batches.len(), 2);
    assert_eq!(cards(&batches[0]), [names(1..=11), vec!["Card 12 [4]".into()]].concat());
    assert_eq!(cards(&batches[1]), ["Card 13 [2]", "Card 14"]);
}

#[test]
fn lists_changed_fields() {
    let changes = field_changes(
        "name = \"A\"\npower = \"2\"\nflavor_text = \"old\"\n",
        "name = \"A\"\npower = \"3\"\nart_prompt = \"a very long prompt that goes on and on and on forever\"\n",
    );
    assert_eq!(changes[0], "power: 2 → 3");
    assert!(changes[1].starts_with("art_prompt: — → a very long"));
    assert!(changes[1].ends_with('…'));
    assert_eq!(changes[2], "flavor_text: old → —");
}

const DELVER: &str = "name = \"Delver of Secrets\" # the front\nlayout = \"transform\"\nrules_text = \"Upkeep.\"\n\n[[faces]]\nname = \"Insectile Aberration\"\nrules_text = \"Flying\"\npower = \"3\"\n";

fn delver() -> (tempfile::TempDir, AgentContext) {
    let (dir, context) = project();
    std::fs::write(dir.path().join("card/delver_of_secrets.toml"), DELVER).unwrap();
    (dir, context)
}

fn only_update(reply: &AgentReply) -> &str {
    let [AgentAction::UpdateCard { text, .. }] = reply.actions.as_slice() else { panic!("{reply:?}") };
    text
}

#[test]
fn set_fields_targets_a_face_by_number_or_name() {
    let (_dir, context) = delver();
    for face in ["2", "\"Insectile Aberration\"", "\"back\""] {
        let answer = format!(
            r#"```actions
{{"actions": [{{"type": "set_fields", "filename": "delver_of_secrets", "face": {face}, "fields": {{"flavor_text": "Bzzt.", "power": ""}}}}]}}
```"#
        );
        let reply = parse_reply(&context, &answer);
        assert!(reply.errors.is_empty(), "{face}: {:?}", reply.errors);
        let text = only_update(&reply);
        // Only the face's lines change; the front keeps its comment.
        assert_eq!(text, DELVER.replace("power = \"3\"\n", "flavor_text = \"Bzzt.\"\n"), "{face}");
        let changes = field_changes(DELVER, text);
        assert_eq!(changes, ["Insectile Aberration: flavor_text: — → Bzzt.", "Insectile Aberration: power: 3 → —"]);
    }
    let answer = r#"```actions
{"actions": [{"type": "set_fields", "filename": "delver_of_secrets", "face": 3, "fields": {"flavor_text": "x"}},
         {"type": "set_fields", "filename": "delver_of_secrets", "face": 1, "fields": {"flavor_text": "Front."}}]}
```"#;
    let reply = parse_reply(&context, answer);
    assert_eq!(reply.errors.len(), 1, "{:?}", reply.errors);
    assert!(reply.errors[0].contains("no face “3”"), "{:?}", reply.errors);
    assert!(only_update(&reply).starts_with("name = \"Delver of Secrets\" # the front\nlayout = \"transform\"\nrules_text = \"Upkeep.\"\nflavor_text = \"Front.\"\n\n[[faces]]"));
}

#[test]
fn set_fields_sets_and_clears_a_flag() {
    let (_dir, context) = delver();
    let answer = r#"```actions
{"actions": [{"type": "set_fields", "filename": "delver_of_secrets", "fields": {"flag": "Check the flip condition"}}]}
```"#;
    let reply = parse_reply(&context, answer);
    assert!(reply.errors.is_empty(), "{:?}", reply.errors);
    let text = only_update(&reply);
    assert_eq!(
        text,
        DELVER.replace("rules_text = \"Upkeep.\"\n", "rules_text = \"Upkeep.\"\nflag = \"Check the flip condition\"\n")
    );
    // The workspace posts the note as the agent's comment and makes it
    // `flag = true` (`workspace::flags`).
    assert_eq!(Card::from_toml(text).unwrap().legacy_flag_note(), Some("Check the flip condition"));
    // `true` is a flag without a note; "" clears it.
    let answer = r#"```actions
{"actions": [{"type": "set_fields", "filename": "delver_of_secrets", "fields": {"flag": true}}]}
```"#;
    let reply = parse_reply(&context, answer);
    assert!(only_update(&reply).contains("flag = true\n"), "{}", only_update(&reply));
    std::fs::write(context.root.join("card/delver_of_secrets.toml"), text).unwrap();
    let answer = r#"```actions
{"actions": [{"type": "set_fields", "filename": "delver_of_secrets", "fields": {"flag": ""}}]}
```"#;
    let reply = parse_reply(&context, answer);
    assert_eq!(only_update(&reply), DELVER);
}

#[test]
fn set_fields_on_two_faces_make_one_update() {
    let (_dir, context) = delver();
    let answer = r#"```actions
{"actions": [{"type": "set_fields", "filename": "delver_of_secrets", "face": 1, "fields": {"flavor_text": "Front."}},
         {"type": "set_fields", "filename": "delver_of_secrets", "face": 2, "fields": {"flavor_text": "Back."}}]}
```"#;
    let reply = parse_reply(&context, answer);
    let changes = field_changes(DELVER, only_update(&reply));
    assert_eq!(changes, ["flavor_text: — → Front.", "Insectile Aberration: flavor_text: — → Back."]);
}

#[test]
fn update_card_merges_into_a_face() {
    let (_dir, context) = delver();
    let answer = r#"```actions
{"actions": [{"type": "update_card", "filename": "delver_of_secrets", "face": 2, "toml": "flavor_text = \"Bzzt.\"\npower = \"4\""}]}
```"#;
    let reply = parse_reply(&context, answer);
    let card = Card::from_toml(only_update(&reply)).unwrap();
    assert_eq!(card.rules_text.as_deref(), Some("Upkeep."));
    assert_eq!(card.faces[0].rules_text.as_deref(), Some("Flying"), "kept");
    assert_eq!((card.faces[0].power.as_deref(), card.faces[0].flavor_text.as_deref()), (Some("4"), Some("Bzzt.")));
    // A whole rewrite with [[faces]] merges face by face, too.
    let answer = r#"```actions
{"actions": [{"type": "update_card", "filename": "delver_of_secrets", "toml": "name = \"Delver of Secrets\"\n\n[[faces]]\nname = \"Insectile Aberration\"\nflavor_text = \"Bzzt.\""}]}
```"#;
    let card = Card::from_toml(only_update(&parse_reply(&context, answer))).unwrap();
    assert_eq!(card.faces[0].rules_text.as_deref(), Some("Flying"), "kept");
    assert_eq!(card.faces[0].flavor_text.as_deref(), Some("Bzzt."));
}

#[test]
fn invalid_json_is_an_error() {
    let (_dir, context) = project();
    let answer = "Hi\n```actions\n{nope\n```";
    let reply = parse_reply(&context, answer);
    assert_eq!(reply.text, "Hi");
    assert_eq!(reply.errors.len(), 1);
    assert!(reply.errors[0].starts_with("The agent's actions aren't valid JSON"), "{:?}", reply.errors);
    assert_eq!(reply.bad_json.map(|bad| bad.kept), Some(0));
    assert_eq!(reply.raw.as_deref(), Some(answer), "kept for a look");
    assert_eq!(parse_reply(&context, "Hi\n```actions\n[]\n```").raw, None);
}

#[test]
fn the_actions_before_a_break_in_the_json_are_made() {
    let (_dir, context) = project();
    let card =
        |name: &str| format!(r#"{{"type": "create_card", "filename": "x.toml", "toml": "name = \"{name}\"\n"}}"#);
    // An unescaped quote in the third card's TOML; what it says is left
    // comes after the break.
    let broken = r#"{"type": "create_card", "filename": "x.toml", "toml": "name = "Ash Hound"\n"}"#;
    let answer = format!(
        "All 200 have a card.\n```actions\n{{\"actions\": [\n{},\n{},\n{broken},\n{}\n], \"remaining\": 0, \"more\": \"x\"}}\n```",
        card("Ember Hound"),
        card("Wick Moth"),
        card("Cinder Rat")
    );
    let reply = parse_reply(&context, &answer);
    let names: Vec<&str> = reply
        .actions
        .iter()
        .filter_map(|action| match action {
            AgentAction::CreateCard { card, .. } => Some(card.name.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(names, ["Ember Hound", "Wick Moth"]);
    assert_eq!((reply.remaining, reply.more.as_deref(), reply.cut_off), (None, None, None), "not believed");
    let bad = reply.bad_json.clone().expect("broken");
    assert_eq!((bad.kept, bad.error.as_str()), (2, "expected `,` or `}` at line 4 column 64"));
    assert!(bad.near.ends_with("\"toml\": \"name = \"<<HERE>>Ash Hound\"\\n\"},"), "{}", bad.near);
    let [error] = reply.errors.as_slice() else { panic!("{reply:?}") };
    assert!(error.contains("Only the 2 before the break were read; action 3 and the ones after it"), "{error}");
    assert_eq!(reply.raw.as_deref(), Some(answer.as_str()));
}

/// A lore page whose Markdown holds a fenced code block: the ``` in
/// the JSON string doesn't end the actions block.
const LORE_WITH_CODE: &str = r##"{"actions": [
  {"type": "create_lore", "path": "print_runs.md", "markdown": "# Print runs\n\n```toml\nname = \"Play\"\n```\n\nMore after the code."},
  {"type": "open", "filename": "ember_hound"}
]}"##;

#[test]
fn a_code_fence_inside_a_json_string_doesnt_end_the_block() {
    let (dir, context) = project();
    std::fs::create_dir_all(dir.path().join("lore")).unwrap();
    let reply = parse_reply(&context, &format!("Written up.\n```actions\n{LORE_WITH_CODE}\n```"));
    assert!(reply.errors.is_empty(), "{:?}", reply.errors);
    assert_eq!(reply.text, "Written up.");
    let [AgentAction::WriteLore { text, .. }, AgentAction::Open(_)] = reply.actions.as_slice() else {
        panic!("{reply:?}")
    };
    assert_eq!(text, "# Print runs\n\n```toml\nname = \"Play\"\n```\n\nMore after the code.\n");
}

#[test]
fn text_after_the_closing_fence_is_ignored() {
    let (dir, context) = project();
    std::fs::create_dir_all(dir.path().join("lore")).unwrap();
    let answer = "Opening it.\n```actions\n[{\"type\": \"open\", \"filename\": \"ember_hound\"}]\n```\nAnything else? ```\n{oops";
    let reply = parse_reply(&context, answer);
    assert!(reply.errors.is_empty(), "{:?}", reply.errors);
    assert!(matches!(reply.actions.as_slice(), [AgentAction::Open(_)]), "{reply:?}");
    // An earlier block doesn't count; the last one does.
    let answer = format!("```actions\n{{nope\n```\nInstead:\n```actions\n{LORE_WITH_CODE}\n```\nDone.");
    let reply = parse_reply(&context, &answer);
    assert!(reply.errors.is_empty(), "{:?}", reply.errors);
    assert!(matches!(reply.actions.as_slice(), [AgentAction::WriteLore { .. }, AgentAction::Open(_)]), "{reply:?}");
}

#[test]
fn a_block_without_its_closing_fence_counts_when_whole() {
    let (dir, context) = project();
    std::fs::create_dir_all(dir.path().join("lore")).unwrap();
    let reply = parse_reply(&context, &format!("Done.\n```actions\n{LORE_WITH_CODE}"));
    assert!(reply.errors.is_empty(), "{:?}", reply.errors);
    assert_eq!(reply.actions.len(), 2);
    // Cut off inside the Markdown: no actions, and the error says so.
    let cut = &LORE_WITH_CODE[..LORE_WITH_CODE.find("More after").unwrap()];
    for answer in [format!("Done.\n```actions\n{cut}"), "Done.\n```actions\n".to_string()] {
        let reply = parse_reply(&context, &answer);
        assert_eq!(reply.text, "Done.");
        assert!(reply.actions.is_empty(), "{reply:?}");
        let [error] = reply.errors.as_slice() else { panic!("{reply:?}") };
        assert!(error.starts_with("The agent's answer looks cut off"), "{error}");
        assert!(error.contains("EOF while parsing"), "{error}");
        assert!(reply.cut_off.is_some(), "a big job's round tries it again, smaller");
    }
    // How many actions it had begun: the batch to halve.
    let begun = format!(
        "```actions\n{{\"actions\": [{0}, {0}, {{\"type\": \"create_card\", \"toml\": \"na",
        r#"{"type": "open", "filename": "x"}"#
    );
    assert_eq!(parse_reply(&context, &begun).cut_off, Some(3));
    // Invalid JSON that isn't cut off isn't.
    assert_eq!(parse_reply(&context, "```actions\n{nope}\n```").cut_off, None);
    assert_eq!(parse_reply(&context, &format!("Done.\n```actions\n{LORE_WITH_CODE}")).cut_off, None);
}

#[test]
fn an_unknown_action_is_named_in_an_error() {
    let (_dir, context) = project();
    let answer = r#"```actions
{"actions": [{"type": "create_spoiler", "filename": "play.toml"}, {"type": "open", "filename": "ember_hound"}]}
```"#;
    let reply = parse_reply(&context, answer);
    assert_eq!(reply.errors, ["The agent asked for an action the app doesn't have: create_spoiler"]);
    assert!(matches!(reply.actions.as_slice(), [AgentAction::Open(_)]), "{reply:?}");
}

#[test]
fn set_fields_writes_translations_in_lang_tables() {
    let (_dir, context) = delver();
    let answer = r#"```actions
{"actions": [{"type": "set_fields", "filename": "delver_of_secrets", "fields": {"lang.sv.name": "Hemlighetsdykare", "lang.sv.rules_text": "Underhåll.\nDra."}},
             {"type": "set_fields", "filename": "delver_of_secrets", "face": 2, "fields": {"lang.sv.name": "Insektsavart", "lang.sv.flavor_text": "Bzz."}}]}
```"#;
    let reply = parse_reply(&context, answer);
    assert!(reply.errors.is_empty(), "{:?}", reply.errors);
    let text = only_update(&reply);
    // The front's comment and order stay; [lang.sv] goes before the faces.
    assert_eq!(
        text,
        "name = \"Delver of Secrets\" # the front\nlayout = \"transform\"\nrules_text = \"Upkeep.\"\n\n[lang.sv]\n\
         name = \"Hemlighetsdykare\"\nrules_text = \"\"\"\nUnderhåll.\nDra.\"\"\"\n\n[[faces]]\nname = \"Insectile Aberration\"\n\
         rules_text = \"Flying\"\npower = \"3\"\n\n[faces.lang.sv]\nname = \"Insektsavart\"\nflavor_text = \"Bzz.\"\n"
    );
    let card = Card::from_toml(text).unwrap();
    assert_eq!(card.lang["sv"].rules_text.as_deref(), Some("Underhåll.\nDra."));
    assert_eq!(card.faces[0].lang["sv"].name.as_deref(), Some("Insektsavart"));
    assert_eq!(
        field_changes(DELVER, text),
        [
            "lang.sv.name: — → Hemlighetsdykare",
            "lang.sv.rules_text: — → Underhåll. / Dra.",
            "Insectile Aberration: lang.sv.name: — → Insektsavart",
            "Insectile Aberration: lang.sv.flavor_text: — → Bzz.",
        ]
    );
    // "" takes a field out, and the table with its last one.
    std::fs::write(context.root.join("card/delver_of_secrets.toml"), text).unwrap();
    let answer = r#"```actions
{"actions": [{"type": "set_fields", "filename": "delver_of_secrets", "face": "back", "fields": {"lang.sv.name": "", "lang.sv.flavor_text": null}}]}
```"#;
    let reply = parse_reply(&context, answer);
    assert!(!only_update(&reply).contains("[faces.lang.sv]"), "{reply:?}");
    assert!(only_update(&reply).contains("[lang.sv]"));
    // A dotted key through a field that isn't a table is an error.
    let answer = r#"```actions
{"actions": [{"type": "set_fields", "filename": "delver_of_secrets", "fields": {"name.sv": "x"}}]}
```"#;
    assert_eq!(parse_reply(&context, answer).errors.len(), 1);
}

const NOT_TRANSLATED: &str = "lang.sv.art_prompt isn't translated: only name, type_line, rules_text and flavor_text \
     are printed (art_prompt stays English, for the image model)";

#[test]
fn set_fields_refuses_a_translated_art_prompt_and_applies_the_rest() {
    let (_dir, context) = delver();
    let answer = r#"```actions
{"actions": [{"type": "set_fields", "filename": "delver_of_secrets", "fields": {"lang.sv.name": "Hemlighetsdykare", "lang.sv.art_prompt": "En trollkarl med en flaska"}}]}
```"#;
    let reply = parse_reply(&context, answer);
    assert_eq!(reply.errors, [format!("set_fields delver_of_secrets: {NOT_TRANSLATED}")]);
    let text = only_update(&reply);
    assert!(!text.contains("art_prompt"), "{text}");
    assert_eq!(Card::from_toml(text).unwrap().lang["sv"].name.as_deref(), Some("Hemlighetsdykare"));
    // Another field that isn't printed is named, with the allowed ones.
    let answer = r#"```actions
{"actions": [{"type": "set_fields", "filename": "delver_of_secrets", "face": 2, "fields": {"lang.sv.artist": "Någon"}}]}
```"#;
    let reply = parse_reply(&context, answer);
    assert!(reply.actions.is_empty(), "{reply:?}");
    assert_eq!(
        reply.errors,
        ["set_fields delver_of_secrets: lang.sv.artist isn't translated: only name, type_line, rules_text and \
          flavor_text are printed (artist has one version, in the card's own field)"]
    );
    // Taking one out (a translation written before) is fine.
    std::fs::write(
        context.root.join("card/delver_of_secrets.toml"),
        format!("{DELVER}\n[lang.sv]\nart_prompt = \"x\"\n"),
    )
    .unwrap();
    let answer = r#"```actions
{"actions": [{"type": "set_fields", "filename": "delver_of_secrets", "fields": {"lang.sv.art_prompt": ""}}]}
```"#;
    let reply = parse_reply(&context, answer);
    assert!(reply.errors.is_empty(), "{:?}", reply.errors);
    assert!(!only_update(&reply).contains("art_prompt"));
}

#[test]
fn update_card_refuses_a_translated_art_prompt() {
    let (_dir, context) = delver();
    let answer = r#"```actions
{"actions": [{"type": "update_card", "filename": "delver_of_secrets", "toml": "[lang.sv]\nname = \"Hemlighetsdykare\"\nart_prompt = \"En trollkarl\"\n\n[[faces]]\n[faces.lang.sv]\nart_prompt = \"En insekt\"\n"}]}
```"#;
    let reply = parse_reply(&context, answer);
    assert_eq!(
        reply.errors,
        [
            format!("update_card delver_of_secrets: {NOT_TRANSLATED}"),
            format!("update_card delver_of_secrets: faces.{NOT_TRANSLATED}"),
        ]
    );
    // The rest applies; the back keeps its fields.
    let card = Card::from_toml(only_update(&reply)).unwrap();
    assert_eq!(card.lang["sv"].name.as_deref(), Some("Hemlighetsdykare"));
    assert!(card.lang["sv"].extra.is_empty(), "{card:?}");
    assert!(card.faces[0].lang.is_empty(), "{card:?}");
    assert_eq!(card.faces[0].rules_text.as_deref(), Some("Flying"));
    // Only an art prompt: refused, and the card stays as it was.
    let answer = r#"```actions
{"actions": [{"type": "update_card", "filename": "delver_of_secrets", "toml": "[lang.sv]\nart_prompt = \"En trollkarl\"\n"}]}
```"#;
    let reply = parse_reply(&context, answer);
    assert_eq!(reply.errors, [format!("update_card delver_of_secrets: {NOT_TRANSLATED}")]);
    assert!(reply.actions.is_empty(), "{reply:?}");
}

/// A new card's translated art prompt is left out too; the card is made.
#[test]
fn create_card_leaves_out_a_translated_art_prompt() {
    let (_dir, context) = delver();
    let answer = r#"```actions
{"actions": [{"type": "create_card", "filename": "sky_kite.toml", "toml": "name = \"Sky Kite\"\nart_prompt = \"A kite over the sea\"\n\n[lang.sv]\nname = \"Himmelsdrake\"\nart_prompt = \"En drake\"\n"}]}
```"#;
    let reply = parse_reply(&context, answer);
    assert_eq!(reply.errors, [format!("create_card sky_kite.toml: {NOT_TRANSLATED}")]);
    let [AgentAction::CreateCard { card, .. }] = reply.actions.as_slice() else { panic!("{reply:?}") };
    assert_eq!(card.default_art_prompt(), Some("A kite over the sea"), "the English one stays");
    assert_eq!(card.lang["sv"].name.as_deref(), Some("Himmelsdrake"));
    assert!(card.lang["sv"].extra.is_empty(), "{card:?}");
}

#[test]
fn a_later_write_to_the_same_lore_page_replaces_the_earlier() {
    let (dir, context) = project();
    std::fs::create_dir_all(dir.path().join("lore")).unwrap();
    let answer = r##"```actions
[{"type": "create_lore", "path": "kingdom.md", "markdown": "# Kingdom\n\nFirst."},
 {"type": "create_lore", "path": "other.md", "markdown": "# Other"},
 {"type": "create_lore", "path": "kingdom.md", "markdown": "# Kingdom\n\nSecond."}]
```"##;
    let reply = parse_reply(&context, answer);
    assert!(reply.errors.is_empty(), "{:?}", reply.errors);
    let [AgentAction::WriteLore { path, text }, AgentAction::WriteLore { path: other, .. }] = reply.actions.as_slice()
    else {
        panic!("{reply:?}")
    };
    assert!(path.ends_with("lore/kingdom.md") && other.ends_with("lore/other.md"), "{path:?} {other:?}");
    assert_eq!(text, "# Kingdom\n\nSecond.\n");
}

/// A new card's `art` may name only a file in the set's art folder: one
/// elsewhere (`..`, a full path, `..\` on Windows) is dropped, said so, and
/// the card gets its own placeholder there; no folder or image is made
/// outside the set. An update that would point a card outside is refused.
#[test]
fn the_agent_never_points_a_card_at_art_outside_the_set() {
    let (dir, context) = project();
    let outside = dir.path().join("elsewhere");
    let full = outside.join("new.png").to_string_lossy().replace('\\', "/");
    let answer = format!(
        r#"```actions
{{"actions": [
  {{"type": "create_card", "filename": "a.toml", "toml": "name = \"Alpha\"\nart = \"{full}\""}},
  {{"type": "create_card", "filename": "b.toml", "toml": "name = \"Beta\"\nart = \"../elsewhere/b.png\""}},
  {{"type": "create_card", "filename": "c.toml", "toml": "name = \"Gamma\"\nart = 'card art/..\\..\\elsewhere\\c.png'"}},
  {{"type": "set_fields", "filename": "ember_hound.toml", "fields": {{"art": "../elsewhere/hound.png"}}}},
  {{"type": "update_card", "filename": "ember_hound.toml", "toml": "art = \"{full}\""}}
]}}
```"#
    );
    let reply = parse_reply(&context, &answer);
    let arts: Vec<Option<String>> = reply
        .actions
        .iter()
        .filter_map(|action| match action {
            AgentAction::CreateCard { card, .. } => Some(card.art.clone()),
            _ => None,
        })
        .collect();
    let own = |name: &str| Some(format!("{}/{name}.png", card::folders::art_dir_name(dir.path())));
    assert_eq!(arts, [own("alpha"), own("beta"), own("gamma")], "{:?}", reply.errors);
    assert_eq!(reply.actions.len(), 3, "the two updates were refused: {:?}", reply.errors);
    assert_eq!(reply.errors.iter().filter(|err| err.contains("isn't a file in the set's art folder")).count(), 5);
    for action in &reply.actions {
        if let AgentAction::CreateCard { card, .. } = action {
            draw_placeholder_art(dir.path(), card);
        }
    }
    // Drawn as given: a card pointing outside draws nothing there.
    let refused = Card { art: Some("../elsewhere/d.png".into()), ..Card::named("Delta") };
    draw_placeholder_art(dir.path(), &refused);
    assert!(!outside.exists(), "nothing made outside the set");
    assert!(dir.path().join(own("alpha").unwrap()).is_file());
}

/// Several updates of one card in an answer, each its whole text as the
/// model was shown it but for one change: every change is made, and what a
/// later text only still has as it was undoes none.
#[test]
fn whole_updates_of_one_card_all_take_effect() {
    let (dir, context) = project();
    let path = dir.path().join("card/ember_hound.toml");
    let was = "name = \"Ember Hound\"\nlayout = \"transform\"\npower = \"2\"\nflavor_text = \"Old.\"\n\n[lang.sv]\nname = \"Hund\"\nflavor_text = \"Gammal.\"\n\n[[faces]]\nname = \"Ash\"\npower = \"1\"\nflavor_text = \"Old ash.\"\n";
    std::fs::write(&path, was).unwrap();
    let mut context = context;
    context.active = None;
    let updates: Vec<serde_json::Value> = [
        ("power = \"2\"", "power = \"7\""),
        ("flavor_text = \"Old.\"", "flavor_text = \"New.\""),
        ("name = \"Hund\"", "name = \"Glöd\""),
        ("flavor_text = \"Gammal.\"", "flavor_text = \"Ny.\""),
        ("power = \"1\"", "power = \"5\""),
        ("flavor_text = \"Old ash.\"", "flavor_text = \"New ash.\""),
    ]
    .into_iter()
    .map(|(old, new)| {
        serde_json::json!({"type": "update_card", "filename": "ember_hound.toml", "toml": was.replacen(old, new, 1)})
    })
    .collect();
    let block = serde_json::json!({ "actions": updates });
    let reply = parse_reply(&context, &format!("Done.\n```actions\n{block}\n```"));
    assert!(reply.errors.is_empty(), "{:?}", reply.errors);
    let [AgentAction::UpdateCard { text, .. }] = reply.actions.as_slice() else { panic!("{:?}", reply.actions) };
    let table: toml::Table = text.parse().unwrap();
    assert_eq!((table["power"].as_str(), table["flavor_text"].as_str()), (Some("7"), Some("New.")), "{text}");
    let sv = &table["lang"]["sv"];
    assert_eq!((sv["name"].as_str(), sv["flavor_text"].as_str()), (Some("Glöd"), Some("Ny.")), "{text}");
    let ash = &table["faces"][0];
    assert_eq!((ash["power"].as_str(), ash["flavor_text"].as_str()), (Some("5"), Some("New ash.")), "{text}");
    // Said outright by a later one, a field does change again.
    let block = serde_json::json!({ "actions": [
        {"type": "set_fields", "filename": "ember_hound.toml", "fields": {"power": "7"}},
        {"type": "update_card", "filename": "ember_hound.toml", "toml": "power = \"9\""},
        {"type": "set_fields", "filename": "ember_hound.toml", "fields": {"flavor_text": ""}},
    ]});
    let reply = parse_reply(&context, &format!("Done.\n```actions\n{block}\n```"));
    let [AgentAction::UpdateCard { text, .. }] = reply.actions.as_slice() else { panic!("{:?}", reply.actions) };
    let table: toml::Table = text.parse().unwrap();
    assert_eq!((table["power"].as_str(), table.get("flavor_text")), (Some("9"), None), "{text}");
}
