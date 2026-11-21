//! Fitting the card tab to its pane: the tab measures its body each frame
//! ([`CardTab::measure`]), and in a narrow pane the preview's card and the
//! print preview's pages shrink to fit ([`zoom::shown`]), the sidebar hides
//! itself ([`CardTab::shows_sidebar`]) and the toolbar folds up
//! ([`ToolbarFit`]).

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::*;

use super::{CardTab, CardView, pick_preview, sidebar, zoom};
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
    /// The zoom folds into a "74% ▾" menu and the sidebar toggle is an icon.
    Compact,
    /// The views fold into a menu too.
    Tiny,
}

impl ToolbarFit {
    /// The fit for a tab `width` wide; the Pick Order tab's views
    /// (List, Print preview) take more room.
    pub fn for_width(width: Pixels, pick_order: bool) -> Self {
        let full = if pick_order { px(560.) } else { px(500.) };
        let compact = if pick_order { px(400.) } else { px(330.) };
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
    fn body(&self) -> Option<Size<Pixels>> {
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
            && self.is_card()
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

    /// The card's width in the preview, and whether the fit made it
    /// smaller than the zoom.
    pub(super) fn preview_width(&self, cx: &App) -> (Pixels, bool) {
        let room = self.body().map(|mut room| {
            if self.shows_sidebar(cx) {
                room.width -= resize::sidebar_width(cx);
            }
            zoom::fit_width(room, self.turns)
        });
        zoom::shown(zoom::BASE_WIDTH, zoom::get(cx), room)
    }

    /// A card's width in the print preview, and whether the fit made it
    /// smaller than the zoom.
    pub(super) fn sheet_width(&self) -> (Pixels, bool) {
        let gap_mm = self.pick.as_ref().map_or(0., |state| state.order.print.gap_mm);
        let room = self.body().map(|room| pick_preview::fit_width(room.width, gap_mm));
        zoom::shown(pick_preview::BASE_WIDTH, self.sheet_zoom, room)
    }

    /// What the view shows, as a fraction of 100%, and whether it is fitted.
    pub(super) fn shown_zoom(&self, cx: &App) -> (f32, bool) {
        if self.view == CardView::Sheet {
            let (width, fitted) = self.sheet_width();
            (width / pick_preview::BASE_WIDTH, fitted)
        } else {
            let (width, fitted) = self.preview_width(cx);
            (width / zoom::BASE_WIDTH, fitted)
        }
    }

    /// The zoom's label: "110%", or "Fit 74%" in a narrow pane.
    pub(super) fn zoom_label(&self, cx: &App) -> String {
        let (shown, fitted) = self.shown_zoom(cx);
        let label = zoom::label(shown);
        if fitted { format!("Fit {label}") } else { label }
    }

    /// Zooms in, out or back to 100%, from what the view shows.
    pub fn step_zoom(&mut self, step: zoom::Step, cx: &mut Context<Self>) {
        let (shown, _) = self.shown_zoom(cx);
        let factor = zoom::stepped(step, self.zoom(cx), shown);
        self.set_zoom(factor, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::{ToolbarFit, resize, sidebar_fits};
    use gpui_kit::px;

    #[test]
    fn the_sidebar_hides_itself_in_a_narrow_pane() {
        let sidebar = px(resize::CARD_SIDEBAR_DEFAULT);
        assert!(sidebar_fits(px(1000.), sidebar));
        assert!(sidebar_fits(px(560.), sidebar));
        assert!(!sidebar_fits(px(559.), sidebar));
        // Before the first frame nothing is measured: as it was.
        assert!(sidebar_fits(px(0.), sidebar));
        // A wider sidebar needs a wider pane.
        assert!(!sidebar_fits(px(600.), px(400.)));
    }

    #[test]
    fn the_toolbar_folds_as_the_pane_narrows() {
        assert_eq!(ToolbarFit::for_width(px(900.), false), ToolbarFit::Full);
        assert_eq!(ToolbarFit::for_width(px(500.), false), ToolbarFit::Full);
        assert_eq!(ToolbarFit::for_width(px(420.), false), ToolbarFit::Compact);
        assert_eq!(ToolbarFit::for_width(px(260.), false), ToolbarFit::Tiny);
        assert_eq!(ToolbarFit::for_width(px(420.), true), ToolbarFit::Compact);
        assert_eq!(ToolbarFit::for_width(px(380.), true), ToolbarFit::Tiny);
        assert_eq!(ToolbarFit::for_width(px(0.), true), ToolbarFit::Full);
    }
}
