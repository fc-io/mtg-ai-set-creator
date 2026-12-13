//! The examples in `docs/writing-toml.md` are what the app does: every
//! `toml` block parses as a card with no `unknown-field` lint, unless a
//! `text` block follows it, which then holds the parse error as the TOML
//! view shows it ("line 2: …") or, for a card that parses, its
//! `unknown-field` lints, one per line. A block without a top-level
//! `name` that should parse gets one put in front.

use card::Card;

const DOC: &str = include_str!("../../../docs/writing-toml.md");

/// The fenced blocks of `doc`, as (info string, text, whether only blank
/// lines separate it from the block before), indentation removed.
fn blocks(doc: &str) -> Vec<(String, String, bool)> {
    let mut blocks = Vec::new();
    let mut lines = doc.lines();
    let mut adjacent = false;
    while let Some(line) = lines.next() {
        let trimmed = line.trim_start();
        let Some(info) = trimmed.strip_prefix("```") else {
            if !trimmed.is_empty() {
                adjacent = false;
            }
            continue;
        };
        let indent = line.len() - trimmed.len();
        let mut body = String::new();
        for line in lines.by_ref() {
            if line.trim_start().starts_with("```") {
                break;
            }
            body.push_str(line.get(indent..).unwrap_or(line.trim_start()));
            body.push('\n');
        }
        blocks.push((info.trim().to_string(), body, adjacent));
        adjacent = true;
    }
    blocks
}

/// `err` as the TOML view's toolbar shows it (`card_tab::describe_error`).
fn describe(text: &str, err: &toml::de::Error) -> String {
    let message = err.message().trim();
    match err.span() {
        Some(span) => format!("line {}: {message}", text[..span.start.min(text.len())].matches('\n').count() + 1),
        None => message.to_string(),
    }
}

fn unknown_fields(card: &Card) -> Vec<String> {
    card::lint::lint(card).into_iter().filter(|lint| lint.id == "unknown-field").map(|lint| lint.message).collect()
}

#[test]
fn examples_do_what_the_page_says() {
    let blocks = blocks(DOC);
    let mut checked = 0;
    for (ix, (info, text, _)) in blocks.iter().enumerate() {
        if info != "toml" {
            continue;
        }
        checked += 1;
        let expected = blocks.get(ix + 1).filter(|(info, _, adjacent)| info == "text" && *adjacent);
        match expected {
            Some((_, said, _)) => {
                let said: Vec<&str> = said.lines().filter(|line| !line.trim().is_empty()).collect();
                let got = match Card::from_toml(text) {
                    Err(err) => vec![describe(text, &err)],
                    Ok(card) => unknown_fields(&card),
                };
                assert_eq!(got, said, "the example\n{text}");
            }
            None => {
                let has_name =
                    text.lines().take_while(|line| !line.starts_with('[')).any(|line| line.starts_with("name"));
                let text = if has_name { text.clone() } else { format!("name = \"Example\"\n{text}") };
                let card = Card::from_toml(&text).unwrap_or_else(|err| panic!("{}\n{text}", describe(&text, &err)));
                assert_eq!(unknown_fields(&card), Vec::<String>::new(), "the example\n{text}");
            }
        }
    }
    assert!(checked >= 20, "only {checked} examples found");
}
