//! The preview's rotation, in quarter turns clockwise (0 to 3): each card
//! tab has its own, from the sidebar's Rotate clockwise / counterclockwise
//! (`⌥⌘→` / `⌥⌘←`). It turns only what the preview shows; the card file
//! and exports are untouched. A card turned a quarter is as wide as it was
//! tall, at the same zoom.

use gpui_kit::Pixels;

/// The rotation after a quarter turn clockwise.
pub fn clockwise(turns: u8) -> u8 {
    (turns + 1) % 4
}

/// The rotation after a quarter turn counterclockwise.
pub fn counterclockwise(turns: u8) -> u8 {
    (turns + 3) % 4
}

/// Whether the card lies on its side: a quarter or three quarters turned.
pub fn sideways(turns: u8) -> bool {
    turns % 2 == 1
}

/// The box a card `width` × `height` takes turned: the two swapped when
/// it lies on its side.
pub fn turned_size(width: Pixels, height: Pixels, turns: u8) -> (Pixels, Pixels) {
    if sideways(turns) { (height, width) } else { (width, height) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::px;

    #[test]
    fn turns_go_round_both_ways() {
        let mut turns = 0;
        let mut seen = Vec::new();
        for _ in 0..4 {
            turns = clockwise(turns);
            seen.push(turns);
        }
        assert_eq!(seen, [1, 2, 3, 0]);
        assert_eq!(counterclockwise(0), 3);
        assert_eq!(counterclockwise(clockwise(2)), 2);
        assert_eq!(clockwise(clockwise(clockwise(clockwise(1)))), 1);
    }

    #[test]
    fn sideways_cards_swap_width_and_height() {
        assert_eq!(turned_size(px(300.), px(419.), 0), (px(300.), px(419.)));
        assert_eq!(turned_size(px(300.), px(419.), 1), (px(419.), px(300.)));
        assert_eq!(turned_size(px(300.), px(419.), 2), (px(300.), px(419.)));
        assert_eq!(turned_size(px(300.), px(419.), 3), (px(419.), px(300.)));
        assert!(!sideways(0) && sideways(1) && !sideways(2) && sideways(3));
    }
}
