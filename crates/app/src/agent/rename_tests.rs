use super::*;
use crate::agent::actions::parse_reply;
use crate::agent::review::{self, ReviewKind, ReviewStatus};

/// A set with singe.toml (Sveda by name now), bolt.toml and red/spark.toml,
/// and a lore page.
fn project() -> (tempfile::TempDir, AgentContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for (file, text) in [
        ("card/singe.toml", "name = \"Sveda\"\ntype_line = \"Instant\"\n"),
        ("card/bolt.toml", "name = \"Blixt\"\ntype_line = \"Instant\"\n"),
        ("card/red/spark.toml", "name = \"Gnista\"\ntype_line = \"Instant\"\n"),
        ("lore/characters/keiga.md", "# Keiga\n"),
    ] {
        let path = root.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let context = AgentContext { root: root.to_path_buf(), ..Default::default() };
    (dir, context)
}

fn answer(actions: &str) -> String {
    format!("Renamed.\n```actions\n{{\"actions\": [{actions}]}}\n```")
}

fn renames(reply: &crate::agent::AgentReply, root: &Path) -> Vec<(String, String)> {
    let rel = |path: &Path| path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
    reply
        .actions
        .iter()
        .filter_map(|action| match action {
            AgentAction::Rename { from, to } => Some((rel(from), rel(to))),
            _ => None,
        })
        .collect()
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

#[test]
fn parses_renames_in_place_and_into_folders() {
    let (_dir, context) = project();
    let reply = parse_reply(
        &context,
        &answer(
            r#"{"type": "rename_card", "filename": "singe.toml", "to": "sveda.toml"},
               {"type": "rename_card", "filename": "spark", "to": "Gnista"},
               {"type": "rename_card", "filename": "card/bolt.toml", "to": "red/blixt.toml"}"#,
        ),
    );
    assert!(reply.errors.is_empty(), "{:?}", reply.errors);
    assert_eq!(
        renames(&reply, &context.root),
        pairs(&[
            ("card/singe.toml", "card/sveda.toml"),
            // A plain name stays in the card's folder, made a file name.
            ("card/red/spark.toml", "card/red/gnista.toml"),
            ("card/bolt.toml", "card/red/blixt.toml"),
        ])
    );
}

#[test]
fn bad_names_and_collisions_are_refused() {
    let (_dir, context) = project();
    let reply = parse_reply(
        &context,
        &answer(
            r#"{"type": "rename_card", "filename": "singe.toml", "to": "../sveda.toml"},
               {"type": "rename_card", "filename": "singe.toml", "to": ".sveda.toml"},
               {"type": "rename_card", "filename": "singe.toml", "to": "bolt.toml"},
               {"type": "rename_card", "filename": "missing.toml", "to": "x.toml"},
               {"type": "rename_card", "filename": "singe.toml"},
               {"type": "rename_card", "filename": "singe.toml", "to": "singe.toml"}"#,
        ),
    );
    assert!(reply.actions.is_empty(), "{:?}", reply.actions);
    assert_eq!(reply.errors.len(), 5, "{:?}", reply.errors);
    assert!(reply.errors[0].contains("isn't a card file name"), "{}", reply.errors[0]);
    assert!(reply.errors[2].contains("card/bolt.toml already exists"), "{}", reply.errors[2]);
    assert!(reply.errors[3].contains("There is no card file missing.toml"), "{}", reply.errors[3]);
    assert!(reply.errors[4].contains("without a new name"), "{}", reply.errors[4]);
}

#[test]
fn two_renames_to_one_name_keep_the_first() {
    let (_dir, context) = project();
    let reply = parse_reply(
        &context,
        &answer(
            r#"{"type": "rename_card", "filename": "singe.toml", "to": "eld.toml"},
               {"type": "rename_card", "filename": "bolt.toml", "to": "Eld.toml"}"#,
        ),
    );
    assert_eq!(renames(&reply, &context.root), pairs(&[("card/singe.toml", "card/eld.toml")]));
    assert_eq!(reply.errors.len(), 1, "{:?}", reply.errors);
    assert!(reply.errors[0].contains("another rename in this answer already gives card/singe.toml that name"));
}

#[test]
fn a_renamed_card_is_named_by_either_name_before_or_after_its_rename() {
    let (_dir, context) = project();
    // set_fields by the new name after the rename, by the old name before
    // it, and by the new name before it: each is the same card, at its new
    // path, one update.
    for actions in [
        r#"{"type": "rename_card", "filename": "singe.toml", "to": "sveda.toml"},
           {"type": "set_fields", "filename": "sveda.toml", "fields": {"flavor_text": "Hett."}}"#,
        r#"{"type": "set_fields", "filename": "singe.toml", "fields": {"flavor_text": "Hett."}},
           {"type": "rename_card", "filename": "singe.toml", "to": "sveda.toml"}"#,
        r#"{"type": "set_fields", "filename": "sveda.toml", "fields": {"flavor_text": "Hett."}},
           {"type": "rename_card", "filename": "singe.toml", "to": "sveda.toml"}"#,
        r#"{"type": "rename_card", "filename": "singe.toml", "to": "sveda.toml"},
           {"type": "set_fields", "filename": "singe.toml", "fields": {"flavor_text": "Hett."}}"#,
    ] {
        let reply = parse_reply(&context, &answer(actions));
        assert!(reply.errors.is_empty(), "{actions}: {:?}", reply.errors);
        assert_eq!(renames(&reply, &context.root), pairs(&[("card/singe.toml", "card/sveda.toml")]), "{actions}");
        let updates: Vec<_> = reply
            .actions
            .iter()
            .filter_map(|action| match action {
                AgentAction::UpdateCard { path, text } => Some((path.clone(), text.clone())),
                _ => None,
            })
            .collect();
        assert_eq!(updates.len(), 1, "{actions}");
        assert_eq!(updates[0].0, context.root.join("card/sveda.toml"), "{actions}");
        assert!(updates[0].1.contains("name = \"Sveda\"") && updates[0].1.contains("Hett."), "{actions}");
    }
    // Art and opening a renamed card name it by its new path too.
    let reply = parse_reply(
        &context,
        &answer(
            r#"{"type": "rename_card", "filename": "red/spark.toml", "to": "gnista.toml"},
               {"type": "generate_art", "filename": "gnista.toml"},
               {"type": "open", "filename": "gnista"}"#,
        ),
    );
    assert!(reply.errors.is_empty(), "{:?}", reply.errors);
    let gnista = context.root.join("card/red/gnista.toml");
    assert!(reply.actions.contains(&AgentAction::GenerateArt { path: gnista.clone(), n: 1 }));
    assert!(reply.actions.contains(&AgentAction::Open(gnista)));
}

#[test]
fn a_card_renamed_twice_is_renamed_once_and_renamed_back_not_at_all() {
    let (_dir, context) = project();
    let reply = parse_reply(
        &context,
        &answer(
            r#"{"type": "rename_card", "filename": "singe.toml", "to": "sveda.toml"},
               {"type": "rename_card", "filename": "sveda.toml", "to": "brand.toml"},
               {"type": "rename_card", "filename": "bolt.toml", "to": "blixt.toml"},
               {"type": "rename_card", "filename": "blixt.toml", "to": "bolt.toml"}"#,
        ),
    );
    assert!(reply.errors.is_empty(), "{:?}", reply.errors);
    assert_eq!(renames(&reply, &context.root), pairs(&[("card/singe.toml", "card/brand.toml")]));
}

#[test]
fn lore_pages_rename_and_keep_their_folder() {
    let (_dir, context) = project();
    let reply = parse_reply(
        &context,
        &answer(
            r##"{"type": "rename_lore", "path": "characters/keiga.md", "to": "keiga_tidvatten.md"},
               {"type": "update_lore", "path": "characters/keiga_tidvatten.md", "markdown": "# Keiga\nTidvattnets stjärna.\n"},
               {"type": "rename_lore", "path": "nowhere.md", "to": "x.md"},
               {"type": "rename_lore", "path": "characters/keiga.md", "to": "../x.md"}"##,
        ),
    );
    assert_eq!(
        renames(&reply, &context.root),
        pairs(&[("lore/characters/keiga.md", "lore/characters/keiga_tidvatten.md")])
    );
    assert_eq!(reply.errors.len(), 2, "{:?}", reply.errors);
    let page = context.root.join("lore/characters/keiga_tidvatten.md");
    assert!(
        reply.actions.iter().any(|action| matches!(action, AgentAction::WriteLore { path, .. } if *path == page)),
        "{:?}",
        reply.actions
    );
}

#[test]
fn a_lore_page_moves_to_the_top_of_lore_however_the_path_is_written() {
    // "Put it in the root of lore instead": the agent wrote "./name.md".
    for to in ["./att_valja_gubbtyp.md", "lore/att_valja_gubbtyp.md", "lore/./att_valja_gubbtyp.md"] {
        let (_dir, context) = project();
        let action = format!(r#"{{"type": "rename_lore", "path": "characters/keiga.md", "to": "{to}"}}"#);
        let reply = parse_reply(&context, &answer(&action));
        assert!(reply.errors.is_empty(), "{to}: {:?}", reply.errors);
        assert_eq!(
            renames(&reply, &context.root),
            pairs(&[("lore/characters/keiga.md", "lore/att_valja_gubbtyp.md")]),
            "{to}"
        );
    }
}

#[test]
fn renames_have_their_own_limit_and_all_go_in_the_last_batch() {
    let (dir, context) = project();
    for i in 0..MAX_RENAMES + 3 {
        std::fs::write(dir.path().join(format!("card/c{i}.toml")), format!("name = \"C{i}\"\n")).unwrap();
    }
    let mut actions: Vec<String> = (0..MAX_RENAMES + 3)
        .map(|i| format!(r#"{{"type": "rename_card", "filename": "c{i}.toml", "to": "k{i}.toml"}}"#))
        .collect();
    // Card writes before them don't hold them back.
    actions.splice(
        0..0,
        (0..30)
            .map(|i| format!(r#"{{"type": "set_fields", "filename": "c{i}.toml", "fields": {{"flavor_text": "x"}}}}"#)),
    );
    let reply = parse_reply(&context, &answer(&actions.join(",")));
    assert_eq!(renames(&reply, &context.root).len(), MAX_RENAMES);
    assert_eq!(
        reply.errors,
        [format!("The agent asked for more than {MAX_RENAMES} renames in one reply; the other 3 weren't made")]
    );
    let batches = crate::agent::actions::batches(reply.actions);
    let renames_in =
        |batch: &Vec<AgentAction>| batch.iter().filter(|a| matches!(a, AgentAction::Rename { .. })).count();
    let (last, earlier) = batches.split_last().unwrap();
    assert_eq!(renames_in(last), MAX_RENAMES);
    assert!(!earlier.is_empty() && earlier.iter().all(|batch| renames_in(batch) == 0));
    // The updates before the renames name the files as they are then.
    let updated = |batch: &Vec<AgentAction>| -> Vec<PathBuf> {
        batch
            .iter()
            .filter_map(|a| match a {
                AgentAction::UpdateCard { path, .. } => Some(path.clone()),
                _ => None,
            })
            .collect()
    };
    assert_eq!(updated(&earlier[0])[0], context.root.join("card/c0.toml"));
    // In the last batch they are made first, by their old paths too.
    let steps = order(last.clone());
    let Step::Action(AgentAction::UpdateCard { path, .. }) = &steps[0] else { panic!("an update first") };
    assert_eq!(*path, context.root.join("card/c24.toml"));
    assert!(matches!(steps.last(), Some(Step::Renames(renames)) if renames.len() == MAX_RENAMES));
}

#[test]
fn the_review_list_has_an_item_per_rename_and_waits_for_it() {
    let (_dir, context) = project();
    let root = context.root.clone();
    let reply = parse_reply(
        &context,
        &answer(
            r#"{"type": "set_fields", "filename": "singe.toml", "fields": {"flavor_text": "Hett."}},
               {"type": "rename_card", "filename": "singe.toml", "to": "sveda.toml"},
               {"type": "open", "filename": "sveda.toml"}"#,
        ),
    );
    let (now, mut items) =
        review::split(reply.actions, &root, |path| std::fs::read_to_string(path).unwrap_or_default());
    // Opened at once, before the rename: by the old name.
    assert_eq!(now, [AgentAction::Open(root.join("card/singe.toml"))]);
    assert_eq!(items.len(), 2);
    // The update reads the card where it is now.
    assert_eq!((items[0].kind, items[0].title.as_str()), (ReviewKind::Update, "Sveda"));
    assert_eq!(items[0].changes.len(), 1, "{:?}", items[0].changes);
    assert_eq!((items[1].kind, items[1].title.as_str()), (ReviewKind::Rename, "Sveda"));
    assert_eq!(items[1].rename(), Some(("card/singe.toml", "card/sveda.toml")));
    // Accepting the update while the rename waits writes the old file.
    let accepted = review::decide(&mut items, &root, |ix| ix == 0, false);
    let AgentAction::UpdateCard { path, .. } = &accepted[0] else { panic!("{accepted:?}") };
    assert_eq!(*path, root.join("card/singe.toml"));
    // Accepted together, the rename comes too and the update goes to the
    // new path (the workspace renames first).
    let (_, mut items) = review::split(
        parse_reply(
            &context,
            &answer(
                r#"{"type": "set_fields", "filename": "singe.toml", "fields": {"flavor_text": "Hett."}},
                   {"type": "rename_card", "filename": "singe.toml", "to": "sveda.toml"}"#,
            ),
        )
        .actions,
        &root,
        |path| std::fs::read_to_string(path).unwrap_or_default(),
    );
    let accepted = review::decide(&mut items, &root, |_| true, false);
    assert!(matches!(&accepted[0], AgentAction::UpdateCard { path, .. } if *path == root.join("card/sveda.toml")));
    assert_eq!(
        accepted[1],
        AgentAction::Rename { from: root.join("card/singe.toml"), to: root.join("card/sveda.toml") }
    );
    assert!(items.iter().all(|item| item.status == ReviewStatus::Accepted));
    // Stored with the chat and back.
    let json = serde_json::to_string(&items).unwrap();
    assert_eq!(serde_json::from_str::<Vec<review::ReviewItem>>(&json).unwrap(), items);
}
