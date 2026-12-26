use super::{DraftView, Filter, Page, Source, deck, draft, ranking};
use gpui_kit::{AppContext as _, TestAppContext};
use std::path::Path;

#[test]
fn inspector_uses_the_rendered_language_on_each_face_with_dictionary_and_english_fallbacks() {
    let card = card::Card::from_toml(
        r#"name='Day'
type_line='Creature'
rules_text='Flying'
layout='transform'
[[faces]]
name='Night'
type_line='Enchantment'
rules_text='Draw a card.'
[faces.lang.sv]
type_line='Natt'
rules_text='Dra ett kort.'"#,
    )
    .unwrap();
    let mut set = card::SetMeta { locale: card::lang::Locale::built_in("sv"), ..Default::default() };
    let text = super::play::inspector_text(&card, &set);
    assert_eq!(text[0].0.trim(), "Varelse");
    assert_eq!(text[0].1, "Flygande");
    assert_eq!(text[1].0.trim(), "Natt");
    assert_eq!(text[1].1, "Dra ett kort.");
    let plain = card::Card::from_toml("name='Test'\nrules_text='Draw a card.'").unwrap();
    assert_eq!(super::play::inspector_text(&plain, &set)[0].1, "Draw a card.");
    set.locale = card::lang::Locale::english();
    assert_eq!(super::play::inspector_text(&card, &set)[1].1, "Draw a card.");
}

#[gpui_kit::test]
fn legacy_draft_shows_only_matching_translations_without_changing_the_saved_deal(cx: &mut TestAppContext) {
    use draft::{Draft, store};
    use std::fs;
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    fs::create_dir(root.join("card")).unwrap();
    fs::write(root.join("set.toml"), "name='Test'\nlanguage='sv'").unwrap();
    let path = root.join("card/day.toml");
    fs::write(&path, "name='Day'\n[lang.sv]\nname='Dag'").unwrap();
    let mut d = Draft { id: store::new_id(), local: true, ..Default::default() };
    d.deal.cards.insert("day".into(), card::Card::named("Day"));
    d.deal.copies = vec!["day".into(); 24];
    d.deal.packs = (0..24).map(|i| vec![i]).collect();
    store::save(root, &d).unwrap();
    let view = cx.new(|cx| DraftView::new(root.to_owned(), cx));
    view.update(cx, |v, cx| {
        v.activate(store::read(root, &d.id).unwrap(), true);
        assert_eq!(v.set.locale.name(v.shown(&d, 0)), "Dag");
        let mut new = d.clone();
        new.deal.translations_frozen = true;
        assert_eq!(v.set.locale.name(v.shown(&new, 0)), "Day");
        v.paused = true;
        v.choose(0, true, cx).unwrap();
        assert_eq!(store::read(root, &d.id).unwrap().deal, d.deal);
        fs::write(&path, "name='Day'\nrules_text='Changed'\n[lang.sv]\nname='Dag'").unwrap();
        v.files_changed(&[path].into(), None, true, cx);
        assert_eq!(v.set.locale.name(v.shown(&d, 0)), "Day");
    });
}

/// Drive the real background coordinator. The first seven seats may lock
/// before the human; the user may also pick while the jobs are in flight.
#[gpui_kit::test]
fn full_table_resumes_then_builds_replays_and_ranks_without_a_provider(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sample-set");
    let deal = draft::supply::deal(&sample, "draft-night", true, None, 15).unwrap();
    let view = cx.new(|cx| DraftView::new(root.to_owned(), cx));
    view.update(cx, |v, cx| {
        v.preview = Some(deal);
        v.local = true;
        v.start(cx).unwrap();
    });
    for number in 0..45 {
        if number > 0 {
            cx.run_until_parked();
        }
        view.update(cx, |v, cx| {
            assert!(v.error.is_none(), "{:?}", v.error);
            let turn = v.current.as_ref().unwrap().turn(0).unwrap();
            v.choose(turn.offered[0], number < 23, cx).unwrap();
        });
        if number == 12 {
            view.update(cx, |v, cx| {
                v.navigate(Page::History);
                assert_eq!(v.history.len(), 1);
                let d = v.history[0].clone();
                assert_eq!(d.working.main.len(), 13);
                v.activate(d, true);
                v.drive(cx);
            });
        }
    }
    cx.run_until_parked();
    view.update(cx, |v, cx| {
        assert!(v.error.is_none(), "{:?}", v.error);
        v.edit_deck(cx, |b| b.basics = [4, 4, 3, 3, 3]).unwrap();
        v.finish(cx).unwrap();
        v.change(cx, |d| {
            d.revealed = true;
            Ok(())
        })
        .unwrap();
        let d = v.current.as_ref().unwrap();
        assert_eq!(d.picks.len(), 360);
        assert_eq!(d.builds.len(), 8);
        assert_eq!(d.picks.iter().filter(|p| p.source == Source::Human).count(), 45);
        for p in d.picks.iter().filter(|p| p.seat != 0) {
            assert!(!p.reason.is_empty() && !p.strategy.is_empty());
        }
        for b in &d.builds {
            deck::validate(d, b).unwrap();
        }
        let last = d.picks.last().unwrap().chosen;
        v.navigate(Page::Replay);
        v.follow(last);
        assert_eq!(v.pos, 44);
        v.navigate(Page::History);
        let d = &v.history[0];
        assert_eq!(d.builds.len(), 8);
        assert!(!v.guide(&d.deal).is_empty());
        assert!(ranking::rank(&v.history, Filter::Llm).is_empty());
        assert!(!ranking::rank(&v.history, Filter::Local).is_empty());
    });
}

#[gpui_kit::test]
fn sealed_builds_immediately_and_arena_restores_each_trio_and_all_decks(cx: &mut TestAppContext) {
    use draft::{Format, supply};
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sample-set");
    let arena = |history: &[draft::Draft], filter| {
        supply::arena(&sample, "draft-night", true, Some(92), history, filter).unwrap()
    };
    let neutral = arena(&[], Filter::Both);
    let view = cx.new(|cx| DraftView::new(root.to_owned(), cx));
    for format in [Format::Sealed, Format::Arena] {
        view.update(cx, |v, cx| {
            v.preview = Some(match format {
                Format::Sealed => supply::sealed(&sample, "draft-night", true, Some(91), 15).unwrap(),
                Format::Arena => {
                    assert!(ranking::rank(&v.history, Filter::Both).is_empty());
                    let llm = arena(&v.history, Filter::Llm);
                    assert_eq!(llm.arena_ranked, 0);
                    assert_eq!(llm.copies, neutral.copies);
                    let next = arena(&v.history, Filter::Both);
                    assert_ne!(next.copies, neutral.copies);
                    next
                }
                _ => unreachable!(),
            });
            // LLM bots chosen for a Booster draft don't carry over: no opponents.
            v.local = false;
            v.start(cx).unwrap();
            let d = v.current.as_ref().unwrap();
            assert_eq!(d.deal.arena_ranked > 0, format == Format::Arena);
            assert_eq!((d.seats(), d.local, d.model_key.as_deref()), (1, true, None));
        });
        if format == Format::Arena {
            for i in 0..45 {
                cx.run_until_parked();
                view.update(cx, |v, cx| {
                    let t = v.current.as_ref().unwrap().turn(0).unwrap();
                    assert_eq!(t.offered.len(), 3);
                    if i == 11 {
                        let id = v.current.as_ref().unwrap().id.clone();
                        v.navigate(Page::History);
                        v.activate(draft::store::read(root, &id).unwrap(), true);
                        assert_eq!(v.current.as_ref().unwrap().turn(0), Some(t.clone()));
                    }
                    v.choose(t.offered[i % 3], i < 23, cx).unwrap();
                });
            }
        }
        cx.run_until_parked();
        view.update(cx, |v, cx| {
            assert!(v.error.is_none(), "{:?}", v.error);
            let d = v.current.as_ref().unwrap();
            assert!(d.complete());
            assert!(d.builds.is_empty(), "no opponents build: you alone");
            if format == Format::Sealed {
                assert_eq!(d.pool(0).len(), 90);
                assert!(d.picks.is_empty());
            } else {
                assert_eq!(d.picks.len(), 45);
                assert!(d.picks.iter().all(|p| p.offered.len() == 3));
            }
            let b = deck::local_build(d, 0);
            v.edit_deck(cx, |work| {
                work.main = b.main;
                work.basics = b.basics;
            })
            .unwrap();
            if format == Format::Sealed {
                // The working deck survives reopening, but neither it nor the seven local builds count.
                v.navigate(Page::History);
                let pending = arena(&v.history, Filter::Both);
                assert_eq!(pending.arena_ranked, 0);
                assert_eq!(pending.copies, neutral.copies);
                v.activate(v.history[0].clone(), true);
            }
            v.finish(cx).unwrap();
            let d = v.current.as_ref().unwrap();
            assert_eq!(&draft::store::read(root, &d.id).unwrap(), d);
            assert_eq!(d.builds.len(), 1);
            for b in &d.builds {
                deck::validate(d, b).unwrap();
            }
            v.navigate(Page::History);
            let next = arena(&v.history, Filter::Both);
            assert!(next.arena_ranked > 0);
            if format == Format::Sealed {
                // Save a different main deck, then put the original back without saving it yet.
                let d = &v.history[0];
                let original = d.working.main.clone();
                let alternate =
                    d.pool(0).into_iter().filter(|id| !original.contains(id)).take(original.len()).collect();
                v.activate(d.clone(), true);
                v.edit_deck(cx, |work| work.main = alternate).unwrap();
                v.finish(cx).unwrap();
                v.edit_deck(cx, |work| work.main = original).unwrap();
                v.navigate(Page::History);
                assert_ne!(arena(&v.history, Filter::Both).copies, next.copies);

                // Saving the original again replaces the evidence rather than adding another vote.
                v.activate(v.history[0].clone(), true);
                v.finish(cx).unwrap();
                v.navigate(Page::History);
                assert_eq!(arena(&v.history, Filter::Human).copies, next.copies);
            }
        });
    }
}

#[gpui_kit::test]
fn a_finished_draft_plays_your_deck_against_a_drafted_one_on_the_games_page(cx: &mut TestAppContext) {
    use card::game::{Control, Origin, setup};
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sample-set");
    let view = cx.new(|cx| DraftView::new(root.to_owned(), cx));
    view.update(cx, |v, cx| {
        v.open_games(cx);
        assert_eq!(v.page, Page::Game);
        assert!(v.games().read(cx).current().is_none());
        v.navigate(Page::History);
        // Sealed dealt for eight seats, as before it was solo: its bots'
        // decks are there to play against.
        v.preview = Some(draft::supply::sealed_table(&sample, "draft-night", true, Some(93), 15).unwrap());
        v.local = true;
        v.start(cx).unwrap();
        assert!(v.play_deck(cx).is_err(), "no saved build yet");
    });
    cx.run_until_parked();
    view.update(cx, |v, cx| {
        let d = v.current.clone().unwrap();
        let b = deck::local_build(&d, 0);
        v.edit_deck(cx, |work| {
            work.main = b.main;
            work.basics = b.basics;
        })
        .unwrap();
        v.finish(cx).unwrap();
        let d = v.current.clone().unwrap();
        v.play_deck(cx).unwrap();
        assert_eq!(v.page, Page::Game);
        assert!(v.current.is_none(), "the draft is left as Home leaves it");
        let games = v.games().clone();
        games.update(cx, |g, cx| g.start(cx)).unwrap();
        let game = games.read(cx).current().unwrap().clone();
        let deck = |seat: usize| setup::from_build(&d, d.latest(seat).unwrap(), "").unwrap().stems;
        assert_eq!(game.players[0].deck, deck(0));
        assert_eq!(game.players[1].deck, deck(1));
        assert_eq!((&game.players[0].control, &game.players[1].control), (&Control::Human, &Control::Local));
        assert_eq!(game.origin, Some(Origin { draft: d.id.clone(), seats: [0, 1], ..Origin::default() }));
        assert_eq!(card::game::store::read(root, &game.id).unwrap(), game);
    });
}

/// A copy of the sample set's cards, print runs and `boosters` (each a
/// copy of its booster file), without its art.
pub(super) fn sample_copy(boosters: &[&str]) -> tempfile::TempDir {
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sample-set");
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::copy(sample.join("set.toml"), root.join("set.toml")).unwrap();
    for folder in ["card", "print runs"] {
        std::fs::create_dir(root.join(folder)).unwrap();
        for entry in std::fs::read_dir(sample.join(folder)).unwrap() {
            let path = entry.unwrap().path();
            if path.is_file() {
                std::fs::copy(&path, root.join(folder).join(path.file_name().unwrap())).unwrap();
            }
        }
    }
    if !boosters.is_empty() {
        std::fs::create_dir(root.join("boosters")).unwrap();
    }
    for name in boosters {
        std::fs::copy(sample.join("boosters/draft-night.toml"), root.join(format!("boosters/{name}.toml"))).unwrap();
    }
    dir
}

#[gpui_kit::test]
fn the_set_decides_the_source_one_booster_file_several_or_all_print_runs(cx: &mut TestAppContext) {
    use draft::supply::ALL_RUNS;
    let view = |dir: &tempfile::TempDir, cx: &mut TestAppContext| {
        let root = dir.path().to_owned();
        let view = cx.new(|cx| DraftView::new(root, cx));
        view.update(cx, |v, _| v.navigate(Page::Setup));
        view
    };
    let sources = |v: &DraftView| v.sources.clone();

    // One booster file: used without asking, never a single print run.
    let one = sample_copy(&["draft-night"]);
    view(&one, cx).update(cx, |v, cx| {
        assert_eq!(sources(v), [("draft-night".to_owned(), true)]);
        assert_eq!(v.selected, Some(("draft-night".to_owned(), true)));
        let runs = v.preview.as_ref().expect("a deal").runs.len();
        assert!(runs > 1, "the recipe draws from several runs");
        // Simulate Draft on a print run's tab: the set's source, not one sheet.
        v.setup("common-sheet-a".into(), false, cx);
        assert_eq!(v.selected, Some(("draft-night".to_owned(), true)));
        assert_eq!(v.preview.as_ref().unwrap().runs.len(), runs);
    });

    // Several: a choice among those, and Simulate Draft picks its own.
    let two = sample_copy(&["draft-night", "league-night"]);
    view(&two, cx).update(cx, |v, cx| {
        assert_eq!(sources(v), [("draft-night".to_owned(), true), ("league-night".to_owned(), true)]);
        v.setup("league-night".into(), true, cx);
        assert_eq!(v.selected, Some(("league-night".to_owned(), true)));
        assert!(v.preview.is_some());
    });

    // None: every print run as one pile, the basic lands left out.
    let none = sample_copy(&[]);
    view(&none, cx).update(cx, |v, cx| {
        assert_eq!(sources(v), [(ALL_RUNS.to_owned(), false)]);
        v.size = 9;
        v.prepare(Some(7));
        let deal = v.preview.clone().unwrap_or_else(|| panic!("{:?}", v.error));
        assert_eq!(deal.name, "All print runs");
        assert!(deal.runs.len() > 1 && !deal.runs.contains_key("basic-lands"), "{:?}", deal.runs.keys());
        v.setup("rare-sheet".into(), false, cx);
        assert_eq!(v.selected, Some((ALL_RUNS.to_owned(), false)));
    });

    // No print runs at all: nothing to deal.
    let bare = tempfile::tempdir().unwrap();
    std::fs::write(bare.path().join("set.toml"), "name = \"Bare\"\n").unwrap();
    view(&bare, cx).update(cx, |v, _| {
        assert!(sources(v).is_empty());
        assert_eq!((&v.selected, v.preview.is_none()), (&None, true));
    });
}

#[gpui_kit::test]
fn llm_bots_are_the_default_only_with_a_provider_and_keep_the_chosen_model(cx: &mut TestAppContext) {
    use crate::agent::models::{Choice, Engine};
    let dir = sample_copy(&["draft-night"]);
    let view = cx.new(|cx| DraftView::new(dir.path().to_owned(), cx));
    view.update(cx, |v, _| {
        v.navigate(Page::Setup);
        // No connected CLI: Non-LLM bots, and nothing to pick.
        v.set_bots(None);
        assert!(v.local);
        let d = v.new_draft().unwrap();
        assert_eq!((d.local, d.model.as_str(), d.model_key), (true, "Local", None));
        v.local = false;
        assert!(v.new_draft().is_err(), "no model to start LLM bots with");
        // A provider: LLM bots, with the model picked for all seven seats.
        let picked = Choice::new(Engine::Claude, "test-model").with_effort("high");
        v.set_bots(Some(picked.clone()));
        assert!(!v.local);
        let d = v.new_draft().unwrap();
        assert!(!d.local);
        assert_eq!(d.model, "Claude · test-model");
        assert_eq!(d.model_key.as_deref(), Some("claude:test-model"));
    });
}

#[gpui_kit::test]
fn a_draft_saved_before_the_model_was_kept_still_resumes(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sample-set");
    let deal = draft::supply::deal(&sample, "draft-night", true, Some(5), 15).unwrap();
    let d = draft::Draft { id: draft::store::new_id(), deal, local: true, model: "Local".into(), ..Default::default() };
    draft::store::save(root, &d).unwrap();
    // As an older app wrote it: no model_key at all.
    let file = root.join(format!("drafts/{}.json", d.id));
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(!text.contains("model_key"));
    let view = cx.new(|cx| DraftView::new(root.to_owned(), cx));
    view.update(cx, |v, cx| {
        assert_eq!(v.history.len(), 1);
        v.activate(draft::store::read(root, &d.id).unwrap(), true);
        assert_eq!(v.page, Page::Table);
        let turn = v.current.as_ref().unwrap().turn(0).unwrap();
        v.choose(turn.offered[0], true, cx).unwrap();
        assert_eq!(draft::store::read(root, &d.id).unwrap().model_key, None);
    });
}

#[test]
fn the_opponents_are_llm_bots_and_non_llm_bots_with_the_agents_models() {
    use crate::agent::models::{Available, Choice, Engine};
    assert_eq!((super::setup::LLM_BOTS, super::setup::NON_LLM_BOTS), ("LLM bots", "Non-LLM bots"));
    let mut available = Available::fallback(true, true);
    available.codex_default = Some("gpt-test".into());
    let current = Choice::new(Engine::Codex, "gpt-test");
    let listed = super::setup::bot_models(&available, Some(&current));
    // Codex's default first, ticked as the model it is; Claude's after.
    assert_eq!((listed[0].engine, listed[0].id.as_str()), (Engine::Codex, ""));
    assert_eq!(listed[0].label, "gpt-test (default)");
    assert_eq!(listed.iter().filter(|m| m.checked).count(), 1);
    assert!(listed[0].checked);
    assert!(listed.iter().any(|m| m.engine == Engine::Claude));
    // The helper isn't a model to draft against.
    assert!(super::setup::bot_models(&Available::fallback(false, false), None).is_empty());
}

#[gpui_kit::test]
fn switching_the_limited_set_leaves_the_open_draft_saved(cx: &mut TestAppContext) {
    let a = sample_copy(&["draft-night"]);
    let b = sample_copy(&[]);
    let (a_root, b_root) = (card::platform::canonical_or_same(a.path()), card::platform::canonical_or_same(b.path()));
    let view = cx.new(|cx| DraftView::new(a_root.clone(), cx));
    let id = view.update(cx, |v, cx| {
        v.navigate(Page::Setup);
        v.local = true;
        v.start(cx).unwrap();
        let turn = v.current.as_ref().unwrap().turn(0).unwrap();
        v.choose(turn.offered[0], true, cx).unwrap();
        v.current.as_ref().unwrap().id.clone()
    });
    cx.run_until_parked();
    let picks = view.read_with(cx, |v, _| v.current.as_ref().unwrap().picks.len());
    assert!(picks >= 8, "the bots picked too");
    view.update(cx, |v, cx| {
        v.use_set(Some(b_root.clone()), cx);
        assert_eq!((v.limited(), v.page, v.current.is_none()), (Some(b_root.as_path()), Page::History, true));
        assert!(v.history.is_empty());
        assert_eq!(draft::store::read(&a_root, &id).unwrap().picks.len(), picks, "saved as it went");
        v.use_set(Some(a_root.clone()), cx);
        assert_eq!(v.history.len(), 1);
        v.activate(v.history[0].clone(), true);
        assert_eq!(v.current.as_ref().unwrap().picks.len(), picks);
    });
}

#[gpui_kit::test]
fn closing_an_unfinished_draft_stops_its_bots_and_reopening_puts_it_back(cx: &mut TestAppContext) {
    let dir = sample_copy(&["draft-night"]);
    let root = card::platform::canonical_or_same(dir.path());
    let deal = draft::supply::deal(&root, "draft-night", true, Some(3), 15).unwrap();
    let d = draft::Draft {
        id: draft::store::new_id(),
        deal,
        local: false,
        model: "Claude · test".into(),
        model_key: Some("claude:test".into()),
        ..Default::default()
    };
    draft::store::save(&root, &d).unwrap();
    let view = cx.new(|cx| DraftView::new(root.clone(), cx));
    view.update(cx, |v, cx| {
        assert_eq!(v.history.len(), 1);
        // At the table, a bot's request on its way.
        v.activate(draft::store::read(&root, &d.id).unwrap(), false);
        v.busy = true;
        v.job = Some(cx.spawn(async move |_, _| futures::future::pending::<()>().await));
        let epoch = v.epoch;
        v.close_draft(&d.id, cx).unwrap();
        assert!(v.job.is_none() && !v.busy && v.current.is_none() && v.epoch > epoch);
        // The reply, coming late, finds no draft to change.
        assert!(v.change(cx, |d| Ok(d.watched.push(0))).is_err());
        let saved = draft::store::read(&root, &d.id).unwrap();
        assert!(saved.closed);
        assert_eq!((saved.picks, saved.watched), (d.picks.clone(), d.watched.clone()));
        // Out of the list, the rankings and Arena's history; under Closed.
        assert!(v.history.is_empty());
        assert_eq!(v.closed.len(), 1);
        v.reopen_draft(&d.id, cx).unwrap();
        assert!(v.closed.is_empty());
        assert_eq!(v.history, [d.clone()]);
        assert_eq!(draft::store::read(&root, &d.id).unwrap(), d);
        // An LLM draft reopens paused, as any from Home.
        v.activate(v.history[0].clone(), true);
        assert!(v.paused);
    });
}

/// LLM bots answered by a script: the last card of each pack is taken
/// without a request, saying so and keeping the seat's plan, so a round of
/// 15-card packs sends 14 requests per LLM seat, and the whole draft sends
/// as many requests as New event says it will.
#[gpui_kit::test]
fn a_forced_pick_sends_no_request_and_a_draft_sends_what_new_event_says(cx: &mut TestAppContext) {
    use serde_json::{Value, json};
    use std::sync::{Arc, Mutex};
    let dir = sample_copy(&["draft-night"]);
    let root = card::platform::canonical_or_same(dir.path());
    let deal = draft::supply::deal(&root, "draft-night", true, Some(3), 15).unwrap();
    let shown = super::bots::requests(&deal);
    let d = draft::Draft {
        id: draft::store::new_id(),
        deal,
        local: false,
        model: "Claude · test".into(),
        model_key: Some("claude:test".into()),
        ..Default::default()
    };
    draft::store::save(&root, &d).unwrap();
    let sent: Arc<Mutex<Vec<Value>>> = Arc::default();
    let log = sent.clone();
    let script: super::bots::Script = Arc::new(move |input: &str| {
        let view: Value = serde_json::from_str(input)?;
        log.lock().unwrap().push(view.clone());
        let ids = |list: &Value| list.as_array().unwrap().iter().map(|c| c["id"].clone()).collect::<Vec<_>>();
        let answer = match view["task"].as_str() {
            Some("pick") => json!({"chosen": view["offered"][0]["id"], "reason": "The best card here.",
                "strategy": format!("Plan after round {} pick {}.", view["round"], view["pick"])}),
            _ => json!({"main": ids(&view["pool"]), "basics": [0, 0, 0, 0, 0], "assessment": "Fine.",
                "strategy_review": "It held."}),
        };
        Ok(answer.to_string())
    });
    let view = cx.new(|cx| DraftView::new(root.clone(), cx));
    view.update(cx, |v, cx| {
        v.script = Some(script);
        v.activate(d, false);
        v.drive(cx);
    });
    for _ in 0..45 {
        cx.run_until_parked();
        view.update(cx, |v, cx| {
            assert!(v.error.is_none(), "{:?}", v.error);
            let turn = v.current.as_ref().unwrap().turn(0).unwrap();
            v.choose(turn.offered[0], true, cx).unwrap();
        });
    }
    cx.run_until_parked();
    let sent = sent.lock().unwrap().clone();
    let picks = |round: u64| sent.iter().filter(|v| v["task"] == "pick" && v["round"] == round).count();
    assert_eq!([picks(1), picks(2), picks(3)], [7 * 14; 3], "one request fewer per LLM seat and pack");
    assert!(sent.iter().all(|v| v["offered"].as_array().is_none_or(|offer| offer.len() > 1)));
    view.read_with(cx, |v, _| {
        assert!(v.error.is_none(), "{:?}", v.error);
        let d = v.current.as_ref().unwrap();
        assert_eq!(d.builds.len(), 7, "every LLM seat built");
        for seat in 1..draft::SEATS {
            let picks: Vec<_> = d.picks.iter().filter(|p| p.seat == seat).collect();
            for (before, p) in picks.iter().zip(&picks[1..]).filter(|(_, p)| p.offered.len() == 1) {
                assert!(p.reason.starts_with("Forced pick: "), "{}", p.reason);
                assert_eq!(p.strategy, before.strategy, "the seat's plan stays as it was");
                assert_eq!(p.source, Source::Llm(d.model.clone()));
            }
        }
    });
    assert_eq!(sent.len(), shown, "New event's count is what the draft sent");
    assert_eq!(shown, 7 * (3 * 14 + 1));
}

#[gpui_kit::test]
fn a_finished_draft_offers_no_close(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sample-set");
    let view = cx.new(|cx| DraftView::new(root.to_owned(), cx));
    view.update(cx, |v, cx| {
        v.preview = Some(draft::supply::sealed(&sample, "draft-night", true, Some(94), 15).unwrap());
        v.local = true;
        v.start(cx).unwrap();
    });
    cx.run_until_parked();
    view.update(cx, |v, cx| {
        let d = v.current.clone().unwrap();
        // All dealt, your build not saved: unfinished, so it can close.
        assert!(d.complete() && d.unfinished());
        let b = deck::local_build(&d, 0);
        v.edit_deck(cx, |work| {
            work.main = b.main;
            work.basics = b.basics;
        })
        .unwrap();
        v.finish(cx).unwrap();
        let d = v.current.clone().unwrap();
        assert!(!d.unfinished());
        v.navigate(Page::History);
        assert!(v.close_draft(&d.id, cx).is_err(), "a finished draft keeps counting: exclude it instead");
        assert!(!draft::store::read(root, &d.id).unwrap().closed);
    });
}

#[test]
fn only_history_rows_near_the_screen_draw_their_card() {
    use gpui_kit::{Bounds, point, px, size};
    let row = |top: f32| Bounds::new(point(px(0.), px(top)), size(px(600.), px(100.)));
    let screen = px(700.);
    assert!(super::home::near(&row(300.), screen));
    // A screen's worth above and below still draws: scrolling finds it ready.
    assert!(super::home::near(&row(-750.), screen) && super::home::near(&row(1350.), screen));
    assert!(!super::home::near(&row(-900.), screen) && !super::home::near(&row(1500.), screen));
    // Before the first frame, only the first rows.
    let seen = super::home::Seen::default();
    assert!(seen.near(0) && seen.near(5) && !seen.near(6));
}

#[gpui_kit::test]
fn home_says_why_a_new_game_cant_start_yet(cx: &mut TestAppContext) {
    use super::sets::Play;
    let view = cx.new(|cx| DraftView::play_mode(None, Play::default(), cx));
    view.update(cx, |v, _| {
        let blockers = [Some("Pick a set under Limited first."), Some("Constructed needs the Play library.")];
        assert_eq!(v.new_game_blockers(), blockers);
    });
    let library = tempfile::tempdir().unwrap();
    let set = sample_copy(&[]);
    let play = Play::open(Some(library.path().join("play")), &[], vec![]);
    let view = cx.new(|cx| DraftView::play_mode(Some(set.path().to_owned()), play, cx));
    view.update(cx, |v, _| {
        assert_eq!(v.new_game_blockers(), [None, Some("Build a deck first: New Deck under Constructed.")]);
        let broken = card::play::DeckSummary { error: Some("Can't read it.".into()), ..Default::default() };
        v.play.decks = vec![broken.clone()];
        assert_eq!(v.new_game_blockers()[1], Some("Build a deck first: New Deck under Constructed."));
        v.play.decks.push(card::play::DeckSummary { stem: "burn".into(), main: 60, ..Default::default() });
        assert_eq!(v.new_game_blockers(), [None, None]);
    });
}

#[test]
fn homes_game_list_names_an_old_saves_you_as_the_table_does() {
    use card::game::{Game, Player};
    let player = |name: &str| Player { name: name.into(), ..Default::default() };
    let old = Game { id: "old".into(), players: vec![player("You"), player("Bo")], ..Default::default() };
    assert_eq!(super::home::game_line(&old, Some("Ada")), "Ada vs Bo   ·   old");
    assert_eq!(super::home::game_line(&old, None), "Player 1 vs Bo   ·   old");
    let new = Game { id: "new".into(), players: vec![player("Ann"), player("Bo")], ..Default::default() };
    assert_eq!(super::home::game_line(&new, Some("Ada")), "Ann vs Bo   ·   new");
}

/// Clicks at `at` against the frame last drawn, without drawing another
/// (a test helper's click draws first): a click that lands before the
/// next frame, as a person's can after a sync changed the list.
fn click_drawn(cx: &mut gpui_kit::VisualTestContext, at: gpui_kit::Point<gpui_kit::Pixels>) {
    use gpui_kit::{InputEvent as _, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent};
    cx.update(|window, cx| {
        let (button, modifiers) = (MouseButton::Left, Modifiers::default());
        let down = MouseDownEvent { button, position: at, modifiers, click_count: 1, first_mouse: false };
        window.dispatch_event(down.to_platform_input(), cx);
        window.dispatch_event(MouseUpEvent { button, position: at, modifiers, click_count: 1 }.to_platform_input(), cx);
    });
    cx.run_until_parked();
}

/// A history row's buttons act on the draft they were drawn for, even when
/// the list changed (a sync, the watcher) before the click.
#[gpui_kit::test]
fn history_buttons_act_on_their_own_draft_after_the_list_changes(cx: &mut TestAppContext) {
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{VisualTestContext, px, size};
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
    });
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path().to_owned();
    std::fs::write(root.join("set.toml"), "name = \"Test\"\n").unwrap();
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sample-set");
    let deal = draft::supply::deal(&sample, "draft-night", true, Some(5), 15).unwrap();
    let save = |root: &Path| {
        let d = draft::Draft { id: draft::store::new_id(), deal: deal.clone(), local: true, ..Default::default() };
        draft::store::save(root, &d).unwrap();
        d.id
    };
    let (older, drawn_first) = (save(&root), save(&root));
    let window = cx.add_window(|_, cx| DraftView::new(root.clone(), cx));
    let cx = &mut VisualTestContext::from_window(window.into(), cx);
    cx.simulate_resize(size(px(1400.), px(1400.)));
    let button = |cx: &mut VisualTestContext, row: usize| {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.find(("load", row)).bounds().center()
        })
    };
    // A newer draft arrives after the frame: the rows move down, unseen.
    let at = button(cx, 0);
    save(&root);
    window.update(cx, |v, _, _| v.refresh()).unwrap();
    click_drawn(cx, at);
    let opened = window.update(cx, |v, _, _| v.current.as_ref().map(|d| d.id.clone())).unwrap();
    assert_eq!(opened, Some(drawn_first), "the row drawn, not the new one in its place");
    // A draft drawn but gone by the click: an error, not a panic.
    window.update(cx, |v, _, _| v.navigate(Page::History)).unwrap();
    let at = button(cx, 2);
    std::fs::remove_file(root.join(format!("drafts/{older}.json"))).unwrap();
    window.update(cx, |v, _, _| v.refresh()).unwrap();
    click_drawn(cx, at);
    window
        .update(cx, |v, _, _| {
            assert!(v.current.is_none());
            assert_eq!(v.error.as_deref(), Some("That draft is gone."));
        })
        .unwrap();
}

#[gpui_kit::test]
fn home_reads_its_lists_in_the_background_and_keeps_a_fresh_pool(cx: &mut TestAppContext) {
    use super::sets::Play;
    use std::sync::Arc;
    let library = tempfile::tempdir().unwrap();
    let set = sample_copy(&[]);
    let candidates = crate::play_library::candidates_from(Some(set.path()), &[], None);
    let play = Play::open(Some(library.path().join("play")), &candidates, vec![]);
    let view = cx.new(|cx| DraftView::play_mode(Some(set.path().to_owned()), play, cx));
    view.update(cx, |v, cx| v.reload_home(cx));
    cx.run_until_parked();
    let pool = view.read_with(cx, |v, _| v.play.pool.clone()).expect("the pool, read");
    assert!(!pool.cards.is_empty());
    let lib = view.read_with(cx, |v, _| v.library().cloned()).unwrap();
    lib.new_deck("Burn").unwrap();
    view.update(cx, |v, cx| {
        v.library_changed(&Default::default(), cx);
        assert!(v.play.decks.is_empty(), "read in the background, not while handling the change");
    });
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.play.decks.len(), 1);
        assert!(Arc::ptr_eq(v.play.pool.as_ref().unwrap(), &pool), "the sets' cards didn't change: the same pool");
    });
    // A card of a constructed set is added: the pool is read again.
    std::fs::write(set.path().join("card/new_card.toml"), "name = \"New Card\"\n").unwrap();
    view.update(cx, |v, cx| v.reload_home(cx));
    cx.run_until_parked();
    view.read_with(cx, |v, _| assert!(!Arc::ptr_eq(v.play.pool.as_ref().unwrap(), &pool)));
}

#[gpui_kit::test]
fn homes_deck_list_calls_only_a_deck_of_colorless_spells_colorless(cx: &mut TestAppContext) {
    use super::sets::Play;
    let library = tempfile::tempdir().unwrap();
    let set = sample_copy(&[]);
    let candidates = crate::play_library::candidates_from(Some(set.path()), &[], None);
    let play = Play::open(Some(library.path().join("play")), &candidates, vec![]);
    let view = cx.new(|cx| DraftView::play_mode(Some(set.path().to_owned()), play, cx));
    let lib = view.read_with(cx, |v, _| v.library().cloned()).unwrap();
    for (name, main) in [
        ("Empty", vec![]),
        ("Lands", vec!["20 SMP:island"]),
        ("Robots", vec!["4 SMP:ornithopter", "4 SMP:bonesplitter"]),
        ("Burn", vec!["4 SMP:avalanche_riders"]),
    ] {
        let stem = lib.new_deck(name).unwrap();
        let mut deck = lib.deck(&stem).unwrap();
        deck.main = main.into_iter().map(String::from).collect();
        lib.save_deck(&stem, &deck).unwrap();
    }
    view.update(cx, |v, cx| v.reload_home(cx));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        let facts = |name: &str| {
            let deck = v.play.decks.iter().find(|d| d.name == name).unwrap_or_else(|| panic!("{name} listed"));
            super::home::deck_facts(deck)
        };
        assert!(!facts("Empty").contains("colorless"), "an empty deck: {}", facts("Empty"));
        assert!(!facts("Lands").contains("colorless"), "lands alone: {}", facts("Lands"));
        assert!(facts("Robots").contains("colorless"), "{}", facts("Robots"));
        assert!(facts("Burn").contains("R") && !facts("Burn").contains("colorless"), "{}", facts("Burn"));
    });
}

#[gpui_kit::test]
fn new_game_says_why_seat_one_is_a_copy_made_of_the_edits_just_now(cx: &mut TestAppContext) {
    use super::sets::Play;
    use gpui_kit::VisualTestContext;
    use gpui_kit::test::TestWindowExt as _;
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
    });
    let library = tempfile::tempdir().unwrap();
    let set = sample_copy(&[]);
    let candidates = crate::play_library::candidates_from(Some(set.path()), &[], None);
    let play = Play::open(Some(library.path().join("play")), &candidates, vec![]);
    let root = set.path().to_owned();
    let window = cx.add_window(|_, cx| DraftView::play_mode(Some(root), play, cx));
    let cx = &mut VisualTestContext::from_window(window.into(), cx);
    let draw = |cx: &mut VisualTestContext| cx.update(|window, cx| window.render_frame(cx));
    let builder = window.update(cx, |v, _, _| v.deck_builder_view()).unwrap().expect("a deck builder");
    let lib = window.update(cx, |v, _, _| v.library().cloned()).unwrap().unwrap();
    let other_deck = lib.new_deck("Other").unwrap();
    window.update(cx, |v, _, cx| v.open_decks(None, cx)).unwrap();
    builder.update(cx, |b, cx| b.new_deck("Burn", cx).unwrap());
    cx.run_until_parked();
    draw(cx);
    // Another app saves Burn; then Play This Deck, with an edit not yet
    // saved: the edit becomes a deck of its own, and that is played.
    let elsewhere = card::play::Library::open(lib.root()).unwrap();
    let mut saved = elsewhere.deck("burn").unwrap();
    saved.main = vec!["4 SMP:avalanche_riders".into()];
    elsewhere.save_deck("burn", &saved).unwrap();
    builder.update(cx, |b, cx| {
        b.add_card("SMP:bonesplitter", card::decks::Part::Main, cx).unwrap();
        b.play(cx).unwrap();
    });
    cx.run_until_parked();
    let games = window.update(cx, |v, _, _| v.constructed_games().cloned()).unwrap().unwrap();
    let (says, seat) = games.read_with(cx, |g, _| {
        let (says, seat) = g.new_game_says();
        (says.to_owned(), seat.map(str::to_owned))
    });
    assert_eq!(seat.as_deref(), Some("burn_your_version"));
    assert!(says.contains("your edits are now the deck \"Burn (your version)\""), "New Game says: {says}");
    assert!(says.contains("seat 1"), "{says}");
    // New Game has been drawn with it (the window draws as each update
    // ends): back in the builder, the next deck opens without it.
    draw(cx);
    builder.update(cx, |b, cx| b.want(false, Some(&other_deck), cx));
    assert_eq!(builder.read_with(cx, |b, _| b.notice.clone()), None);
}

#[gpui_kit::test]
fn one_unreadable_game_file_doesnt_empty_homes_games(cx: &mut TestAppContext) {
    use super::sets::{Games, Play};
    let set = sample_copy(&[]);
    let view = cx.new(|cx| DraftView::play_mode(Some(set.path().to_owned()), Play::default(), cx));
    let games = view.read_with(cx, |v, _| v.games().clone());
    games.update(cx, |g, cx| g.start(cx)).unwrap();
    cx.run_until_parked();
    // A game of the set, and a file beside it that doesn't read.
    let dir = set.path().join(card::game::store::DIR);
    let saved: Vec<String> =
        std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    let [saved] = saved.as_slice() else { panic!("{saved:?}") };
    let broken = saved.replace(".json", "0.json");
    std::fs::write(dir.join(&broken), "{ half a sync").unwrap();
    view.update(cx, |v, cx| v.reload_home(cx));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.play.games.len(), 1, "the game that reads stays listed");
        assert_eq!(v.play.broken_games.len(), 1, "and the file that doesn't is shown");
        assert_eq!(v.play.broken_games[0].0, Games::Limited);
        assert_eq!(v.play.broken_games[0].1.file, format!("games/{broken}"));
    });
}

/// A Sealed or Arena event dealt for eight seats, before those were solo,
/// still resumes as dealt: its bots build (and pick), and the table can be
/// revealed. Same packs replays it with your seat's packs alone.
#[gpui_kit::test]
fn an_old_eight_seat_sealed_event_resumes_with_its_bots_and_same_packs_is_solo(cx: &mut TestAppContext) {
    use draft::{Format, supply};
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sample-set");
    let deal = supply::sealed_table(&sample, "draft-night", true, Some(95), 15).unwrap();
    let old =
        draft::Draft { id: draft::store::new_id(), deal, local: true, model: "Local".into(), ..Default::default() };
    draft::store::save(root, &old).unwrap();
    let view = cx.new(|cx| DraftView::new(root.to_owned(), cx));
    view.update(cx, |v, cx| {
        v.activate(draft::store::read(root, &old.id).unwrap(), true);
        v.drive(cx);
    });
    cx.run_until_parked();
    view.update(cx, |v, cx| {
        let d = v.current.as_ref().unwrap();
        assert_eq!((d.seats(), d.builds.len()), (draft::SEATS, 7), "the seven bots built");
        let b = deck::local_build(d, 0);
        v.edit_deck(cx, |work| {
            work.main = b.main;
            work.basics = b.basics;
        })
        .unwrap();
        v.finish(cx).unwrap();
        v.navigate(Page::History);
        v.refresh();
        let same = v.history[0].deal.only_your_seat();
        assert_eq!((same.format, same.seats(), same.packs.len()), (Format::Sealed, 1, 6));
    });
}
