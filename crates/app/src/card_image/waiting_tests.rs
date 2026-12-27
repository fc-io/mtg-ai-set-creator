//! A card that takes long to draw shows as its outline, never as nothing.
use std::cell::RefCell;

use gpui_kit::ParentElement as _;
use gpui_kit::{Context, IntoElement, Render, Styled as _, TestAppContext, VisualTestContext, Window, div, px, size};

use super::{CardImages, HOLD, State};

/// The preview of a card whose image never comes.
struct Preview;

impl Render for Preview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let card = card::Card::named("Slow");
        let root = std::path::Path::new("/nowhere");
        let image = super::view(&card, &card::SetMeta::default(), root, px(300.), "preview:slow", window, cx);
        div().size_full().child(image)
    }
}

#[gpui_kit::test]
fn a_card_still_being_drawn_shows_its_outline_after_a_moment(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
        // Nothing draws it: no renders, no queue.
        cx.set_global(CardImages(RefCell::new(State::default())));
    });
    let window = cx.add_window(|_, _| Preview);
    let cx = VisualTestContext::from_window(window.into(), cx).into_mut();
    cx.simulate_resize(size(px(800.), px(800.)));
    let outline = |cx: &mut VisualTestContext| {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        cx.debug_bounds("card-outline")
    };
    // A card that comes within a few frames just appears.
    assert!(outline(cx).is_none());
    std::thread::sleep(HOLD + std::time::Duration::from_millis(60));
    let bounds = outline(cx).expect("the outline is drawn");
    assert_eq!(bounds.size.width, px(300.));
    assert!(bounds.size.height > px(400.));
}
