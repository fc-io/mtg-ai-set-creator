//! Exercise the real search path, replacing only the external classifier.
use super::*;
use crate::agent::play::PlayContext;
use card::play::{Candidate, Library};
use futures::{StreamExt, executor::block_on};
use std::fs;

fn project(root: &Path, code: &str) -> AgentContext {
    fs::create_dir_all(root.join("card")).unwrap();
    fs::write(root.join("set.toml"), format!("name='{code}'\ncode='{code}'")).unwrap();
    AgentContext { root: root.into(), ..Default::default() }
}

fn card(set: &AgentContext, file: &str, name: &str, kind: &str, mana: &str) {
    fs::write(
        set.root.join(format!("card/{file}.toml")),
        format!("name='{name}'\ntype_line='{kind}'\nmana_cost='{mana}'"),
    )
    .unwrap();
}

fn request(query: &str) -> Request {
    Request::parse(query, None).unwrap()
}

/// Reopen the store every time. Assert the exact provider inputs, including
/// *no calls* on a hit (not even a call with an empty list).
fn search(store: &Store, context: &AgentContext, query: &str, expected: &[&str]) -> Matches {
    let (send, mut recv) = mpsc::unbounded();
    let mut calls = 0;
    let (result, _) = block_on(Store(store.0.clone()).search_with(
        context,
        request(query),
        &Choice::new(Engine::Codex, ""),
        send,
        async |base, cards, progress| {
            calls += 1;
            assert_eq!(cards.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), expected, "{base}");
            for _ in cards.chunks(card_filter::BATCH_SIZE) {
                progress.complete();
            }
            Ok(cards.iter().map(|c| (!c.name.starts_with("Miss")).then(|| format!("{}: {base}", c.name))).collect())
        },
    ))
    .unwrap()
    .unwrap();
    assert_eq!(calls, usize::from(!expected.is_empty()), "{query}");
    if expected.is_empty() {
        assert!(block_on(recv.next()).is_none());
    }
    result
}

#[test]
fn swedish_hexproof_is_local_on_first_search_replay_and_refresh() {
    let dir = tempfile::tempdir().unwrap();
    let set = project(dir.path(), "ONE");
    let store = Store(Some(dir.path().join("filters")));
    for (name, cost, rules) in [
        ("pine", "{G}", "Hexproof"),
        ("mist", "{G}{U}", "Flying, hexproof"),
        ("wave", "{U}", "Hexproof"),
        ("gift", "{G}", "Target creature gains hexproof."),
    ] {
        card(&set, name, name, "Creature", cost);
        let file = set.root.join(format!("card/{name}.toml"));
        let mut text = fs::read_to_string(&file).unwrap();
        text.push_str(&format!("\nrules_text='{rules}'"));
        fs::write(file, text).unwrap();
    }
    for message in [
        "visa gröna hexproof",
        "/recent-filter gröna hexproof",
        "/filter gröna kort med hexproof",
        "/refresh-filter gröna hexproof",
        "Show all green cards with hexproof",
    ] {
        let matches = search(&store, &set, message, &[]);
        assert_eq!(matches.paths.values().map(|h| h.name.as_str()).collect::<Vec<_>>(), ["mist", "pine"]);
    }
    assert_eq!(store.history(&[Source::new(&set.root, None)]).len(), 1);
    let blue = search(&store, &set, "/filter gröna hexproof; only blue", &[]);
    assert_eq!(blue.paths.len(), 1);
    assert_eq!(blue.paths.values().next().unwrap().name, "mist");
}

#[test]
fn swedish_filter_destination_is_not_part_of_the_saved_query() {
    let dir = tempfile::tempdir().unwrap();
    let set = project(dir.path(), "EMW");
    let store = Store(Some(dir.path().join("filters")));
    card(&set, "oak", "Oak", "Creature", "{G}");
    for q in ["visa gröna hexproof i filter", "Visa mig alla gröna hexproof i filtret.", "visa gröna hexproof"] {
        let result = search(&store, &set, q, &[]);
        assert_eq!(result.query, "gröna hexproof");
        assert!(result.paths.is_empty());
    }
    let history = store.history(&[Source::new(&set.root, None)]);
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].query, "gröna hexproof");
}

#[test]
fn broad_search_answers_red_burn_including_multicolor_and_negatives_without_sending() {
    let dir = tempfile::tempdir().unwrap();
    let set = project(dir.path(), "ONE");
    let store = Store(Some(dir.path().join("filters")));
    card(&set, "a", "Red", "Sorcery", "{2}{R}");
    card(&set, "b", "Both", "Instant", "{U}{R}");
    card(&set, "c", "Blue", "Instant", "{U}");
    card(&set, "d", "Miss", "Instant", "{R}");
    let names = ["Red", "Both", "Blue", "Miss"];
    let broad = search(&store, &set, "Show all burn spells", &names);
    assert_eq!(broad.paths.len(), 3);
    assert_eq!(search(&store, &set, "/filter ALL  Burn  Spells?", &[]).paths.len(), 3);
    let red = search(&store, &set, "show me all red burn spells", &[]);
    assert_eq!(red.query, "red burn spells");
    assert_eq!(red.paths.len(), 2);
    for (path, hit) in red.paths {
        assert_eq!(hit.why, broad.paths[&path].why);
        assert!(matches!(hit.name.as_str(), "Red" | "Both"));
    }
    for query in [
        "show all red burn spells under three mana",
        "/filter burn spells; only red ones under three mana",
        "/filter burn spells; only red instants",
        "/filter burn spells; only red; only cards with mana value 2",
    ] {
        let hits = search(&store, &set, query, &[]).paths;
        assert_eq!(hits.len(), 1, "{query}");
        assert_eq!(hits.values().next().unwrap().why, "Both: burn spells");
    }
    search(&store, &set, "/refresh-filter red burn spells", &["Red", "Both", "Miss"]);
    search(&store, &set, "/filter burn spells", &[]);
    search(&store, &set, "/refresh-filter burn spells", &names);
}

#[test]
fn narrow_first_checks_only_the_rest_then_only_changed_inputs() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store(Some(dir.path().join("filters")));
    let set = project(&dir.path().join("ONE"), "TST");
    card(&set, "a", "One", "Instant", "{R}");
    card(&set, "b", "Miss", "Sorcery", "{R}");
    card(&set, "c", "Three", "Instant", "{U}");
    search(&store, &set, "show me red burn spells", &["One", "Miss"]);
    let old = search(&store, &set, "/filter burn spells", &["Three"]);
    assert_eq!(old.paths.len(), 2);
    fs::rename(set.root.join("card/a.toml"), set.root.join("card/z.toml")).unwrap();
    card(&set, "c", "Three", "Instant", "{1}{U}");
    card(&set, "a", "Added", "Sorcery", "{W}");
    let new = search(&store, &set, "/filter burn spells", &["Added", "Three"]);
    assert_eq!(old.invalid().len(), 1);
    assert_eq!(new.paths.len(), 3);
    assert!(new.paths.iter().any(|(path, hit)| path.ends_with("z.toml") && hit.why == "One: burn spells"));
    fs::remove_file(set.root.join("card/a.toml")).unwrap();
    let deleted = search(&store, &set, "/filter burn spells", &[]);
    assert_eq!(deleted.paths.len(), 2);
    // Another folder with the same code has its own results; a card the
    // AI was shown already, in any set alike, isn't asked about again.
    let other = project(&dir.path().join("TWO"), "TST");
    card(&other, "z", "One", "Instant", "{R}");
    card(&other, "y", "Uno", "Instant", "{R}");
    let twin = search(&store, &other, "/filter burn spells", &["Uno"]);
    assert!(twin.paths.iter().any(|(path, hit)| path.ends_with("z.toml") && hit.why == "One: burn spells"));
    for reminder in ["Draw a card.", "Discard a card."] {
        fs::write(
            set.root.join("set.toml"),
            format!("name='TST'\ncode='TST'\n[[keywords]]\nname='Study'\nreminder='{reminder}'"),
        )
        .unwrap();
        search(&store, &set, "/filter burn spells", &["Miss", "Three", "One"]);
    }
}

#[test]
fn exact_local_and_offline_results_never_supply_ai_answers_or_vice_versa() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store(Some(dir.path().join("filters")));
    let set = project(dir.path(), "TST");
    card(&set, "a", "Red", "Creature", "{R}{G}");
    card(&set, "b", "Blue", "Instant", "{U}");
    let offline = || {
        block_on(store.search(
            &set,
            request("/filter burn spells"),
            &Choice::new(Engine::Stub, ""),
            mpsc::unbounded().0,
        ))
        .unwrap()
        .unwrap()
        .0
    };
    assert!(offline().paths.is_empty());
    assert_eq!(search(&store, &set, "/filter burn spells", &["Red", "Blue"]).paths.len(), 2);
    assert!(offline().paths.is_empty());
    let grant = "/filter cards that grant flying";
    search(&store, &set, grant, &["Red", "Blue"]);
    assert_eq!(search(&store, &set, "show me red creatures that grant flying", &[]).paths.len(), 1);
    assert!(search(&store, &set, "show me cards that have flying", &[]).paths.is_empty());
    search(&store, &set, "/filter cards that prevent flying", &["Red", "Blue"]);
    search(&store, &set, "/filter red burn spells or creatures", &["Red", "Blue"]);
}

#[test]
fn cancellation_failure_or_a_changed_snapshot_commits_no_new_answers() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store(Some(dir.path().join("filters")));
    let set = project(dir.path(), "TST");
    let q = "/filter burn spells";
    search(&store, &set, q, &[]);
    let choice = Choice::new(Engine::Codex, "");
    card(&set, "a", "One", "Instant", "{R}");
    search(&store, &set, q, &["One"]);
    card(&set, "b", "Two", "Instant", "{R}");
    for case in ["failed", "incomplete", "cancel", "stale"] {
        let (send, mut recv) = mpsc::unbounded();
        let result = block_on(store.search_with(&set, request(q), &choice, send, async |_, cards, progress| {
            assert_eq!(cards.len(), 1);
            assert_eq!(cards[0].name, "Two");
            match case {
                "failed" => anyhow::bail!("provider error"),
                "incomplete" => return Ok(vec![]),
                "cancel" => recv.close(),
                _ => card(&set, "c", "Three", "Instant", "{R}"),
            }
            progress.complete();
            Ok(vec![None])
        }));
        if case == "cancel" {
            assert!(result.unwrap().is_none());
        } else {
            assert!(result.is_err(), "{case}");
        }
    }
    let final_result = search(&store, &set, q, &["Two", "Three"]);
    assert_eq!(final_result.paths.len(), 3);
}

#[test]
fn mixed_collection_gates_just_the_misses_and_editor_adds_only_tokens() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store(Some(dir.path().join("filters")));
    let library = Library::open(&dir.path().join("play")).unwrap();
    let sets = ["ONE", "TWO"].map(|code| project(&dir.path().join(code), code));
    let q = "/filter burn spells";
    for (set, code) in sets.iter().zip(["ONE", "TWO"]) {
        library.register(&[Candidate { name: code.into(), code: code.into(), path: set.root.clone() }]).unwrap();
        card(set, "known", "Known", "Instant", "{U}");
        // The second set's is the first's card: asked about once.
        search(&store, set, q, if code == "ONE" { &["Known"] } else { &[] });
        for i in 0..if code == "ONE" { 64 } else { 65 } {
            card(set, &format!("c{i}"), &format!("{code} {i}"), "Instant", "{R}");
        }
        card(set, "token", "Token", "Token Creature", "");
    }
    library.new_collection(&["ONE".into(), "TWO".into()], Some("Both")).unwrap();
    let context = AgentContext {
        play: Some(Box::new(PlayContext::of_library(&library, Some("Both")).unwrap())),
        ..Default::default()
    };
    let choice = Choice::new(Engine::Codex, "");
    for allow in [false, true] {
        block_on(async {
            let (send, mut recv) = mpsc::unbounded();
            let run = store.search_with(&context, request(q), &choice, send, async |_, cards, progress| {
                assert!(allow);
                assert_eq!(cards.len(), 129);
                assert!(cards.iter().all(|c| c.name.starts_with("ONE ") || c.name.starts_with("TWO ")));
                for _ in cards.chunks(card_filter::BATCH_SIZE) {
                    progress.complete();
                }
                Ok(cards.iter().map(|c| Some(c.name.clone())).collect())
            });
            let listen = async {
                let Some(Event::Confirm { cards, messages, reply }) = recv.next().await else { panic!() };
                assert_eq!((cards, messages), (129, 5));
                reply.send(allow).unwrap();
                if allow {
                    for i in 0..=5 {
                        let Some(Event::Progress { completed, total }) = recv.next().await else { panic!() };
                        assert_eq!((completed, total), (i, 5));
                    }
                }
                assert!(recv.next().await.is_none());
            };
            let (answer, _) = futures::join!(run, listen);
            assert_eq!(answer.unwrap().map(|(m, _)| m.paths.len()), allow.then_some(131));
        });
    }
    assert_eq!(search(&store, &context, q, &[]).paths.len(), 131);
    assert_eq!(search(&store, &sets[0], q, &["Token"]).paths.len(), 66);
    assert_eq!(search(&store, &context, q, &[]).paths.len(), 131);
}

#[test]
fn imports_complete_legacy_answers_but_not_unchecked_multicolor_negatives() {
    let dir = tempfile::tempdir().unwrap();
    let set = project(dir.path(), "ONE");
    let store = Store(Some(dir.path().join("filters")));
    card(&set, "a", "Red", "Sorcery", "{R}");
    card(&set, "b", "Both", "Instant", "{R}{G}");
    let source = Source::new(&set.root, None);
    let stamp = source.read().unwrap().legacy_stamp;
    for (version, q) in [("v1", "burn spells"), ("subset-v2", "ramp; only red")] {
        let path = store.path(&source, version, q, false).unwrap();
        let old = serde_json::json!({"stamp":stamp,"decisions":["Previous", null]});
        card::project::atomic_write(&path, &old.to_string()).unwrap();
    }
    let broad = search(&store, &set, "show me red burn spells", &[]);
    assert_eq!(broad.paths.len(), 1);
    assert_eq!(broad.paths.values().next().unwrap().why, "Previous");
    assert_eq!(search(&store, &set, "/filter ramp; only red", &["Both"]).paths.len(), 2);
}

#[test]
fn cached_replay_needs_the_saved_question_current_inputs_and_all_answers() {
    let dir = tempfile::tempdir().unwrap();
    let set = project(dir.path(), "ONE");
    let store = || Store(Some(dir.path().join("filters")));
    let choice = Choice::new(Engine::Codex, "");
    card(&set, "red", "Red", "Sorcery", "{R}");
    card(&set, "miss", "Miss", "Instant", "{R}");
    let replay = |q: &str| store().replay(&set, &request(&format!("/recent-filter {q}")), &choice);
    search(&store(), &set, "show all burn spells", &["Miss", "Red"]);
    assert!(replay("red burn spells").is_none(), "a broader search isn't a saved entry");
    let saved = search(&store(), &set, "show red burn spells", &[]);
    let (found, report) = replay("red burn spells").unwrap();
    assert!(found.replace && report.contains("cached result"));
    assert_eq!(found.paths.len(), 1);
    assert_eq!(found.paths.values().next().unwrap().why, saved.paths.values().next().unwrap().why);
    assert!(store().replay(&set, &request("/refresh-filter red burn spells"), &choice).is_none());
    assert!(store().replay(&set, &request("/recent-filter red burn spells"), &Choice::new(Engine::Stub, "")).is_none());
    search(&store(), &set, "/filter blue burn spells", &[]);
    assert!(replay("blue burn spells").unwrap().0.paths.is_empty());
    let file = store().path(&Source::new(&set.root, None), "v3", "burn spells", false).unwrap();
    let original = fs::read(&file).unwrap();
    let mut record: serde_json::Value = serde_json::from_slice(&original).unwrap();
    record["decisions"].as_object_mut().unwrap().retain(|_, v| !v.is_null());
    fs::write(&file, serde_json::to_vec(&record).unwrap()).unwrap();
    assert!(replay("red burn spells").is_none(), "missing negative is not an answer");
    fs::write(&file, original).unwrap();
    card(&set, "blue", "Blue", "Instant", "{U}");
    assert!(replay("red burn spells").is_none(), "changed snapshot even with the same red cards");
}

/// A card several sets of a collection print is asked about once, and the
/// approval counts the cards asked about; a set added later with them asks
/// nothing, and one whose keywords differ asks again.
#[test]
fn reprints_are_asked_about_once_across_sets() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store(Some(dir.path().join("filters")));
    let library = Library::open(&dir.path().join("play")).unwrap();
    let codes = ["ONE", "TWO", "NEW", "KEY"];
    let sets = codes.map(|code| project(&dir.path().join(code), code));
    for (set, code) in sets.iter().zip(codes) {
        library.register(&[Candidate { name: code.into(), code: code.into(), path: set.root.clone() }]).unwrap();
        for i in 0..80 {
            card(set, &format!("c{i}"), &format!("Shared {i}"), "Instant", "{R}");
        }
    }
    card(&sets[0], "own", "Only One", "Instant", "{R}");
    fs::write(sets[3].root.join("set.toml"), "name='KEY'\ncode='KEY'\n[[keywords]]\nname='Study'\nreminder='Draw.'")
        .unwrap();
    library.new_collection(&["ONE".into(), "TWO".into()], Some("Both")).unwrap();
    let both = AgentContext {
        play: Some(Box::new(PlayContext::of_library(&library, Some("Both")).unwrap())),
        ..Default::default()
    };
    let q = "/filter burn spells";
    let (send, recv) = mpsc::unbounded();
    let codex = Choice::new(Engine::Codex, "");
    let run = store.search_with(&both, request(q), &codex, send, async |_, cards, progress| {
        // 161 cards in the two sets, 81 different ones: 3 messages, no question.
        assert_eq!(cards.len(), 81);
        for _ in cards.chunks(card_filter::BATCH_SIZE) {
            progress.complete();
        }
        Ok(cards.iter().map(|c| Some(c.name.clone())).collect())
    });
    let (found, _) = block_on(run).unwrap().unwrap();
    assert_eq!(found.paths.len(), 161);
    assert!(found.paths.contains_key(Path::new("TWO:c7")) && found.paths[Path::new("TWO:c7")].why == "Shared 7");
    let events: Vec<Event> = block_on(recv.collect());
    assert!(events.iter().all(|event| matches!(event, Event::Progress { total: 3, .. })), "no approval asked");
    assert_eq!(search(&store, &sets[2], q, &[]).paths.len(), 80, "a set added later asks nothing");
    let names: Vec<String> = (0..80).map(|i| format!("Shared {i}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut sorted = names.clone();
    sorted.sort_by_key(|name| format!("card/c{}.toml", &name[7..]));
    search(&store, &sets[3], q, &sorted);
}

/// A card two sets print at other rarities is one card to the AI, unless
/// the question is about rarity: then each printing is asked about.
#[test]
fn reprints_at_other_rarities_are_one_card_unless_rarity_is_asked() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store(Some(dir.path().join("filters")));
    let library = Library::open(&dir.path().join("play")).unwrap();
    for (code, rarity) in [("ONE", "common"), ("TWO", "uncommon")] {
        let set = project(&dir.path().join(code), code);
        let text = format!("name='Shock'\ntype_line='Instant'\nmana_cost='{{R}}'\nrarity='{rarity}'");
        fs::write(set.root.join("card/shock.toml"), text).unwrap();
        library.register(&[Candidate { name: code.into(), code: code.into(), path: set.root.clone() }]).unwrap();
    }
    library.new_collection(&["ONE".into(), "TWO".into()], Some("Both")).unwrap();
    let both = AgentContext {
        play: Some(Box::new(PlayContext::of_library(&library, Some("Both")).unwrap())),
        ..Default::default()
    };
    assert_eq!(search(&store, &both, "/filter burn spells", &["Shock"]).paths.len(), 2);
    assert_eq!(search(&store, &both, "/filter burn spells for pauper", &["Shock", "Shock"]).paths.len(), 2);
    assert_eq!(search(&store, &both, "/filter burn spells", &[]).paths.len(), 2);
}

/// The same search again takes each unchanged set's part as it was, with no
/// card read; a set changed since is read again, and Refresh asks again.
#[test]
fn a_search_repeated_reads_only_the_sets_that_changed() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store(Some(dir.path().join("filters")));
    let library = Library::open(&dir.path().join("play")).unwrap();
    let sets = ["ONE", "TWO"].map(|code| project(&dir.path().join(code), code));
    let settle = |set: &AgentContext| {
        let then = std::time::SystemTime::now() - std::time::Duration::from_secs(3_600);
        for path in card::project::card_files(&set.root) {
            fs::File::options().write(true).open(&path).unwrap().set_modified(then).unwrap();
        }
    };
    for (set, code) in sets.iter().zip(["ONE", "TWO"]) {
        library.register(&[Candidate { name: code.into(), code: code.into(), path: set.root.clone() }]).unwrap();
        card(set, "bolt", &format!("{code} Bolt"), "Instant", "{R}");
        settle(set);
    }
    library.new_collection(&["ONE".into(), "TWO".into()], Some("Both")).unwrap();
    let both = AgentContext {
        play: Some(Box::new(PlayContext::of_library(&library, Some("Both")).unwrap())),
        ..Default::default()
    };
    let q = "/filter burn spells";
    let first = search(&store, &both, q, &["ONE Bolt", "TWO Bolt"]);
    let reads = || super::SNAPSHOTS.with(|reads| reads.get());
    let was = reads();
    let again = search(&store, &both, q, &[]);
    assert_eq!(reads(), was, "no card read");
    assert_eq!(again.paths.keys().collect::<Vec<_>>(), first.paths.keys().collect::<Vec<_>>());
    card(&sets[1], "shock", "TWO Shock", "Instant", "{R}");
    settle(&sets[1]);
    assert_eq!(search(&store, &both, q, &["TWO Shock"]).paths.len(), 3);
    assert_eq!(
        search(&store, &both, "/refresh-filter burn spells", &["ONE Bolt", "TWO Bolt", "TWO Shock"]).paths.len(),
        3
    );
}

/// A card file that is a link out of the set, or in a folder that is, isn't
/// read for the AI: the search says which, as before its folder was checked
/// once for all its files.
#[cfg(unix)]
#[test]
fn a_card_behind_a_link_out_of_the_set_is_never_read() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store(Some(dir.path().join("filters")));
    let outside = dir.path().join("outside");
    fs::create_dir_all(outside.join("more")).unwrap();
    fs::write(outside.join("secret.toml"), "name='Secret'\ntype_line='Instant'").unwrap();
    fs::write(outside.join("more/other.toml"), "name='Other'\ntype_line='Instant'").unwrap();
    for (name, target, link) in [("file", "secret.toml", "card/linked.toml"), ("folder", "more", "card/out")] {
        let set = project(&dir.path().join(name), "ONE");
        card(&set, "bolt", "Bolt", "Instant", "{R}");
        std::os::unix::fs::symlink(outside.join(target), set.root.join(link)).unwrap();
        let request = Request::parse("/filter burn spells", None).unwrap();
        let (send, _recv) = mpsc::unbounded();
        let codex = Choice::new(Engine::Codex, "");
        let result = block_on(store.search_with(&set, request, &codex, send, async |_, _, _| panic!("nothing asked")));
        let error = result.err().map(|err| format!("{err:#}")).unwrap_or_default();
        let card = if name == "file" { "linked" } else { "out/other" };
        assert!(error.contains(&format!("Can't check {card}.")), "{name}: {error}");
    }
}
