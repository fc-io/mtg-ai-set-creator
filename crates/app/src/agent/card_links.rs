//! Card names in the agent's answers as links that open the card
//! (`docs/agent.md`, "Card links"). The agent writes a name as
//! `[[Name]]` or links its file (`[Name](card/x.toml)`), as the system
//! prompt asks; older answers and plain mentions are found by name: a
//! card's name, any face's and translations (`[lang.sv]`), a lore page's
//! title and other names and a keyword's, matched ignoring case and
//! accents (`card::fold`) between word boundaries, and file names
//! (`card/x.toml`, `x.toml`). Code is left alone. [`linkify`] turns the
//! answer's text into Markdown with each one a link to [`SCHEME`]`<file>`,
//! which the panel opens ([`target`]).
//!
//! [`LinkNames`] is made once per read of the set (the tree filter's
//! [`crate::workspace::tree_filter::Index`] holds it), so an answer costs
//! one pass over its text, and the panel keeps each message's result.
//! No GPUI here.

use std::collections::HashMap;
use std::path::Path;

use card::Card;

/// A link's URL: this, then the file relative to the set.
pub const SCHEME: &str = "mtg-open:";

/// Before a word that is no name, though a card may be called it: a role in a
/// table ("Counterspells"), a verb in the app's question. Nothing is seen of
/// it (U+2060, word joiner).
pub const NO_LINK: char = '\u{2060}';

/// The file a link opens, relative to the set, if `url` is one of ours.
pub fn target(url: &str) -> Option<&str> {
    url.strip_prefix(SCHEME).filter(|rel| !rel.is_empty())
}

/// Single words too common in chat to link by themselves when found in
/// plain text (folded, lowercase): a card or keyword named so still links
/// as `[[Name]]` or by its file. The evergreen keywords are here too, so
/// "flying" in a rules text isn't a link on every card.
const COMMON: &[&str] = &[
    "the",
    "and",
    "for",
    "you",
    "your",
    "with",
    "this",
    "that",
    "from",
    "into",
    "onto",
    "card",
    "cards",
    "creature",
    "creatures",
    "land",
    "lands",
    "spell",
    "spells",
    "token",
    "tokens",
    "draw",
    "attack",
    "attacks",
    "block",
    "blocks",
    "damage",
    "life",
    "mana",
    "turn",
    "player",
    "players",
    "target",
    "flying",
    "trample",
    "haste",
    "vigilance",
    "reach",
    "deathtouch",
    "lifelink",
    "menace",
    "defender",
    "flash",
    "hexproof",
    "indestructible",
    "ward",
    "first",
    "strike",
    "double",
    "equip",
    "scry",
    "mill",
    "fight",
    "exile",
    "destroy",
    "sacrifice",
    "counter",
    "counters",
    "discard",
    "return",
    "search",
    "create",
    "copy",
    "tap",
    "untap",
    "yes",
    "not",
    "all",
    "one",
    "two",
    "three",
    "new",
    "old",
    "art",
    "name",
    "set",
    "more",
    "here",
    "there",
    "when",
    "then",
    "also",
    "each",
    "other",
    "some",
    "any",
    "can",
    "will",
    "its",
    "his",
    "her",
    "their",
    "they",
    "was",
    "are",
    "has",
    "have",
    "but",
    "out",
    "about",
    "only",
    "lore",
    "keyword",
    "och",
    "att",
    "det",
    "som",
    "med",
    "den",
    "inte",
    "kort",
    "varelse",
    "har",
    "kan",
    "till",
    "eller",
];

/// What a link opens.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Target {
    /// The file, relative to the set, with `/`.
    rel: String,
}

/// The set's names and files to link, made once per read of the set.
#[derive(Debug, Default)]
pub struct LinkNames {
    targets: Vec<Target>,
    /// Every name, folded and lowercase: `[[Name]]`'s lookup.
    by_name: HashMap<String, usize>,
    /// The names found in plain text, by their first word, longest first.
    by_first: HashMap<String, Vec<(String, usize)>>,
    /// Each file by its path relative to the set, lowercase.
    by_rel: HashMap<String, usize>,
    /// Each file by its name alone (`x.toml`), lowercase; the first wins.
    by_file_name: HashMap<String, usize>,
}

impl LinkNames {
    /// The names of `cards` (each with its file), then of the lore pages
    /// and keywords among `files` (each with its title, translated names
    /// and other names): the first file to take a name keeps it, so a
    /// card's name wins over a page's.
    pub fn build<'a>(
        root: &Path,
        cards: impl IntoIterator<Item = (&'a Path, &'a Card)>,
        files: impl IntoIterator<Item = (&'a Path, &'a crate::workspace::tree_filter::Names)>,
    ) -> LinkNames {
        let mut names = LinkNames::default();
        for (path, card) in cards {
            let Some(ix) = names.target(root, path) else { continue };
            let langs = std::iter::once(&card.lang).chain(card.faces.iter().map(|face| &face.lang));
            let translated = langs.flat_map(|lang| lang.values()).filter_map(|t| t.field("name"));
            let faces = card.faces.iter().map(|face| face.name.as_str());
            for name in std::iter::once(card.name.as_str()).chain(faces).chain(translated) {
                names.add_name(name, ix);
            }
            // "Turn // Burn", whole.
            if !card.faces.is_empty() {
                names.add_name(&card.full_name(), ix);
            }
        }
        let lore = card::folders::lore_dir(root);
        let keywords = card::folders::keywords_dir(root);
        for (path, file) in files {
            let ext = path.extension().and_then(|ext| ext.to_str()).unwrap_or_default();
            if !matches!(ext, "toml" | "md") {
                continue;
            }
            let Some(ix) = names.target(root, path) else { continue };
            let named = (path.starts_with(&lore) && ext == "md") || (path.starts_with(&keywords) && ext == "toml");
            if !named {
                continue;
            }
            let translated = file.translated.iter().map(|(_, name)| name.as_str());
            let aliases = file.aliases.iter().map(String::as_str);
            for name in file.title.as_deref().into_iter().chain(translated).chain(aliases) {
                names.add_name(name, ix);
            }
        }
        for list in names.by_first.values_mut() {
            list.sort_by_key(|(name, _)| std::cmp::Reverse(name.len()));
        }
        names
    }

    /// `name` a link to `rel`, for the tests.
    #[cfg(test)]
    pub(crate) fn add_for_test(&mut self, name: &str, rel: &str) {
        let ix = self.targets.len();
        self.targets.push(Target { rel: rel.to_owned() });
        self.add_name(name, ix);
    }

    /// `path`'s target, added if it's new; `None` outside the set.
    fn target(&mut self, root: &Path, path: &Path) -> Option<usize> {
        let rel = card::paths::try_rel(root, path)?;
        let key = rel.to_lowercase();
        if let Some(&ix) = self.by_rel.get(&key) {
            return Some(ix);
        }
        let ix = self.targets.len();
        self.targets.push(Target { rel });
        self.by_rel.insert(key.clone(), ix);
        let file_name = key.rsplit('/').next().unwrap_or(&key).to_string();
        self.by_file_name.entry(file_name).or_insert(ix);
        Some(ix)
    }

    fn add_name(&mut self, name: &str, ix: usize) {
        let key = folded(name.trim());
        if key.is_empty() || self.by_name.contains_key(&key) {
            return;
        }
        self.by_name.insert(key.clone(), ix);
        if detectable(&key) {
            let first = first_word(&key).to_string();
            self.by_first.entry(first).or_default().push((key, ix));
        }
    }

    /// The file named `name` (`[[Name]]`), or the file `name` is.
    pub fn resolve_name(&self, name: &str) -> Option<&str> {
        let ix = self.by_name.get(&folded(name.trim())).copied();
        ix.map(|ix| self.targets[ix].rel.as_str()).or_else(|| self.resolve_file(name))
    }

    /// The set's file `file` means: a path relative to the set
    /// (`card/x.toml`), inside `lore/`, or a file name alone (`x.toml`).
    pub fn resolve_file(&self, file: &str) -> Option<&str> {
        let file = file.trim().trim_start_matches("./").to_lowercase();
        let ix = self.by_rel.get(&file).or_else(|| self.by_rel.get(&format!("lore/{file}")));
        let ix = ix.or_else(|| (!file.contains('/')).then(|| self.by_file_name.get(&file)).flatten());
        ix.map(|&ix| self.targets[ix].rel.as_str())
    }

    /// The names in `text` (plain, no Markdown): each match's byte range
    /// in `text` and the file it opens.
    fn find(&self, text: &str) -> Vec<(std::ops::Range<usize>, &str)> {
        if self.by_first.is_empty() {
            return Vec::new();
        }
        let (folded, orig) = folded_with_offsets(text);
        let bytes = folded.as_bytes();
        let mut found = Vec::new();
        let mut i = 0;
        while i < folded.len() {
            let ch = folded[i..].chars().next().unwrap_or_default();
            let starts_word = ch.is_alphanumeric() && !folded[..i].chars().next_back().is_some_and(is_word_char);
            if starts_word {
                let word = first_word(&folded[i..]);
                let hit = self.by_first.get(word).into_iter().flatten().find(|(name, _)| {
                    let end = i + name.len();
                    folded[i..].starts_with(name.as_str())
                        && !folded[end..].chars().next().is_some_and(is_word_char)
                        // Not in the middle of one letter's folding (`æ` → `ae`).
                        && (end == bytes.len() || orig[end] != orig[end - 1])
                });
                if let Some((name, ix)) = hit {
                    let end = i + name.len();
                    found.push((orig[i]..orig[end], self.targets[*ix].rel.as_str()));
                    i = end;
                    continue;
                }
            }
            i += ch.len_utf8();
        }
        found
    }
}

/// Whether a name is linked when found in plain text: three letters or
/// more, and not a common word alone.
fn detectable(key: &str) -> bool {
    key.chars().filter(|ch| ch.is_alphanumeric()).count() >= 3
        && key.chars().next().is_some_and(char::is_alphanumeric)
        && (key.contains(' ') || !COMMON.contains(&key))
}

fn is_word_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_' || ch == NO_LINK
}

/// The first run of letters and digits.
fn first_word(text: &str) -> &str {
    let end = text.find(|ch: char| !ch.is_alphanumeric()).unwrap_or(text.len());
    &text[..end]
}

/// `text` folded (`card::fold`) and lowercase.
fn folded(text: &str) -> String {
    folded_with_offsets(text).0
}

/// `text` folded and lowercase, with each of its bytes' place in `text`
/// (one more at the end: `text.len()`).
fn folded_with_offsets(text: &str) -> (String, Vec<usize>) {
    let mut out = String::with_capacity(text.len());
    let mut orig = Vec::with_capacity(text.len() + 1);
    let mut buf = [0u8; 4];
    for (at, ch) in text.char_indices() {
        let plain = card::fold::fold(ch.encode_utf8(&mut buf));
        for lower in plain.chars().flat_map(char::to_lowercase) {
            let before = out.len();
            out.push(lower);
            orig.extend(std::iter::repeat_n(at, out.len() - before));
        }
    }
    orig.push(text.len());
    (out, orig)
}

/// The agent's answer `text` (Markdown) with the set's cards, lore pages,
/// keywords and files as links ([`SCHEME`]); `[[Name]]` loses its
/// brackets either way. Fenced and inline code, URLs and images stay as
/// they are; a Markdown link to a set file is pointed at it.
pub fn linkify(text: &str, names: &LinkNames) -> String {
    let mut out = String::with_capacity(text.len() + text.len() / 4);
    let mut lines = Lines::default();
    for (n, line) in text.split('\n').enumerate() {
        if n > 0 {
            out.push('\n');
        }
        lines.line(line, names, &mut out);
    }
    out
}

/// An answer streaming in, as [`super::mana_text::to_markdown`] of it
/// [`linkify`]d: its whole lines made once, with what is between them (in
/// fenced code or not), so each new look at it makes only the line still
/// coming, however long the answer is.
#[derive(Default)]
pub struct Streaming {
    /// The text of the whole lines, each with its `\n`.
    done: String,
    links: Lines,
    marks: Option<super::mana_text::Lines>,
    /// Their Markdown, each line with its break.
    markdown: String,
}

impl Streaming {
    /// `text` linked with `names` as Markdown: the lines of it this has
    /// made already taken as they are, while `text` goes on from them (else
    /// made anew).
    pub fn markdown(&mut self, text: &str, names: &LinkNames) -> String {
        use super::mana_text::Lines as Marks;
        if !text.starts_with(self.done.as_str()) {
            *self = Streaming::default();
        }
        let marks = self.marks.get_or_insert(Marks::new(false));
        let whole = text.rfind('\n').map_or(0, |at| at + 1);
        if whole > self.done.len() {
            for line in text[self.done.len()..whole - 1].split('\n') {
                let mut linked = String::new();
                self.links.line(line, names, &mut linked);
                let (line, breaks) = marks.line(&linked);
                self.markdown.push_str(&line);
                self.markdown.push_str(Marks::end(&line, breaks));
            }
            self.done.push_str(&text[self.done.len()..whole]);
        }
        let mut linked = String::new();
        self.links.clone().line(&text[whole..], names, &mut linked);
        let mut after = *marks;
        let (coming, _) = after.line(&linked);
        let mut out = String::with_capacity(self.markdown.len() + coming.len());
        out.push_str(&self.markdown);
        out.push_str(&coming);
        out
    }
}

/// [`linkify`] a line at a time, for a text that grows (an answer streaming
/// in): the lines done stay done, and what is between them (in fenced code
/// or not) is kept here.
#[derive(Clone, Debug, Default)]
pub struct Lines {
    fence: Option<&'static str>,
}

impl Lines {
    /// `line` (without its `\n`) linked onto `out`.
    pub fn line(&mut self, line: &str, names: &LinkNames, out: &mut String) {
        let trimmed = line.trim_start();
        match self.fence {
            Some(marker) => {
                if trimmed.starts_with(marker) {
                    self.fence = None;
                }
                out.push_str(line);
            }
            None if trimmed.starts_with("```") || trimmed.starts_with("~~~") => {
                self.fence = Some(if trimmed.starts_with("```") { "```" } else { "~~~" });
                out.push_str(line);
            }
            None => linkify_line(line, names, out),
        }
    }
}

/// One line outside fenced code.
fn linkify_line(line: &str, names: &LinkNames, out: &mut String) {
    let mut plain = 0;
    let mut i = 0;
    while i < line.len() {
        let rest = &line[i..];
        // A span to keep as it is (code, an image, a URL), or to write anew.
        let span: Option<(usize, Option<String>)> = if rest.starts_with('`') {
            let ticks = rest.len() - rest.trim_start_matches('`').len();
            let fence = &rest[..ticks];
            rest[ticks..].find(fence).map(|close| (ticks + close + ticks, None))
        } else if rest.starts_with("[[") {
            rest.find("]]").filter(|&close| close > 2).and_then(|close| {
                let inner = &rest[2..close];
                (!inner.contains(['[', ']'])).then(|| (close + 2, Some(link(inner, names.resolve_name(inner)))))
            })
        } else if rest.starts_with("![") {
            markdown_link(&rest[1..]).map(|(len, _, _)| (len + 1, None))
        } else if rest.starts_with('[') {
            markdown_link(rest).map(|(len, label, url)| {
                let file = (!url.contains(':')).then(|| names.resolve_file(url.split('#').next().unwrap_or(url)));
                match file.flatten() {
                    Some(rel) => (len, Some(link(label, Some(rel)))),
                    None => (len, None),
                }
            })
        } else if rest.starts_with("http://") || rest.starts_with("https://") || rest.starts_with("<http") {
            Some((rest.find(char::is_whitespace).unwrap_or(rest.len()), None))
        } else {
            None
        };
        match span {
            Some((len, written)) => {
                plain_names(&line[plain..i], names, out);
                match written {
                    Some(written) => out.push_str(&written),
                    None => out.push_str(&rest[..len]),
                }
                i += len;
                plain = i;
            }
            None => i += rest.chars().next().map_or(1, char::len_utf8),
        }
    }
    plain_names(&line[plain..], names, out);
}

/// `[label](url)` at the start of `text`: its length, label and URL
/// (without `<>`).
fn markdown_link(text: &str) -> Option<(usize, &str, &str)> {
    let close = text.find("](")?;
    let label = &text[1..close];
    if label.contains(['[', ']']) {
        return None;
    }
    let after = &text[close + 2..];
    let end = after.find(')')?;
    let url = after[..end].trim();
    let url = url.strip_prefix('<').and_then(|url| url.strip_suffix('>')).unwrap_or(url);
    Some((close + 2 + end + 1, label, url))
}

/// `label` linking to `rel`, or `label` alone without a file.
fn link(label: &str, rel: Option<&str>) -> String {
    match rel.filter(|rel| !rel.contains(['<', '>', '\n'])) {
        Some(rel) if !label.trim().is_empty() => format!("[{label}](<{SCHEME}{rel}>)"),
        _ => label.to_string(),
    }
}

/// Plain text with its file names (`card/x.toml`) and names linked.
fn plain_names(text: &str, names: &LinkNames, out: &mut String) {
    // By where they start; of two at one place, the longer first.
    let mut found = file_tokens(text, names);
    found.extend(names.find(text));
    found.sort_by_key(|(range, _)| (range.start, std::cmp::Reverse(range.end)));
    let mut done = 0;
    for (range, rel) in found {
        if range.start < done {
            continue;
        }
        out.push_str(&text[done..range.start]);
        out.push_str(&link(&text[range.clone()], Some(rel)));
        done = range.end;
    }
    out.push_str(&text[done..]);
}

/// The set's files named in `text`: `card/x.toml`, `x.toml`, `lore/x.md`.
fn file_tokens<'a>(text: &str, names: &'a LinkNames) -> Vec<(std::ops::Range<usize>, &'a str)> {
    let file_char = |ch: char| ch.is_alphanumeric() || matches!(ch, '_' | '-' | '.' | '/');
    let mut found = Vec::new();
    let mut start = None;
    for (at, ch) in text.char_indices().chain(std::iter::once((text.len(), ' '))) {
        match (file_char(ch), start) {
            (true, None) => start = Some(at),
            (false, Some(from)) => {
                start = None;
                let token = text[from..at].trim_end_matches('.');
                let lower = token.to_lowercase();
                if (lower.ends_with(".toml") || lower.ends_with(".md"))
                    && let Some(rel) = names.resolve_file(token)
                {
                    found.push((from..from + token.len(), rel));
                }
            }
            _ => {}
        }
    }
    found
}

#[cfg(test)]
#[path = "card_links_tests.rs"]
mod tests;
