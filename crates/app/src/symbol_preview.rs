//! The Preview of a set symbol, `template/set-symbol/symbol.svg` (or an
//! SVG beside it, such as MSE's `symbol (imported).svg`): the symbol in
//! each of the five rarities, as cards draw it
//! ([`card_render::set_symbol_preview`]), large and at about the size it
//! has on a card. Its images are drawn again when the file or the
//! template changes.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use card::watch::FileStamp;
use card::{Rarity, SetMeta};
use gpui_kit::*;

use crate::theme;
use crate::zoom::pt;

const RARITIES: [(Rarity, &str); 5] = [
    (Rarity::Common, "Common"),
    (Rarity::Uncommon, "Uncommon"),
    (Rarity::Rare, "Rare"),
    (Rarity::Mythic, "Mythic"),
    (Rarity::Special, "Special"),
];

/// How much larger than on the card the images are drawn.
const SCALE: f32 = 4.;

/// Whether `path` is a set symbol of the set at `root`: an SVG in
/// `template/set-symbol/` other than the rarity gems.
pub fn is_symbol_file(root: &Path, path: &Path) -> bool {
    let gem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .is_some_and(|stem| RARITIES.iter().any(|(_, name)| name.eq_ignore_ascii_case(stem)));
    let svg = path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("svg"));
    svg && !gem && path.parent() == Some(root.join("template/set-symbol").as_path())
}

/// The images drawn, per symbol file, with what they were drawn from.
#[derive(Default)]
struct Drawn(RefCell<HashMap<PathBuf, DrawnFile>>);

/// A symbol file's stamp and hash when drawn, and its images.
type DrawnFile = (Option<FileStamp>, blake3::Hash, Vec<Arc<RenderImage>>);

impl Global for Drawn {}

/// An RGBA image as GPUI's `RenderImage`, which wants BGRA.
fn render_image(mut image: image::RgbaImage) -> Arc<RenderImage> {
    for pixel in image.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    Arc::new(RenderImage::new(vec![image::Frame::new(image)]))
}

/// The five rarities' images of `path`, drawn again if it or the template
/// changed; empty when the SVG doesn't load.
pub(crate) fn images(root: &Path, path: &Path, cx: &mut App) -> Vec<Arc<RenderImage>> {
    if cx.try_global::<Drawn>().is_none() {
        cx.set_global(Drawn::default());
    }
    let stamp = FileStamp::of(path);
    let template = card_render::Template::for_set(root).fingerprint;
    let old = {
        let drawn = cx.global::<Drawn>().0.borrow();
        match drawn.get(path) {
            Some((s, t, images)) if *s == stamp && *t == template => return images.clone(),
            Some((_, _, images)) => images.clone(),
            None => Vec::new(),
        }
    };
    for image in old {
        cx.drop_image(image, None);
    }
    let images: Vec<_> = RARITIES
        .iter()
        .filter_map(|(rarity, _)| card_render::set_symbol_preview(root, path, *rarity, SCALE).map(render_image))
        .collect();
    cx.global::<Drawn>().0.borrow_mut().insert(path.to_path_buf(), (stamp, template, images.clone()));
    images
}

/// Whether cards show the symbol at `path` (relative `rel`), for the
/// Preview's note; `set` is the set's `set.toml`.
fn note(root: &Path, rel: &str, set: &SetMeta) -> String {
    match card::set_symbol::resolved(root, set) {
        Some(used) if used == rel => "The set's symbol, on every card without its own set_symbol.".to_string(),
        Some(used) => format!("Not shown on cards: they show {used}. Rename this file to symbol.svg to use it."),
        None => "Not shown on cards. Rename this file to symbol.svg to use it.".to_string(),
    }
}

/// The Preview of the set symbol at `path`; `set` is the open set's
/// `set.toml` (the project keeps it loaded).
pub fn view(root: &Path, path: &Path, set: &SetMeta, cx: &mut App) -> AnyElement {
    let colors = theme::colors(cx);
    let images = images(root, path, cx);
    let rel = card::paths::rel(root, path);
    let note = note(root, &rel, set);
    let body = if images.len() == RARITIES.len() {
        div()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap_8()
            .children(RARITIES.iter().zip(images).map(|((_, name), image)| {
                let (w, h) = (image.size(0).width.0 as f32, image.size(0).height.0 as f32);
                // The large one at half its pixels (a Retina screen's
                // points), the small one about as on a card on screen.
                let large = img(image.clone()).w(px(w / 2.)).h(px(h / 2.));
                let small = img(image).w(px(w / (SCALE * 2.))).h(px(h / (SCALE * 2.)));
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_3()
                    .child(div().h(px(h / 2.)).flex().items_center().child(large))
                    .child(div().h(px(24.)).flex().items_center().child(small))
                    .child(div().text_size(theme::TEXT_UI_SIZE).text_color(colors.text_muted).child(*name))
            }))
            .into_any_element()
    } else {
        let message = match path.is_file() {
            true => format!("{rel} isn't an SVG the app can draw."),
            false => format!("{rel} was deleted; it shows again if it comes back."),
        };
        div().text_color(colors.text_placeholder).text_size(theme::TEXT_UI_SIZE).child(message).into_any_element()
    };
    div()
        .id("symbol-preview")
        .size_full()
        .overflow_y_scroll()
        .bg(colors.editor_background)
        .p_6()
        .flex()
        .flex_col()
        .gap_4()
        .child(
            div()
                .flex()
                .flex_row()
                .items_baseline()
                .gap_3()
                .child(
                    div()
                        .text_size(pt(22.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.text)
                        .child("Set symbol"),
                )
                .child(div().text_color(colors.text_muted).child(rel.clone())),
        )
        .child(div().text_size(theme::TEXT_UI_SIZE).text_color(colors.text_muted).child(note))
        .child(body)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{is_symbol_file, note};

    #[test]
    fn the_note_says_whether_cards_show_it() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut set = card::SetMeta::default();
        let note = |set: &card::SetMeta, rel| note(root, rel, set);
        assert_eq!(
            note(&set, "template/set-symbol/x.svg"),
            "Not shown on cards. Rename this file to symbol.svg to use it."
        );
        std::fs::create_dir_all(root.join("template/set-symbol")).unwrap();
        std::fs::write(root.join("template/set-symbol/symbol.svg"), "<svg/>").unwrap();
        assert_eq!(
            note(&set, "template/set-symbol/symbol.svg"),
            "The set's symbol, on every card without its own set_symbol."
        );
        set.extra.insert("symbol".into(), toml::Value::String("template/set-symbol/x.svg".into()));
        assert_eq!(
            note(&set, "template/set-symbol/symbol.svg"),
            "Not shown on cards: they show template/set-symbol/x.svg. Rename this file to symbol.svg to use it."
        );
    }

    #[test]
    fn only_svgs_beside_the_gems_are_symbols() {
        let root = Path::new("/set");
        assert!(is_symbol_file(root, &root.join("template/set-symbol/symbol.svg")));
        assert!(is_symbol_file(root, &root.join("template/set-symbol/symbol (imported).svg")));
        for rel in ["template/set-symbol/rare.svg", "template/set-symbol/symbol.png", "symbol.svg", "art/symbol.svg"] {
            assert!(!is_symbol_file(root, &root.join(rel)), "{rel}");
        }
    }
}
