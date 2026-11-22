//! "Let AI merge": one agent request with the three versions of a file
//! (the base, mine, theirs), answered with the merged file in a ```toml
//! block, which must parse (as a card, for a card file) before it is shown
//! as a preview to accept, edit or reject. The app sends [`request`]
//! through its agent backend; the stub backend answers with [`stub_merge`].

use std::path::Path;

use anyhow::{Context as _, anyhow, bail};

use crate::merge::{FieldMerge, Side, apply};

/// How a merge request starts (the stub backend looks for it).
pub const MERGE_REQUEST: &str = "Merge two versions of";

const BASE: &str = "----- BASE (the version both started from) -----";
const MINE: &str = "----- MINE -----";
const THEIRS: &str = "----- THEIRS -----";
const END: &str = "----- END -----";

/// The message: what to merge and how to answer. AI prompt: github-merge
pub fn request(path: &str, base: Option<&str>, mine: &str, theirs: &str, them: &str) -> String {
    let mut out = format!(
        "{MERGE_REQUEST} {path}. Two people edited this file at the same time: me, and {them}. Merge them into \
         one file that keeps what each of us meant: take a change only one side made; where both changed the \
         same field, combine the two if they fit together (rules text abilities, flavor ideas), otherwise pick \
         the better one for the set. Keep every field and the file's layout. Don't use any actions: answer \
         with one sentence on what you did, then the whole merged file in a single ```toml code block.\n\n"
    );
    out.push_str(&format!("{BASE}\n{}\n", base.unwrap_or("(none: the file is new on both sides)")));
    out.push_str(&format!("{MINE}\n{mine}\n{THEIRS}\n{theirs}\n{END}\n"));
    out
}

/// The three versions in a [`request`], for the stub backend.
pub fn parse_request(message: &str) -> Option<(Option<String>, String, String)> {
    let section = |start: &str, end: &str| -> Option<String> {
        let from = message.find(start)? + start.len();
        let to = from + message[from..].find(end)?;
        Some(message[from..to].trim_start_matches('\n').trim_end_matches('\n').to_string() + "\n")
    };
    let base = section(BASE, MINE)?;
    let base = (!base.starts_with("(none")).then_some(base);
    Some((base, section(MINE, THEIRS)?, section(THEIRS, END)?))
}

/// The merged file in an answer: its last ```toml block (or last ```
/// block).
pub fn extract_toml(answer: &str) -> Option<String> {
    let mut found = None;
    let mut rest = answer;
    while let Some(start) = rest.find("```") {
        let after = &rest[start + 3..];
        let line_end = after.find('\n')?;
        let lang = after[..line_end].trim().to_lowercase();
        let body = &after[line_end + 1..];
        let end = body.find("```")?;
        if lang.is_empty() || lang == "toml" {
            found = Some(body[..end].trim_end().to_string() + "\n");
        }
        rest = &body[end + 3..];
    }
    found
}

/// Checks the merged text: valid TOML, and a card that parses for a card
/// file (`card/x.toml`); the text, or why not.
pub fn validate(path: &str, text: &str) -> anyhow::Result<String> {
    toml::from_str::<toml::Table>(text).context("the merge isn't valid TOML")?;
    if card::project::is_card_file(Path::new(path)) {
        card::Card::from_toml(text).map_err(|err| anyhow!("the merge isn't a valid card: {err}"))?;
    }
    if text.trim().is_empty() {
        bail!("the merge is empty");
    }
    Ok(text.to_string())
}

/// The merged file from an answer, checked.
pub fn merged_from_answer(path: &str, answer: &str) -> anyhow::Result<String> {
    let text = extract_toml(answer).ok_or_else(|| anyhow!("the answer has no ```toml block"))?;
    validate(path, &text)
}

/// The stub's merge: every one-sided change, and for each field both
/// changed the longer text (theirs for anything else).
pub fn stub_merge(base: Option<&str>, mine: &str, theirs: &str) -> anyhow::Result<String> {
    let merge = FieldMerge::new(base, mine, theirs)?;
    apply(&merge, mine, theirs, |change| {
        let len = |value: &Option<toml::Value>| value.as_ref().and_then(|v| v.as_str()).map(str::len);
        match (len(&change.mine), len(&change.theirs)) {
            (Some(mine), Some(theirs)) if mine > theirs => Some(Side::Mine),
            _ => Some(Side::Theirs),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE_TEXT: &str = "name = \"Serra Angel\"\nrules_text = \"Flying\"\nflavor_text = \"Wings.\"\n";

    #[test]
    fn a_request_carries_the_three_versions() {
        let mine = BASE_TEXT.replace("Flying", "Flying, vigilance");
        let theirs = BASE_TEXT.replace("Wings.", "Light.");
        let message = request("card/serra_angel.toml", Some(BASE_TEXT), &mine, &theirs, "Anna");
        assert!(message.starts_with(MERGE_REQUEST));
        let (base, m, t) = parse_request(&message).unwrap();
        assert_eq!((base.as_deref(), m.as_str(), t.as_str()), (Some(BASE_TEXT), mine.as_str(), theirs.as_str()));
        let message = request("card/x.toml", None, &mine, &theirs, "Anna");
        assert_eq!(parse_request(&message).unwrap().0, None);
    }

    #[test]
    fn finds_and_checks_the_merged_file() {
        let answer = "I kept both.\n```toml\nname = \"Serra Angel\"\nrules_text = \"Flying, vigilance\"\n```\n";
        let text = merged_from_answer("card/serra_angel.toml", answer).unwrap();
        assert_eq!(text, "name = \"Serra Angel\"\nrules_text = \"Flying, vigilance\"\n");
        assert!(merged_from_answer("card/x.toml", "No block here").is_err());
        let bad = "```toml\nname = \n```";
        assert!(merged_from_answer("card/x.toml", bad).unwrap_err().to_string().contains("valid TOML"));
        // A card must parse as a card.
        let not_card = "```toml\nname = 3\n```";
        assert!(merged_from_answer("card/x.toml", not_card).unwrap_err().to_string().contains("valid card"));
    }

    #[test]
    fn the_stub_merges_by_length() {
        let mine = BASE_TEXT.replace("Flying", "Flying, vigilance");
        let theirs = BASE_TEXT.replace("Flying", "Reach").replace("Wings.", "Light.");
        let merged = stub_merge(Some(BASE_TEXT), &mine, &theirs).unwrap();
        assert!(merged.contains("Flying, vigilance") && merged.contains("Light."), "{merged}");
        assert!(validate("card/serra_angel.toml", &merged).is_ok());
    }
}
