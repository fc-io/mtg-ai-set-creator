//! The card beside each event the Draft Lobby lists, drawn only near the
//! screen, and the lobby on an event's own deal (Same Packs).
use super::*;
use gpui_kit::component::tooltip::Tooltip;
use std::cell::RefCell;
use std::rc::Rc;

/// Where a list's rows were at the last frame, and the window's height:
/// only rows near the screen draw their card ([`DraftView::signature`]),
/// so a long history renders and decodes no more than the screen shows.
#[derive(Clone, Default)]
pub(super) struct Seen(Rc<RefCell<(Vec<Bounds<Pixels>>, Pixels)>>);

impl Seen {
    /// Whether row `ix` is within a screen of the window: before the first
    /// frame, the first few rows.
    pub(super) fn near(&self, ix: usize) -> bool {
        let seen = self.0.borrow();
        match seen.0.get(ix) {
            Some(bounds) => near(bounds, seen.1),
            None => ix < 6,
        }
    }

    /// Follows `list`'s rows: a row coming near the screen, or leaving it,
    /// draws `view` again.
    pub(super) fn track(&self, list: Div, drawn: Vec<bool>, view: EntityId) -> Div {
        let seen = self.clone();
        list.on_children_prepainted(move |rows, window, cx| {
            let height = window.viewport_size().height;
            let now: Vec<bool> = rows.iter().map(|bounds| near(bounds, height)).collect();
            *seen.0.borrow_mut() = (rows, height);
            if now != drawn {
                cx.notify(view);
            }
        })
    }
}

pub(super) fn near(bounds: &Bounds<Pixels>, height: Pixels) -> bool {
    bounds.bottom() >= -height && bounds.top() <= height * 2.
}

impl DraftView {
    /// An event's card: the most costly one you drafted
    /// ([`Draft::signature_card`]), as dealt; an empty outline before your
    /// first pick, or while the row is far from the screen. `width` is in
    /// points.
    pub(super) fn signature(
        &self,
        d: &Draft,
        ix: usize,
        width: f32,
        shown: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // Points that zoom with the window, as `pt` lengths do.
        let width = px(width * crate::zoom::get(cx));
        let Some(id) = d.signature_card().filter(|_| shown) else {
            let height = crate::card_image::height_for(width);
            let c = theme::colors(cx);
            return div()
                .flex_none()
                .w(width)
                .h(height)
                .rounded(crate::card_image::corner_radius(width))
                .border_1()
                .border_color(c.border)
                .into_any_element();
        };
        let name: SharedString = self.name(d, id).into();
        let image = crate::card_image::play::view(
            self.shown(d, id),
            self.card_set(d),
            self.card_root(d),
            width,
            self.image_slot(format!("signature-{}", d.id)),
            window,
            cx,
        );
        div()
            .id(("signature", ix))
            .flex_none()
            .tooltip(move |window, cx| Tooltip::new(name.clone()).build(window, cx))
            .child(image)
            .into_any_element()
    }

    /// Same packs: the Draft Lobby with `deal`, dealt before.
    pub(super) fn deal_again(&mut self, deal: &Deal) {
        self.format = deal.format;
        self.navigate(Page::Lobby);
        self.selected = None;
        // An old Sealed or Arena event of eight seats replays with your
        // seat's packs alone.
        self.preview = Some(deal.only_your_seat());
        self.error = None;
    }
}
