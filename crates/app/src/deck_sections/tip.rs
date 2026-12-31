//! Tooltips and menu items in the deck areas. GPUI asks only whether the pointer is in an
//! element's bounds when it shows one, not whether a menu lies over it, so
//! a menu opened on the element got its tooltip on top.
use gpui_kit::component::menu::PopupMenuItem;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::*;

/// The key context of an open menu, which has the focus.
const MENU_CONTEXT: &str = "PopupMenu";

/// Whether a menu is open in the window.
pub(crate) fn menu_open(window: &Window) -> bool {
    window.context_stack().iter().any(|context| context.contains(MENU_CONTEXT))
}

/// What stands for a tooltip while a menu is open: GPUI wants a view.
struct Nothing;

impl Render for Nothing {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

/// `text` as a tooltip, for an element's `.tooltip(…)`; none while a menu
/// is open. After the menu it shows on a new hover.
pub(crate) fn tip(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView {
    let text = text.into();
    tip_now(move |_| text.clone())
}

/// [`tip`] with the text as it is when it shows: a click meanwhile may have
/// changed it.
pub(crate) fn tip_now(text: impl Fn(&App) -> SharedString) -> impl Fn(&mut Window, &mut App) -> AnyView {
    move |window, cx| {
        if menu_open(window) {
            return cx.new(|_| Nothing).into();
        }
        let text = text(cx);
        let shown = Tooltip::element(move |_, _| div().debug_selector(|| "deck-tip".into()).child(text.clone()));
        shown.build(window, cx)
    }
}

/// Show the current zoom even if it changed while the pointer rested on a button.
pub(super) fn zoom<V: super::Sections>(
    this: WeakEntity<V>,
    part: V::Part,
    text: String,
) -> impl Fn(&mut Window, &mut App) -> AnyView {
    tip_now(move |cx| {
        let zoom = this.upgrade().map_or(1., |v| v.read(cx).eyes().of(part).zoom);
        format!("{text} (now {}%)", (zoom * 100.).round().max(1.)).into()
    })
}

/// Edit Card in the menu of a land added with the icons: grayed out, as it
/// is no card of a set.
pub(crate) fn no_edit() -> PopupMenuItem {
    PopupMenuItem::element(|_, cx| {
        let why = div().text_size(crate::theme::TEXT_UI_SM_SIZE).text_color(crate::theme::colors(cx).text_placeholder);
        let row = div().debug_selector(|| "no-edit-card".into()).flex().items_center().gap_3();
        row.child("Edit Card").child(why.child("an added land"))
    })
    .disabled(true)
}

/// Add Copy, or Duplicate … Cards, in a card's menu, with its key.
pub(crate) fn duplicate_item(label: impl Into<SharedString>) -> PopupMenuItem {
    PopupMenuItem::new(label).action(Box::new(super::DuplicateCards))
}

/// Delete is handled on key-down in the deck areas, not by a bound action.
/// Draw its key in the same style as the menu's action shortcuts.
pub(crate) fn remove_item(label: impl Into<SharedString>) -> PopupMenuItem {
    use gpui_kit::component::kbd::Kbd;
    let label = label.into();
    PopupMenuItem::element(move |_, _| {
        let key = Kbd::new(Keystroke::parse("delete").unwrap()).p_0().border_0().bg(transparent_white());
        div().flex().w_full().gap_3().items_center().justify_between().child(label.clone()).child(key)
    })
}
