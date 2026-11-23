//! Chat text with mana symbols: `{W}`, `{2}{U}`, `{T}` and the like are
//! drawn as `card_render`'s symbol SVGs, inline with the words, as on a
//! card. Braces that aren't a symbol (`{foo}`) stay text. [`to_markdown`]
//! makes text for the panel's selectable views, where a symbol is an
//! inline image that copies as its text.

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

/// The image of the symbol `text` (`{W}`, `{2/U}`), if it is one worth
/// drawing.
pub fn symbol_img(text: &str) -> Option<Arc<Image>> {
    match pieces(text).as_slice() {
        [Piece::Symbol(symbol)] => Some(symbol_image(symbol)),
        _ => None,
    }
}

/// `text` as Markdown for a selectable text view (`agent/panel/text.rs`):
/// each symbol becomes `![{W}](<mana:W>)`, which the view draws as the
/// symbol and copies as `{W}`, and each line break stays one. `literal`
/// text (the user's messages, errors, diffs) is escaped, so nothing in it
/// is taken as Markdown; otherwise symbols in code are left alone.
pub fn to_markdown(text: &str, literal: bool) -> String {
    let mut lines: Vec<(String, bool)> = Vec::new();
    let mut fenced = false;
    for line in text.split('\n') {
        if !literal && line.trim_start().starts_with("```") {
            fenced = !fenced;
            lines.push((line.to_string(), false));
        } else if fenced {
            lines.push((line.to_string(), false));
        } else if literal {
            lines.push((markdown_line(line, true), true));
        } else {
            // Symbols outside `code` only.
            let line = line
                .split('`')
                .enumerate()
                .map(|(i, part)| if i % 2 == 0 { markdown_line(part, false) } else { part.to_string() })
                .collect::<Vec<_>>()
                .join("`");
            lines.push((line, true));
        }
    }
    let mut out = String::new();
    for (i, (line, breaks)) in lines.iter().enumerate() {
        out.push_str(line);
        if i + 1 < lines.len() {
            // Two spaces: a hard line break, as the text had.
            out.push_str(if *breaks && !line.trim().is_empty() { "  \n" } else { "\n" });
        }
    }
    out
}

/// One line: symbols as images, the rest escaped when `literal`.
fn markdown_line(line: &str, literal: bool) -> String {
    let mut out = String::new();
    let mut rest = line;
    let mut start = true;
    while !rest.is_empty() {
        let braced = rest.starts_with('{').then(|| rest.find('}')).flatten().map(|end| &rest[..=end]);
        if let Some(braced) = braced.filter(|braced| symbol_img(braced).is_some()) {
            let inner = &braced[1..braced.len() - 1];
            out.push_str(&format!("![{braced}](<mana:{inner}>)"));
            rest = &rest[braced.len()..];
            start = false;
            continue;
        }
        let ch = rest.chars().next().unwrap_or_default();
        rest = &rest[ch.len_utf8()..];
        match ch {
            // Leading spaces would make a code block.
            ' ' | '\t' if literal && start => out.push('\u{a0}'),
            ch if literal && ch.is_ascii_punctuation() => {
                out.push('\\');
                out.push(ch);
                start = false;
            }
            ch => {
                out.push(ch);
                start = false;
            }
        }
    }
    out
}

/// `text`'s pieces, with braces that aren't symbols turned back into text.
fn pieces(text: &str) -> Vec<Piece> {
    mana::pieces(text)
        .into_iter()
        .map(|piece| match piece {
            Piece::Symbol(symbol) if symbol.kind() == SymbolKind::Other => Piece::Text(format!("{{{}}}", symbol.0)),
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
    use super::{Piece, pieces, to_markdown};

    fn has_symbols(text: &str) -> bool {
        to_markdown(text, true).contains("](<mana:")
    }

    #[test]
    fn markdown_draws_symbols_and_keeps_lines() {
        assert_eq!(to_markdown("Costs {2}{W}.", false), "Costs ![{2}](<mana:2>)![{W}](<mana:W>).");
        // Line breaks stay; code keeps its braces.
        assert_eq!(to_markdown("**Hi**\n`{T}` and {T}", false), "**Hi**  \n`{T}` and ![{T}](<mana:T>)");
        assert_eq!(to_markdown("```\n{W}\n```", false), "```\n{W}\n```");
        // Literal text is escaped; a brace that isn't a symbol stays as it was.
        assert_eq!(to_markdown("  *a* {foo} {G}", true), "\u{a0}\u{a0}\\*a\\* \\{foo\\} ![{G}](<mana:G>)");
        assert_eq!(to_markdown("a\n\nb", true), "a  \n\nb");
    }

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
