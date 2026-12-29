// Not `super::*`: its `gpui_kit::*` would make `#[test]` gpui's own.
use super::{AROUND, Area, Eye, Eyes, Frame, PAST, stepped};

fn frame(cards: Area) -> Frame {
    Frame { size: (1000., 400.), cards, reach: cards, columns: true }
}

fn area(left: f32, top: f32, right: f32, bottom: f32) -> Area {
    Area { left, top, right, bottom }
}

#[test]
fn it_pans_a_little_past_the_cards_every_way() {
    // How the cards lie to the frame, panned as far as it goes: past
    // each of their edges, and some of them in sight.
    for cards in [area(0., 0., 2000., 400.), area(-300., -80., 500., 200.), area(0., 0., 50., 60.)] {
        let frame = frame(cards);
        for zoom in [0.3, 1., 3.] {
            for (x, y) in [(1e6, 1e6), (-1e6, -1e6), (1e6, -1e6)] {
                let eye = frame.within(Eye { pan: (x, y), zoom });
                let left = (cards.left + eye.pan.0) * zoom;
                let right = (cards.right + eye.pan.0) * zoom;
                // Cards smaller than that are at least where they were.
                let least = PAST.min(cards.right * zoom) - 1.;
                let edge = if x > 0. { left } else { right };
                assert!((least..=1000. - PAST + 1.).contains(&edge), "{cards:?} {zoom}: {edge}");
            }
        }
    }
    // The normal view is always one.
    for cards in [area(0., 0., 0., 0.), area(0., 0., 300., 100.), area(-900., 0., -700., 90.)] {
        assert_eq!(frame(cards).within(Eye::default()), Eye::default());
    }
}

#[test]
fn a_zoom_keeps_what_is_under_the_pointer() {
    let frame = frame(area(0., 0., 3000., 2000.));
    let eye = Eye { pan: (-200., -100.), zoom: 1. };
    let at = (400., 150.);
    let under = |eye: Eye| (at.0 / eye.zoom - eye.pan.0, at.1 / eye.zoom - eye.pan.1);
    for zoom in [0.5, 1.5, 4.] {
        let next = frame.zoomed(eye, zoom, at);
        let (was, now) = (under(eye), under(next));
        assert!((was.0 - now.0).abs() < 0.01 && (was.1 - now.1).abs() < 0.01, "{zoom}: {was:?} {now:?}");
    }
    assert_eq!((stepped(1., true), stepped(1., false), stepped(4., true), stepped(0.25, false)), (1.1, 0.9, 4., 0.25));
    assert_eq!((stepped(0.97, true), stepped(1.04, false), stepped(0.05, true)), (1., 1., 0.25));
}

#[test]
fn all_cards_are_found_however_far() {
    let shows = |frame: Frame, eye: Eye| {
        let sees = frame.sees(eye.zoom);
        let c = frame.cards;
        c.left + eye.pan.0 >= -0.5
            && c.top + eye.pan.1 >= -0.5
            && c.right + eye.pan.0 <= sees.0 + 0.5
            && c.bottom + eye.pan.1 <= sees.1 + 0.5
    };
    for cards in [
        area(-90., 0., 500., 200.),
        area(0., 0., 5000., 300.),
        area(-20_000., -20_000., 20_000., 20_000.),
        area(600., 100., 1300., 390.),
    ] {
        let frame = frame(cards);
        let all = frame.all();
        assert!(shows(frame, all), "{cards:?}: {all:?}");
        assert!(!frame.hides(all) && frame.hides(Eye::default()), "{cards:?}");
        assert_eq!(frame.within(all), all, "a place it may be");
    }
    // All there: the normal view; and never larger than that.
    assert_eq!(frame(area(0., 0., 900., 400.)).all(), Eye::default());
    assert_eq!(frame(area(-90., 0., 500., 200.)).all().zoom, 1., "moved, not smaller");
}

#[test]
fn a_card_at_the_edge_moves_on_only_where_there_is_more() {
    let wide = frame(area(0., 0., 1500., 400.));
    let eye = Eye::default();
    assert_eq!(wide.carried(eye, (20., 0.)).pan, (-20., 0.));
    assert_eq!(wide.carried(eye, (-20., 20.)), eye, "nothing is that way");
    let before = frame(area(-300., 0., 500., 400.));
    assert_eq!(before.carried(eye, (-1e6, 0.)).pan, (300. + AROUND, 0.));
    let end = wide.carried(eye, (1e6, 0.));
    assert_eq!(end.pan.0, -(500. + AROUND));
    assert_eq!(wide.carried(end, (20., 0.)), end);
    // One panned past the cards goes no farther, and doesn't jump back.
    let past = Eye { pan: (PAST, 0.), zoom: 1. };
    assert_eq!(wide.carried(past, (-20., 0.)), past);
}

#[test]
fn a_free_section_stays_as_high_for_a_drop_and_grows_for_the_rest() {
    let eyes = Eyes::<u8>::default();
    assert_eq!(eyes.height(0, 300., 5), 300.);
    assert_eq!(eyes.height(0, 500., 5), 300., "one moved under the edge is cut off");
    eyes.dropping(0);
    assert_eq!(eyes.height(0, 500., 6), 300., "one dropped there from elsewhere too");
    assert_eq!(eyes.height(0, 600., 7), 600., "one added shows");
    assert_eq!(eyes.height(0, 200., 3), 600., "it doesn't shrink while it shows");
}
