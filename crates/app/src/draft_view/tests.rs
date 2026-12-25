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
            if number == 0 {
                v.pin(turn.offered[0]);
                v.pin(turn.offered[1]);
                v.pin(turn.offered[2]);
                assert_eq!(v.pins, turn.offered[1..3]);
                v.pin(turn.offered[1]);
                assert_eq!(v.pins, turn.offered[2..3]);
                v.pin(usize::MAX);
                assert_eq!(v.pins.len(), 1);
            }
            v.choose(turn.offered[0], number < 23, cx).unwrap();
            assert!(v.pins.is_empty());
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
            v.local = true;
            v.start(cx).unwrap();
            assert_eq!(v.current.as_ref().unwrap().deal.arena_ranked > 0, format == Format::Arena);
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
            assert_eq!(d.builds.len(), 7);
            if format == Format::Sealed {
                assert_eq!(d.pool(0).len(), 90);
                assert!(d.picks.is_empty());
            } else {
                assert_eq!(d.picks.len(), 360);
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
            assert_eq!(d.builds.len(), 8);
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
