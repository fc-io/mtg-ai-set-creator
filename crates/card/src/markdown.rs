//! A small Markdown reader for the lore tab's Preview ([`crate::lore`]):
//! headings, paragraphs, bullet and numbered lists (nested by indent),
//! quotes, rules, fenced code and images on a line of their own, and in
//! text **bold**, *italic*, `code` and [links](url). Enough for notes
//! about a world; anything else shows as its text.

/// A run of text with one style.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Span {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    /// The link's target, for a `[text](target)`.
    pub link: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    /// `#` to `######`.
    Heading {
        level: u8,
        spans: Vec<Span>,
    },
    Paragraph(Vec<Span>),
    /// One item; `depth` 0 at the margin, one more per two spaces of indent.
    /// `number` for a numbered list's item.
    Item {
        depth: usize,
        number: Option<u32>,
        spans: Vec<Span>,
    },
    Quote(Vec<Span>),
    /// `---`, `***` or `___`.
    Rule,
    /// `![alt](src)` alone on a line.
    Image {
        alt: String,
        src: String,
    },
    /// A fenced code block's lines.
    Code(String),
}

/// The blocks of `text`.
pub fn parse(text: &str) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut paragraph: Vec<&str> = Vec::new();
    let mut quote: Vec<&str> = Vec::new();
    let mut code: Option<Vec<&str>> = None;
    let flush = |blocks: &mut Vec<Block>, lines: &mut Vec<&str>, quote: bool| {
        if lines.is_empty() {
            return;
        }
        // A line ending in two spaces or `\\` breaks the line.
        let mut text = String::new();
        for (ix, line) in lines.iter().enumerate() {
            let hard = line.ends_with("  ") || line.ends_with('\\');
            text.push_str(line.trim_end().trim_end_matches('\\'));
            if ix + 1 < lines.len() {
                text.push(if hard { '\n' } else { ' ' });
            }
        }
        let spans = inline(&text);
        blocks.push(if quote { Block::Quote(spans) } else { Block::Paragraph(spans) });
        lines.clear();
    };
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(lines) = &mut code {
            if trimmed.starts_with("```") {
                blocks.push(Block::Code(lines.join("\n")));
                code = None;
            } else {
                lines.push(line);
            }
            continue;
        }
        if let Some(rest) = line.trim_start().strip_prefix('>') {
            flush(&mut blocks, &mut paragraph, false);
            quote.push(rest.trim_start());
            continue;
        }
        flush(&mut blocks, &mut quote, true);
        if trimmed.is_empty() {
            flush(&mut blocks, &mut paragraph, false);
            continue;
        }
        if trimmed.starts_with("```") {
            flush(&mut blocks, &mut paragraph, false);
            code = Some(Vec::new());
            continue;
        }
        if let Some(block) = line_block(line) {
            flush(&mut blocks, &mut paragraph, false);
            blocks.push(block);
            continue;
        }
        paragraph.push(line.trim_start());
    }
    if let Some(lines) = code {
        blocks.push(Block::Code(lines.join("\n")));
    }
    flush(&mut blocks, &mut quote, true);
    flush(&mut blocks, &mut paragraph, false);
    blocks
}

/// A line that is a block by itself: a heading, a rule, an image or a
/// list item.
fn line_block(line: &str) -> Option<Block> {
    let trimmed = line.trim();
    let hashes = trimmed.chars().take_while(|&c| c == '#').count();
    if (1..=6).contains(&hashes) && trimmed[hashes..].starts_with(' ') {
        return Some(Block::Heading { level: hashes as u8, spans: inline(trimmed[hashes..].trim()) });
    }
    let compact: String = trimmed.chars().filter(|c| !c.is_whitespace()).collect();
    if compact.len() >= 3 && ["-", "*", "_"].iter().any(|c| compact.chars().all(|x| x.to_string() == *c)) {
        return Some(Block::Rule);
    }
    if let Some((alt, src, rest)) = image(trimmed)
        && rest.trim().is_empty()
    {
        return Some(Block::Image { alt, src });
    }
    let indent: usize =
        line.chars().take_while(|c| *c == ' ' || *c == '\t').map(|c| if c == '\t' { 4 } else { 1 }).sum();
    let depth = indent / 2;
    for bullet in ["- ", "* ", "+ "] {
        if let Some(rest) = trimmed.strip_prefix(bullet) {
            return Some(Block::Item { depth, number: None, spans: inline(rest.trim()) });
        }
    }
    let digits = trimmed.chars().take_while(char::is_ascii_digit).count();
    if digits > 0 && digits < 6 {
        let rest = &trimmed[digits..];
        if let Some(rest) = rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") ")) {
            let number = trimmed[..digits].parse().ok();
            return Some(Block::Item { depth, number, spans: inline(rest.trim()) });
        }
    }
    None
}

/// `![alt](src)` at the start of `text`: the alt text, the source and
/// what follows.
fn image(text: &str) -> Option<(String, String, &str)> {
    let rest = text.strip_prefix("![")?;
    let (alt, rest) = rest.split_once("](")?;
    let (src, rest) = rest.split_once(')')?;
    Some((alt.to_string(), src.trim().to_string(), rest))
}

/// The styled runs of one paragraph's text.
pub fn inline(text: &str) -> Vec<Span> {
    let mut spans: Vec<Span> = Vec::new();
    let (mut bold, mut italic) = (false, false);
    let mut current = String::new();
    let push = |spans: &mut Vec<Span>, text: &mut String, bold: bool, italic: bool| {
        if text.is_empty() {
            return;
        }
        match spans.last_mut() {
            Some(last) if last.bold == bold && last.italic == italic && !last.code && last.link.is_none() => {
                last.text.push_str(text)
            }
            _ => spans.push(Span { text: text.clone(), bold, italic, ..Default::default() }),
        }
        text.clear();
    };
    let chars: Vec<char> = text.chars().collect();
    let mut ix = 0;
    while ix < chars.len() {
        let c = chars[ix];
        let next = chars.get(ix + 1).copied();
        let prev = ix.checked_sub(1).map(|p| chars[p]);
        let rest: String = chars[ix..].iter().collect();
        if c == '\\' && next.is_some_and(|n| "*_`[]()!#\\".contains(n)) {
            current.push(next.unwrap_or_default());
            ix += 2;
            continue;
        }
        if c == '`'
            && let Some(len) = chars[ix + 1..].iter().position(|&x| x == '`')
        {
            push(&mut spans, &mut current, bold, italic);
            let code: String = chars[ix + 1..ix + 1 + len].iter().collect();
            spans.push(Span { text: code, code: true, ..Default::default() });
            ix += len + 2;
            continue;
        }
        if c == '['
            && let Some((label, target, after)) = link(&rest)
        {
            push(&mut spans, &mut current, bold, italic);
            spans.push(Span { text: label, bold, italic, link: Some(target), ..Default::default() });
            ix += rest.chars().count() - after.chars().count();
            continue;
        }
        if c == '!'
            && next == Some('[')
            && let Some((alt, _, after)) = image(&rest)
        {
            current.push_str(&alt);
            ix += rest.chars().count() - after.chars().count();
            continue;
        }
        let word_edge = |ch: Option<char>| ch.is_none_or(|ch| !ch.is_alphanumeric());
        if (c == '*' || c == '_') && next == Some(c) {
            push(&mut spans, &mut current, bold, italic);
            bold = !bold;
            ix += 2;
            continue;
        }
        // `_` only at a word's edge, so snake_case stays as it is.
        if c == '*' || (c == '_' && (word_edge(prev) || word_edge(next))) {
            let opens = next.is_some_and(|n| !n.is_whitespace());
            if italic || opens {
                push(&mut spans, &mut current, bold, italic);
                italic = !italic;
                ix += 1;
                continue;
            }
        }
        current.push(c);
        ix += 1;
    }
    push(&mut spans, &mut current, bold, italic);
    spans
}

/// `[label](target)` at the start of `text`.
fn link(text: &str) -> Option<(String, String, &str)> {
    let rest = text.strip_prefix('[')?;
    let (label, rest) = rest.split_once("](")?;
    if label.contains('[') {
        return None;
    }
    let (target, rest) = rest.split_once(')')?;
    Some((label.to_string(), target.trim().to_string(), rest))
}

/// The plain text of `spans`.
pub fn plain(spans: &[Span]) -> String {
    spans.iter().map(|span| span.text.as_str()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_blocks() {
        let text = "# Kamigawa\n\nA plane of *spirits*\nand steel.\n\n## Factions\n- The **Imperials**\n  - Nested\n1. First\n> A quote\n> goes on\n\n---\n![Map](card art/map.png)\n```\ncode *here*\n```\n";
        let blocks = parse(text);
        assert_eq!(blocks.len(), 10, "{blocks:#?}");
        assert!(matches!(&blocks[0], Block::Heading { level: 1, spans } if plain(spans) == "Kamigawa"));
        let Block::Paragraph(spans) = &blocks[1] else { panic!() };
        assert_eq!(plain(spans), "A plane of spirits and steel.");
        assert!(spans[1].italic && spans[1].text == "spirits");
        assert!(matches!(&blocks[2], Block::Heading { level: 2, .. }));
        let Block::Item { depth: 0, number: None, spans } = &blocks[3] else { panic!("{:?}", blocks[3]) };
        assert!(spans[1].bold && spans[1].text == "Imperials");
        assert!(matches!(&blocks[4], Block::Item { depth: 1, .. }));
        assert!(matches!(&blocks[5], Block::Item { number: Some(1), .. }));
        assert!(matches!(&blocks[6], Block::Quote(spans) if plain(spans) == "A quote goes on"));
        assert_eq!(blocks[7], Block::Rule);
        assert_eq!(blocks[8], Block::Image { alt: "Map".into(), src: "card art/map.png".into() });
        assert_eq!(blocks[9], Block::Code("code *here*".into()));
    }

    #[test]
    fn two_trailing_spaces_break_a_line() {
        let blocks = parse("**Role:** dragon  \n**Home:** Bellwater\nand more\\\nlast\n");
        let [Block::Paragraph(spans)] = blocks.as_slice() else { panic!("{blocks:?}") };
        assert_eq!(plain(spans), "Role: dragon\nHome: Bellwater and more\nlast");
        let blocks = parse("> \"Quote.\"  \n> —Someone\n");
        assert_eq!(blocks, [Block::Quote(inline("\"Quote.\"\n—Someone"))]);
    }

    #[test]
    fn reads_inline_styles() {
        let spans = inline("See [Keiga](characters/keiga.md), `code`, **bold _both_** and snake_case_name.");
        assert_eq!(plain(&spans), "See Keiga, code, bold both and snake_case_name.");
        assert_eq!(spans[1].link.as_deref(), Some("characters/keiga.md"));
        assert!(spans[3].code);
        let both = spans.iter().find(|span| span.text == "both").unwrap();
        assert!(both.bold && both.italic);
        assert!(spans.last().unwrap().text.contains("snake_case_name"));
        // A lone asterisk is text.
        assert_eq!(plain(&inline("5 * 3")), "5 * 3");
    }
}
