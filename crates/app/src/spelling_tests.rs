//! The app's own words are in American English, as Magic's are (flavor
//! text, colorless, multicolor): no British spellings in the crates'
//! string literals or in the docs, but for the few that read what people
//! write ([`ALLOWED`]).

use std::path::{Path, PathBuf};

/// British spellings to keep out, lowercase. Each matches inside a word
/// too ("multicolour", "licences"), but for "grey", which must start one.
const BRITISH: &[&str] = &[
    "colour",
    "flavour",
    "licence",
    "catalogue",
    "behaviour",
    "centre",
    "grey",
    "armour",
    "neighbour",
    "favour",
    "honour",
    "dialogue",
    "summarise",
    "normalise",
    "optimise",
    "recognise",
    "analyse",
];

/// String literals that may hold a British spelling on purpose, by the end
/// of their file's path: input the app reads in either spelling, a
/// misspelled key the lint corrects, and the style words the art prompt
/// lint looks for in either spelling.
const ALLOWED: &[(&str, &str)] = &[
    ("app/src/agent/request_kind.rs", "flavour"),
    ("app/src/agent/stub.rs", "colour to"),
    ("app/src/agent/stub.rs", "flavour:"),
    ("app/src/agent/stub.rs", "flavour text:"),
    ("app/src/art/framing.rs", "centred"),
    ("app/src/art/framing.rs", "off-centre"),
    ("card/src/card.rs", "multicolour"),
    ("card/src/card.rs", "colourless"),
    // A check's color, read in British too.
    ("card/src/checks/mod.rs", "multicolour"),
    ("card/src/checks/mod.rs", "colourless"),
    ("card/src/lint/art_prompt_style.rs", "colour"),
    ("card/src/lint/unknown_field_tests.rs", "flavour_text"),
];

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn files(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            files(&path, ext, out);
        } else if path.extension().is_some_and(|e| e == ext) {
            out.push(path);
        }
    }
}

/// The British spellings in `text`.
fn british(text: &str) -> Vec<&'static str> {
    let lower = text.to_lowercase();
    BRITISH
        .iter()
        .copied()
        .filter(|word| {
            lower
                .match_indices(word)
                .any(|(at, _)| *word != "grey" || !lower[..at].chars().next_back().is_some_and(|c| c.is_alphabetic()))
        })
        .collect()
}

/// Rust source's string literals (plain, raw and byte), without comments
/// and char literals.
fn string_literals(src: &str) -> Vec<&str> {
    let bytes = src.as_bytes();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < bytes.len() {
        let rest = &src[i..];
        if rest.starts_with("//") {
            i += rest.find('\n').unwrap_or(rest.len());
        } else if rest.starts_with("/*") {
            let mut depth = 0;
            while i < bytes.len() {
                if src[i..].starts_with("/*") {
                    depth += 1;
                    i += 2;
                } else if src[i..].starts_with("*/") {
                    depth -= 1;
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    i += 1;
                }
            }
        } else if let Some(raw) = raw_string(src, i) {
            out.push(&src[i..raw]);
            i = raw;
        } else if bytes[i] == b'"' {
            let start = i;
            i += 1;
            while i < bytes.len() && bytes[i] != b'"' {
                i += if bytes[i] == b'\\' { 2 } else { 1 };
            }
            i += 1;
            out.push(&src[start..i.min(src.len())]);
        } else if bytes[i] == b'\'' {
            // A char literal ('"', '\''), else a lifetime.
            i += match (bytes.get(i + 1), bytes.get(i + 2), bytes.get(i + 3)) {
                (Some(b'\\'), _, _) => rest[2..].find('\'').map_or(1, |end| end + 3),
                (Some(_), Some(b'\''), _) => 3,
                _ => rest.chars().nth(1).map_or(1, |c| 1 + c.len_utf8()),
            };
        } else {
            i += rest.chars().next().map_or(1, char::len_utf8);
        }
    }
    out
}

/// The end of a raw string starting at `i` (`r"…"`, `br#"…"#`).
fn raw_string(src: &str, i: usize) -> Option<usize> {
    let bytes = src.as_bytes();
    if i > 0 && (bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_') {
        return None;
    }
    let mut j = i + usize::from(bytes[i] == b'b');
    if bytes.get(j) != Some(&b'r') {
        return None;
    }
    j += 1;
    let hashes = src[j..].bytes().take_while(|&b| b == b'#').count();
    j += hashes;
    if bytes.get(j) != Some(&b'"') {
        return None;
    }
    let close = format!("\"{}", "#".repeat(hashes));
    Some(src[j + 1..].find(&close).map_or(src.len(), |end| j + 1 + end + close.len()))
}

/// A Markdown line without its inline code spans (`flavor_text`,
/// `land_<color>`), which name keys and files; a code fence's line is
/// none.
fn prose(line: &str) -> String {
    if line.trim_start().starts_with("```") {
        return String::new();
    }
    line.split('`').step_by(2).collect::<Vec<_>>().join(" ")
}

#[test]
fn the_apps_words_are_in_american_english() {
    let root = repo();
    let mut problems = Vec::new();

    let mut sources = Vec::new();
    let Ok(crates) = std::fs::read_dir(root.join("crates")) else { panic!("no crates/") };
    for krate in crates.flatten() {
        files(&krate.path().join("src"), "rs", &mut sources);
    }
    assert!(sources.len() > 100, "found only {} Rust files", sources.len());
    for path in sources {
        let rel = path.strip_prefix(&root).unwrap_or(&path).to_string_lossy().replace('\\', "/");
        if rel.ends_with("spelling_tests.rs") {
            continue;
        }
        let src = std::fs::read_to_string(&path).unwrap();
        for literal in string_literals(&src) {
            let allowed = |word: &str| {
                ALLOWED
                    .iter()
                    .any(|(file, ok)| rel.ends_with(file) && ok.contains(word) && literal.to_lowercase().contains(ok))
            };
            for word in british(literal).into_iter().filter(|word| !allowed(word)) {
                problems.push(format!("{rel}: “{word}” in {}", literal.chars().take(80).collect::<String>()));
            }
        }
    }

    let mut docs = vec![root.join("README.md"), root.join("AGENTS.md")];
    files(&root.join("docs"), "md", &mut docs);
    for path in docs {
        let rel = path.strip_prefix(&root).unwrap_or(&path).to_string_lossy().replace('\\', "/");
        let text = std::fs::read_to_string(&path).unwrap();
        for (n, line) in text.lines().enumerate() {
            for word in british(&prose(line)) {
                problems.push(format!("{rel}:{}: “{word}”: {line}", n + 1));
            }
        }
    }

    assert!(
        problems.is_empty(),
        "American English, as Magic's terms (color, flavor, license, catalog, gray, center…):\n{}",
        problems.join("\n")
    );
}

/// Play Mode's bots are "LLM bots" and "Non-LLM bots": the one that calls
/// no model is never a "local bot" on screen or in the docs (the stored
/// `Source::Local` keeps its name).
#[test]
fn the_bots_without_a_model_are_never_called_local() {
    let root = repo();
    let mut problems = Vec::new();
    let mut sources = Vec::new();
    files(&root.join("crates/app/src"), "rs", &mut sources);
    for path in sources.into_iter().filter(|path| !path.ends_with("spelling_tests.rs")) {
        let src = std::fs::read_to_string(&path).unwrap();
        for literal in string_literals(&src).into_iter().filter(|l| l.to_lowercase().contains("local bot")) {
            problems.push(format!("{}: {literal}", path.display()));
        }
    }
    let mut docs = vec![root.join("README.md")];
    files(&root.join("docs"), "md", &mut docs);
    for path in docs {
        let text = std::fs::read_to_string(&path).unwrap();
        for (n, line) in text.lines().enumerate().filter(|(_, line)| prose(line).to_lowercase().contains("local bot")) {
            problems.push(format!("{}:{}: {line}", path.display(), n + 1));
        }
    }
    assert!(problems.is_empty(), "say Non-LLM bot:\n{}", problems.join("\n"));
}

#[test]
fn the_scan_finds_literals_and_skips_comments() {
    let src = "// colour\nlet a = \"Colour\"; let c = '\"'; /* grey */ let b = r#\"grey \"x\"\"#;\nfn f<'a>() {}";
    assert_eq!(string_literals(src), ["\"Colour\"", "r#\"grey \"x\"\"#"]);
    assert_eq!(british("Multicolour licences"), ["colour", "licence"]);
    assert!(british("Greyhound and greyed").contains(&"grey"));
    assert!(british("the osprey").is_empty());
    assert_eq!(prose("`land_<colour>` and flavor"), "  and flavor");
}
