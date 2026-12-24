use super::{DraftView, Filter, Page, Source, deck, draft, ranking};
use gpui_kit::{AppContext as _, TestAppContext};
use std::path::Path;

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
