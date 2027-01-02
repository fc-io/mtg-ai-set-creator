//! A card's image turned a quarter at a time, for the preview's rotation
//! (`card_tab::rotation`): GPUI draws images only upright, so the copy a
//! view shows is turned once and kept for that view until its image or
//! rotation changes.

use std::sync::Arc;

use gpui_kit::*;
use image::RgbaImage;

use super::State;

/// What a view showed turned last: the image it turned, how far, and the
/// result.
pub(super) struct Turned {
    source: Arc<RenderImage>,
    turns: u8,
    image: Arc<RenderImage>,
}

impl Turned {
    /// The turned copy, to drop from the GPU.
    pub(super) fn into_image(self) -> Arc<RenderImage> {
        self.image
    }
}

/// `image` turned `turns` quarter turns clockwise, for the view `slot`;
/// the view's last turned copy goes when it is replaced.
pub(super) fn turned(state: &mut State, slot: &SharedString, image: Arc<RenderImage>, turns: u8) -> Arc<RenderImage> {
    if let Some(last) = state.turned.get(slot)
        && Arc::ptr_eq(&last.source, &image)
        && last.turns == turns
    {
        return last.image.clone();
    }
    let size = image.size(0);
    let Some(pixels) = image
        .as_bytes(0)
        .and_then(|bytes| RgbaImage::from_raw(size.width.0 as u32, size.height.0 as u32, bytes.to_vec()))
    else {
        return image;
    };
    let rotated = Arc::new(RenderImage::new(vec![::image::Frame::new(rotate(&pixels, turns))]));
    let turned = Turned { source: image, turns, image: rotated.clone() };
    if let Some(old) = state.turned.insert(slot.clone(), turned) {
        state.to_drop.push(old.image);
    }
    rotated
}

/// `pixels` turned `turns` quarter turns clockwise.
fn rotate(pixels: &RgbaImage, turns: u8) -> RgbaImage {
    match turns % 4 {
        1 => ::image::imageops::rotate90(pixels),
        2 => ::image::imageops::rotate180(pixels),
        3 => ::image::imageops::rotate270(pixels),
        _ => pixels.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::rotate;
    use image::{Rgba, RgbaImage};

    #[test]
    fn turns_clockwise() {
        // A 2 × 1 image: red on the left, blue on the right.
        let mut pixels = RgbaImage::new(2, 1);
        pixels.put_pixel(0, 0, Rgba([255, 0, 0, 255]));
        pixels.put_pixel(1, 0, Rgba([0, 0, 255, 255]));
        let quarter = rotate(&pixels, 1);
        assert_eq!(quarter.dimensions(), (1, 2));
        // Clockwise, the left end goes to the top.
        assert_eq!(quarter.get_pixel(0, 0), &Rgba([255, 0, 0, 255]));
        let three = rotate(&pixels, 3);
        assert_eq!(three.get_pixel(0, 0), &Rgba([0, 0, 255, 255]));
        assert_eq!(rotate(&pixels, 2).get_pixel(0, 0), &Rgba([0, 0, 255, 255]));
        assert_eq!(rotate(&pixels, 4), pixels);
    }
}
