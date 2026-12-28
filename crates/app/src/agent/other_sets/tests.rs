use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::json;

use super::*;
use crate::agent::AgentAction;
use crate::agent::actions::parse_reply;

pub(crate) fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let path = entry.path();
        let name = entry.file_name();
        if name.to_string_lossy().starts_with('.') {
            continue;
        }
        if path.is_dir() {
            copy_dir(&path, &to.join(&name));
        } else {
            std::fs::copy(&path, to.join(&name)).unwrap();
        }
    }
}

/// A copy of the sample set's cards and art in a temporary folder, with a
/// Swedish translation on Divination, a set keyword (Stonecast), an art
/// style of its own and a card that uses both.
pub(crate) fn source() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sample-set");
    std::fs::copy(sample.join("set.toml"), root.join("set.toml")).unwrap();
    for part in ["card", "card art"] {
        copy_dir(&sample.join(part), &root.join(part));
    }
    let divination = root.join("card/divination.toml");
    let text = std::fs::read_to_string(&divination).unwrap();
    std::fs::write(&divination, format!("{text}\n[lang.sv]\nname = \"Spådom\"\nrules_text = \"Dra två kort.\"\n"))
        .unwrap();
    std::fs::create_dir_all(root.join("keywords/mechanics")).unwrap();
    std::fs::write(
        root.join("keywords/mechanics/stonecast.toml"),
        "name = \"Stonecast\"\npattern = \"Stonecast {N}.\"\nreminder = \"Mill {N:words} cards.\"\n",
    )
    .unwrap();
    std::fs::create_dir_all(root.join("art styles")).unwrap();
    std::fs::write(root.join("art styles/fjord-ink.toml"), "name = \"Fjord Ink\"\nprompt = \"ink wash\"\n").unwrap();
    std::fs::write(
        root.join("card/giant_of_hesterslid.toml"),
        "name = \"Giant of Hesterslid\"\nmana_cost = \"{3}{G}\"\ntype_line = \"Creature — Giant\"\n\
         collector_number = \"040\"\nart_style = \"fjord-ink\"\nrules_text = \"When this creature enters, stonecast 2.\"\n\
         lore = [\"places/hesterslid\"]\nflag = true\n",
    )
    .unwrap();
    dir
}

/// A set of one card, Bolt (#001), to copy into.
pub(crate) fn target() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("set.toml"), "name = \"Target\"\ncode = \"TGT\"\nlanguage = \"sv\"\n").unwrap();
    std::fs::create_dir_all(root.join("card")).unwrap();
    std::fs::create_dir_all(root.join("card art")).unwrap();
    std::fs::write(
        root.join("card/bolt.toml"),
        "name = \"Bolt\"\ntype_line = \"Instant\"\ncollector_number = \"001\"\n",
    )
    .unwrap();
    dir
}

/// What the agent knows in `target`, with `source` the one other set.
pub(crate) fn context(target: &Path, source: &Path) -> AgentContext {
    let set = card::project::load_set(target).unwrap();
    let cards = card::project::card_files(target)
        .into_iter()
        .map(|path| {
            let card = Card::from_toml(&std::fs::read_to_string(&path).unwrap()).unwrap();
            (path, card)
        })
        .collect();
    let other_sets = list(target, &[source.to_path_buf()], None);
    AgentContext { root: target.to_path_buf(), set, cards, other_sets, ..Default::default() }
}

/// Every file under `root` with its bytes.
pub(crate) fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    card::folders::files_under(root).into_iter().map(|path| (path.clone(), std::fs::read(&path).unwrap())).collect()
}

fn answer(actions: serde_json::Value) -> String {
    format!("Done.\n```actions\n{}\n```", json!({ "actions": actions }))
}

fn created(actions: &[AgentAction]) -> Vec<(&Card, Option<&copy::CopiedFrom>)> {
    actions
        .iter()
        .filter_map(|action| match action {
            AgentAction::CreateCard { card, from, .. } => Some((card.as_ref(), from.as_deref())),
            _ => None,
        })
        .collect()
}

#[test]
fn lists_the_recent_sets_and_the_sample_but_not_the_open_set_or_gone_folders() {
    let (source, target) = (source(), target());
    let sample = tempfile::tempdir().unwrap();
    std::fs::write(sample.path().join("set.toml"), "name = \"Sample Set\"\n").unwrap();
    let recent = [target.path().to_path_buf(), source.path().to_path_buf(), PathBuf::from("/nowhere/at/all")];
    let sets = list(target.path(), &recent, Some(sample.path()));
    let names: Vec<&str> = sets.iter().map(|set| set.name.as_str()).collect();
    assert_eq!(names, ["Sample Set", "Sample Set"], "the copy of the sample and the bundled one");
    assert_eq!(sets[0].root, source.path());
    let cards = card::project::card_files(source.path()).len();
    assert_eq!(sets[0].line(), format!("Sample Set (SMP, en, {cards} cards)"));
    assert_eq!(sets[1].line(), "Sample Set (en, 0 cards)");
    // The sample once, when it is in the Recent list too.
    let sets = list(target.path(), &[sample.path().to_path_buf()], Some(sample.path()));
    assert_eq!(sets.len(), 1);
}

#[test]
fn copies_a_card_with_its_selected_art_and_translation_and_leaves_the_source_alone() {
    let (source, target) = (source(), target());
    let before = snapshot(source.path());
    let context = context(target.path(), source.path());
    let reply =
        parse_reply(&context, &answer(json!([{"type": "copy_card_from_set", "set": "SMP", "card": "Divination"}])));
    assert!(reply.errors.is_empty(), "{:?}", reply.errors);
    let [(card, Some(from))] = created(&reply.actions)[..] else { panic!("{:?}", reply.actions) };
    let mut card = card.clone();
    assert_eq!(card.name, "Divination");
    assert_eq!(card.lang["sv"].name.as_deref(), Some("Spådom"), "its translation comes along");
    assert_eq!(card.collector_number, None, "numbered in this set, not with SMP's #012");
    assert_eq!(from.changes()[0], "Divination from SMP");
    // Only the image it shows (divination-2.jpg), not its other version.
    assert_eq!(from.art.as_deref(), Some(source.path().join("card art/divination-2.jpg").as_path()));
    let copied = copy::copy_art(target.path(), &mut card, from).unwrap().unwrap();
    assert_eq!(copied, target.path().join("card art/divination.jpg"));
    assert_eq!(card.art.as_deref(), Some("card art/divination.jpg"));
    assert_eq!(
        std::fs::read(&copied).unwrap(),
        std::fs::read(source.path().join("card art/divination-2.jpg")).unwrap()
    );
    let art: Vec<_> = std::fs::read_dir(target.path().join("card art")).unwrap().flatten().collect();
    assert_eq!(art.len(), 1, "one image");
    assert_eq!(snapshot(source.path()), before, "the other set is never changed");

    // `as`: a new name, its file named after it; translated names go.
    let reply = parse_reply(
        &context,
        &answer(
            json!([{"type": "copy_card_from_set", "set": "Sample Set", "card": "divination.toml", "as": "Fjordsight", "with_art": false}]),
        ),
    );
    let [(card, Some(from))] = created(&reply.actions)[..] else { panic!("{:?}", reply) };
    assert_eq!((card.name.as_str(), card.lang["sv"].name.as_deref()), ("Fjordsight", None));
    assert_eq!(card.lang["sv"].rules_text.as_deref(), Some("Dra två kort."));
    assert_eq!(from.art, None);
}

#[test]
fn a_copy_and_set_fields_on_it_in_one_answer_make_one_card() {
    let (source, target) = (source(), target());
    let context = context(target.path(), source.path());
    let reply = parse_reply(
        &context,
        &answer(json!([
            {"type": "copy_card_from_set", "set": "smp", "card": "Spådom"},
            {"type": "set_fields", "filename": "divination.toml", "fields": {"mana_cost": "{1}{U}{U}", "lang.sv.name": "Fjordsyn"}},
        ])),
    );
    assert!(reply.errors.is_empty(), "{:?}", reply.errors);
    assert_eq!(reply.actions.len(), 1, "{:?}", reply.actions);
    let [(card, Some(_))] = created(&reply.actions)[..] else { panic!("{:?}", reply.actions) };
    assert_eq!(card.mana_cost.as_deref(), Some("{1}{U}{U}"));
    assert_eq!(card.lang["sv"].name.as_deref(), Some("Fjordsyn"));
}

#[test]
fn a_missing_keyword_and_art_style_are_noted_or_copied_with_the_options() {
    let (source, target) = (source(), target());
    let context = context(target.path(), source.path());
    let copy = json!({"type": "copy_card_from_set", "set": "SMP", "card": "Giant of Hesterslid"});
    let reply = parse_reply(&context, &answer(json!([copy])));
    assert!(reply.errors.is_empty(), "{:?}", reply.errors);
    let [(card, Some(from))] = created(&reply.actions)[..] else { panic!("{:?}", reply.actions) };
    assert_eq!(card.art_style, None, "dropped: the set's default applies");
    assert!(card.lore.is_empty() && card.flag.is_none(), "{card:?}");
    let notes = from.changes().join("\n");
    assert!(notes.contains("uses Stonecast, which this set doesn't have"), "{notes}");
    assert!(notes.contains("its art style “fjord-ink” isn't in this set"), "{notes}");
    assert!(notes.contains("1 lore link(s)"), "{notes}");
    assert!(notes.contains("no art in SMP"), "{notes}");
    assert_eq!(reply.actions.len(), 1);

    let mut copy = copy;
    copy["with_keywords"] = json!(true);
    copy["with_style"] = json!(true);
    let reply = parse_reply(&context, &answer(json!([copy])));
    let [(card, Some(from))] = created(&reply.actions)[..] else { panic!("{:?}", reply.actions) };
    assert_eq!(card.art_style.as_deref(), Some("fjord-ink"));
    assert!(!from.changes().join("\n").contains("Stonecast"), "{:?}", from.changes());
    let writes: Vec<(PathBuf, String)> = reply
        .actions
        .iter()
        .filter_map(|action| match action {
            AgentAction::PrintFiles(change) => Some(change.writes.clone()),
            _ => None,
        })
        .flatten()
        .map(|(path, text)| (path, text.unwrap()))
        .collect();
    let read = |rel: &str| std::fs::read_to_string(source.path().join(rel)).unwrap();
    assert_eq!(
        writes,
        [
            (target.path().join("art styles/fjord-ink.toml"), read("art styles/fjord-ink.toml")),
            (target.path().join("keywords/mechanics/stonecast.toml"), read("keywords/mechanics/stonecast.toml")),
        ]
    );
}

#[test]
fn a_card_or_set_that_isnt_there_is_an_error() {
    let (source, target) = (source(), target());
    let context = context(target.path(), source.path());
    let reply = parse_reply(
        &context,
        &answer(json!([
            {"type": "copy_card_from_set", "set": "XYZ", "card": "Divination"},
            {"type": "copy_card_from_set", "set": "SMP", "card": "Nobody"},
            {"type": "copy_card_from_set", "set": "SMP", "card": "../../set"},
        ])),
    );
    assert!(reply.actions.is_empty());
    assert!(reply.errors[0].contains("There is no other set “XYZ” (the other sets: SMP)"), "{:?}", reply.errors);
    assert!(reply.errors[1].contains("SMP has no card “Nobody”"), "{:?}", reply.errors);
    assert!(reply.errors[2].contains("SMP has no card"), "{:?}", reply.errors);
}

#[test]
fn paths_out_of_the_other_set_or_into_its_hidden_folders_are_refused() {
    let source = source();
    let root = source.path();
    std::fs::create_dir_all(root.join(".mtg")).unwrap();
    std::fs::write(root.join(".mtg/secret.toml"), "x = 1\n").unwrap();
    assert!(safe_path(root, "card/divination.toml").is_ok());
    assert!(safe_path(root, "card art/divination-2.jpg").is_ok());
    for bad in [
        "../secret.toml",
        "card/../../secret.toml",
        "card/../set.toml",
        ".mtg/secret.toml",
        ".git/config",
        "lore/world.md",
        "/etc/passwd",
        "card\\divination.toml",
        "",
    ] {
        assert!(safe_path(root, bad).is_err(), "{bad}");
    }
    #[cfg(unix)]
    {
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("secret.toml"), "name = \"Secret\"\n").unwrap();
        std::os::unix::fs::symlink(outside.path().join("secret.toml"), root.join("card/secret.toml")).unwrap();
        std::os::unix::fs::symlink(outside.path(), root.join("card/elsewhere")).unwrap();
        assert!(safe_path(root, "card/secret.toml").is_err());
        let set = OtherSet::read(root).unwrap();
        assert!(cards(&set).iter().all(|(_, card)| card.name != "Secret"), "a symlink out isn't listed");
        assert!(find_card(&set, "Secret").is_err());
    }
}

#[test]
fn the_other_sets_line_always_and_a_sets_cards_only_when_the_message_is_about_it() {
    let (source, target) = (source(), target());
    let mut context = context(target.path(), source.path());
    let line = summary_section(&context);
    assert!(line.contains("# Other sets") && line.contains("Sample Set (SMP, en, "), "{line}");
    assert!(cards_section(&context, "make a blue flier").is_empty());
    assert!(cards_section(&context, "smp is a word here but not the code").is_empty(), "codes as written");
    for message in ["copy Divination from SMP", "borrow a card from the sample set", "take one from another set"] {
        let list = cards_section(&context, message);
        assert!(list.contains("# Cards of Sample Set (SMP), another set"), "{message}: {list}");
        assert!(list.contains("\ndivination.toml | Divination |  | Sorcery | {2}{U}\n"), "{message}: {list}");
    }
    // An @ reference to one of its cards lists it too.
    context.references = refs::attach(target.path(), &context.other_sets, &["SMP:card/divination.toml".to_string()]);
    assert!(cards_section(&context, "make @SMP:card/divination.toml blue").contains("# Cards of Sample Set"));

    // A big set's list is cut, with a note.
    for n in 0..MAX_LISTED + 10 {
        std::fs::write(source.path().join(format!("card/z{n:03}.toml")), format!("name = \"Z {n}\"\n")).unwrap();
    }
    let context = super::tests::context(target.path(), source.path());
    let list = cards_section(&context, "copy from SMP");
    assert_eq!(list.lines().filter(|line| line.contains(".toml | ")).count(), MAX_LISTED);
    let more = context.other_sets[0].cards - MAX_LISTED;
    assert!(list.ends_with(&format!("…and {more} more; ask by name\n")), "{list}");
    assert_eq!(summary_section(&AgentContext::default()), "");
}

#[test]
fn the_at_picker_lists_other_sets_cards_below_the_open_sets_and_attaches_their_toml() {
    let (source, target) = (source(), target());
    let context = context(target.path(), source.path());
    let mut candidates = crate::agent::refs::candidates(target.path());
    let own = candidates.len();
    candidates.extend(refs::candidates(&context.other_sets));
    let divination = candidates.iter().position(|c| c.rel == "SMP:card/divination.toml").expect("listed");
    assert_eq!(candidates[divination].detail, "SMP · Sorcery");
    assert_eq!(candidates[divination].set.as_deref(), Some("SMP"));
    let rank = |query: &str| -> Vec<String> {
        crate::agent::refs::rank(&candidates, query).into_iter().map(|ix| candidates[ix].rel.clone()).collect()
    };
    assert_eq!(rank("divin"), ["SMP:card/divination.toml"]);
    assert_eq!(rank("SMP:divi"), ["SMP:card/divination.toml"]);
    assert!(rank("sample/divination").contains(&"SMP:card/divination.toml".to_string()));
    // The open set's first, then the other sets'.
    let found = rank("b");
    let first_other = found.iter().position(|rel| rel.starts_with("SMP:")).unwrap();
    assert!(found[..first_other].iter().all(|rel| !rel.contains(':')), "{found:?}");
    assert!(found.len() - first_other <= crate::agent::refs::MAX_OTHER_ROWS);
    assert!(own > 0);

    // Picked or typed, as the request carries it: the whole TOML.
    let typed = crate::agent::refs::referenced("make @SMP:divination blue, like @card/bolt.toml", &candidates);
    assert_eq!(typed, ["SMP:card/divination.toml", "card/bolt.toml"]);
    let attached = refs::attach(target.path(), &context.other_sets, &typed);
    let text = std::fs::read_to_string(source.path().join("card/divination.toml")).unwrap();
    assert_eq!(attached[0].body, crate::agent::refs::Body::Text { text, cut_from: None });
    assert!(matches!(&attached[1].body, crate::agent::refs::Body::Text { text, .. } if text.contains("Bolt")));
    let section = crate::agent::refs::prompt_section(&attached);
    assert!(section.contains("## SMP:card/divination.toml (a card of the other set SMP, read-only"), "{section}");
    // Not out of the set.
    let out = refs::attach(target.path(), &context.other_sets, &["SMP:../set.toml".to_string()]);
    assert_eq!(out[0].body, crate::agent::refs::Body::Missing);
}

/// A card whose art in the other set is behind a link out of that set
/// (allowed there or not: the agent copies only from inside a set) comes
/// with placeholder art, and says why: not that it has no art.
#[cfg(unix)]
#[test]
fn art_behind_a_link_in_the_other_set_is_said_so_not_called_missing() {
    let (source, target) = (source(), target());
    let elsewhere = tempfile::tempdir().unwrap();
    let library = elsewhere.path().join("library");
    std::fs::rename(source.path().join("card art"), &library).unwrap();
    std::os::unix::fs::symlink(&library, source.path().join("card art")).unwrap();
    let context = context(target.path(), source.path());
    let reply =
        parse_reply(&context, &answer(json!([{"type": "copy_card_from_set", "set": "SMP", "card": "Divination"}])));
    let [(_, Some(from))] = created(&reply.actions)[..] else { panic!("{:?}", reply.actions) };
    assert_eq!(from.art, None);
    let notes = from.changes().join("\n");
    assert!(notes.contains("its art isn't copied") && notes.contains("leads out of its set"), "{notes}");
    assert!(!notes.contains("no art in SMP"), "{notes}");
}

#[test]
fn a_card_from_a_magic_set_comes_with_a_word_where_the_set_can_be_shared() {
    let (source, target) = (source(), target());
    let copy = |target: &std::path::Path| {
        let context = context(target, source.path());
        let copy = json!([{"type": "copy_card_from_set", "set": "SMP", "card": "Divination"}]);
        let reply = parse_reply(&context, &answer(copy));
        let [(_, Some(from))] = created(&reply.actions)[..] else { panic!("{:?}", reply.actions) };
        from.changes().iter().any(|note| note.contains("a real Magic card"))
    };
    assert!(!copy(target.path()), "an ordinary set's card needs none");
    let mark = |root: &std::path::Path| {
        let file = root.join("set.toml");
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        std::fs::write(&file, format!("{text}\n[scryfall]\nset = \"smp\"\n")).unwrap();
    };
    mark(source.path());
    assert!(copy(target.path()));
    // Its copy isn't that printing: without Scryfall's ID of it.
    let files = card::project::card_files(source.path());
    let file = files.iter().find(|file| file.ends_with("divination.toml")).unwrap();
    let text = std::fs::read_to_string(file).unwrap();
    std::fs::write(file, format!("scryfall_id = \"6904ea20-e504-47da-95a0-08739fdde260\"\n{text}")).unwrap();
    let context = context(target.path(), source.path());
    let copy_it = json!([{"type": "copy_card_from_set", "set": "SMP", "card": "Divination"}]);
    let reply = parse_reply(&context, &answer(copy_it));
    let made = format!("{:?}", created(&reply.actions));
    assert!(made.contains("Divination") && !made.contains("6904ea20"), "{made}");
    // Into another Magic set, which can't be shared either: nothing to say.
    mark(target.path());
    assert!(!copy(target.path()));
}
