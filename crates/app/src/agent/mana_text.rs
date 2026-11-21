//! Chat text with mana symbols: `{W}`, `{2}{U}`, `{T}` and the like are
//! drawn as `card_render`'s symbol SVGs, inline with the words, as on a
//! card. Braces that aren't a symbol (`{foo}`) stay text.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

use card::mana::{self, Piece, Symbol, SymbolKind};
use gpui_kit::*;

/// The symbols drawn so far, by their text; they never change.
static SYMBOL_IMAGES: LazyLock<Mutex<HashMap<String, Arc<Image>>>> = LazyLock::new(Default::default);

fn symbol_image(symbol: &Symbol) -> Arc<Image> {
    SYMBOL_IMAGES
        .lock()
        .unwrap()
        .entry(symbol.0.clone())
        .or_insert_with(|| {
            let svg = card_render::symbol_svg(symbol, false, 3.);
            Arc::new(Image::from_bytes(ImageFormat::Svg, svg.into_bytes()))
        })
        .clone()
}

/// Whether `text` has a symbol worth drawing.
pub fn has_symbols(text: &str) -> bool {
    text.contains('{') && pieces(text).iter().any(|piece| matches!(piece, Piece::Symbol(_)))
}

/// `text`'s pieces, with braces that aren't symbols turned back into text.
fn pieces(text: &str) -> Vec<Piece> {
    mana::pieces(text)
        .into_iter()
        .map(|piece| match piece {
            Piece::Symbol(symbol) if symbol.kind() == SymbolKind::Other => {
                Piece::Text(format!("{{{}}}", symbol.0))
            }
            other => other,
        })
        .collect()
}

/// One line of chat text, wrapping between words, with its symbols drawn
/// `size` high.
pub fn line(text: &str, size: Pixels) -> Div {
    let mut row = div().flex().flex_row().flex_wrap().items_center();
    for piece in pieces(text) {
        match piece {
            Piece::Text(text) => {
                // One element per word (with its trailing space), so the
                // line wraps between words.
                for word in text.split_inclusive(' ') {
                    row = row.child(div().whitespace_nowrap().child(word.replace(' ', "\u{a0}")));
                }
            }
            Piece::Symbol(symbol) => {
                let image = symbol_image(&symbol);
                row = row.child(img(image).w(size * (108. / 110.)).h(size).mx(px(0.5)));
            }
        }
    }
    row
}

#[cfg(test)]
mod tests {
    use super::{Piece, has_symbols, pieces};

    #[test]
    fn finds_real_symbols_only() {
        assert!(has_symbols("Costs {2}{W}{U}."));
        assert!(has_symbols("{T}: Add {G}."));
        assert!(!has_symbols("No symbols here"));
        assert!(!has_symbols("A {template} word"));
        let text: Vec<_> = pieces("{foo} {R}")
            .into_iter()
            .map(|piece| match piece {
                Piece::Text(text) => text,
                Piece::Symbol(symbol) => format!("<{}>", symbol.0),
            })
            .collect();
        assert_eq!(text, ["{FOO}", " ", "<R>"]);
    }
}
