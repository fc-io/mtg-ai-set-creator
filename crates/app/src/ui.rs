//! Small pieces the set's pages share, so they look and behave the same:
//! a small bordered button, a page's heading, and the "Show all n" /
//! "Show fewer" of a list cut short.

use std::collections::HashSet;
use std::hash::Hash;

use gpui_kit::*;

use crate::theme;
use crate::zoom::pt;

/// A small bordered button: Issues' fixes, the set page's actions, the
/// Archive's Restore, News' "Show more days".
pub fn small_button(id: impl Into<ElementId>, label: impl Into<SharedString>, cx: &App) -> Stateful<Div> {
    let colors = theme::colors(cx);
    div()
        .id(id.into())
        .flex_none()
        .px_2()
        .py_0p5()
        .rounded(pt(4.))
        .border_1()
        .border_color(colors.border)
        .bg(colors.element_background)
        .text_size(theme::TEXT_UI_SM_SIZE)
        .text_color(colors.text)
        .hover(|el| el.bg(colors.ghost_element_hover))
        .cursor_pointer()
        .child(label.into())
}

/// A page's title, large.
pub fn page_title(title: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .pr_2()
        .text_size(pt(22.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme::colors(cx).text)
        .child(title.into())
}

/// A page's heading: its title, then `subtitle` (the set's name) muted,
/// in a row that wraps; add more to its end.
pub fn page_heading(title: impl Into<SharedString>, subtitle: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(page_title(title, cx))
        .child(div().text_color(theme::colors(cx).text_muted).child(subtitle.into()))
}

/// What a list cut short offers: "Show all 12", or "Show fewer" while
/// it shows them all.
pub fn show_all_label(total: usize, all: bool) -> String {
    if all { "Show fewer".to_string() } else { format!("Show all {total}") }
}

/// "1 error", "3 errors": `n` and the word for that many.
pub fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// Puts `key` in `set`, or takes it out when it was there.
pub fn toggle_in<T: Eq + Hash>(set: &mut HashSet<T>, key: T) {
    if !set.remove(&key) {
        set.insert(key);
    }
}

/// For a page that lays itself out from its list's width on the last
/// frame (Cards' cards a row, the set page's columns): put on the element
/// around the list (`on_children_prepainted`), it draws the page again
/// once the list is laid out at another width than `drawn_at`, the width
/// it was built for (none before the first frame; the window or the pane
/// resized). The tab draws the page from its cache until it is notified
/// (`workspace::pane_render`), so it would keep the old layout.
pub fn redraw_at_new_width<V: 'static>(
    drawn_at: Pixels,
    cx: &Context<V>,
) -> impl Fn(Vec<Bounds<Pixels>>, &mut Window, &mut App) + 'static {
    let page = cx.entity().downgrade();
    move |bounds, _, cx| {
        if let Some(width) = bounds.first().map(|bounds| bounds.size.width)
            && width > px(0.)
            && width != drawn_at
        {
            // After this frame: a notify while drawing is dropped.
            let page = page.clone();
            cx.defer(move |cx| drop(page.update(cx, |_, cx| cx.notify())));
        }
    }
}

/// Play Mode's pages' layout: a wrapping row of items, centered.
pub fn row() -> Div {
    div().flex().flex_row().flex_wrap().gap_2().items_center()
}

/// Items one under another.
pub fn stack() -> Div {
    div().flex().flex_col().gap_2().min_w_0()
}

/// A bordered panel of items one under another.
pub fn panel(cx: &App) -> Div {
    let c = theme::colors(cx);
    stack().rounded(pt(7.)).border_1().border_color(c.border).bg(c.panel_background).p_3()
}

/// A line of small, muted text.
pub fn note(text: impl Into<SharedString>, cx: &App) -> Div {
    div().text_size(theme::TEXT_UI_SM_SIZE).text_color(theme::colors(cx).text_muted).child(text.into())
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::{count, show_all_label, toggle_in};

    #[test]
    fn show_all_says_how_many_or_fewer() {
        assert_eq!(show_all_label(12, false), "Show all 12");
        assert_eq!(show_all_label(12, true), "Show fewer");
    }

    #[test]
    fn counts_say_one_or_many() {
        assert_eq!(count(0, "card", "cards"), "0 cards");
        assert_eq!(count(1, "card", "cards"), "1 card");
        assert_eq!(count(2, "rarity", "rarities"), "2 rarities");
    }

    #[test]
    fn toggle_in_adds_then_removes() {
        let mut set = HashSet::new();
        toggle_in(&mut set, "a");
        assert!(set.contains("a"));
        toggle_in(&mut set, "a");
        assert!(set.is_empty());
    }
}
