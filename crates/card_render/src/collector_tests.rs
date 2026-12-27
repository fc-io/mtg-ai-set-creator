use super::*;
use crate::canvas::Canvas;
use crate::parts::Parts;
use crate::text::fonts;
use crate::{Layout, Template};

/// Where a card with this artist and this text in its corner box has them,
/// in a set with this copyright.
fn credits(artist: &str, corner: Option<&str>, copyright: &str) -> (Credits, Layout) {
    let template = Template::builtin();
    let set = SetMeta { code: "DMR".into(), copyright: copyright.into(), ..SetMeta::default() };
    let card = Card {
        artist: Some(artist.into()),
        collector_number: Some("215".into()),
        power: corner.map(str::to_owned),
        toughness: corner.map(str::to_owned),
        ..Card::named("Fire")
    };
    let layout = template.regular.clone();
    let mut canvas = Canvas::new(744, 1039, 1.);
    let mut fonts = fonts();
    fonts.use_template(&template);
    let (parts, locale) = (Parts::default(), &set.locale);
    let mut draw = Draw {
        canvas: &mut canvas,
        fonts: &mut fonts,
        template: &template,
        layout: &layout,
        parts: &parts,
        night: false,
        locale,
    };
    (draw.collector(&card, &set), layout)
}

const WIZARDS: &str = "™ & © 2023 Wizards of the Coast";

/// The longest of four real sets, a usual pair, and one name.
const ARTISTS: [&str; 4] = [
    "Christopher Moeller & Anthony S. Waters",
    "David Martin & Franz Vohwinkel",
    "Victor Adame Minguez",
    "John Tedrick",
];

#[test]
fn the_artist_and_the_copyright_never_touch() {
    for artist in ARTISTS {
        for corner in [None, Some("4")] {
            let (Credits { artist: Some(a), legal: Some(l) }, layout) = credits(artist, corner, WIZARDS) else {
                panic!("both are drawn")
            };
            let apart = a.right() + 8. <= l.x || l.y + l.h <= a.y + 1. || a.y + a.h <= l.y + 1.;
            assert!(apart, "{artist} {corner:?}: {a:?} {l:?}");
            assert!(a.x > layout.collector.area.x && l.right() <= layout.frame.right(), "{artist}: {a:?} {l:?}");
            // Not under the box in the corner, and never too small to read.
            if corner.is_some() {
                assert_eq!((a.y + a.h).round(), (l.y + l.h).round(), "{artist}: on one line");
            }
            assert!(a.h >= 8. && l.h >= 8., "{artist} {corner:?}: {a:?} {l:?}");
        }
    }
}

#[test]
fn what_fits_on_one_line_stays_as_it_was() {
    let (short, _) = credits("John Tedrick", None, WIZARDS);
    let (alone, _) = credits("John Tedrick", None, "");
    assert_eq!(short.artist, alone.artist, "the copyright changes nothing of it");
    let (artist, legal) = (short.artist.unwrap(), short.legal.unwrap());
    assert_eq!((artist.y + artist.h).round(), (legal.y + legal.h).round());
    // Without a copyright the longest is as big as there is room for.
    let (long, _) = credits(ARTISTS[0], None, "");
    assert_eq!((long.artist.unwrap().h, long.legal), (artist.h, None));
}
