//! MSE's hierarchical text format, the `set` file inside a `.mse-set`:
//! `key: value` lines, one tab of indentation per level, and a key with
//! nothing after its colon followed by more indented lines, which are
//! either its block of keys (`card:`) or a multi-line text value
//! (`rule_text:`). Which one depends on the key, as in MSE, so an
//! [`Entry`] keeps both readings ([`Entry::value`], [`Entry::nested`]).
//!
//! As MSE's reader (`src/util/io/reader.cpp`): keys are compared in their
//! canonical form, spaces as underscores (`casting cost` is
//! `casting_cost`, as MSE 0.3.8 wrote them); a value's leading spaces are
//! trimmed; blank lines and `#` comments at the top level are skipped.
//! As its writer (`writer.cpp`): a UTF-8 byte order mark, `\n` line ends,
//! `key: ` for an empty value, and a value with a line break or a leading
//! space written as an indented block.

/// One `key: value` line and what is indented under it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    /// In canonical form: `casting_cost`.
    pub key: String,
    /// The text after the colon, or the indented block's lines joined
    /// with `\n` (one tab less), as a multi-line value reads.
    pub value: String,
    /// The indented block read as keys; empty for a one-line value.
    pub nested: Vec<Entry>,
}

impl Entry {
    /// A text value; written on its line, or as a block if it has a line
    /// break or starts with a space.
    pub fn text(key: &str, value: impl Into<String>) -> Entry {
        Entry { key: key.into(), value: value.into(), nested: Vec::new() }
    }

    /// A block of keys (`card:`, `set_info:`).
    pub fn block(key: &str, nested: Vec<Entry>) -> Entry {
        Entry { key: key.into(), value: String::new(), nested }
    }

    /// The first nested entry named `key` (canonical form).
    pub fn get(&self, key: &str) -> Option<&Entry> {
        get(&self.nested, key)
    }

    /// The value of the first nested entry named `key`, `""` if none.
    pub fn str(&self, key: &str) -> &str {
        self.get(key).map_or("", |entry| entry.value.as_str())
    }
}

/// The first entry named `key` in `entries`.
pub fn get<'a>(entries: &'a [Entry], key: &str) -> Option<&'a Entry> {
    entries.iter().find(|entry| entry.key == key)
}

/// `casting cost` → `casting_cost`: MSE's canonical key, spaces as
/// underscores, in lower case.
pub fn canonical(key: &str) -> String {
    key.trim().replace(' ', "_").to_lowercase()
}

/// Parses a whole file (a byte order mark at its start is skipped).
pub fn parse(text: &str) -> Vec<Entry> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let lines: Vec<&str> = text.split('\n').map(|line| line.strip_suffix('\r').unwrap_or(line)).collect();
    parse_lines(&lines)
}

fn parse_lines(lines: &[&str]) -> Vec<Entry> {
    let mut entries = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        i += 1;
        if line.trim().is_empty() || line.starts_with('#') || line.starts_with('\t') {
            // Blank, a comment, or indented under nothing (MSE warns).
            continue;
        }
        let (key, value) = match line.split_once(':') {
            Some((key, value)) => (key, value.trim_start_matches([' ', '\t'])),
            None => (line, ""),
        };
        // Indented lines, and blank ones between them (a line of spaces
        // under its tab is text, as `copyright:` with ` ` in it).
        let mut block: Vec<&str> = Vec::new();
        let mut content = 0;
        while i < lines.len() && (lines[i].starts_with('\t') || lines[i].trim().is_empty()) {
            block.push(lines[i].strip_prefix('\t').unwrap_or(""));
            if lines[i].starts_with('\t') {
                content = block.len();
            }
            i += 1;
        }
        block.truncate(content);
        let entry = if value.is_empty() && !block.is_empty() {
            Entry { key: canonical(key), value: block.join("\n"), nested: parse_lines(&block) }
        } else {
            Entry::text(&canonical(key), value)
        };
        entries.push(entry);
    }
    entries
}

/// The file's text for `entries`, as MSE writes it: a byte order mark,
/// then one line per key.
pub fn write(entries: &[Entry]) -> String {
    let mut out = String::from("\u{feff}");
    write_entries(&mut out, entries, 0);
    out
}

fn write_entries(out: &mut String, entries: &[Entry], depth: usize) {
    for entry in entries {
        let indent = "\t".repeat(depth);
        if entry.value.is_empty() && !entry.nested.is_empty() {
            out.push_str(&format!("{indent}{}:\n", entry.key));
            write_entries(out, &entry.nested, depth + 1);
        } else if entry.value.contains('\n') || entry.value.starts_with(char::is_whitespace) {
            out.push_str(&format!("{indent}{}:\n", entry.key));
            for line in entry.value.split('\n') {
                out.push_str(&format!("{indent}\t{line}\n"));
            }
        } else {
            out.push_str(&format!("{indent}{}: {}\n", entry.key, entry.value));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SET: &str = "\u{feff}mse_version: 2.0.2\ngame: magic\nset_info:\n\ttitle: Pirates\n\tsymbol: \ncard:\n\tname: Storm Petrel\n\tcasting cost: 3U\n\trule_text:\n\t\tFlying\n\t\t\n\t\tWhen it enters, draw a card.\n\tcopyright:\n\t\t \n\tstyling_data:\n\t\tchop_bottom: 7\n\n# a comment\ncard:\n\tname: Other\n";

    #[test]
    fn parses_keys_blocks_and_multiline_text() {
        let doc = parse(SET);
        assert_eq!(doc.len(), 5);
        assert_eq!(doc[0], Entry::text("mse_version", "2.0.2"));
        assert_eq!(doc[2].str("title"), "Pirates");
        assert_eq!(doc[2].str("symbol"), "");
        let card = &doc[3];
        assert_eq!(card.str("casting_cost"), "3U");
        assert_eq!(card.str("rule_text"), "Flying\n\nWhen it enters, draw a card.");
        assert_eq!(card.str("copyright"), " ");
        assert_eq!(card.get("styling_data").unwrap().str("chop_bottom"), "7");
        assert_eq!(doc[4].str("name"), "Other");
    }

    #[test]
    fn writes_as_mse_does() {
        let entries = vec![
            Entry::text("mse_version", "2.0.2"),
            Entry::block(
                "card",
                vec![
                    Entry::text("name", "Bolt"),
                    Entry::text("image", ""),
                    Entry::text("rule_text", "Line one\nLine two"),
                    Entry::text("copyright", " x"),
                    Entry::block("styling_data", vec![Entry::text("dfc_type", "transforming")]),
                ],
            ),
        ];
        let text = write(&entries);
        assert_eq!(
            text,
            "\u{feff}mse_version: 2.0.2\ncard:\n\tname: Bolt\n\timage: \n\trule_text:\n\t\tLine one\n\t\tLine two\n\tcopyright:\n\t\t x\n\tstyling_data:\n\t\tdfc_type: transforming\n"
        );
        let again = parse(&text);
        assert_eq!(again[1].str("rule_text"), "Line one\nLine two");
        assert_eq!(again[1].str("copyright"), " x");
        assert_eq!(again[1].get("styling_data").unwrap().str("dfc_type"), "transforming");
    }

    #[test]
    fn a_parsed_block_writes_back_unchanged() {
        let text = "card:\n\tname: A\n\tstyling_data:\n\t\tchop_bottom: 7\n\t\toverlay: \n";
        let doc = parse(text);
        assert_eq!(write(&doc), format!("\u{feff}{text}"));
    }
}
