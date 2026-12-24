//! The optional AI judge (`--judge`): a second request to the same backend
//! with the case's request, the answer and what it changed, scored 1–5 on
//! Magic design sense, Oracle templating and fit with the set's lore.

use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use super::snapshot::Snapshot;

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
pub struct JudgeScore {
    pub design: f64,
    pub templating: f64,
    pub lore: f64,
    #[serde(default)]
    pub notes: String,
}

impl JudgeScore {
    pub fn mean(&self) -> f64 {
        (self.design + self.templating + self.lore) / 3.0
    }
}

/// The most of each changed file the judge sees.
const FILE_CHARS: usize = 2_500;
/// The most changed files it sees.
const FILES: usize = 20;

/// The judge's message: the rubric, the request, the answer and the
/// changed card files, before and after.
pub fn message(request: &str, answer: &str, notes: Option<&str>, before: &Snapshot, after: &Snapshot) -> String {
    let mut out = String::from(
        "You are judging another assistant's answer to a request about this Magic set; do not change anything \
         and do not write an actions block. Score each 1 (poor) to 5 (excellent):\n\
         - design: Magic design sense (power level and cost for the rarity, a clear role, fits its color and the \
         set's archetypes, no rules nonsense);\n\
         - templating: modern Oracle templating and correct card fields;\n\
         - lore: fits the set's world and lore (names, flavor, tone).\n\
         Answer with one line of JSON and nothing else: \
         {\"design\": n, \"templating\": n, \"lore\": n, \"notes\": \"one or two sentences\"}\n\n",
    );
    if let Some(notes) = notes {
        let _ = writeln!(out, "What to weigh for this request: {notes}\n");
    }
    let _ = writeln!(out, "## The request\n{request}\n\n## The answer's text\n{}\n", answer.trim());
    let _ = writeln!(out, "## What it changed");
    let cut = |text: &str| text.chars().take(FILE_CHARS).collect::<String>();
    let mut shown = 0;
    for (path, file) in after.created(before) {
        if shown == FILES {
            break;
        }
        let _ = writeln!(out, "\n### New: {path}\n```toml\n{}\n```", cut(&file.text));
        shown += 1;
    }
    for (path, file) in after.changed(before) {
        if shown == FILES {
            break;
        }
        let was = before.cards.get(path).map(|was| was.text.as_str()).unwrap_or_default();
        let _ = writeln!(
            out,
            "\n### Changed: {path}\nBefore:\n```toml\n{}\n```\nAfter:\n```toml\n{}\n```",
            cut(was),
            cut(&file.text)
        );
        shown += 1;
    }
    for page in after.lore.difference(&before.lore) {
        let _ = writeln!(out, "\n### New lore page: {page}");
    }
    if shown == 0 {
        out.push_str("\nNo card files changed.\n");
    }
    out
}

/// The scores in the judge's answer: the first `{…}` holding them.
pub fn parse(answer: &str) -> Option<JudgeScore> {
    let mut from = 0;
    while let Some(start) = answer[from..].find('{').map(|at| at + from) {
        let end = answer[start..].find('}').map(|at| at + start + 1)?;
        if let Ok(score) = serde_json::from_str::<JudgeScore>(&answer[start..end]) {
            let ok = |n: f64| (1.0..=5.0).contains(&n);
            if ok(score.design) && ok(score.templating) && ok(score.lore) {
                return Some(score);
            }
        }
        from = start + 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_scores_line() {
        let answer = "Here you go:\n{\"design\": 4, \"templating\": 5, \"lore\": 3.5, \"notes\": \"Solid.\"}";
        let score = parse(answer).unwrap();
        assert_eq!((score.design, score.templating, score.lore), (4.0, 5.0, 3.5));
        assert_eq!(score.notes, "Solid.");
        assert_eq!(parse("{\"design\": 9, \"templating\": 1, \"lore\": 1}"), None);
        assert_eq!(parse("no scores"), None);
    }
}
