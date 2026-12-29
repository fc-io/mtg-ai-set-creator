//! Dropdown menu items, shared by every dropdown (the overview's goals
//! preset, the settings' choices): [`choice`] ticks the current one with
//! a ✓ in a column of its own, so the labels line up. (The menu's own
//! `checked` draws an icon the app doesn't ship.)

use gpui_kit::component::menu::PopupMenuItem;
use gpui_kit::*;

use crate::theme;

/// The tick column's text: a ✓ for the current choice, else nothing.
pub fn tick(checked: bool) -> &'static str {
    if checked { "✓" } else { "" }
}

/// A dropdown item labeled `label`, ticked when it is the current
/// choice; add the click with `.on_click`.
pub fn choice(label: impl Into<SharedString>, checked: bool) -> PopupMenuItem {
    tagged_choice(label, checked, String::new)
}

/// A [`choice`] with a debug selector, for tests to click.
pub fn tagged_choice(
    label: impl Into<SharedString>,
    checked: bool,
    selector: impl Fn() -> String + Clone + 'static,
) -> PopupMenuItem {
    let label: SharedString = label.into();
    PopupMenuItem::element(move |_, cx| row(label.clone(), checked, selector.clone(), cx))
}

/// What a choice's row draws: the tick column, then the label.
pub fn row(label: SharedString, checked: bool, selector: impl Fn() -> String + 'static, cx: &App) -> Div {
    div()
        .debug_selector(selector)
        .flex()
        .flex_row()
        .items_center()
        .child(div().flex_none().w(px(16.)).text_color(theme::colors(cx).border_focused).child(tick(checked)))
        .child(label)
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_the_current_choice_is_ticked() {
        assert_eq!(super::tick(true), "✓");
        assert_eq!(super::tick(false), "");
    }
}
