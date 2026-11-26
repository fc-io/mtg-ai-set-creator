//! Fitting the card tab to its pane: the tab measures its body each frame
//! ([`CardTab::measure`]), and in a narrow pane the preview's card and the
//! print preview's pages fit the pane ([`zoom::shown`]), the sidebar hides
//! itself ([`CardTab::shows_sidebar`]) and the toolbar folds up
//! ([`ToolbarFit`]).

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::*;

use super::{CardTab, CardView, run_preview, sheet_zoom, sidebar, zoom};
use crate::workspace::resize;

/// The least room the preview keeps beside the sidebar: a 248 pt sidebar
/// hides itself in a pane narrower than 560 pt.
pub const MIN_PREVIEW: Pixels = px(312.);

/// The tab's body as last drawn: zero before the first frame.
pub(super) type Measured = Rc<Cell<Size<Pixels>>>;

/// How much of the toolbar fits across the tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ToolbarFit {
    /// Everything, with labels.
    Full,
    /// The sidebar toggle is an icon.
    Compact,
    /// The views fold into a menu too.
    Tiny,
}

impl ToolbarFit {
    /// The fit for a tab `width` wide; the Print Run tab's views (List,
    /// Preview) take more room.
    pub fn for_width(width: Pixels, run: bool) -> Self {
        let full = if run { px(560.) } else { px(500.) };
        let compact = if run { px(400.) } else { px(330.) };
        if width <= px(0.) || width >= full {
            Self::Full
        } else if width >= compact {
            Self::Compact
        } else {
            Self::Tiny
        }
    }
}

/// Whether a sidebar `sidebar` wide fits beside the preview in a body
/// `body` wide (unknown before the first frame: it does).
pub fn sidebar_fits(body: Pixels, sidebar: Pixels) -> bool {
    body <= px(0.) || body >= sidebar + MIN_PREVIEW
}

impl CardTab {
    /// A box the size of the tab's body that records it as it lays out
    /// and draws the tab again when it changed (a pane split or resized).
    pub(super) fn measure(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let measured = self.measured.clone();
        let id = cx.entity_id();
        canvas(
            move |bounds, _, cx| {
                if measured.replace(bounds.size) != bounds.size {
                    cx.defer(move |cx| cx.notify(id));
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full()
    }

    /// The tab's body as last drawn, once it has been.
    pub(super) fn body(&self) -> Option<Size<Pixels>> {
        let size = self.measured.get();
        (size.width > px(0.) && size.height > px(0.)).then_some(size)
    }

    /// The tab's width as last drawn (zero before the first frame).
    pub(super) fn width(&self) -> Pixels {
        self.measured.get().width
    }

    /// Whether the sidebar fits beside the preview.
    fn sidebar_fits(&self, cx: &App) -> bool {
        sidebar_fits(self.width(), resize::sidebar_width(cx))
    }

    /// Whether the sidebar shows: on the card preview, when it is open
    /// and fits, or in a narrow pane after the toggle asked for it there.
    pub fn shows_sidebar(&self, cx: &App) -> bool {
        self.view == CardView::Preview
            && (self.is_card() || self.is_lore(cx))
            && sidebar::is_open(cx)
            && (self.sidebar_fits(cx) || self.sidebar_forced)
    }

    /// The sidebar toggle (`⌘⇧K`): in a pane too narrow for it, shows or
    /// hides it in this tab without changing whether it is open elsewhere.
    pub fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        if self.sidebar_fits(cx) {
            sidebar::toggle(cx);
            self.sidebar_forced = false;
        } else if !sidebar::is_open(cx) {
            sidebar::toggle(cx);
            self.sidebar_forced = true;
        } else {
            self.sidebar_forced = !self.sidebar_forced;
        }
        cx.notify();
    }

    /// The card's width in the preview: the fit up to 360 pt, times the zoom.
    pub(super) fn preview_width(&self, cx: &App) -> Pixels {
        let room = self.preview_room(cx).map(|room| zoom::fit_width(room, self.turns));
        zoom::shown(zoom::BASE_WIDTH, crate::zoom::get(cx), room)
    }

    /// The preview's room: the body less the sidebar, once measured.
    pub(super) fn preview_room(&self, cx: &App) -> Option<Size<Pixels>> {
        self.body().map(|mut room| {
            if self.shows_sidebar(cx) {
                room.width -= resize::sidebar_width(cx);
            }
            room
        })
    }

    /// The widest card a page fits across the pane, once measured.
    pub(super) fn sheet_fit(&self) -> Option<Pixels> {
        let gap_mm = self.run.as_ref().map_or(0., |state| state.run.print.gap_mm);
        self.body().map(|room| run_preview::fit_width(room.width, gap_mm))
    }

    /// A card's width in the print preview.
    pub(super) fn sheet_width(&self, cx: &App) -> Pixels {
        sheet_zoom::card_width(self.sheet_fit(), crate::zoom::get(cx))
    }
}
