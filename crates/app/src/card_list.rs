//! A Preview's list of cards under a heading: a creature-type page's
//! "Cards of this type (n)" and an art style's "Cards in this style (n)".
//! Each card's name (in the set's language, [`crate::card_names`]), its
//! mana cost and a note, a click opening it. Every card shows; the list
//! doesn't collapse.

use std::path::PathBuf;

use gpui_kit::*;

use crate::theme;

/// A card in the list.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ListedCard {
    pub name: String,
    pub path: PathBuf,
    pub mana_cost: Option<String>,
    /// A muted note after the cost ("set default", a face's name).
    pub note: Option<String>,
}

/// The list `id` with its heading "`heading` (n)" and `cards`, or `empty`
/// when there are none; a click emits `open` with the card's file.
pub fn render<T, E>(
    id: &'static str,
    heading: &str,
    cards: &[ListedCard],
    empty: &'static str,
    open: fn(PathBuf) -> E,
    cx: &mut Context<T>,
) -> AnyElement
where
    T: EventEmitter<E> + 'static,
    E: 'static,
{
    let colors = theme::colors(cx);
    let rows: Vec<AnyElement> = cards
        .iter()
        .enumerate()
        .map(|(ix, listed)| {
            let path = listed.path.clone();
            div()
                .id((id, ix))
                .flex()
                .items_center()
                .gap_2()
                .px_2()
                .py(px(2.))
                .rounded(crate::zoom::pt(4.))
                .cursor_pointer()
                .hover(|el| el.bg(colors.ghost_element_hover))
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(open(path.clone()))))
                .child(div().text_color(colors.text_accent).child(listed.name.clone()))
                .children(
                    listed
                        .mana_cost
                        .as_deref()
                        .filter(|cost| !cost.trim().is_empty())
                        .map(|cost| crate::agent::mana_text::line(cost, px(13.))),
                )
                .children(listed.note.clone().map(|note| {
                    div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_placeholder).child(note)
                }))
                .into_any_element()
        })
        .collect();
    let none = cards.is_empty().then(|| div().px_2().text_color(colors.text_placeholder).child(empty));
    div()
        .id(id)
        .flex()
        .flex_col()
        .gap_1()
        .pt_2()
        .child(
            div()
                .pb_1()
                .text_size(rems(1.1))
                .font_weight(FontWeight::SEMIBOLD)
                .child(format!("{heading} ({})", cards.len())),
        )
        .children(rows)
        .children(none)
        .into_any_element()
}
