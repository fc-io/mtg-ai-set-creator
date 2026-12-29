//! Dragging borders, as Zed's: the docks' inner edges, the card sidebar's
//! left edge and the dividers between panes are each a thin handle
//! ([`handle`]) with a resize cursor and a highlight on hover; a drag moves
//! it, a double-click puts it back. The docks' and the sidebar's widths are
//! the set's, kept in `session.toml` (`[widths]`, [`super::session`]); the
//! sidebar's is shared by every card tab ([`SidebarWidth`]).

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde::{Deserialize, Serialize};

use crate::theme;

pub const LEFT_DOCK_DEFAULT: f32 = 240.;
pub const RIGHT_DOCK_DEFAULT: f32 = 360.;
pub const CARD_SIDEBAR_DEFAULT: f32 = 248.;
/// The narrowest and widest a dock or the sidebar gets.
pub const MIN_WIDTH: f32 = 160.;
pub const MAX_WIDTH: f32 = 600.;
/// What a dock leaves the center, at the least.
const MIN_CENTER: f32 = 240.;
/// The handle's grab area across, centered on the border.
const HANDLE_SIZE: Pixels = px(6.);

/// What a handle being dragged resizes.
#[derive(Clone, Debug, PartialEq)]
pub enum Drag {
    LeftDock,
    RightDock,
    CardSidebar,
    /// The divider after member `ix` of the pane axis at `path`
    /// ([`super::pane_group::PaneGroup::axis_at_mut`]).
    Pane {
        path: Vec<usize>,
        ix: usize,
    },
}

/// What a drag shows under the mouse: nothing, the border moves instead.
struct DragGhost;

impl Render for DragGhost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

/// The docks' widths, in points.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Widths {
    pub left: f32,
    pub right: f32,
    pub card_sidebar: f32,
}

impl Default for Widths {
    fn default() -> Self {
        Self { left: LEFT_DOCK_DEFAULT, right: RIGHT_DOCK_DEFAULT, card_sidebar: CARD_SIDEBAR_DEFAULT }
    }
}

impl Widths {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Each width in its range (a hand-edited file may say anything).
    pub fn clamped(self) -> Self {
        let clamp = |width: f32, default: f32| {
            if width.is_finite() { width.clamp(MIN_WIDTH, MAX_WIDTH) } else { default }
        };
        Self {
            left: clamp(self.left, LEFT_DOCK_DEFAULT),
            right: clamp(self.right, RIGHT_DOCK_DEFAULT),
            card_sidebar: clamp(self.card_sidebar, CARD_SIDEBAR_DEFAULT),
        }
    }
}

/// A width dragged to `wanted`: within [`MIN_WIDTH`]..[`MAX_WIDTH`], and
/// leaving the center [`MIN_CENTER`] of a `window` wide window beside
/// `others` (the other dock).
// Not clamp(): with a NaN width that gives NaN, and the clamp below panics.
#[allow(clippy::manual_clamp)]
pub fn clamp_width(wanted: f32, window: f32, others: f32) -> f32 {
    let max = (window - others - MIN_CENTER).min(MAX_WIDTH).max(MIN_WIDTH);
    wanted.clamp(MIN_WIDTH, max)
}

/// The card sidebar's width at 100%, shared by every card tab.
pub struct SidebarWidth(pub Pixels);

impl Global for SidebarWidth {}

/// The card sidebar's width at 100%, as `session.toml` keeps it.
pub fn stored_sidebar_width(cx: &App) -> Pixels {
    cx.try_global::<SidebarWidth>().map_or(px(CARD_SIDEBAR_DEFAULT), |width| width.0)
}

/// The card sidebar's width as it shows: it zooms with what is in it.
pub fn sidebar_width(cx: &App) -> Pixels {
    crate::zoom::scaled(stored_sidebar_width(cx), cx)
}

/// Sets the card sidebar's width at 100%.
pub fn set_sidebar_width(width: f32, cx: &mut App) {
    cx.set_global(SidebarWidth(px(width)));
}

/// Sets the card sidebar's width from the width it shows (a drag).
pub fn set_shown_sidebar_width(width: f32, cx: &mut App) {
    set_sidebar_width(width / crate::zoom::get(cx), cx);
}

/// The handle on the left edge of a tab's sidebar; the body both are in
/// follows it with [`sidebar_dragged`].
pub fn sidebar_handle(cx: &App) -> impl IntoElement {
    handle(
        "card-sidebar-handle",
        Axis::Horizontal,
        Drag::CardSidebar,
        |window, cx| {
            set_sidebar_width(CARD_SIDEBAR_DEFAULT, cx);
            window.dispatch_action(Box::new(super::SaveWidths), cx);
            window.refresh();
        },
        cx,
    )
}

/// Follows the sidebar's border as it is dragged.
pub fn sidebar_dragged(event: &DragMoveEvent<Drag>, window: &mut Window, cx: &mut App) {
    if *event.drag(cx) != Drag::CardSidebar {
        return;
    }
    let wanted = f32::from(event.bounds.right() - event.event.position.x);
    let room = f32::from(event.bounds.size.width);
    set_shown_sidebar_width(clamp_width(wanted, room, 0.), cx);
    window.refresh();
}

/// A border's drag handle: put it in a `relative` parent at the edge it
/// sits on (`axis` is the direction it moves: Horizontal for a vertical
/// border). It grabs a few points either side of the border, drawn over
/// what is next to it; `on_reset` runs on a double-click.
pub fn handle(
    id: impl Into<ElementId>,
    axis: Axis,
    drag: Drag,
    on_reset: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> impl IntoElement {
    let colors = theme::colors(cx);
    let hover = colors.text_accent.opacity(0.5);
    let grab = div()
        .id(id)
        .absolute()
        .occlude()
        .map(|el| match axis {
            Axis::Horizontal => {
                el.top_0().bottom_0().left(-HANDLE_SIZE / 2.).w(HANDLE_SIZE).cursor(CursorStyle::ResizeLeftRight)
            }
            Axis::Vertical => {
                el.left_0().right_0().top(-HANDLE_SIZE / 2.).h(HANDLE_SIZE).cursor(CursorStyle::ResizeUpDown)
            }
        })
        .hover(move |el| el.bg(hover))
        .on_drag(drag, |_, _, _, cx| cx.new(|_| DragGhost))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(move |event, window, cx| {
            if event.click_count() == 2 {
                on_reset(window, cx);
            }
        });
    // Zero across, so it takes no room; deferred, so it is over both sides.
    div()
        .relative()
        .flex_none()
        .map(|el| match axis {
            Axis::Horizontal => el.w_0().h_full(),
            Axis::Vertical => el.h_0().w_full(),
        })
        .child(deferred(grab).with_priority(1))
}

#[cfg(test)]
mod tests {
    use super::{LEFT_DOCK_DEFAULT, MAX_WIDTH, MIN_WIDTH, RIGHT_DOCK_DEFAULT, Widths, clamp_width};

    #[test]
    fn widths_clamp_to_their_range_and_the_window() {
        assert_eq!(clamp_width(100., 1440., 360.), MIN_WIDTH);
        assert_eq!(clamp_width(300., 1440., 360.), 300.);
        assert_eq!(clamp_width(900., 1440., 360.), MAX_WIDTH);
        // A narrow window leaves the center its room.
        assert_eq!(clamp_width(600., 900., 360.), 300.);
        // Never under the minimum, however small the window.
        assert_eq!(clamp_width(600., 500., 360.), MIN_WIDTH);
        let wild = Widths { left: 5000., right: f32::NAN, card_sidebar: 10. }.clamped();
        assert_eq!(wild, Widths { left: MAX_WIDTH, right: RIGHT_DOCK_DEFAULT, card_sidebar: MIN_WIDTH });
        assert!(Widths::default().is_default());
    }

    #[test]
    fn widths_round_trip_and_fill_in_defaults() {
        let widths = Widths { left: 300., ..Default::default() };
        let text = toml::to_string(&widths).unwrap();
        assert_eq!(toml::from_str::<Widths>(&text).unwrap(), widths);
        assert_eq!(toml::from_str::<Widths>("right = 400.0").unwrap().left, LEFT_DOCK_DEFAULT);
    }
}
