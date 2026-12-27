//! A card of a deck that can't be drawn: its set isn't on this computer, or
//! has no such card. The one drawing of it, in a card's shape: what it
//! goes by on the title bar, where the card's own name would be, and why
//! below the band that holds its count, so that neither is covered in a
//! column of overlapping cards.
use super::*;

/// The card `name` at `width`, with `why` it can't be drawn; `strip` is how
/// much of it shows above the next card in its column.
pub(crate) fn missing_card(name: &str, why: &str, width: f32, strip: f32, cx: &App) -> AnyElement {
    let c = theme::colors(cx);
    let height = f32::from(crate::card_image::height_for(px(width)));
    div()
        .relative()
        .w(px(width))
        .h(px(height))
        .overflow_hidden()
        .rounded(px(width * 0.05))
        .border_1()
        .border_color(c.error)
        .bg(c.element_background)
        .text_size(theme::TEXT_UI_SM_SIZE)
        .child(div().px_1().w_full().overflow_hidden().whitespace_nowrap().text_ellipsis().child(name.to_owned()))
        .child(
            div()
                .absolute()
                .top(px(strip + 4.))
                .left_0()
                .w(px(width - 2.))
                .px_1()
                .text_color(c.text_muted)
                .child(why.to_owned()),
        )
        .into_any_element()
}

impl DeckView {
    /// Why the card `key` can't be drawn, naming its set.
    pub(super) fn why_missing(&self, key: &str) -> String {
        let Some((code, _)) = key.split_once(':') else { return "The deck names no set for it".to_owned() };
        match self.sets.get(code) {
            Some(set) if !set.is_missing() => format!("Not in {}", set.label()),
            Some(set) => format!("{} isn't on this computer", set.label()),
            None => {
                let named = self.format.as_ref().and_then(|format| format.set_name(code));
                format!("{} isn't on this computer", named.unwrap_or(code))
            }
        }
    }
}
