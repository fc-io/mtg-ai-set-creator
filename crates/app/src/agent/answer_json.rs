//! The JSON of an answer's ```actions block ([`super::actions`]): where
//! the block is and the value it holds. The JSON parser decides where the
//! value ends, so a ``` inside a string (a code block in a lore page's
//! Markdown) can't end the block, and what follows the value (the closing
//! fence, more text) is ignored.
//!
//! JSON that breaks without being cut off (an unescaped `"` in a string,
//! often in a create_card's TOML; a missing comma) still gives the
//! actions that came whole before the break ([`salvage`]), and says where
//! it broke ([`BadJson`]), for the chat's error and for the next round,
//! which asks the model for the rest ([`super::job`]).

use std::fmt;

use serde::de::{DeserializeSeed, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The start of the actions block.
pub const FENCE: &str = "```actions";
/// Marks the break in [`BadJson::near`].
pub const HERE: &str = "<<HERE>>";
/// How many characters of the block [`BadJson::near`] quotes before the
/// break, and after it.
const NEAR_BEFORE: usize = 60;
const NEAR_AFTER: usize = 30;

/// What an answer's actions block holds.
#[derive(Debug, PartialEq)]
pub enum Block {
    /// Its JSON, whole.
    Whole(Value),
    /// Its JSON breaks off at the end of the answer: cut off. The error to
    /// show.
    CutOff(String),
    /// Its JSON is broken partway: where, and the actions that came whole
    /// before the break.
    Broken(BadJson, Vec<Value>),
}

/// An actions block whose JSON broke partway (not cut off).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BadJson {
    /// The parser's error: "expected `,` or `}` at line 17 column 67".
    pub error: String,
    /// The block around the break, the break marked [`HERE`].
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub near: String,
    /// How many of its actions came whole before the break (and were read).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub kept: usize,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

impl BadJson {
    /// The chat's error: what broke and where, and what of the block was
    /// read.
    pub fn message(&self) -> String {
        let near = match self.near.is_empty() {
            true => String::new(),
            false => format!(", near “{}”", self.near),
        };
        match self.kept {
            0 => format!("The agent's actions aren't valid JSON, so none were made: {}{near}", self.error),
            kept => format!(
                "The agent's actions aren't valid JSON: {}{near}. Only the {kept} before the break were read; action \
                 {} and the ones after it weren't made",
                self.error,
                kept + 1
            ),
        }
    }
}

/// What the last ```actions block in `answer` holds, if there is one. A
/// block cut off at the end (no closing fence) still counts when its JSON
/// is whole.
pub fn block(answer: &str) -> Option<Block> {
    let start = answer.rfind(FENCE)? + FENCE.len();
    let json = answer[start..].trim_start();
    let mut de = serde_json::Deserializer::from_str(json);
    Some(match Value::deserialize(&mut de) {
        Ok(value) => Block::Whole(value),
        Err(err) if err.is_eof() => Block::CutOff(format!(
            "The agent's answer looks cut off: its actions stop partway through, so none were made; try asking \
             again, perhaps for fewer changes at once ({err})"
        )),
        Err(err) => {
            let actions = salvage(json);
            let near = near(json, err.line(), err.column());
            Block::Broken(BadJson { error: err.to_string(), near, kept: actions.len() }, actions)
        }
    })
}

/// The actions that came whole in the broken JSON `json` before its
/// break: the elements of its top-level `"actions"` array (or of a bare
/// array), read one at a time until the one that breaks. What the object
/// holds besides (`"remaining"`, `"more"`) isn't read: it may come after
/// the break, and counts the actions lost as made.
pub fn salvage(json: &str) -> Vec<Value> {
    let mut actions = Vec::new();
    let mut de = serde_json::Deserializer::from_str(json);
    // The error is the break, known already.
    let _ = Top(&mut actions).deserialize(&mut de);
    actions
}

/// The top-level value: an object with `"actions"`, or an array.
struct Top<'a>(&'a mut Vec<Value>);

/// The actions array: each whole element is kept as it is read.
struct Items<'a>(&'a mut Vec<Value>);

impl<'de> DeserializeSeed<'de> for Top<'_> {
    type Value = ();

    fn deserialize<D: serde::Deserializer<'de>>(self, de: D) -> Result<(), D::Error> {
        de.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Top<'_> {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("an object with actions, or an array of them")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<(), A::Error> {
        Items(self.0).visit_seq(seq)
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        let actions = self.0;
        while let Some(key) = map.next_key::<String>()? {
            match key.as_str() {
                "actions" => map.next_value_seed(Items(&mut *actions))?,
                _ => drop(map.next_value::<IgnoredAny>()?),
            }
        }
        Ok(())
    }
}

impl<'de> DeserializeSeed<'de> for Items<'_> {
    type Value = ();

    fn deserialize<D: serde::Deserializer<'de>>(self, de: D) -> Result<(), D::Error> {
        de.deserialize_seq(self)
    }
}

impl<'de> Visitor<'de> for Items<'_> {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("an array of actions")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
        while let Some(action) = seq.next_element::<Value>()? {
            self.0.push(action);
        }
        Ok(())
    }
}

/// The text of `json` around the parser's `line` and `column` (1-based;
/// the column counts bytes and is the offending character's), the break
/// marked [`HERE`]: `…name = "<<HERE>>Ash Hound"\nmana_cost…`.
pub fn near(json: &str, line: usize, column: usize) -> String {
    let Some(text) = json.split('\n').nth(line.saturating_sub(1)) else {
        return String::new();
    };
    let mut at = column.saturating_sub(1).min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    let (before, after) = text.split_at(at);
    let skip = before.chars().count().saturating_sub(NEAR_BEFORE);
    let before: String = before.chars().skip(skip).collect();
    let cut = after.chars().count() > NEAR_AFTER;
    let after: String = after.chars().take(NEAR_AFTER).collect();
    let (open, close) = (if skip > 0 { "…" } else { "" }, if cut { "…" } else { "" });
    format!("{open}{}{HERE}{}{close}", before.trim_start(), after.trim_end())
}

#[cfg(test)]
mod tests {
    use super::{Block, HERE, block, near, salvage};

    const WHOLE: &str = r#"{"type": "create_card", "filename": "a.toml", "toml": "name = \"A\"\n"}"#;
    const BROKEN: &str = r#"{"type": "create_card", "filename": "b.toml", "toml": "name = "B"\n"}"#;

    #[test]
    fn the_actions_before_the_break_are_salvaged() {
        let json = format!("{{\"actions\": [\n  {WHOLE},\n  {WHOLE},\n  {BROKEN},\n  {WHOLE}\n], \"remaining\": 0}}");
        assert_eq!(salvage(&json).len(), 2);
        // A bare array, and a break in the first action.
        assert_eq!(salvage(&format!("[{WHOLE}, {BROKEN}, {WHOLE}]")).len(), 1);
        assert_eq!(salvage(&format!("{{\"actions\": [{BROKEN}, {WHOLE}]}}")).len(), 0);
        // Keys before the actions are skipped; a break before them keeps none.
        assert_eq!(salvage(&format!("{{\"note\": {{\"a\": [1]}}, \"actions\": [{WHOLE}, {BROKEN}]}}")).len(), 1);
        assert_eq!(salvage(&format!("{{\"more\": \"x\"y\", \"actions\": [{WHOLE}]}}")).len(), 0);
        // A missing comma, or a trailing one: what came whole.
        assert_eq!(salvage(&format!("[{WHOLE} {WHOLE}]")).len(), 1);
        assert_eq!(salvage(&format!("[{WHOLE}, {WHOLE},]")).len(), 2);
    }

    #[test]
    fn a_broken_block_says_where_it_broke() {
        let answer = format!("All done.\n```actions\n{{\"actions\": [\n  {WHOLE},\n  {BROKEN}\n]}}\n```");
        let Some(Block::Broken(bad, actions)) = block(&answer) else { panic!() };
        assert_eq!((actions.len(), bad.kept), (1, 1));
        assert_eq!(bad.error, "expected `,` or `}` at line 3 column 66");
        assert_eq!(
            bad.near,
            format!("…ype\": \"create_card\", \"filename\": \"b.toml\", \"toml\": \"name = \"{HERE}B\"\\n\"}}")
        );
        let message = bad.message();
        assert!(message.starts_with("The agent's actions aren't valid JSON: expected `,`"), "{message}");
        assert!(
            message.ends_with("Only the 1 before the break were read; action 2 and the ones after it weren't made")
        );
        // Cut off, and whole.
        assert!(matches!(block(&answer[..answer.find("B\"").unwrap()]), Some(Block::CutOff(_))));
        assert!(matches!(block(&format!("```actions\n[{WHOLE}")), Some(Block::CutOff(_))));
        assert!(matches!(block(&format!("```actions\n[{WHOLE}]")), Some(Block::Whole(_))));
        assert_eq!(block("No block."), None);
    }

    #[test]
    fn near_quotes_the_line_around_the_column() {
        assert_eq!(near("ab\ncdef", 2, 3), format!("cd{HERE}ef"));
        assert_eq!(near("åäö", 1, 3), format!("å{HERE}äö"), "inside a character: before it");
        let long = "x".repeat(200);
        let quoted = near(&long, 1, 101);
        assert_eq!(quoted, format!("…{}{HERE}{}…", "x".repeat(60), "x".repeat(30)));
        assert_eq!(near("ab", 4, 1), "");
    }
}
